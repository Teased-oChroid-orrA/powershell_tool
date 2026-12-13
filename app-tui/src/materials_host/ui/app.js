'use strict';
// Material Lookup page. The program owns the query, the filtering, the sorting, the counts, the values and their
// decimals (`MaterialsSession`); this file draws what it sends and posts what the person does. See bridge.rs for the
// protocol. The listed materials arrive once per change of the list (`rows`); the highlight, marks and choices are `snap`.
let snap = null, rows = [], dark = true, selftest = false;
let cursorDrawn = -2, rowsEpoch = 0, lastEpoch = -1;
const ROW_H = 46, OVER = 6;
const columns = (si) => [
  { title: 'Material', key: 'name' }, { title: 'Basis' },
  { title: si ? 'Ftu MPa' : 'Ftu ksi', key: 'ftu', r: 1 }, { title: si ? 'Fty MPa' : 'Fty ksi', key: 'fty', r: 1 }, { title: si ? 'Fbru MPa' : 'Fbru ksi', key: 'fbru', r: 1 },
  { title: si ? 'E MPa' : 'E ksi', key: 'modulus', r: 1 }, { title: si ? 'kg/m^3' : 'lb/in^3', key: 'density', r: 1 }, { title: si ? 'Fty/dens mm' : 'Fty/dens in', key: 'specific_yield', r: 1 },
];
const SORTS = [['name', 'Name'], ['ftu', 'Ftu'], ['fty', 'Fty'], ['fbru', 'Fbru'], ['modulus', 'E'], ['density', 'Density'], ['specific_yield', 'Fty / density'], ['specific_modulus', 'E / density']];
const group = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ',');

function toast(message) {
  $('toastText').textContent = message;
  $('toast').hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { $('toast').hidden = true; }, 3200);
}

// ---- palette and theme ----------------------------------------------------------------------------------------
function palette(p) {
  dark = kit.palette(p);
  document.documentElement.style.setProperty('--shadow', p.dark ? '0 10px 30px #0008' : '0 10px 30px #4a321a33');
  $('bTheme').textContent = dark ? 'Light' : 'Dark';
}
$('bTheme').addEventListener('click', () => host({ op: 'theme', dark: !dark }));
$('bUnits').addEventListener('click', () => host({ op: 'units', si: !(snap && snap.si) }));
$('bHelp').addEventListener('click', () => $('helpDlg').showModal());
kit.closeDialogs();

// ---- the Refine rail ------------------------------------------------------------------------------------------
function paintRail(s) {
  $('railCount').textContent = `${group(s.shown)} of ${group(s.total)}`;
  $('bClearAll').hidden = !s.query.has_facets;
  put($('bases'), s.bases.map((b) => `<button data-basis="${b.key}" aria-pressed="${b.on}" title="${esc(b.label)}">${b.key}<small>${group(b.count)}</small></button>`).join(''));
  const opt = (b, attr, radio) => `<button class="opt${b.on ? ' on' : ''}${radio ? ' radio' : ''}${b.count === 0 && !b.on ? ' zero' : ''}" ${attr} role="${radio ? 'radio' : 'checkbox'}" aria-checked="${b.on}"${b.full ? ` title="${esc(b.full)}"` : ''}><span class="box">${b.on && !radio ? '✓' : ''}</span><span class="lbl">${esc(b.label)}</span><span class="n">${group(b.count)}</span></button>`;
  put($('forms'), s.forms.map((f, k) => opt(f, `data-form="${k}"`, false)).join(''));
  put($('groups'), s.groups.map((g) => opt(g, `data-group="${g.i}"`, true)).join(''));
  // A slider being dragged keeps its own thumb; the rest follow the program.
  if (!$('floors').children.length) {
    $('floors').innerHTML = s.floors.map((f) => `<div class="floor" data-floor="${f.id}"><div class="top"><span>${esc(f.label)}</span><b></b></div><input type="range" aria-label="${esc(f.label)}" min="${f.min}" max="${f.max}" step="${f.step}"></div>`).join('');
  }
  for (const f of s.floors) {
    const box = $('floors').querySelector(`[data-floor="${f.id}"]`), input = box.querySelector('input');
    input.min = f.min;
    input.max = f.max;
    input.step = f.step;
    if (document.activeElement !== input) input.value = f.value;
    const free = f.free_at_max ? 'no limit' : 'any';
    box.querySelector('b').innerHTML = f.active ? `${f.free_at_max ? '≤' : '≥'} ${Number(f.value).toFixed(f.decimals)} ${esc(f.unit)} <button class="ghost" data-clearfloor="${f.id}" title="Take this limit back">×</button>` : `<span class="free">${free}</span>`;
  }
}
$('rail').addEventListener('click', (ev) => {
  const t = ev.target.closest('button');
  if (!t) return;
  if (t.dataset.basis) host({ op: 'basis', key: t.dataset.basis });
  else if (t.dataset.form != null) host({ op: 'form', i: Number(t.dataset.form) });
  else if (t.dataset.group != null) host({ op: 'group', i: Number(t.dataset.group) });
  else if (t.dataset.clearfloor != null) host({ op: 'clearFloor', id: Number(t.dataset.clearfloor) });
  else if (t.id === 'bClearAll') host({ op: 'clearFacets' });
});
$('floors').addEventListener('input', (ev) => {
  const input = ev.target, id = Number(input.closest('[data-floor]').dataset.floor), f = snap && snap.floors[id];
  if (!f) return;
  // The free end of a slider is "no limit".
  const v = Number(input.value), free = f.free_at_max ? v >= f.max : v <= f.min;
  host({ op: 'floor', id, text: free ? '' : String(v) });
});

