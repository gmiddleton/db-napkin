'use strict';

const { app, BrowserWindow, Menu, dialog, ipcMain, nativeTheme, shell } = require('electron');
const path = require('path');
const { writeXlsx } = require('./xlsx');

const isMac = process.platform === 'darwin';
let win = null;

function createWindow() {
  win = new BrowserWindow({
    width: 1280,
    height: 820,
    minWidth: 640,
    minHeight: 400,
    title: 'Napkin',
    show: false,
    backgroundColor: nativeTheme.shouldUseDarkColors ? '#131715' : '#f3f5f4',
    icon: isMac ? undefined : path.join(__dirname, 'icon.png'),
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      spellcheck: false
    }
  });

  win.loadFile(path.join(__dirname, 'index.html'));
  win.once('ready-to-show', () => win.show());

  // Keep the window on the app: no navigation, no popups.
  win.webContents.on('will-navigate', e => e.preventDefault());
  win.webContents.setWindowOpenHandler(({ url }) => {
    if (/^https?:\/\//.test(url)) shell.openExternal(url);
    return { action: 'deny' };
  });
  // Ctrl/⌘ + scroll is the sheet's own zoom, not page zoom.
  win.webContents.setVisualZoomLevelLimits(1, 1);

  win.on('closed', () => { win = null; });
}

/* ---------- Menu ---------- */
// Shortcuts the sheet already handles itself are shown in the menu but not
// registered on Linux, so a key press never fires twice. macOS always
// registers them; the sheet ignores a menu action that repeats a key press.
function send(action) {
  const target = BrowserWindow.getFocusedWindow() || win;
  if (target) target.webContents.send('menu', action);
}
const item = (label, accelerator, action, extra = {}) => ({
  label, accelerator, registerAccelerator: false, click: () => send(action), ...extra
});

function buildMenu() {
  const template = [
    ...(isMac ? [{ role: 'appMenu' }] : []),
    {
      label: 'File',
      submenu: [
        { label: 'Export to Excel…', accelerator: 'CmdOrCtrl+E', click: () => send('export') },
        { type: 'separator' },
        { label: 'Clear Sheet', click: () => send('clear') },
        { type: 'separator' },
        isMac ? { role: 'close' } : { role: 'quit' }
      ]
    },
    {
      label: 'Edit',
      submenu: [
        item('Undo', 'CmdOrCtrl+Z', 'undo'),
        item('Redo', isMac ? 'Shift+Cmd+Z' : 'Ctrl+Y', 'redo'),
        { type: 'separator' },
        { role: 'cut', registerAccelerator: false },
        { role: 'copy', registerAccelerator: false },
        { role: 'paste', registerAccelerator: false },
        item('Select All', 'CmdOrCtrl+A', 'selectAll')
      ]
    },
    {
      label: 'Format',
      submenu: [
        item('Bold', 'CmdOrCtrl+B', 'bold'),
        { type: 'separator' },
        { label: 'Make Table', click: () => send('table') },
        { label: 'Remove Table', click: () => send('untable') }
      ]
    },
    {
      label: 'View',
      submenu: [
        item('Zoom In', 'CmdOrCtrl+=', 'zoomIn'),
        item('Zoom Out', 'CmdOrCtrl+-', 'zoomOut'),
        item('Actual Size', 'CmdOrCtrl+0', 'zoomReset'),
        { type: 'separator' },
        { role: 'togglefullscreen' }
      ]
    },
    ...(isMac ? [{ role: 'windowMenu' }] : [])
  ];
  Menu.setApplicationMenu(Menu.buildFromTemplate(template));
}

ipcMain.handle('export-xlsx', async (event, state) => {
  const owner = BrowserWindow.fromWebContents(event.sender);
  const d = new Date();
  const stamp = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  const { canceled, filePath } = await dialog.showSaveDialog(owner, {
    title: 'Export to Excel',
    defaultPath: path.join(app.getPath('documents'), `napkin-${stamp}.xlsx`),
    filters: [{ name: 'Excel Workbook', extensions: ['xlsx'] }]
  });
  if (canceled || !filePath) return { saved: false };
  const out = filePath.toLowerCase().endsWith('.xlsx') ? filePath : filePath + '.xlsx';
  await writeXlsx(state, out);
  return { saved: true, path: out };
});

/* ---------- App lifecycle ---------- */
app.setName('Napkin');
app.whenReady().then(() => {
  buildMenu();
  createWindow();
  app.on('activate', () => { if (!BrowserWindow.getAllWindows().length) createWindow(); });
});
app.on('window-all-closed', () => { if (!isMac) app.quit(); });

