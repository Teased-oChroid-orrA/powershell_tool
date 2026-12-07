'use strict';
// The Search page. It holds no search logic: the program sends a snapshot of the whole document (`snap`), result
// rows (`rows`), the selected file's text (`text`) and the palette (`pal`); the page sends back action numbers
// (`act`), field text (`field`), row clicks (`row`) and keys (`key`). Every snapshot carries a generation `g`, and a
// click names the generation it was drawn from, so it still means the right thing if a newer snapshot has arrived.
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const host = (m) => window.ipc.postMessage(JSON.stringify(m));
const ROW_H = 118, LINE_H = 19.2;
let snap = null, rows = [], text = { id: 0, content: null, marks: [] }, dark = true, selftest = false;
const lastHtml = new Map();

// Set an element's HTML only when it changed, so the 100 ms progress snapshots do not rebuild the page.
function put(el, html) {
  if (lastHtml.get(el) === html) return;
  lastHtml.set(el, html);
  el.innerHTML = html;
}
function toast(message) {
  const t = $('toast');
  t.textContent = message;
  t.classList.add('show');
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => t.classList.remove('show'), 3200);
}
function act(i) { if (snap && i != null) host({ op: 'act', g: snap.g, i }); }

// ---- palette -------------------------------------------------------------------------------------------------
function palette(p) {
  const s = document.documentElement.style;
  const map = { bg: 'bg', panel: 'panel', raised: 'raised', line: 'line', side: 'field', text: 'text', dim: 'dim', muted: 'muted', accent: 'accent', link: 'accent2', select: 'select', onAccent: 'accentInk', good: 'ok', warn: 'warn', bad: 'err' };
  for (const k in map) s.setProperty('--' + map[k], p[k]);
  s.setProperty('color-scheme', p.dark ? 'dark' : 'light');
  dark = p.dark;
  $('bTheme').textContent = dark ? 'Light' : 'Dark';
}

// ---- small renderers -----------------------------------------------------------------------------------------
// A button for an entry: a disabled one still takes the click and says why.
function btn(e, cls, label) {
  const off = e.enabled ? '' : ` data-off="${esc(e.reason || 'Not available now')}"`;
  const pressed = e.checked == null ? '' : ` aria-pressed="${e.checked ? 'true' : 'false'}"`;
  const tip = e.shortcut ? ` title="${esc(e.shortcut)}"` : '';
  return `<button class="${cls || ''}${e.enabled ? '' : ' off'}" data-a="${e.action}"${off}${pressed}${tip}>${label == null ? esc(e.label) : label}</button>`;
}
function marked(str, marks) {
  let out = '', at = 0;
  for (const [a, b] of (marks || []).slice().sort((x, y) => x[0] - y[0])) {
    if (a < at || b <= a) continue;
    out += esc(str.slice(at, a)) + '<mark>' + esc(str.slice(a, b)) + '</mark>';
    at = b;
  }
  return out + esc(str.slice(at));
}
const tile = (badge) => `<div class="ft t-${esc(String(badge || 'txt').toLowerCase().slice(0, 3))}">${esc(String(badge || 'TXT').toUpperCase().slice(0, 4))}</div>`;

