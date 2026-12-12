'use strict';
// Margin Summary page. The program owns the list, the runs, the order, the verdicts and the number formats
// (`Session::snapshot`); this file draws what it sends, filters what is shown and posts what the person does.
let snap = null, dark = true, selftest = false;
let verdictFilter = null, kindFilter = null, openId = null, showSkipped = false;
const TONE = { FAIL: 'err', UNREADABLE: 'warn', REVIEW: 'warn', PASS: 'ok', 'NO MARGIN': 'none' };
const STATE_TONE = { MET: 'ok', WARN: 'warn', 'NOT MET': 'err', INFO: 'none' };
const tag = (word, tone) => `<span class="tag ${tone} v">${esc(word)}</span>`;

function toast(message) {
  $('toastText').textContent = message;
  $('toast').hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { $('toast').hidden = true; }, 3600);
}
function palette(p) {
  dark = kit.palette(p);
  document.documentElement.style.setProperty('--shadow', p.dark ? '0 10px 30px #0008' : '0 10px 30px #4a321a33');
  $('bTheme').textContent = dark ? 'Light' : 'Dark';
}

const visible = () => snap.rows.filter((r) => (!verdictFilter || r.verdict === verdictFilter) && (!kindFilter || r.kind === kindFilter));

// The bar runs from -1 (left) through 0 (the middle mark) to +1 (right).
function meter(v) {
  if (v == null) return '';
  const w = Math.min(Math.abs(v), 1) * 50;
  const cls = v < 0 ? 'neg' : v < 0.05 ? 'thin' : '';
  return `<div class="meter"><u></u><i class="${cls}" style="${v < 0 ? 'right' : 'left'}:50%;width:${w.toFixed(1)}%"></i></div>`;
}
const msClass = (r) => (r.msValue == null ? '' : r.msValue < 0 ? 'neg' : r.msValue < 0.05 ? 'thin' : '');

function detail(r) {
  const checks = r.checks.length
    ? `<table><tr><th>Check</th><th class="r">MS</th><th>Result</th><th>Note</th></tr>${r.checks.map((c) => `<tr><td>${esc(c.name)}${c.advisory ? ' <span class="sub">(outside the verdict)</span>' : ''}</td><td class="ms ${c.neg ? 'neg' : ''}">${esc(c.ms == null ? '—' : c.ms)}</td><td>${tag(c.state, STATE_TONE[c.state])}</td><td class="sub">${esc(c.note)}</td></tr>`).join('')}</table>`
    : '';
  const notes = r.notes.length ? `<ul class="sub">${r.notes.map((n) => `<li>${esc(n)}</li>`).join('')}</ul>` : '';
  const busy = r.state === 'running' || r.state === 'waiting';
  return `<tr class="detail"><td colspan="8"><div class="row between"><span class="sub">${esc(r.path)}${r.saved ? ` · saved ${esc(r.saved)}` : ''}${r.state === 'done' && r.verdict ? ` · ran in ${esc(r.secs)} s` : ''}</span><span>${r.kind ? `<button data-open="${r.id}">Open in ${esc(r.kind)}</button> ` : ''}<button data-run="${r.id}" ${busy ? 'disabled' : ''}>Re-run</button> <button class="ghost" data-remove="${r.id}">Remove from list</button></span></div>${checks}${notes}</td></tr>`;
}

function row(r) {
  const open = r.id === openId;
  const result = r.verdict ? tag(r.verdict, TONE[r.verdict]) : tag(r.state.toUpperCase(), 'none');
  const main = `<tr class="case${open ? ' open' : ''}" data-id="${r.id}" tabindex="0" aria-expanded="${open}"><td>${result}</td><td class="name"><b>${esc(r.file)}</b>${r.name ? `<div class="sub">${esc(r.name)}</div>` : ''}</td><td>${esc(r.kind || '—')}</td><td${r.verdict === 'UNREADABLE' ? ' class="sub"' : ''}>${esc(r.governing)}</td><td class="ms ${msClass(r)}">${esc(r.ms == null ? '—' : r.ms)}</td><td>${meter(r.msValue)}</td><td>${r.of ? `${r.met} / ${r.of}` : '—'}</td><td>${r.flags.map((f) => `<span class="flag">${esc(f)}</span>`).join('')}</td></tr>`;
  return main + (open ? detail(r) : '');
}