// ---- search, chips, sort ------------------------------------------------------------------------------------
$('find').addEventListener('input', () => host({ op: 'search', text: $('find').value }));
$('bClearFind').addEventListener('click', () => { host({ op: 'clearSearch' }); $('find').focus(); });
$('sortBy').innerHTML = SORTS.map(([k, l]) => `<option value="${k}">${l}</option>`).join('');
$('sortBy').addEventListener('change', () => {
  // Choosing the sorted key again would reverse it; a select only chooses, so ask for the key and fix the direction.
  const key = $('sortBy').value;
  if (snap && snap.query.sort !== key) host({ op: 'sort', key });
});
$('bDir').addEventListener('click', () => snap && host({ op: 'sort', key: snap.query.sort }));
$('chips').addEventListener('click', (ev) => {
  const b = ev.target.closest('button[data-op]');
  if (!b) return;
  const arg = b.dataset.arg;
  if (b.dataset.op === 'group') host({ op: 'group', i: Number(arg) });
  else if (b.dataset.op === 'basis') host({ op: 'basis', key: arg });
  else if (b.dataset.op === 'form') host({ op: 'form', i: Number(arg) });
  else if (b.dataset.op === 'floor') host({ op: 'clearFloor', id: Number(arg) });
});
function paintBar(s) {
  const q = s.query;
  if (document.activeElement !== $('find')) $('find').value = q.text;
  $('bClearFind').hidden = !q.text;
  $('sortBy').value = q.sort;
  $('bDir').textContent = q.desc ? '↓ Largest first' : (q.sort === 'name' ? '↓ A to Z' : '↑ Smallest first');
  $('bDir').title = 'Reverse the order';
  put($('chips'), s.chips.map((c) => `<span class="fchip">${esc(c.label)}<button data-op="${c.op}" data-arg="${esc(c.arg)}" aria-label="Take back ${esc(c.label)}">×</button></span>`).join(''));
  $('count').textContent = s.shown === s.total ? `${group(s.total)} materials` : `${group(s.shown)} of ${group(s.total)}`;
}