// ---- fields --------------------------------------------------------------------------------------------------
function field(el, input) {
  el._in = input || null;
  if (!input) return;
  if (document.activeElement !== el && el.value !== input.text) el.value = input.text;
  if (el.placeholder !== (input.hint || '')) el.placeholder = input.hint || '';
}
document.addEventListener('input', (ev) => {
  const el = ev.target;
  if (el._in) host({ op: 'field', id: el._in.id, text: el.value });
});
document.addEventListener('keydown', (ev) => {
  const el = ev.target, inField = el && el.tagName === 'INPUT';
  const ctrl = ev.ctrlKey || ev.metaKey;
  if (ctrl && ev.key.toLowerCase() === 'k') { ev.preventDefault(); $('find').focus(); $('find').select(); return; }
  if (inField && ev.key === 'Enter' && !ctrl) {
    ev.preventDefault();
    if (el._in && el._in.submit != null) act(el._in.submit);
    return;
  }
  const forward = ev.key === 'Escape' || (ctrl && ev.key === 'Enter') || (!inField && ['ArrowUp', 'ArrowDown', 'Enter', 'PageUp', 'PageDown', 'Home', 'End'].includes(ev.key));
  if (forward) {
    ev.preventDefault();
    host({ op: 'key', key: ev.key, ctrl, shift: ev.shiftKey });
  }
});
document.addEventListener('click', (ev) => {
  const a = ev.target.closest('[data-a]');
  if (a) {
    closeMenu();
    if (a.dataset.off) toast(a.dataset.off); else act(Number(a.dataset.a));
    return;
  }
  const m = ev.target.closest('[data-menu]');
  if (m) { openMenu(m, m.dataset.menu); return; }
  if (!ev.target.closest('#menu')) closeMenu();
  const r = ev.target.closest('[data-row]');
  if (r) host({ op: 'row', i: Number(r.dataset.row), what: 'select' });
});
document.addEventListener('dblclick', (ev) => {
  const r = ev.target.closest('[data-row]');
  if (r) host({ op: 'row', i: Number(r.dataset.row), what: 'open' });
});
$('bTheme').addEventListener('click', () => host({ op: 'theme', dark: !dark }));

// ---- menus ---------------------------------------------------------------------------------------------------
function closeMenu() { $('menu').classList.remove('open'); }
function openMenu(anchor, kind) {
  if (!snap) return;
  const list = kind === 'folders' ? (snap.inputs.find((i) => i.id === 0) || {}).choices : kind === 'index' ? snap.sidebar && snap.sidebar.indexActions : [];
  const menu = $('menu');
  if (!list || !list.length) { toast(kind === 'folders' ? 'No recent folders yet' : 'Nothing to show'); return closeMenu(); }
  menu.innerHTML = list.map((e) => btn(e, 'mi ' + (e.checked ? 'on' : ''), `<span>${esc(e.label)}</span>`).replace('<button', '<div role="button"').replace('</button>', '</div>')).join('');
  const r = anchor.getBoundingClientRect();
  menu.style.top = r.bottom + 6 + 'px';
  menu.style.left = Math.max(8, Math.min(r.left, innerWidth - 260)) + 'px';
  menu.classList.add('open');
}