function paint() {
  const s = snap;
  if (!s) return;
  put($('tiles'), s.counts.map((c) => `<button class="tile ${c.verdict.split(' ')[0]}${c.n ? '' : ' zero'}" data-verdict="${c.verdict}" aria-pressed="${verdictFilter === c.verdict}"><b>${c.n}</b><span>${c.verdict}</span></button>`).join(''));
  const kinds = new Map();
  for (const r of s.rows) if (r.kind) kinds.set(r.kind, (kinds.get(r.kind) || 0) + 1);
  if (kindFilter && !kinds.has(kindFilter)) kindFilter = null;
  const opt = (label, key, n) => `<button class="opt" data-kind="${esc(key)}" aria-pressed="${(kindFilter || '') === key}">${esc(label)}<i>${n}</i></button>`;
  put($('kinds'), opt('All', '', s.rows.length) + [...kinds].sort().map(([k, n]) => opt(k, k, n)).join(''));
  put($('sources'), s.sources.length ? s.sources.map((p) => `<div class="src"><span>${esc(p)}</span></div>`).join('') : '<div class="sub">Nothing added yet.</div>');
  $('bClear').hidden = !s.sources.length;
  put($('skipped'), s.skipped.length ? `<h3>Not case files</h3><div class="sub">${s.skipped.length} other JSON file${s.skipped.length === 1 ? ' was' : 's were'} skipped. <button class="ghost" data-skipped>${showSkipped ? 'Hide' : 'Show'}</button></div>${showSkipped ? s.skipped.map((p) => `<div class="src"><span>${esc(p)}</span></div>`).join('') : ''}` : '');
  put($('notes'), s.notes.map((n) => `<div class="note warn">${esc(n)}</div>`).join(''));

  const run = s.run;
  $('bCancel').hidden = !run;
  $('bar').hidden = !run;
  $('bChanged').hidden = !!run || !s.changed;
  $('bChanged').textContent = `Re-run ${s.changed} changed`;
  $('bAll').disabled = $('bReport').disabled = $('bCsv').disabled = !s.rows.length;
  if (run) {
    put($('runText'), run.name ? `Running ${run.done + 1} of ${run.total} · <b>${esc(run.name)}</b> (${esc(run.kind)}) · ${esc(run.secs)} s` : `Running ${run.done} of ${run.total}`);
    $('barFill').style.width = `${run.total ? (100 * run.done) / run.total : 0}%`;
    $('runSub').textContent = run.stage || '';
  } else {
    put($('runText'), s.rows.length ? `${s.rows.length} case${s.rows.length === 1 ? '' : 's'} listed, worst first` : '');
    $('runSub').textContent = '';
  }

  const shown = visible();
  // A repaint must not take the keyboard focus away from the row it is on.
  const focused = document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.id : null;
  put($('rows'), shown.map(row).join(''));
  if (focused && document.activeElement === document.body) {
    const tr = $('rows').querySelector(`tr[data-id="${focused}"]`);
    if (tr) tr.focus();
  }
  $('empty').hidden = !!s.rows.length;
  $('status').textContent = `Case files are only read. ${shown.length} of ${s.rows.length} shown, from ${s.sources.length} source${s.sources.length === 1 ? '' : 's'}.`;
}

function toggle(id) {
  openId = openId === id ? null : id;
  paint();
}