// ---- the table (a window of rows: only what is on screen is built) ----------------------------------------------
const head = () => `<span></span>` + columns(!!(snap && snap.si)).map((c) => {
  const sorted = snap && c.key && snap.query.sort === c.key;
  const arrow = sorted ? (snap.query.desc ? ' ↓' : ' ↑') : '';
  return c.key ? `<button data-sort="${c.key}" class="${c.r ? 'r' : ''}${sorted ? ' sorted' : ''}" title="Sort by ${esc(c.title)}">${esc(c.title)}${arrow}</button>` : `<span class="${c.r ? 'r' : ''}">${esc(c.title)}</span>`;
}).join('');
$('thead').addEventListener('click', (ev) => {
  const b = ev.target.closest('button[data-sort]');
  if (b) host({ op: 'sort', key: b.dataset.sort });
});
function paintRows() {
  const body = $('tbody'), n = rows.length;
  $('spacer').style.height = n * ROW_H + 'px';
  $('empty').hidden = n > 0;
  if (!snap) { put($('rows'), ''); return; }
  const first = Math.max(0, Math.floor(body.scrollTop / ROW_H) - OVER), last = Math.min(n, Math.ceil((body.scrollTop + body.clientHeight) / ROW_H) + OVER);
  $('rows').style.top = first * ROW_H + 'px';
  const marks = new Map(snap.marked.map((m, k) => [m.i, k + 1]));
  let html = '';
  for (let r = first; r < last; r++) {
    const [i, name, basis, ftu, fty, fbru, e, dens, spy, sub] = rows[r];
    const mk = marks.get(i);
    html += `<div class="trow${r === snap.cursor ? ' sel' : ''}${mk ? ' marked' : ''}" role="row" data-r="${r}" data-i="${i}" aria-selected="${r === snap.cursor}">`
      + `<button class="mk" data-mark="${i}" role="checkbox" aria-checked="${!!mk}" aria-label="Mark ${esc(name)} for Compare">${mk ? '✓' : ''}</button>`
      + `<span class="nm" title="${esc(name)} · ${esc(sub)}"><b>${mk ? `<span class="badge">#${mk}</span>` : ''}<span>${esc(name)}</span></b><small>${esc(sub)}</small></span>`
      + `<span class="bs">${esc(basis)}</span><span class="r">${ftu}</span><span class="r">${fty}</span><span class="r">${fbru}</span><span class="r">${e}</span><span class="r">${dens}</span><span class="r">${spy}</span></div>`;
  }
  put($('rows'), html);
}
$('tbody').addEventListener('scroll', paintRows, { passive: true });
addEventListener('resize', paintRows);
$('rows').addEventListener('click', (ev) => {
  const mk = ev.target.closest('[data-mark]');
  if (mk) return host({ op: 'mark', i: Number(mk.dataset.mark) });
  const row = ev.target.closest('.trow');
  if (row) host({ op: 'select', row: Number(row.dataset.r) });
});
$('rows').addEventListener('dblclick', (ev) => {
  const row = ev.target.closest('.trow');
  if (row && !ev.target.closest('[data-mark]')) host({ op: 'mark', i: Number(row.dataset.i) });
});
// Keep the highlighted row on screen after the program moved it (a key, a new search, a filter that kept it).
function ensureVisible(row) {
  const body = $('tbody');
  if (row == null || row < 0) return;
  const top = row * ROW_H, h = body.clientHeight;
  if (top < body.scrollTop) body.scrollTop = top;
  else if (top + ROW_H > body.scrollTop + h) body.scrollTop = top + ROW_H - h;
}

// ---- compare basket, steps --------------------------------------------------------------------------------------
function paintBasket(s) {
  let html = '';
  for (let k = 0; k < s.max_compare; k++) {
    const m = s.marked[k];
    html += m ? `<div class="slot"><span class="n">#${k + 1}</span><span class="t"><b title="${esc(m.name)}">${esc(m.name)}</b><small>${esc(m.detail)}</small></span><button data-unmark="${m.i}" aria-label="Remove ${esc(m.name)} from Compare" title="Remove">×</button></div>` : `<div class="slot empty">Add a material</div>`;
  }
  html += `<div class="basketbtns"><button class="${s.compare ? 'primary' : ''}" data-act="compare" aria-pressed="${s.compare}"${s.can_compare ? '' : ' disabled'} title="Show the marked materials side by side">Compare</button><button class="ghost" data-act="clearMarks"${s.can_compare ? '' : ' disabled'}>Clear marks</button></div>`;
  put($('basket'), html);
  $('stepBrowse').classList.toggle('on', !s.compare);
  $('stepCompare').classList.toggle('on', s.compare);
  $('stepCompare').classList.toggle('done', s.step_done.compare);
  $('stepBrowse').classList.toggle('done', true);
  $('hint').textContent = s.compare ? 'Comparing the marked materials. Esc goes back to the properties.' : (s.marked.length < 2 ? 'Mark two to four materials (Enter or a double-click) to compare them.' : 'Compare shows the marked materials side by side.');
}
$('basket').addEventListener('click', (ev) => {
  const b = ev.target.closest('button');
  if (!b || b.disabled) return;
  if (b.dataset.unmark != null) host({ op: 'mark', i: Number(b.dataset.unmark) });
  else if (b.dataset.act === 'compare') host({ op: 'compare' });
  else if (b.dataset.act === 'clearMarks') host({ op: 'clearMarks' });
});
document.querySelector('.steps').addEventListener('click', (ev) => {
  const b = ev.target.closest('[data-go]');
  if (!b || !snap) return;
  if (b.dataset.go === 'compare') { if (!snap.can_compare) toast('Mark a material first (Enter or a double-click on a row).'); else if (!snap.compare) host({ op: 'compare' }); }
  else if (snap.compare) host({ op: 'compare' });
});