// ---- sections ------------------------------------------------------------------------------------------------
function paintSpot(s) {
  const folder = s.inputs.find((i) => i.id === 0), find = s.inputs.find((i) => i.id === 1);
  const exclude = s.extraInputs[0];
  field($('folder'), folder);
  field($('find'), find);
  field($('excl'), exclude);
  field($('resFilter'), s.table.filter);
  put($('reading'), s.reading.map((e) => btn(e)).join(''));
  $('reading').hidden = !s.reading.length;
  put($('runBtns'), s.buttons.map((e, i) => btn(e, i === 0 ? (/stop/i.test(e.label) ? 'stop' : 'primary') : '')).join(''));
  const choices = (find && find.choices) || [];
  put($('sugg'), choices.map((e) => btn(e, 'p add')).join('') + (find && find.error ? `<span class="err">${esc(find.error)}</span>` : ''));
  put($('browse'), folder && folder.trailing ? btn(folder.trailing, 'ghost') : '');
  put($('also'), s.sidebar && s.sidebar.alsoIndexed && s.sidebar.alsoIndexed.label ? btn(s.sidebar.alsoIndexed, 'p add') : '');
  const note = folder && (folder.error || folder.note);
  put($('folderNote'), note ? `<span class="${folder.error ? 'err' : ''}">${esc(note)}</span>` : '');
  $('exclRow').hidden = !exclude;
  put($('exclScope'), exclude ? exclude.choices.map((e) => btn(e)).join('') : '');
  put($('exclNote'), exclude ? esc(exclude.error || exclude.note || '') : '');
  put($('mode'), s.matching.map((e) => btn(e)).join(''));
  $('mode').hidden = !s.matching.length;
  put($('chips'), s.chips.map((e) => btn(e, 'chip')).join(''));
}
function paintStart(s) {
  const sb = s.sidebar;
  $('page').classList.toggle('hero', !!(sb && sb.idle));
  $('tagTitle').textContent = (s.header && s.header.title) || 'Search every project file';
  $('tagSub').textContent = (s.header && s.header.subtitle) || '';
  if (!sb) return;
  put($('recents'), sb.recents.length
    ? sb.recents.map((r) => `<div class="li" data-a="${r.action}"><span>${esc(r.label)}</span><button class="ghost" data-a="${r.remove}" title="Remove">×</button></div>`).join('')
    : '<div class="sub">Your searches show up here.</div>');
  put($('clearRecent'), sb.clearRecents != null ? `<button class="ghost" data-a="${sb.clearRecents}">Clear</button>` : '');
  put($('presets'), sb.presets.length
    ? sb.presets.map((p) => `<div class="li" data-a="${p.apply}"><span>${esc(p.label)}</span><button class="ghost" data-a="${p.delete}" title="Delete">×</button></div>`).join('')
    : '<div class="sub">Save the current words and filters to reuse them.</div>');
  put($('savePreset'), `<button data-a="${sb.savePreset}">Save as preset</button>`);
  put($('idxPill'), esc(sb.indexState || ''));
  put($('idxDetail'), esc(sb.indexDetail || ''));
  put($('idxActs'), sb.indexActions.map((e) => btn(e)).join(''));
  $('idxBar').hidden = !sb.indexBuilding;
  const dot = $('idxDot');
  dot.classList.toggle('warn', !!sb.indexBuilding);
  put($('idxTxt'), esc(sb.indexName || sb.indexState || 'No index'));
}
function paintNotice(s) {
  $('notice').hidden = !s.notice;
  if (!s.notice) return;
  put($('noticeText'), esc(s.notice.text));
  put($('noticeActs'), s.notice.actions.map((e) => btn(e)).join(''));
}
function paintCapsule(s) {
  const p = s.progress, show = !!(p && p.cancel);
  $('capsule').classList.toggle('show', show);
  const pct = p ? Math.max(0, Math.min(1, Number(p.fraction) || 0)) * 100 : 0;
  $('topline').style.width = (p ? pct : 0) + '%';
  if (!show) return;
  put($('cHead'), esc(p.headline));
  put($('cDetail'), esc([p.detail].concat(p.metrics.map((m) => m.label + ' ' + m.value)).filter(Boolean).join('  ·  ')));
  put($('cCancel'), btn(p.cancel, 'stop'));
  $('cBar').style.width = pct + '%';
  put($('flight'), p.active.map((f) => `<div class="f"><span class="nm">${esc(f.name)}</span><span class="st">${esc(f.status)}</span></div>`).join(''));
}
function paintResults(s) {
  const shown = s.stats.length > 0 || rows.length > 0 || !!s.progress;
  $('results').hidden = !shown;
  if (!shown) return;
  put($('sumbar'), s.stats.map((x, i) => (i ? '<span class="div"></span>' : '') + `<div class="stat"><b>${esc(x.value)}</b><span>${esc(x.label)}</span></div>`).join(''));
  put($('resTitle'), esc(s.table.title || 'Results'));
  put($('resChips'), s.table.chips.map((c) => `<span class="p">${esc(c.label)} <button class="ghost" data-a="${c.remove}" title="Remove">×</button></span>`).join(' '));
  $('resEmpty').hidden = rows.length > 0;
  put($('resEmpty'), `<b>${esc(s.table.emptyTitle || '')}</b><span>${esc(s.table.emptyBody || '')}</span>`);
  $('feed').hidden = rows.length === 0;
  paintFeed();
  paintPreview(s);
}
function card(r, i, top) {
  const sel = snap && snap.table.selected === i;
  const meta = r.cells.slice(1).map((c, k) => `<span title="${esc((snap.table.columns[k + 1] || {}).title || '')}">${esc(c)}</span>`).join('');
  const snips = r.snippets.slice(0, 2).map((x) => `<div><i>${esc(x.line)}</i><span>${marked(x.text, x.marks)}</span></div>`).join('');
  return `<div class="rc${sel ? ' sel' : ''}" data-row="${i}" style="top:${top}px">${tile(r.badge)}<div style="min-width:0"><div class="nm">${esc(r.cells[0])}${r.cue ? `<span class="cue" title="${esc(r.cue.hint)}">${esc(r.cue.text)}</span>` : ''}</div><div class="crumb">${esc(r.sub)}</div><div class="snip">${snips}</div><div class="meta">${meta}</div></div></div>`;
}
function paintFeed() {
  const body = $('resBody'), feed = $('feed');
  feed.style.height = rows.length * ROW_H + 10 + 'px';
  const first = Math.max(0, Math.floor(body.scrollTop / ROW_H) - 2);
  const last = Math.min(rows.length, Math.ceil((body.scrollTop + body.clientHeight) / ROW_H) + 2);
  let html = '';
  for (let i = first; i < last; i++) html += card(rows[i], i, 10 + i * ROW_H);
  put(feed, html);
}
$('resBody').addEventListener('scroll', paintFeed);

