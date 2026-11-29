'use strict';

const ExcelJS = require('exceljs');

/* ---------- Excel export ---------- */
const hex = s => (typeof s === 'string' && /^#[0-9a-f]{6}$/i.test(s) ? s.slice(1).toUpperCase() : '1F7A6D');
function tint(color, amount) {
  // Mix the colour with white; amount is the share of colour (0–1).
  const n = parseInt(hex(color), 16);
  const ch = shift => Math.round(((n >> shift) & 255) * amount + 255 * (1 - amount));
  return [ch(16), ch(8), ch(0)].map(v => v.toString(16).padStart(2, '0')).join('').toUpperCase();
}
function toValue(v) {
  // Plain numbers become numbers so Excel doesn't flag "number stored as text".
  // Leading zeros (IDs, codes) stay text.
  if (/^-?(0|[1-9]\d{0,14})(\.\d+)?$/.test(v)) return Number(v);
  return v;
}

async function writeXlsx(state, filePath) {
  const cells = state && typeof state.cells === 'object' ? state.cells : {};
  const bold = state && typeof state.bold === 'object' ? state.bold : {};
  const tables = Array.isArray(state && state.tables) ? state.tables : [];
  const colW = Array.isArray(state && state.colW) ? state.colW : [];

  const wb = new ExcelJS.Workbook();
  wb.creator = 'Napkin';
  wb.created = new Date();
  const ws = wb.addWorksheet('Sheet1');
  ws.columns = colW.map(w => ({ width: Math.max(4, Math.round((Number(w) || 120) / 7)) }));

  const tmap = {};
  for (const T of tables) {
    for (let r = T.r1; r <= T.r2; r++) for (let c = T.c1; c <= T.c2; c++) tmap[r + ',' + c] = T;
  }
  const keys = new Set([...Object.keys(cells), ...Object.keys(bold), ...Object.keys(tmap)]);

  for (const k of keys) {
    const [r, c] = k.split(',').map(Number);
    if (!Number.isInteger(r) || !Number.isInteger(c) || r < 0 || c < 0) continue;
    const cell = ws.getCell(r + 1, c + 1);
    const v = cells[k];
    if (typeof v === 'string' && v !== '') cell.value = toValue(v);

    const T = tmap[k];
    const isHead = T && r === T.r1;
    const font = { name: 'Calibri', size: 11 };
    if (bold[k] || isHead) font.bold = true;

    if (T) {
      const main = hex(T.color);
      const line = { style: 'thin', color: { argb: 'FF' + tint(T.color, 0.3) } };
      const edge = { style: 'medium', color: { argb: 'FF' + main } };
      if (isHead) {
        font.color = { argb: 'FFFFFFFF' };
        cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF' + main } };
      } else {
        const banded = (r - T.r1) % 2 === 0;
        cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF' + tint(T.color, banded ? 0.13 : 0.05) } };
      }
      cell.border = {
        top: r === T.r1 ? edge : line,
        bottom: r === T.r2 ? edge : line,
        left: c === T.c1 ? edge : line,
        right: c === T.c2 ? edge : line
      };
    }
    cell.font = font;
  }

  await wb.xlsx.writeFile(filePath);
}

module.exports = { writeXlsx };