document.addEventListener('click', (ev) => {
  const t = ev.target.closest('button');
  if (t) {
    const d = t.dataset;
    if (d.verdict) { verdictFilter = verdictFilter === d.verdict ? null : d.verdict; paint(); }
    else if (d.kind != null) { kindFilter = d.kind || null; paint(); }
    else if (d.open) host({ op: 'open', id: +d.open });
    else if (d.run) host({ op: 'run', id: +d.run });
    else if (d.remove) host({ op: 'remove', id: +d.remove });
    else if (d.skipped != null) { showSkipped = !showSkipped; paint(); }
    else if (d.add) host({ op: d.add === 'files' ? 'addFiles' : 'addFolder' });
    return;
  }
  const tr = ev.target.closest('tr.case');
  if (tr) toggle(+tr.dataset.id);
});
const BUTTONS = { bFiles: 'addFiles', bFolder: 'addFolder', bAll: 'runAll', bReport: 'exportReport', bCsv: 'exportCsv', bCancel: 'cancel', bChanged: 'runChanged', bClear: 'clear' };
for (const [id, op] of Object.entries(BUTTONS)) $(id).addEventListener('click', () => host({ op }));
$('bTheme').addEventListener('click', () => host({ op: 'theme', dark: !dark }));
$('bHelp').addEventListener('click', () => $('helpDlg').showModal());
kit.closeDialogs();

addEventListener('keydown', (ev) => {
  if ($('helpDlg').open) return;
  const mod = ev.ctrlKey || ev.metaKey, key = ev.key.toLowerCase();
  const tr = ev.target.closest ? ev.target.closest('tr.case') : null;
  if (mod && key === 'o') { ev.preventDefault(); host({ op: 'addFiles' }); }
  else if (mod && key === 'e') { ev.preventDefault(); if (snap && snap.rows.length) host({ op: 'exportReport' }); }
  else if (ev.key === 'Escape' && snap && snap.run) host({ op: 'cancel' });
  else if (ev.key === 'Enter' && tr) { ev.preventDefault(); toggle(+tr.dataset.id); }
  else if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
    const all = [...document.querySelectorAll('tr.case')];
    if (!all.length) return;
    ev.preventDefault();
    const i = all.indexOf(tr) + (ev.key === 'ArrowDown' ? 1 : -1);
    all[Math.max(0, Math.min(all.length - 1, tr ? i : 0))].focus();
  }
});

async function runSelftest() {
  await kit.selftest(async (check) => {
    check('the sample folder is listed', await until(() => snap && snap.rows.length === 4, 20000), snap && String(snap.rows.length));
    check('every case is run', await until(() => !snap.run && snap.rows.every((r) => r.verdict), 120000));
    check('worst first', snap.rows[0].verdict === 'FAIL' && snap.rows[0].file === 'tank.json', `${snap.rows[0].verdict} ${snap.rows[0].file}`);
    check('the broken file is not evaluated', snap.rows.some((r) => r.file === 'broken.json' && r.verdict === 'UNREADABLE'));
    check('the other JSON file is skipped', snap.skipped.length === 1);
    check('a row per case', document.querySelectorAll('tr.case').length === 4);
    document.querySelector('tr.case').click();
    check('a row opens its checks', !!document.querySelector('tr.detail table'));
    $('tiles').querySelector('[data-verdict="FAIL"]').click();
    check('a verdict tile filters', [...document.querySelectorAll('tr.case')].length === snap.rows.filter((r) => r.verdict === 'FAIL').length);
    $('tiles').querySelector('[data-verdict="FAIL"]').click();
    host({ op: 'exportReport' });
    check('the report is written', await until(() => $('toastText').textContent.includes('margin-summary.html'), 5000), $('toastText').textContent);
  });
}

kit.listen('margins', (m) => {
  if (m.t === 'init') { selftest = m.selftest; if (selftest) runSelftest(); }
  else if (m.t === 'snap') { snap = m; paint(); }
  else if (m.t === 'pal') palette(m);
  else if (m.t === 'toast') toast(m.text);
});
host({ op: 'ready' });