// ---- preview -------------------------------------------------------------------------------------------------
let lines = [], lineStart = [], pvText = -1, pvScroll = null;
function buildPreview() {
  $('prevBody').innerHTML = '<div class="pv"><div id="pvHead"></div><div id="pvBlocks"></div><div class="docwrap" id="pvWrap" hidden><div class="doc" id="pvDoc"><div id="pvH" style="position:relative"></div></div></div></div>';
  $('pvDoc').addEventListener('scroll', paintLines);
}
function paintPreview(s) {
  if (!$('pvHead')) buildPreview();
  const d = s.detail;
  const head = !d ? '<div class="empty"><b>Nothing selected</b><span>Pick a result to see its text here.</span></div>' : [
    `<div class="pvh">${tile((s.table.selected != null && rows[s.table.selected]) ? rows[s.table.selected].badge : '')}<div style="min-width:0"><h2>${esc(d.title)}</h2><div class="sub">${esc(d.subtitle)}</div></div></div>`,
    `<div class="acts">${d.actions.map((e) => btn(e)).join('')}</div>`,
    d.signals.length ? `<div class="meters">${d.signals.map((g) => `<div class="meter" title="${esc(g.hint)}"><small><span>${esc(g.label)}</span><span>${Math.round(g.fraction * 100)}%</span></small><div class="bar"><i style="width:${Math.round(g.fraction * 100)}%"></i></div></div>`).join('')}</div>` : '',
    d.notes.length ? `<div class="row">${d.notes.map((n) => `<span class="p warn" title="${esc(n.hint)}">${esc(n.text)}</span>`).join('')}</div>` : '',
  ].join('');
  put($('pvHead'), head);
  put($('matchNav'), d && d.matches ? `<button class="ghost" data-a="${d.matches.previous}" title="Previous match">‹</button><span class="sub">${d.matches.total ? d.matches.current + 1 + ' of ' + d.matches.total : 'No matches'}</span><button class="ghost" data-a="${d.matches.next}" title="Next match">›</button>` : '');
  const wantText = d && d.text != null && text.id === d.text && text.content != null;
  if (wantText && pvText !== text.id) {
    pvText = text.id;
    lines = text.content.split('\n');
    lineStart = [];
    let at = 0;
    for (const l of lines) { lineStart.push(at); at += l.length + 1; }
    $('pvDoc').scrollTop = 0;
  }
  if (!wantText) { pvText = -1; lines = []; }
  $('pvWrap').hidden = !wantText;
  put($('pvBlocks'), !wantText && d ? d.blocks.map((b) => `<div class="doc" style="margin-bottom:6px"><div class="l"><i>${esc(b.number)}</i><span>${marked(b.text, b.marks)}</span></div></div>`).join('') : '');
  if (wantText && d.scrollRequest !== pvScroll) {
    pvScroll = d.scrollRequest;
    if (d.scrollToLine != null) $('pvDoc').scrollTop = Math.max(0, d.scrollToLine * LINE_H - $('pvDoc').clientHeight / 3);
  }
  paintLines();
}
function paintLines() {
  const doc = $('pvDoc'), h = $('pvH');
  if (!h) return;
  h.style.height = lines.length * LINE_H + 'px';
  const first = Math.max(0, Math.floor(doc.scrollTop / LINE_H) - 3), last = Math.min(lines.length, Math.ceil((doc.scrollTop + doc.clientHeight) / LINE_H) + 3);
  const marks = text.marks;
  let html = '';
  // The marks are in order, so the first one that can touch line `first` is found by bisection.
  let lo = 0, hi = marks.length;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (marks[mid][1] <= (lineStart[first] || 0)) lo = mid + 1; else hi = mid; }
  for (let i = first; i < last; i++) {
    const a = lineStart[i], b = a + lines[i].length, local = [];
    while (lo < marks.length && marks[lo][0] < b) {
      local.push([Math.max(marks[lo][0], a) - a, Math.min(marks[lo][1], b) - a]);
      if (marks[lo][1] > b) break;
      lo++;
    }
    html += `<div class="l${local.length ? ' hit' : ''}" style="top:${i * LINE_H}px"><i>${i + 1}</i><span>${marked(lines[i], local)}</span></div>`;
  }
  put(h, html);
}

