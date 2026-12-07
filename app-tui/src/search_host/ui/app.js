'use strict';
// The Search page. It holds no search logic: the program sends a snapshot of the whole document (`snap`), result
// rows (`rows`), the selected file's text (`text`) and the palette (`pal`); the page sends back action numbers
// (`act`), field text (`field`), row clicks (`row`) and keys (`key`). Every snapshot carries a generation `g`, and a
// click names the generation it was drawn from, so it still means the right thing if a newer snapshot has arrived.
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const host = (m) => window.ipc.postMessage(JSON.stringify(m));
// A script error would otherwise leave a self test silent until its time limit. The host ignores `selftest` outside
// `--selftest`, so this is safe to send always.
addEventListener('error', (e) => host({ op: 'selftest', ok: false, lines: [`page error: ${e.message} (${String(e.filename).split('/').pop()}:${e.lineno})`] }));
addEventListener('unhandledrejection', (e) => host({ op: 'selftest', ok: false, lines: [`page error: ${e.reason}`] }));
const ROW_H = 120, LINE_H = 19.2;
let snap = null, rows = [], text = { id: 0, content: null, marks: [] }, dark = true, selftest = false;
const lastHtml = new Map();

// Set an element's HTML only when it changed, so the 100 ms progress snapshots do not rebuild the page.
function put(el, html) {
  if (lastHtml.get(el) === html) return;
  lastHtml.set(el, html);
  el.innerHTML = html;
  if (html.includes('data-nf=')) mountFlows(el);
}