// ---- the detail pane ----------------------------------------------------------------------------------------
// A property grid is Property | Value | Unit; a comparison is Property | Unit | #1 .. #n (values right-aligned).
const gridClass = (columns, k) => (columns === 3 ? ['', 'v', 'u'][k] : ['', 'u', 'v'][Math.min(k, 2)]);
function grid(g) {
  const n = g.columns.length;
  const head = `<tr>${g.columns.map((c, k) => `<th class="${gridClass(n, k) === 'v' ? 'v' : ''}">${esc(c)}</th>`).join('')}</tr>`;
  const body = g.rows.map((r) => r.s ? `<tr class="sec"><td colspan="${n}">${esc(r.c[0])}</td></tr>`
    : `<tr>${r.c.map((c, k) => `<td class="${gridClass(n, k)}${r.b.includes(k) ? ' best' : ''}">${esc(c)}</td>`).join('')}</tr>`).join('');
  return `<table class="grid"><thead>${head}</thead><tbody>${body}</tbody></table><p class="gnote">${esc(g.note)}</p>`;
}
function paintDetail(s) {
  const d = s.detail;
  // Four compared materials need a wider pane than one material's properties.
  document.querySelector('main').classList.toggle('comparing', !!d && d.kind === 'compare');
  if (!d) return put($('detailBody'), `<div class="placeholder"><strong>No material highlighted</strong><span>Nothing matches the search and the choices in the Refine rail.</span></div>`);
  let html = `<h2 class="dtitle">${esc(d.title)}</h2><p class="dsub">${esc(d.subtitle)}</p>`;
  if (d.kind === 'compare') {
    html += `<div class="dact"><button data-act="compare">Properties</button><button class="ghost" data-act="clearMarks">Clear marks</button><button class="ghost" data-act="export">Export report</button></div>`;
    html += `<ul class="cmplist">${s.marked.map((m, k) => `<li><b>#${k + 1}</b>${esc(m.name)}</li>`).join('')}</ul>`;
  } else {
    html += `<div class="dact"><button data-act="markCurrent" aria-pressed="${d.marked}">${d.marked ? 'Unmark' : 'Mark for Compare'}</button><button${s.can_compare ? '' : ' disabled'} data-act="compare">Compare${s.marked.length ? ` (${s.marked.length})` : ''}</button></div>`;
  }
  put($('detailBody'), html + grid(d.grid));
}
$('detailBody').addEventListener('click', (ev) => {
  const b = ev.target.closest('button[data-act]');
  if (!b || b.disabled) return;
  host({ op: b.dataset.act });
});
$('bExport').addEventListener('click', () => host({ op: 'export' }));
$('bRefine').addEventListener('click', () => document.body.classList.toggle('rail'));
document.addEventListener('click', (ev) => { if (document.body.classList.contains('rail') && !ev.target.closest('#rail,#bRefine')) document.body.classList.remove('rail'); });

