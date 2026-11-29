(() => {
  const ROWS = 200, COLS = 26, BASE_W = 120, HEAD_W = 46;
  const PALETTE = ['#1f7a6d', '#2f5fb3', '#b0650f', '#8a3f7a', '#56606b'];
  const ZOOMS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
  const api = window.napkin || null;
  const MOD = (api ? api.platform === 'darwin' : /Mac/.test(navigator.platform)) ? '⌘' : 'Ctrl';
  const $ = id => document.getElementById(id);
  const scroller = $('scroller'), wrap = $('wrap'), grid = $('grid'), colsEl = $('cols'),
        headRow = $('headRow'), bodyEl = $('body'), selEl = $('sel'), actEl = $('act'), editor = $('editor');

  let S = { cells: {}, bold: {}, tables: [], colW: Array(COLS).fill(BASE_W), nextColor: 0 };
  let z = 1, act = { r: 0, c: 0 }, head = { r: 0, c: 0 }, editing = false, drag = null;
  const undoStack = [], redoStack = [];

  const key = (r, c) => r + ',' + c;
  const colName = c => String.fromCharCode(65 + c);
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const rect = () => ({
    r1: Math.min(act.r, head.r), r2: Math.max(act.r, head.r),
    c1: Math.min(act.c, head.c), c2: Math.max(act.c, head.c)
  });
  const single = R => R.r1 === R.r2 && R.c1 === R.c2;
  const contains = (T, r, c) => r >= T.r1 && r <= T.r2 && c >= T.c1 && c <= T.c2;
  const intersects = (A, B) => A.r1 <= B.r2 && B.r1 <= A.r2 && A.c1 <= B.c2 && B.c1 <= A.c2;
  const tableAt = (r, c) => S.tables.find(T => contains(T, r, c));

  /* ---------- Build the grid ---------- */
  const colEls = [], tdEls = [], colHeads = [], rowHeads = [];
  const headCol = document.createElement('col');
  colsEl.appendChild(headCol);
  const corner = document.createElement('th');
  corner.className = 'corner';
  corner.title = 'Select all';
  headRow.appendChild(corner);
  for (let c = 0; c < COLS; c++) {
    const col = document.createElement('col');
    colsEl.appendChild(col); colEls.push(col);
    const th = document.createElement('th');
    th.className = 'ch'; th.dataset.c = c; th.textContent = colName(c);
    const rz = document.createElement('div');
    rz.className = 'rz'; rz.dataset.c = c; rz.title = 'Drag to resize';
    th.appendChild(rz);
    headRow.appendChild(th); colHeads.push(th);
  }
  const frag = document.createDocumentFragment();
  for (let r = 0; r < ROWS; r++) {
    const tr = document.createElement('tr');
    const th = document.createElement('th');
    th.className = 'rh'; th.dataset.r = r; th.textContent = r + 1;
    tr.appendChild(th); rowHeads.push(th);
    const row = [];
    for (let c = 0; c < COLS; c++) {
      const td = document.createElement('td');
      td.dataset.r = r; td.dataset.c = c;
      tr.appendChild(td); row.push(td);
    }
    tdEls.push(row);
    frag.appendChild(tr);
  }
  bodyEl.appendChild(frag);

  $('hint').innerHTML =
    `Type to fill · <kbd>F2</kbd> or double-click to edit · <kbd>${MOD} B</kbd> bold · <kbd>${MOD}</kbd> + scroll to zoom`;
  $('zoomOut').title = `Zoom out (${MOD} −)`;
  $('zoomIn').title = `Zoom in (${MOD} +)`;
  $('zoomReset').title = `Reset to 100% (${MOD} 0)`;
  $('boldBtn').title = `Bold (${MOD} B)`;
  $('tableBtn').title = 'Turn the selected cells into a table. The first row becomes the header. With one cell selected, the filled block around it is used.';
  $('undoBtn').title = `Undo (${MOD} Z)`;
  $('redoBtn').title = `Redo (${MOD} Shift Z)`;

  PALETTE.forEach(color => {
    const b = document.createElement('button');
    b.style.setProperty('--sw', color);
    b.dataset.color = color;
    b.setAttribute('aria-label', 'Table colour');
    b.setAttribute('aria-pressed', 'false');
    $('swatches').appendChild(b);
  });

  /* ---------- Rendering ---------- */
  function applyWidths() {
    headCol.style.width = HEAD_W * z + 'px';
    let total = HEAD_W * z;
    for (let c = 0; c < COLS; c++) {
      const w = S.colW[c] * z;
      colEls[c].style.width = w + 'px';
      total += w;
    }
    grid.style.width = total + 'px';
  }

  function renderCells() {
    const tmap = {};
    S.tables.forEach(T => {
      for (let r = T.r1; r <= T.r2; r++) for (let c = T.c1; c <= T.c2; c++) tmap[key(r, c)] = T;
    });
    for (let r = 0; r < ROWS; r++) {
      for (let c = 0; c < COLS; c++) {
        const k = key(r, c), td = tdEls[r][c], T = tmap[k];
        const v = S.cells[k] || '';
        if (td.textContent !== v) td.textContent = v;
        let cls = S.bold[k] ? 'b' : '';
        let sh = '';
        if (T) {
          cls += ' t' + (r === T.r1 ? ' h' : ((r - T.r1) % 2 === 0 ? ' band' : ''));
          td.style.setProperty('--tc', T.color);
          const s = [];
          if (c === T.c1) s.push('inset 2px 0 0 var(--tc)');
          if (c === T.c2) s.push('inset -2px 0 0 var(--tc)');
          if (r === T.r2) s.push('inset 0 -2px 0 var(--tc)');
          sh = s.join(', ');
        } else if (td.style.length) {
          td.style.removeProperty('--tc');
        }
        if (td.className !== cls) td.className = cls;
        if (td.dataset.sh !== sh) { td.style.boxShadow = sh; td.dataset.sh = sh; }
      }
    }
  }

  function cellBox(r, c) {
    const a = tdEls[r][c].getBoundingClientRect(), w = wrap.getBoundingClientRect();
    return { left: a.left - w.left, top: a.top - w.top, width: a.width, height: a.height };
  }
  function place(el, b) {
    el.style.left = b.left + 'px'; el.style.top = b.top + 'px';
    el.style.width = b.width + 'px'; el.style.height = b.height + 'px';
  }

  function renderSelection() {
    const R = rect();
    const a = cellBox(R.r1, R.c1), b = cellBox(R.r2, R.c2);
    place(selEl, { left: a.left, top: a.top, width: b.left + b.width - a.left, height: b.top + b.height - a.top });
    selEl.hidden = single(R);
    place(actEl, cellBox(act.r, act.c));
    actEl.hidden = editing;

    for (let c = 0; c < COLS; c++) colHeads[c].classList.toggle('on', c >= R.c1 && c <= R.c2);
    for (let r = 0; r < ROWS; r++) rowHeads[r].classList.toggle('on', r >= R.r1 && r <= R.r2);

    const A1 = (r, c) => colName(c) + (r + 1);
    $('ref').textContent = single(R) ? A1(act.r, act.c) : `${A1(R.r1, R.c1)}:${A1(R.r2, R.c2)}`;
    if (!$('info').classList.contains('flash')) {
      const nr = R.r2 - R.r1 + 1, nc = R.c2 - R.c1 + 1;
      $('info').textContent = single(R) ? '' : `${nr} ${nr === 1 ? 'row' : 'rows'} × ${nc} ${nc === 1 ? 'column' : 'columns'}`;
    }

    let allBold = true;
    for (let r = R.r1; r <= R.r2 && allBold; r++)
      for (let c = R.c1; c <= R.c2; c++) if (!S.bold[key(r, c)]) { allBold = false; break; }
    $('boldBtn').setAttribute('aria-pressed', String(allBold));

    const T = tableAt(act.r, act.c);
    $('untableBtn').disabled = !T;
    $('swatches').hidden = !T;
    if (T) $('swatches').querySelectorAll('button').forEach(b =>
      b.setAttribute('aria-pressed', String(b.dataset.color === T.color)));
  }

  function renderAll() {
    applyWidths(); renderCells(); renderSelection(); updateUndo();
  }

  let flashTimer;
  function flash(msg) {
    const info = $('info');
    info.textContent = msg; info.classList.add('flash');
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => { info.classList.remove('flash'); renderSelection(); }, 3500);
  }

  function ensureVisible(r, c) {
    const td = tdEls[r][c].getBoundingClientRect(), sr = scroller.getBoundingClientRect();
    const top = sr.top + headRow.getBoundingClientRect().height + 1;
    const left = sr.left + corner.getBoundingClientRect().width + 1;
    const bottom = sr.top + scroller.clientTop + scroller.clientHeight;
    const right = sr.left + scroller.clientLeft + scroller.clientWidth;
    if (td.top < top) scroller.scrollTop -= top - td.top;
    else if (td.bottom > bottom) scroller.scrollTop += td.bottom - bottom;
    if (td.left < left) scroller.scrollLeft -= left - td.left;
    else if (td.right > right) scroller.scrollLeft += Math.min(td.right - right, td.left - left);
  }

  /* ---------- Undo ---------- */
  function checkpoint() {
    undoStack.push(JSON.stringify(S));
    if (undoStack.length > 300) undoStack.shift();
    redoStack.length = 0;
    updateUndo();
  }
  function undo() {
    if (!undoStack.length) return;
    redoStack.push(JSON.stringify(S));
    S = JSON.parse(undoStack.pop());
    renderAll();
  }
  function redo() {
    if (!redoStack.length) return;
    undoStack.push(JSON.stringify(S));
    S = JSON.parse(redoStack.pop());
    renderAll();
  }
  function updateUndo() {
    $('undoBtn').disabled = !undoStack.length;
    $('redoBtn').disabled = !redoStack.length;
  }

  /* ---------- Editing ---------- */
  function isHeaderCell(r, c) { const T = tableAt(r, c); return T && T.r1 === r; }

  function placeEditor() {
    const b = cellBox(act.r, act.c);
    place(editor, b);
    editor.style.minWidth = b.width + 'px';
    editor.style.width = b.width + 'px';
    if (editor.scrollWidth > editor.clientWidth) editor.style.width = editor.scrollWidth + 12 * z + 'px';
  }
  function startEdit(keep, initial) {
    const k = key(act.r, act.c);
    editing = true;
    ensureVisible(act.r, act.c);
    editor.value = keep ? (S.cells[k] || '') : (initial || '');
    editor.className = 'editor' + (S.bold[k] || isHeaderCell(act.r, act.c) ? ' b' : '');
    editor.hidden = false;
    actEl.hidden = true;
    placeEditor();
    editor.focus({ preventScroll: true });
    const n = editor.value.length;
    editor.setSelectionRange(n, n);
  }
  function commit() {
    if (!editing) return;
    editing = false;
    const k = key(act.r, act.c), v = editor.value;
    if ((S.cells[k] || '') !== v) {
      checkpoint();
      if (v) S.cells[k] = v; else delete S.cells[k];
    }
    editor.hidden = true;
    renderCells(); renderSelection();
    scroller.focus({ preventScroll: true });
  }
  function cancel() {
    if (!editing) return;
    editing = false;
    editor.hidden = true;
    renderSelection();
    scroller.focus({ preventScroll: true });
  }
  editor.addEventListener('input', placeEditor);
  editor.addEventListener('blur', () => { if (editing) commit(); });

  /* ---------- Actions ---------- */
  function move(dr, dc, extend) {
    const base = extend ? head : act;
    const n = { r: clamp(base.r + dr, 0, ROWS - 1), c: clamp(base.c + dc, 0, COLS - 1) };
    if (extend) head = n; else { act = n; head = { ...n }; }
    ensureVisible(n.r, n.c);
    renderSelection();
  }

  function selectAll() {
    act = { r: 0, c: 0 }; head = { r: ROWS - 1, c: COLS - 1 }; renderSelection();
  }

  function toggleBold() {
    commit();
    const R = rect();
    let all = true;
    for (let r = R.r1; r <= R.r2 && all; r++)
      for (let c = R.c1; c <= R.c2; c++) if (!S.bold[key(r, c)]) { all = false; break; }
    checkpoint();
    for (let r = R.r1; r <= R.r2; r++)
      for (let c = R.c1; c <= R.c2; c++) {
        if (all) delete S.bold[key(r, c)]; else S.bold[key(r, c)] = 1;
      }
    renderCells(); renderSelection();
  }

  function clearSelection() {
    const R = rect();
    let any = false;
    for (let r = R.r1; r <= R.r2; r++)
      for (let c = R.c1; c <= R.c2; c++) if (S.cells[key(r, c)]) any = true;
    if (!any) return;
    checkpoint();
    for (let r = R.r1; r <= R.r2; r++)
      for (let c = R.c1; c <= R.c2; c++) delete S.cells[key(r, c)];
    renderCells(); renderSelection();
  }

  function filledIn(r1, r2, c1, c2) {
    for (let r = Math.max(0, r1); r <= Math.min(ROWS - 1, r2); r++)
      for (let c = Math.max(0, c1); c <= Math.min(COLS - 1, c2); c++)
        if (S.cells[key(r, c)]) return true;
    return false;
  }
  function currentRegion(r, c) {
    const b = { r1: r, r2: r, c1: c, c2: c };
    let changed = true;
    while (changed) {
      changed = false;
      if (b.r1 > 0 && filledIn(b.r1 - 1, b.r1 - 1, b.c1 - 1, b.c2 + 1)) { b.r1--; changed = true; }
      if (b.r2 < ROWS - 1 && filledIn(b.r2 + 1, b.r2 + 1, b.c1 - 1, b.c2 + 1)) { b.r2++; changed = true; }
      if (b.c1 > 0 && filledIn(b.r1 - 1, b.r2 + 1, b.c1 - 1, b.c1 - 1)) { b.c1--; changed = true; }
      if (b.c2 < COLS - 1 && filledIn(b.r1 - 1, b.r2 + 1, b.c2 + 1, b.c2 + 1)) { b.c2++; changed = true; }
    }
    return b;
  }

  function makeTable() {
    commit();
    let R = rect();
    if (single(R)) {
      R = currentRegion(act.r, act.c);
      if (single(R) && !S.cells[key(R.r1, R.c1)]) {
        flash('Select the cells for the table first, or type the column names and try again.');
        return;
      }
    }
    checkpoint();
    S.tables = S.tables.filter(T => !intersects(T, R));
    S.tables.push({ ...R, color: PALETTE[S.nextColor++ % PALETTE.length] });
    act = { r: R.r1, c: R.c1 }; head = { r: R.r2, c: R.c2 };
    renderCells(); renderSelection();
  }

  function removeTable() {
    commit();
    if (!tableAt(act.r, act.c)) return;
    checkpoint();
    S.tables = S.tables.filter(T => !contains(T, act.r, act.c));
    renderCells(); renderSelection();
  }

  function setTableColor(color) {
    const T = tableAt(act.r, act.c);
    if (!T || T.color === color) return;
    checkpoint();
    tableAt(act.r, act.c).color = color;
    renderCells(); renderSelection();
  }

  function clearSheet() {
    commit();
    if (!Object.keys(S.cells).length && !S.tables.length && !Object.keys(S.bold).length) return;
    checkpoint();
    S.cells = {}; S.bold = {}; S.tables = [];
    act = { r: 0, c: 0 }; head = { r: 0, c: 0 };
    scroller.scrollTop = 0; scroller.scrollLeft = 0;
    renderCells(); renderSelection();
    flash(`Sheet cleared. Press ${MOD} Z to bring it back.`);
  }

  /* ---------- Zoom ---------- */
  function setZoom(nz, ax, ay) {
    nz = clamp(Math.round(nz * 1000) / 1000, 0.5, 3);
    if (nz === z) return;
    if (ax == null) { ax = 0; ay = 0; }
    const k = nz / z;
    const sx = (scroller.scrollLeft + ax) * k - ax, sy = (scroller.scrollTop + ay) * k - ay;
    z = nz;
    scroller.style.setProperty('--z', z);
    $('zoomReset').textContent = Math.round(z * 100) + '%';
    applyWidths();
    scroller.scrollLeft = sx; scroller.scrollTop = sy;
    renderSelection();
    if (editing) placeEditor();
  }
  function zoomStep(dir) {
    const next = dir > 0 ? ZOOMS.find(v => v > z + 0.001) : [...ZOOMS].reverse().find(v => v < z - 0.001);
    if (next) setZoom(next);
  }
  window.addEventListener('wheel', e => {
    if (!(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    const dy = e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
    const sr = scroller.getBoundingClientRect();
    const inside = e.clientX >= sr.left && e.clientX <= sr.right && e.clientY >= sr.top && e.clientY <= sr.bottom;
    setZoom(z * Math.exp(-dy * 0.0025), inside ? e.clientX - sr.left : null, inside ? e.clientY - sr.top : null);
  }, { passive: false });

  /* ---------- Keyboard ---------- */
  // On macOS a shortcut can reach both this handler and the app menu.
  // Remember what the keyboard just did so the menu echo is ignored.
  const lastKey = {};
  const mark = action => { lastKey[action] = performance.now(); };
  const recentlyKeyed = action => performance.now() - (lastKey[action] || -1e9) < 400;

  document.addEventListener('keydown', e => {
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (mod && (e.key === '=' || e.key === '+')) { e.preventDefault(); mark('zoomIn'); zoomStep(1); return; }
    if (mod && (e.key === '-' || e.key === '_')) { e.preventDefault(); mark('zoomOut'); zoomStep(-1); return; }
    if (mod && e.key === '0') { e.preventDefault(); mark('zoomReset'); setZoom(1); return; }

    if (editing) {
      if (e.key === 'Enter') { e.preventDefault(); commit(); move(e.shiftKey ? -1 : 1, 0); }
      else if (e.key === 'Tab') { e.preventDefault(); commit(); move(0, e.shiftKey ? -1 : 1); }
      else if (e.key === 'Escape') { e.preventDefault(); cancel(); }
      else if (mod && k === 'b') { e.preventDefault(); mark('bold'); toggleBold(); }
      return;
    }
    if (e.target.closest && e.target.closest('button') && (e.key === 'Enter' || e.key === ' ')) return;

    if (mod) {
      if (k === 'b') { e.preventDefault(); mark('bold'); toggleBold(); }
      else if (k === 'z') { e.preventDefault(); mark(e.shiftKey ? 'redo' : 'undo'); e.shiftKey ? redo() : undo(); }
      else if (k === 'y') { e.preventDefault(); mark('redo'); redo(); }
      else if (k === 'a') { e.preventDefault(); mark('selectAll'); selectAll(); }
      return;
    }

    const ext = e.shiftKey;
    switch (e.key) {
      case 'ArrowUp': e.preventDefault(); move(-1, 0, ext); break;
      case 'ArrowDown': e.preventDefault(); move(1, 0, ext); break;
      case 'ArrowLeft': e.preventDefault(); move(0, -1, ext); break;
      case 'ArrowRight': e.preventDefault(); move(0, 1, ext); break;
      case 'Tab': e.preventDefault(); move(0, ext ? -1 : 1); break;
      case 'Enter': e.preventDefault(); move(ext ? -1 : 1, 0); break;
      case 'F2': e.preventDefault(); startEdit(true); break;
      case 'Delete': case 'Backspace': e.preventDefault(); clearSelection(); break;
      case 'Escape': head = { ...act }; renderSelection(); break;
      default:
        if (e.key.length === 1 && !e.altKey) {
          e.preventDefault();
          head = { ...act };
          startEdit(false, e.key);
        }
    }
  });

  /* ---------- Mouse ---------- */
  function startPointer() {
    if (editing) commit();
    scroller.focus({ preventScroll: true });
  }
  headRow.addEventListener('pointerdown', e => {
    if (e.button !== 0) return;
    const rz = e.target.closest('.rz');
    if (rz) {
      e.preventDefault(); e.stopPropagation();
      startPointer();
      const c = +rz.dataset.c;
      rz.classList.add('drag');
      drag = { type: 'resize', c, x: e.clientX, w: S.colW[c], before: JSON.stringify(S), el: rz };
      return;
    }
    e.preventDefault();
    startPointer();
    if (e.target.closest('.corner')) {
      act = { r: 0, c: 0 }; head = { r: ROWS - 1, c: COLS - 1 };
      renderSelection(); return;
    }
    const th = e.target.closest('th.ch');
    if (!th) return;
    const c = +th.dataset.c;
    if (e.shiftKey) { act = { r: 0, c: act.c }; head = { r: ROWS - 1, c }; }
    else { act = { r: 0, c }; head = { r: ROWS - 1, c }; }
    drag = { type: 'cols' };
    renderSelection();
  });
  bodyEl.addEventListener('pointerdown', e => {
    if (e.button !== 0) return;
    const rh = e.target.closest('th.rh');
    const td = e.target.closest('td');
    if (!rh && !td) return;
    e.preventDefault();
    startPointer();
    if (rh) {
      const r = +rh.dataset.r;
      if (e.shiftKey) { act = { r: act.r, c: 0 }; head = { r, c: COLS - 1 }; }
      else { act = { r, c: 0 }; head = { r, c: COLS - 1 }; }
      drag = { type: 'rows' };
    } else {
      const r = +td.dataset.r, c = +td.dataset.c;
      if (e.shiftKey) head = { r, c };
      else { act = { r, c }; head = { r, c }; }
      drag = { type: 'cells' };
    }
    renderSelection();
  });
  bodyEl.addEventListener('dblclick', e => {
    const td = e.target.closest('td');
    if (!td) return;
    act = { r: +td.dataset.r, c: +td.dataset.c }; head = { ...act };
    startEdit(true);
  });
  window.addEventListener('pointermove', e => {
    if (!drag) return;
    if (drag.type === 'resize') {
      S.colW[drag.c] = Math.max(36, Math.round(drag.w + (e.clientX - drag.x) / z));
      applyWidths(); renderSelection();
      return;
    }
    const sr = scroller.getBoundingClientRect();
    if (e.clientY > sr.bottom - 16) scroller.scrollTop += 18;
    else if (e.clientY < sr.top + 30) scroller.scrollTop -= 18;
    if (e.clientX > sr.right - 16) scroller.scrollLeft += 18;
    else if (e.clientX < sr.left + 50) scroller.scrollLeft -= 18;
    const el = document.elementFromPoint(
      clamp(e.clientX, sr.left + 1, sr.right - 2), clamp(e.clientY, sr.top + 1, sr.bottom - 2));
    if (!el) return;
    const cell = el.closest('td, th.ch, th.rh');
    if (!cell) return;
    const r = cell.dataset.r != null ? +cell.dataset.r : null;
    const c = cell.dataset.c != null ? +cell.dataset.c : null;
    if (drag.type === 'cells' && r != null && c != null) head = { r, c };
    else if (drag.type === 'cols' && c != null) head = { r: ROWS - 1, c };
    else if (drag.type === 'rows' && r != null) head = { r, c: COLS - 1 };
    else return;
    renderSelection();
  });
  function endDrag() {
    if (drag && drag.type === 'resize') {
      drag.el.classList.remove('drag');
      if (drag.w !== S.colW[drag.c]) {
        undoStack.push(drag.before); redoStack.length = 0; updateUndo();
      }
    }
    drag = null;
  }
  window.addEventListener('pointerup', endDrag);
  window.addEventListener('pointercancel', endDrag);

  /* ---------- Clipboard ---------- */
  function selectionData() {
    const R = rect(), rows = [];
    for (let r = R.r1; r <= R.r2; r++) {
      const row = [];
      for (let c = R.c1; c <= R.c2; c++) row.push({ v: S.cells[key(r, c)] || '', b: !!S.bold[key(r, c)] || !!isHeaderCell(r, c) });
      rows.push(row);
    }
    return rows;
  }
  const esc = s => s.replace(/[&<>"]/g, ch => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[ch]));
  function onCopy(e, cut) {
    if (editing) return;
    const rows = selectionData();
    const tsv = rows.map(r => r.map(x => x.v).join('\t')).join('\n');
    const html = '<table border="1" cellpadding="4" style="border-collapse:collapse">' +
      rows.map(r => '<tr>' + r.map(x => `<td>${x.b ? '<b>' : ''}${esc(x.v)}${x.b ? '</b>' : ''}</td>`).join('') + '</tr>').join('') +
      '</table>';
    e.clipboardData.setData('text/plain', tsv);
    e.clipboardData.setData('text/html', html);
    e.preventDefault();
    if (cut) clearSelection();
  }
  document.addEventListener('copy', e => onCopy(e, false));
  document.addEventListener('cut', e => onCopy(e, true));
  document.addEventListener('paste', e => {
    if (editing) return;
    const text = e.clipboardData.getData('text/plain');
    if (!text) return;
    e.preventDefault();
    const lines = text.replace(/\r/g, '').split('\n');
    if (lines.length > 1 && lines[lines.length - 1] === '') lines.pop();
    const R = rect();
    checkpoint();
    let maxC = 0;
    lines.forEach((line, i) => {
      line.split('\t').forEach((v, j) => {
        const r = R.r1 + i, c = R.c1 + j;
        if (r >= ROWS || c >= COLS) return;
        if (v) S.cells[key(r, c)] = v; else delete S.cells[key(r, c)];
        maxC = Math.max(maxC, j);
      });
    });
    act = { r: R.r1, c: R.c1 };
    head = { r: Math.min(ROWS - 1, R.r1 + lines.length - 1), c: Math.min(COLS - 1, R.c1 + maxC) };
    renderCells(); renderSelection();
  });

  /* ---------- Export ---------- */
  async function exportXlsx() {
    commit();
    if (!api) { flash('Export works in the desktop app.'); return; }
    if (!Object.keys(S.cells).length && !S.tables.length) { flash('The sheet is empty. Type something first.'); return; }
    try {
      const res = await api.exportXlsx(JSON.parse(JSON.stringify(S)));
      if (res && res.saved) flash('Exported to ' + res.path);
    } catch (err) {
      flash('Export failed: ' + (err && err.message ? err.message : err));
    }
  }

  /* ---------- Toolbar ---------- */
  const tb = document.querySelector('.bar');
  tb.addEventListener('pointerdown', e => { if (e.target.closest('button')) e.preventDefault(); });
  const on = (id, fn) => $(id).addEventListener('click', () => { fn(); if (!editing) scroller.focus({ preventScroll: true }); });
  on('zoomOut', () => zoomStep(-1));
  on('zoomIn', () => zoomStep(1));
  on('zoomReset', () => setZoom(1));
  on('boldBtn', toggleBold);
  on('tableBtn', makeTable);
  on('untableBtn', removeTable);
  on('undoBtn', () => { commit(); undo(); });
  on('redoBtn', () => { commit(); redo(); });
  on('clearBtn', clearSheet);
  on('exportBtn', exportXlsx);
  $('exportBtn').title = `Export to an Excel file (${MOD} E)`;

  if (api) api.onMenu(action => {
    if (recentlyKeyed(action)) return;
    ({
      export: exportXlsx,
      clear: clearSheet,
      undo: () => { if (editing) document.execCommand('undo'); else undo(); },
      redo: () => { if (editing) document.execCommand('redo'); else redo(); },
      selectAll: () => { if (editing) editor.select(); else selectAll(); },
      zoomIn: () => zoomStep(1),
      zoomOut: () => zoomStep(-1),
      zoomReset: () => setZoom(1),
      bold: toggleBold,
      table: makeTable,
      untable: removeTable
    }[action] || (() => {}))();
  });
  $('swatches').addEventListener('click', e => {
    const b = e.target.closest('button');
    if (b) { setTableColor(b.dataset.color); scroller.focus({ preventScroll: true }); }
  });

  renderAll();
  scroller.focus({ preventScroll: true });
})();
