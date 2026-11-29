'use strict';

const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('napkin', {
  platform: process.platform,
  exportXlsx: state => ipcRenderer.invoke('export-xlsx', state),
  onMenu: cb => ipcRenderer.on('menu', (_e, action) => cb(action))
});