// ---- keys -----------------------------------------------------------------------------------------------------
document.addEventListener('keydown', (ev) => {
  const t = ev.target, tag = t.tagName, cmd = ev.ctrlKey || ev.metaKey;
  if ($('helpDlg').open) return;
  if (cmd && ev.key.toLowerCase() === 'e') { ev.preventDefault(); return host({ op: 'export' }); }
  if (cmd && ev.key.toLowerCase() === 'f') { ev.preventDefault(); return $('find').focus(); }
  if (tag === 'SELECT' || (tag === 'INPUT' && t.type === 'range')) return;
  const typing = tag === 'INPUT' && t.type === 'text';
  const step = { ArrowDown: 1, ArrowUp: -1, PageDown: 10, PageUp: -10 }[ev.key];
  if (step) { ev.preventDefault(); return host({ op: 'move', delta: step }); }
  if (!typing && (ev.key === 'Home' || ev.key === 'End')) { ev.preventDefault(); return host({ op: 'move', delta: ev.key === 'Home' ? -1e6 : 1e6 }); }
  if (ev.key === 'Enter' && (typing || tag === 'BODY' || t.id === 'tbody')) { ev.preventDefault(); return host({ op: 'markCurrent' }); }
  if (ev.key === 'Escape') { ev.preventDefault(); return host({ op: 'esc' }); }
  if (!cmd && !ev.altKey && ev.key.length === 1 && !typing && tag !== 'BUTTON' && tag !== 'DIALOG') {
    if (ev.key === '/') ev.preventDefault();
    $('find').focus();
  }
});

// ---- messages from the program ----------------------------------------------------------------------------------
function draw() {
  if (!snap) return;
  $('bUnits').textContent = snap.si ? 'US units' : 'SI units';
  $('helpUnits').innerHTML = `<b>Values are MIL-HDBK-5J design values in ${snap.si ? 'MPa, kg/m^3 and mm' : 'ksi, lb/in^3 and in'}</b>, plus a curated table of typical values (no basis, no density). A dash is a value the source does not give.`;
  paintRail(snap);
  paintBar(snap);
  put($('thead'), head());
  paintBasket(snap);
  paintDetail(snap);
  $('status').textContent = snap.status;
  if (snap.cursor !== cursorDrawn || rowsEpoch !== lastEpoch) ensureVisible(snap.cursor);
  cursorDrawn = snap.cursor;
  lastEpoch = rowsEpoch;
  paintRows();
}
kit.listen('materials', (m) => {
  if (m.t === 'pal') palette(m);
  else if (m.t === 'rows') { rows = m.rows; rowsEpoch++; draw(); }
  else if (m.t === 'snap') { snap = m; draw(); }
  else if (m.t === 'init') { selftest = !!m.selftest; if (selftest) runSelftest(); }
});
host({ op: 'ready' });