// ---- snapshots -----------------------------------------------------------------------------------------------
function paint() {
  const s = snap;
  document.title = s.title || 'Search';
  paintSpot(s);
  paintStart(s);
  paintNotice(s);
  paintCapsule(s);
  paintResults(s);
  put($('status'), `<span>${esc(s.status || '')}</span>`);
}
window.__search = {
  recv(m) {
    if (m.t === 'pal') palette(m);
    else if (m.t === 'init') { selftest = !!m.selftest; if (selftest) runSelftest(); }
    else if (m.t === 'rows') {
      if (m.mode === 'reset') rows = m.rows; else rows = rows.slice(0, m.from).concat(m.rows);
      if (snap) paintResults(snap);
    } else if (m.t === 'text') {
      text = { id: m.id, content: m.content, marks: m.marks || [] };
      if (snap) paintPreview(snap);
    } else if (m.t === 'snap') {
      snap = m;
      paint();
      watch.forEach((f) => f(snap));
    }
  },
};
const watch = [];
const until = (ok, ms) => new Promise((res) => {
  const t0 = Date.now();
  const iv = setInterval(() => { if (ok() || Date.now() - t0 > ms) { clearInterval(iv); res(ok()); } }, 40);
});

// ---- self test (--selftest): drives the page the way a person would and reports what it saw -------------------
async function runSelftest() {
  const lines = [];
  let ok = true;
  const check = (name, pass, detail) => { lines.push(`host.selftest ${name}: ${pass ? 'ok' : 'FAILED'}${detail ? ' (' + detail + ')' : ''}`); if (!pass) ok = false; };
  try {
    check('page has the program\'s first snapshot', await until(() => snap, 20000));
    check('start page is shown', $('page').classList.contains('hero') && !$('spot').hidden);
    check('palette applied', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim().startsWith('#'), getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
    const find = $('find');
    find.focus();
    find.value = 'selftestword';
    find.dispatchEvent(new Event('input', { bubbles: true }));
    await until(() => snap.inputs.find((i) => i.id === 1).text === 'selftestword', 5000);
    check('typed Find reached the program', snap.inputs.find((i) => i.id === 1).text === 'selftestword');
    let sawCapsule = false, sawFile = false;
    watch.push((s) => { if (s.progress && s.progress.cancel) { sawCapsule = true; if (s.progress.active.length) sawFile = true; } });
    $('runBtns').querySelector('button').click();
    const done = await until(() => snap.stats.length > 0 && !(snap.progress && snap.progress.cancel), 60000);
    check('search finished', done, snap.stats.map((x) => x.label + ' ' + x.value).join(', '));
    lines.push(`host.selftest capsule seen during the run: ${sawCapsule ? 'yes' : 'no'}; a file in flight listed: ${sawFile ? 'yes' : 'no'}`);
    check('result rows arrived', await until(() => rows.length === 6, 5000), rows.length + ' rows');
    check('feed draws cards', document.querySelectorAll('#feed .rc').length > 0, document.querySelectorAll('#feed .rc').length + ' cards');
    check('capsule is hidden when idle', !$('capsule').classList.contains('show'));
    document.querySelector('#feed .rc').click();
    check('selection shows the file', await until(() => snap.detail && $('pvHead').textContent.includes('note-'), 5000), snap.detail && snap.detail.title);
    check('preview text has a marked match', await until(() => document.querySelector('#pvH mark'), 5000));
  } catch (e) {
    check('no script error', false, String(e));
  }
  host({ op: 'selftest', ok, lines });
}

host({ op: 'ready' });