// ---- animated numbers (NumberFlow, vendored with the Taper Surface page) ---------------------------------------
// A figure the program formats ("18,402", "41.3s") is written as a placeholder carrying that text; after the HTML is
// set, mountFlows swaps each placeholder for the one persistent <number-flow> kept per key and gives it the number, so
// the digits roll instead of the element being rebuilt. The program's text stays the fallback (library not loaded,
// or a figure that is not a plain number such as "1m 20s"). The number handed over is parsed from that text, so the
// digits printed are the digits the program formatted: this page does no rounding of its own.
const flowEls = new Map(), flowAt = new Map();
let flowsReady = false;
const FLOW_GAP_MS = 350; // a counter that ticks every 100 ms would never settle; the last value is always delivered
const FIGURE = /^(-?)(\d[\d,]*)(\.\d+)?(\s?[a-zA-Z%]{0,3})$/;
function flow(key, text) {
  const m = FIGURE.exec(String(text == null ? '' : text).trim());
  if (!m) return esc(text);
  const value = Number((m[1] + m[2].replace(/,/g, '') + (m[3] || '')));
  return `<span data-nf="${esc(key)}" data-v="${value}" data-d="${m[3] ? m[3].length - 1 : 0}" data-g="${m[2].includes(',') ? 1 : 0}" data-s="${esc(m[4])}">${esc(text)}</span>`;
}
function setFlow(el, v) {
  const now = Date.now(), at = flowAt.get(el) || { t: 0, timer: null };
  flowAt.set(el, at);
  clearTimeout(at.timer);
  const wait = at.t + FLOW_GAP_MS - now;
  if (wait <= 0 || el.value == null) { at.t = now; el.update(v); } else at.timer = setTimeout(() => { at.t = Date.now(); el.update(v); }, wait);
}
function mountFlows(root) {
  if (!flowsReady) return;
  for (const ph of root.querySelectorAll('[data-nf]')) {
    const key = ph.dataset.nf, d = +ph.dataset.d, g = ph.dataset.g === '1';
    let el = flowEls.get(key);
    if (!el) { el = document.createElement('number-flow'); el.locales = 'en-US'; flowEls.set(key, el); }
    if (el.format?.minimumFractionDigits !== d || el.format?.useGrouping !== g) el.format = { minimumFractionDigits: d, maximumFractionDigits: d, useGrouping: g };
    el.numberSuffix = ph.dataset.s;
    ph.replaceWith(el);
    setFlow(el, +ph.dataset.v);
  }
}
document.addEventListener('numberflow-ready', () => { flowsReady = true; lastHtml.clear(); if (snap) { paint(); } });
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
// `cur` is the index (in the order drawn) of the mark that is the current match.
function marked(str, marks, cur) {
  let out = '', at = 0, k = 0;
  for (const [a, b] of (marks || []).slice().sort((x, y) => x[0] - y[0])) {
    if (a < at || b <= a) continue;
    out += esc(str.slice(at, a)) + (k++ === cur ? '<mark class="cur">' : '<mark>') + esc(str.slice(a, b)) + '</mark>';
    at = b;
  }
  return out + esc(str.slice(at));
}
const RING = 2 * Math.PI * 17;
// The relevance ring of a result card: `pct` is 0..100.
function ring(pct) {
  const p = Math.max(0, Math.min(100, pct));
  return `<div class="ring" title="Relevance ${Math.round(p)}%"><svg width="42" height="42"><circle cx="21" cy="21" r="17" fill="none" stroke="var(--line)" stroke-width="4"/><circle cx="21" cy="21" r="17" fill="none" stroke="url(#ringGrad)" stroke-width="4" stroke-linecap="round" stroke-dasharray="${(RING * p / 100).toFixed(1)} ${RING.toFixed(1)}"/></svg><b>${Math.round(p)}</b></div>`;
}
// The "related" items of the selected file (rows with an action, notes, headings), as the program built them.
function dock(items) {
  return items.map((it) => {
    if (it.k === 'heading') return `<div class="sub hd">${esc(it.text)}</div>`;
    if (it.k === 'line') {
      return it.action != null
        ? `<div class="rl tn-${esc(it.tone)}" role="button" tabindex="0" data-a="${it.action}"><span class="sp">${esc(it.text)}</span></div>`
        : `<div class="sub tn-${esc(it.tone)}">${esc(it.text)}</div>`;
    }
    if (it.k === 'field') {
      if (it.action == null) return `<div class="sub"><b>${esc(it.label)}</b> ${esc(it.value)}</div>`;
      // A setting: a switch reads On / Off; any other value is typed in the value card the click opens.
      const sw = /^(on|off)$/i.test(it.value);
      return `<div class="rl fld${it.focused ? ' sel' : ''}" role="button" tabindex="0" data-a="${it.action}"><span class="sp">${esc(it.label)}</span>${sw ? `<span class="sw${/^on$/i.test(it.value) ? ' on' : ''}" title="${esc(it.value)}"></span>` : `<code class="val tn-${esc(it.tone)}">${esc(it.value)}</code>`}</div>`;
    }
    if (it.k === 'chips') return `<div class="row">${it.label ? `<span class="sub">${esc(it.label)}</span>` : ''}${it.chips.map((e) => btn(e, 'p add')).join('')}</div>`;
    if (it.k === 'segmented') return `<span class="seg">${it.items.map((e) => btn(e)).join('')}</span>`;
    if (it.k === 'pills') return `<div class="row">${it.items.map((p) => `<span class="p ${p.tone === 'warn' ? 'warn' : ''}"${p.action != null ? ` data-a="${p.action}"` : ''}>${esc(p.text)}</span>`).join('')}</div>`;
    return '';
  }).join('');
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
  if (el._card != null) host({ op: 'card', index: el._card, text: el.value });
  else if (el._in) host({ op: 'field', id: el._in.id, text: el.value });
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
  if (ev.key === 'Escape' && popKey) { ev.preventDefault(); closePop(); return; }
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
    if (a.dataset.close) closePop();
    if (a.dataset.off) toast(a.dataset.off); else act(Number(a.dataset.a));
    return;
  }
  const pp = ev.target.closest('[data-pop]');
  if (pp) { togglePop(pp, pp.dataset.pop); return; }
  const m = ev.target.closest('[data-menu]');
  if (m) { openMenu(m, m.dataset.menu); return; }
  if (!ev.target.closest('#menu')) closeMenu();
  if (!ev.target.closest('#pop') && !ev.target.closest('dialog')) closePop();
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
// What a menu lists: {a: action, label, count?, on?, off?: reason it cannot be used now}.
function menuItems(kind) {
  const e2i = (e) => ({ a: e.action, label: e.label, on: e.checked, off: e.enabled ? null : e.reason || 'Not available now' });
  if (kind === 'folders') return (((snap.inputs.find((i) => i.id === 0) || {}).choices) || []).map(e2i);
  if (kind === 'sort') {
    return snap.table.columns.filter((c) => c.sort != null).map((c) => ({ a: c.sort, label: c.title + (c.sorted === true ? ' ↑' : c.sorted === false ? ' ↓' : ''), on: c.sorted != null }));
  }
  if (kind.startsWith('facet:')) {
    const sec = snap.sidebar && snap.sidebar.narrow && snap.sidebar.narrow.sections[Number(kind.slice(6))];
    return sec ? sec.options.map((o) => ({ a: o.action, label: o.label, count: o.count, on: o.on })) : [];
  }
  return [];
}
function openMenu(anchor, kind) {
  if (!snap) return;
  const list = menuItems(kind), menu = $('menu');
  if (!list.length) { toast(kind === 'folders' ? 'No recent folders yet' : 'Nothing to show'); return closeMenu(); }
  menu.innerHTML = list.map((m) => `<div role="button" tabindex="0" class="mi${m.on ? ' on' : ''}${m.off ? ' off' : ''}" data-a="${m.a}"${m.off ? ` data-off="${esc(m.off)}"` : ''}><span>${esc(m.label)}</span>${m.count != null ? `<span>${esc(m.count)}</span>` : ''}</div>`).join('');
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
  put($('runBtns'), s.buttons.slice(0, 1).map((e) => btn(e, /stop/i.test(e.label) ? 'stop' : 'primary')).join(''));
  const choices = (find && find.choices) || [];
  const fromHits = choices.some((e) => /related from hits/i.test(e.shortcut || ''));
  put($('sugg'), (fromHits ? '<span class="sub">Related from hits</span>' : '') + choices.map((e) => btn(e, 'p add')).join('') + (find && find.error ? `<span class="err">${esc(find.error)}</span>` : '') + (find && find.note ? `<span class="fnote" style="margin-left:auto">${esc(find.note)}</span>` : ''));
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
  $('notice').className = 'notice' + (s.notice.tone === 'on' ? ' ok' : s.notice.tone === 'dim' || s.notice.tone === 'normal' ? ' calm' : '');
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
  const extra = s.buttons.slice(1), report = !!panelOf('Report');
  put($('sumbar'), s.stats.map((x, i) => (i ? '<span class="div"></span>' : '') + `<div class="stat"><b>${flow('stat' + i, x.value)}</b><span>${esc(x.label)}</span></div>`).join('')
    + ((s.stats.length && (extra.length || report)) ? '<span class="spacer"></span>' : '')
    + (s.stats.length && report ? '<button data-pop="panel:Report" title="Where reports and exports are written, and which formats">Export ▾</button>' : '')
    + (s.stats.length ? extra.map((e) => btn(e)).join('') : ''));
  put($('resTitle'), esc(s.table.title || 'Results'));
  put($('resChips'), s.table.chips.map((c) => `<span class="p">${esc(c.label)} <button class="ghost" data-a="${c.remove}" title="Remove">×</button></span>`).join(' '));
  paintFacets(s);
  paintSort(s);
  $('resEmpty').hidden = rows.length > 0;
  put($('resEmpty'), `<b>${esc(s.table.emptyTitle || '')}</b><span>${esc(s.table.emptyBody || '')}</span>`);
  $('feed').hidden = rows.length === 0;
  paintFeed();
  paintPreview(s);
}
// The Narrow row: one button per facet of the sidebar; each opens a menu of its options with their counts.
function paintFacets(s) {
  const n = s.sidebar && s.sidebar.narrow;
  if (!n) { put($('facets'), rows.length ? '' : '<span class="sub">Narrowing opens when there are results. It filters what was found and never searches again.</span>'); return; }
  put($('facets'), '<span class="sub">Narrow</span>' + n.sections.map((sec, k) => {
    const on = sec.options.filter((o) => o.on).map((o) => o.label);
    return `<button class="fbtn" data-menu="facet:${k}" aria-pressed="${on.length > 0}">${esc(sec.title)}${on.length ? ': <b>' + esc(on.join(', ')) + '</b>' : ' ▾'}</button>`;
  }).join('') + (n.clear != null ? `<button class="ghost" data-a="${n.clear}">Clear all</button>` : '') + `<span class="sub">${flow('shown', n.shown)} of ${flow('total', n.total)} ${esc(n.noun)}</span>`);
}
function paintSort(s) {
  const cols = s.table.columns.filter((c) => c.sort != null), by = cols.find((c) => c.sorted != null);
  $('bSort').hidden = !cols.length;
  put($('bSort'), 'Sort' + (by ? ': ' + esc(by.title) + (by.sorted ? ' ↑' : ' ↓') : '') + ' ▾');
}
function card(r, i, top) {
  const sel = snap && snap.table.selected === i, cols = snap.table.columns;
  const rel = cols.findIndex((c) => c.title === 'Relevance');
  const pct = rel > 0 ? parseFloat(r.cells[rel]) : NaN;
  const meta = r.cells.map((c, k) => [c, k]).filter(([c, k]) => k > 0 && k !== rel && c !== '').map(([c, k]) => {
    const t = (cols[k] || {}).title || '';
    return `<span title="${esc(t)}">${esc(c)}${t === 'Matches' ? (c === '1' ? ' matching line' : ' matching lines') : ''}</span>`;
  }).join('');
  const snips = r.snippets.slice(0, 2).map((x) => `<div><i>${esc(x.line)}</i><span>${marked(x.text, x.marks)}</span></div>`).join('');
  return `<div class="rc${sel ? ' sel' : ''}" data-row="${i}" style="top:${top}px">${tile(r.badge)}<div style="min-width:0"><div class="nm">${esc(r.cells[0])}${r.cue ? `<span class="cue" title="${esc(r.cue.hint)}">${esc(r.cue.text)}</span>` : ''}</div><div class="crumb">${esc(r.sub)}</div><div class="snip">${snips}</div><div class="meta">${meta}</div></div>${Number.isNaN(pct) ? '' : ring(pct)}</div>`;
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
  $('prevBody').innerHTML = '<div class="pv"><div id="pvHead"></div><div id="pvBlocks"></div><div id="pvRelated" class="related"></div><div class="docwrap" id="pvWrap" hidden><div class="doc" id="pvDoc"><div id="pvH" style="position:relative"></div></div><div class="mini" id="pvMini" title="Where the matches are"></div></div></div>';
  $('pvDoc').addEventListener('scroll', paintLines);
  $('pvMini').addEventListener('click', (ev) => {
    const r = $('pvMini').getBoundingClientRect(), doc = $('pvDoc');
    doc.scrollTop = Math.max(0, (ev.clientY - r.top) / r.height * lines.length * LINE_H - doc.clientHeight / 2);
  });
}
function paintPreview(s) {
  if (!$('pvHead')) buildPreview();
  const d = s.detail;
  const head = !d ? '<div class="empty"><b>Nothing selected</b><span>Pick a result to see its text here.</span></div>' : [
    `<div class="pvh">${tile((s.table.selected != null && rows[s.table.selected]) ? rows[s.table.selected].badge : '')}<div style="min-width:0"><h2>${esc(d.title)}</h2><div class="sub">${esc(d.subtitle)}</div></div></div>`,
    `<div class="acts">${d.actions.map((e) => /^open$/i.test(e.label) ? btn(e, 'primary', 'Open <kbd>Enter</kbd>') : btn(e)).join('')}</div>`,
    d.signals.length ? `<div class="meters">${d.signals.map((g) => `<div class="meter" title="${esc(g.hint)}"><small><span>${esc(g.label)}</span><span>${Math.round(g.fraction * 100)}%</span></small><div class="bar"><i style="width:${Math.round(g.fraction * 100)}%"></i></div></div>`).join('')}</div>` : '',
    d.notes.length ? `<div class="row">${d.notes.map((n) => `<span class="p warn" title="${esc(n.hint)}">${esc(n.text)}</span>`).join('')}</div>` : '',
  ].join('');
  put($('pvHead'), head);
  put($('pvRelated'), d ? dock(d.related) : '');
  put($('matchNav'), d && d.matches ? `<button class="ghost" data-a="${d.matches.previous}" title="Previous match">‹</button><span class="sub">${d.matches.total ? flow('mcur', d.matches.current) + ' of ' + flow('mtot', d.matches.total) : 'No matches'}</span><button class="ghost" data-a="${d.matches.next}" title="Next match">›</button>` : '');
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
  paintMini(wantText);
  put($('pvBlocks'), !wantText && d ? d.blocks.map((b) => `<div class="doc" style="margin-bottom:6px"><div class="l"><i>${esc(b.number)}</i><span>${marked(b.text, b.marks)}</span></div></div>`).join('') : '');
  if (wantText && d.scrollRequest !== pvScroll) {
    pvScroll = d.scrollRequest;
    // The inner height must exist before scrollTop is set, or the browser clamps it to 0.
    $('pvH').style.height = lines.length * LINE_H + 'px';
    if (d.scrollToLine != null) $('pvDoc').scrollTop = Math.max(0, d.scrollToLine * LINE_H - $('pvDoc').clientHeight / 3);
  }
  paintLines();
}
// One tick per place with matches on the minimap (the bar beside the text); a click on it scrolls there.
let miniFor = null;
function lineAt(offset) {
  let lo = 0, hi = lineStart.length;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (lineStart[mid] <= offset) lo = mid + 1; else hi = mid; }
  return Math.max(0, lo - 1);
}
function paintMini(on) {
  if (!on) { miniFor = null; put($('pvMini'), ''); return; }
  if (miniFor === text.marks) return;
  miniFor = text.marks;
  const seen = new Set();
  let html = '';
  for (const m of text.marks) {
    const top = lineAt(m[0]) / Math.max(1, lines.length) * 100, key = Math.round(top * 5);
    if (seen.has(key)) continue;
    seen.add(key);
    html += `<i style="top:${top.toFixed(2)}%"></i>`;
  }
  put($('pvMini'), html);
}
function paintLines() {
  const doc = $('pvDoc'), h = $('pvH');
  if (!h) return;
  h.style.height = lines.length * LINE_H + 'px';
  const first = Math.max(0, Math.floor(doc.scrollTop / LINE_H) - 3), last = Math.min(lines.length, Math.ceil((doc.scrollTop + doc.clientHeight) / LINE_H) + 3);
  const marks = text.marks, curLine = snap && snap.detail ? snap.detail.scrollToLine : null;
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
    const here = local.length && curLine === i + 1;
    html += `<div class="l${local.length ? ' hit' : ''}" style="top:${i * LINE_H}px"><i>${i + 1}</i><span>${marked(lines[i], local, here ? 0 : -1)}</span></div>`;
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
  paintFurniture(s);
}
window.__search = {
  recv(m) {
    if (m.t === 'pal') palette(m);
    else if (m.t === 'init') { applyLayout(m.layout); selftest = !!m.selftest; if (selftest) runSelftest(); }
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
    check('the capsule was shown during the run', sawCapsule);
    check('a file in flight was listed in the capsule', sawFile);
    check('result rows arrived', await until(() => rows.length === 6, 5000), rows.length + ' rows');
    check('feed draws cards', document.querySelectorAll('#feed .rc').length > 0, document.querySelectorAll('#feed .rc').length + ' cards');
    check('capsule is hidden when idle', !$('capsule').classList.contains('show'));
    document.querySelector('#feed .rc').click();
    check('selection shows the file', await until(() => snap.detail && $('pvHead').textContent.includes('note-'), 5000), snap.detail && snap.detail.title);
    check('preview text has a marked match', await until(() => document.querySelector('#pvH mark'), 5000));
    check('the current match is marked', !!document.querySelector('#pvH mark.cur'));
    check('minimap has a tick', await until(() => document.querySelectorAll('#pvMini i').length > 0, 3000), document.querySelectorAll('#pvMini i').length + ' ticks');
    check('sort menu lists the sortable columns', (() => { $('bSort').click(); const n = document.querySelectorAll('#menu .mi').length; closeMenu(); return n >= 3; })());
    const facetBtns = document.querySelectorAll('#facets .fbtn');
    check('narrow row has facets', facetBtns.length > 0, facetBtns.length + ' facets');
    if (facetBtns.length) { facetBtns[0].click(); check('a facet menu lists options with counts', document.querySelectorAll('#menu .mi').length > 0, document.querySelectorAll('#menu .mi').length + ' options'); closeMenu(); }
    // ---- P3: NumberFlow, popovers, value card, types modal, context menu, layout, status strip ----
    const printed = () => { const el = document.querySelector('#sumbar number-flow'); return el && el._data && el._data.valueAsString; };
    check('the stats strip prints the program\'s number through NumberFlow', await until(() => printed() === String(snap.stats[0].value), 4000), printed() + ' vs ' + snap.stats[0].value);
    check('the status strip carries the ribbon text', snap.ribbon ? $('status').textContent.includes(snap.ribbon.state) : $('status').textContent.length > 0, $('status').textContent.slice(0, 60));
    $('bOptions').click();
    const optionsPanel = snap.panels.find((p) => p.label === 'Options');
    check('Options opens a popover', await until(() => $('pop').classList.contains('open'), 2000));
    check('Options tabs list the program\'s cards', document.querySelectorAll('#optTabs [data-tab]').length === optionsPanel.cards.length, optionsPanel.cards.length + ' cards');
    const proxOf = () => [...document.querySelectorAll('#pop .fld')].find((r) => r.querySelector('.sp').textContent === 'Proximity lines');
    const proxRow = proxOf();
    check('a typed setting is a clickable row', !!proxRow);
    if (proxRow) {
      proxRow.click();
      check('clicking it opens the value card', await until(() => $('vcard').open, 4000), proxRow.outerHTML.slice(0, 160) + ' | vc=' + JSON.stringify(snap.valueCard).slice(0, 120));
      const inp = $('vcard').querySelector('[data-vc]');
      check('the value card has an input holding the current value', !!inp && inp.value !== '', inp && inp.value);
      if (inp) {
        inp.value = '7';
        inp.dispatchEvent(new Event('input', { bubbles: true }));
        $('vcFoot').querySelector('.primary').click();
        check('Apply closes the card', await until(() => !$('vcard').open, 4000));
        check('Apply stored the typed value', await until(() => { const r = proxOf(); return r && /7/.test(r.textContent); }, 4000));
        proxOf().click();
        await until(() => $('vcard').open, 4000);
        $('vcFoot').querySelector('.ghost').click();
        check('Cancel closes the card', await until(() => !$('vcard').open, 4000));
      }
    }
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    check('Escape closes the popover', await until(() => !$('pop').classList.contains('open'), 2000));
    $('bHelp').click();
    check('Help opens the Find guide', await until(() => $('pop').classList.contains('open') && /Find|SEARCH/i.test($('pop').textContent), 2000));
    closePop();
    const typesChip = [...document.querySelectorAll('button')].find((b) => /^Types:/.test(b.textContent));
    check('the Types chip is on the page', !!typesChip);
    if (typesChip) {
      typesChip.click();
      check('the Types chip opens the file-types modal', await until(() => $('typesDlg').open && $('typesDlg').querySelectorAll('.typegrid label').length > 0, 4000), $('typesDlg').querySelectorAll('.typegrid label').length + ' types ' + (snap.modal ? snap.modal.card.items.length + ' items, ' + snap.modal.card.items.filter((i) => i.k === 'field').length + ' fields' : 'no modal'));
      $('tyClose').querySelector('button').click();
      check('Close closes the file-types modal', await until(() => !$('typesDlg').open, 4000));
    }
    const rowEl = document.querySelector('#feed [data-row]');
    rowEl.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 200, clientY: 200 }));
    check('a right-click opens the result menu', await until(() => $('menu').classList.contains('open') && $('menu').querySelectorAll('[data-a]').length > 0, 4000), $('menu').querySelectorAll('[data-a]').length + ' entries');
    closeMenu();
    applyLayout({ detailFirst: true, stacked: false, split: 0.4 });
    check('a stored layout puts the preview first', $('pPrev').style.order === '0' && $('pRes').style.order === '2');
    $('split').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    check('double-clicking the splitter resets the layout', $('pRes').style.order === '0' && $('pPrev').style.order === '2');
  } catch (e) {
    check('no script error', false, String(e));
  }
  host({ op: 'selftest', ok, lines });
}