// ---- self test (--selftest): drives the page the way a person would and reports what it saw ------------------
async function runSelftest() {
  await kit.selftest(async (check) => {
    // From the body, where a real key press lands when no field has focus (`document` itself is never a target).
    const press = (key, extra) => document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...extra }));
    const shownRows = () => document.querySelectorAll('#rows .trow').length;
    check('page has the program\'s first snapshot and rows', await until(() => snap && rows.length > 1000, 20000), rows.length + ' rows');
    check('palette applied', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim().startsWith('#'));
    const total = snap.total;
    check('the whole catalog is listed', rows.length === total && total > 1000, `${rows.length} of ${total}`);
    check('only a window of rows is built', shownRows() > 5 && shownRows() < 80, shownRows() + ' built');
    check('the first row is highlighted', snap.cursor === 0 && !!document.querySelector('#rows .trow.sel'));
    check('the status line shows the hint', /Type to search/.test($('status').textContent));
    check('three property limits, seven forms, a group list', snap.floors.length === 3 && snap.forms.length === 7 && snap.groups.length >= 5, `${snap.groups.length} groups`);

    // Search: typing narrows the list; Escape clears it.
    $('find').focus();
    $('find').value = '7075 t6';
    $('find').dispatchEvent(new Event('input', { bubbles: true }));
    check('a search narrows the list', await until(() => snap.query.text === '7075 t6' && rows.length > 0 && rows.length < total, 5000), rows.length + ' rows');
    check('the first hit mentions 7075', /7075/.test(rows[0][1]), rows[0][1]);
    check('the count in the header follows', /of/.test($('count').textContent), $('count').textContent);

    // Keys: Down moves the highlight, Enter marks it, a double-click marks another.
    press('ArrowDown');
    check('Down moves the highlight', await until(() => snap.cursor === 1, 5000));
    press('Enter');
    check('Enter marks the highlighted row', await until(() => snap.marked.length === 1 && snap.marked[0].i === rows[1][0], 5000));
    check('the row carries its mark badge', !!document.querySelector('#rows .trow.marked .badge'));
    const third = document.querySelector('#rows .trow[data-r="2"]');
    third.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    check('a double-click marks a row', await until(() => snap.marked.length === 2, 5000));
    check('two marks make Compare a done step', snap.step_done.compare && $('stepCompare').classList.contains('done'));
    document.querySelector('#basket [data-act="compare"]').click();
    check('Compare shows the marked materials side by side', await until(() => snap.compare && document.querySelectorAll('#detailBody table.grid th').length === 4, 5000));
    check('the best of a row is starred', document.querySelectorAll('#detailBody td.best').length > 0);
    press('Escape');
    check('Esc leaves Compare first', await until(() => !snap.compare && snap.query.text === '7075 t6', 5000));
    press('Escape');
    check('Esc then clears the search', await until(() => snap.query.text === '' && rows.length === total, 5000));

    // Choices: basis, form, group, a property limit, and taking them back.
    document.querySelector('#bases [data-basis="A"]').click();
    check('A-basis narrows the list', await until(() => snap.query.has_facets && rows.length < total && snap.chips.some((c) => c.op === 'basis'), 5000), rows.length + ' rows');
    document.querySelector('#forms [data-form="1"]').click();
    check('the Plate form narrows it further', await until(() => snap.forms[1].on && snap.chips.length === 2, 5000));
    const slider = document.querySelector('#floors [data-floor="0"] input');
    slider.value = String(Math.round(Number(snap.floors[0].min) + (snap.floors[0].max - snap.floors[0].min) / 3));
    slider.dispatchEvent(new Event('input', { bubbles: true }));
    check('a Fty limit shows as a chip', await until(() => snap.floors[0].active && snap.chips.some((c) => /Fty >=/.test(c.label)), 5000));
    check('every listed Fty meets the limit', rows.every((r) => Number(r[4]) >= snap.floors[0].value - 0.5), 'limit ' + snap.floors[0].value);
    document.querySelector('#groups [data-group]').click();
    check('a group narrows the list', await until(() => snap.groups.some((g) => g.on), 5000));
    $('bClearAll').click();
    check('Clear all takes every choice back', await until(() => !snap.query.has_facets && snap.chips.length === 0 && rows.length === total, 5000));

    // Sorting: a click sorts, the same click reverses.
    const th = document.querySelector('#thead [data-sort="fty"]');
    th.click();
    check('a column click sorts, largest first', await until(() => snap.query.sort === 'fty' && snap.query.desc, 5000));
    const first = Number(rows[0][4]);
    check('the first Fty is the largest', rows.slice(0, 40).every((r) => !(Number(r[4]) > first)), String(first));
    document.querySelector('#thead [data-sort="fty"]').click();
    check('the same column reverses', await until(() => !snap.query.desc, 5000));
    $('sortBy').value = 'name'; $('sortBy').dispatchEvent(new Event('change', { bubbles: true }));
    check('the sort menu chooses a key', await until(() => snap.query.sort === 'name' && !snap.query.desc, 5000));

    // Export writes the report into the self test's scratch folder and says so.
    $('bExport').click();
    check('Export says where the report went', await until(() => /^Report written to /.test(snap.status), 10000), snap.status);
    document.querySelector('#basket [data-act="clearMarks"]').click();
    check('Clear marks empties the basket', await until(() => snap.marked.length === 0 && document.querySelectorAll('#basket .slot.empty').length === snap.max_compare, 5000));

    // Units: toggle SI and back to US.
    $('bUnits').click();
    check('SI units converts headers and detail', await until(() => snap.si && /MPa/.test($('thead').textContent) && $('bUnits').textContent === 'US units', 5000));
    $('bUnits').click();
    check('US units restores headers', await until(() => !snap.si && /ksi/.test($('thead').textContent) && $('bUnits').textContent === 'SI units', 5000));
  });
}
