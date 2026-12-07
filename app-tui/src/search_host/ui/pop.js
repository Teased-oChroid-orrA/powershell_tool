'use strict';
// The page's furniture, from mockup B: the header buttons and their popovers (Presets, Projects, Options, Report,
// Help, the index), the typed-value card and the file-types modal, the insight card, the status strip, the right-click
// menu and the movable cards. Like app.js it holds no search logic: every entry is an action number from the
// program's snapshot, and a click sends that number back. It shares app.js's globals (`snap`, `$`, `esc`, `put`, ...).

// ---- popovers ------------------------------------------------------------------------------------------------
let popKey = null, popAnchor = null, optTab = null;
const panelOf = (label) => snap && snap.panels.find((p) => p.label === label);
const findInput = () => snap && snap.inputs.find((i) => i.id === 1);

function closePop() { popKey = null; $('pop').classList.remove('open'); }
function placePop() {
  const el = $('pop');
  if (!popAnchor || !el.classList.contains('open')) return;
  const r = popAnchor.getBoundingClientRect(), w = el.offsetWidth;
  el.style.top = r.bottom + 8 + 'px';
  el.style.left = Math.max(8, Math.min(innerWidth - w - 8, r.left + r.width / 2 > innerWidth / 2 ? r.right - w : r.left)) + 'px';
}
function togglePop(anchor, key) {
  closeMenu();
  if (popKey === key) { closePop(); return; }
  popKey = key; popAnchor = anchor;
  if (!$('pop').classList.contains('open')) $('pop').classList.add('open');
  paintPop(snap);
  placePop();
}

// A card of a panel (or of the types modal): its title and its dock items.
const cardHtml = (c) => `<div class="cardx">${c.title ? `<h4>${esc(c.title)}${c.tag ? ` <span class="sub">${esc(c.tag)}</span>` : ''}</h4>` : ''}<div class="related">${dock(c.items, true)}</div></div>`;

function popBody(s) {
  const sb = s.sidebar;
  if (popKey === 'presets') {
    if (!sb) return '';
    return '<h4>Presets</h4>'
      + (sb.presets.length ? sb.presets.map((p) => `<div class="rl"><span class="sp">${esc(p.label)}</span><button class="ghost" data-close="1" data-a="${p.apply}">Apply</button><button class="ghost" data-a="${p.delete}" title="Delete">✕</button></div>`).join('') : '<div class="sub">Save the current words and filters to reuse them.</div>')
      + `<button data-a="${sb.savePreset}">Save current setup as preset…</button>`
      + `<h4>Recent searches${sb.clearRecents != null ? ` <button class="ghost" data-a="${sb.clearRecents}" style="padding:0 6px">Clear</button>` : ''}</h4>`
      + (sb.recents.length ? sb.recents.map((r) => `<div class="rl"><span class="sp">${esc(r.label)}</span><button class="ghost" data-close="1" data-a="${r.action}">Search</button><button class="ghost" data-a="${r.remove}" title="Remove">✕</button></div>`).join('') : '<div class="sub">Your searches show up here.</div>');
  }
  if (popKey === 'index') {
    if (!sb) return '';
    return '<h4>Fast re-search index</h4><div class="sub">Makes repeat searches near instant. The search itself stays exact: the index only narrows candidates.</div>'
      + `<div class="row"><span class="p ${sb.indexBuilding ? 'warn' : sb.indexFiles != null ? 'ok' : ''}">${esc(sb.indexState || 'No index')}</span><span class="sub">${esc(sb.indexDetail || '')}</span></div>`
      + (sb.indexBuilding ? '<div class="bar"><i style="width:100%;animation:none"></i></div>' : '')
      + `<div class="row">${sb.indexActions.map((e) => btn(e)).join('')}</div>`;
  }
  if (popKey === 'help') {
    const guides = [findInput(), s.extraInputs[0]].filter((i) => i && i.help);
    if (!guides.length) return '<div class="sub">No guide is available.</div>';
    return guides.map((i) => `<h4>${esc(i.help.title)}</h4>` + (i.help.intro ? `<div class="sub">${esc(i.help.intro)}</div>` : '')
      + i.help.sections.map((sec) => `<h4 style="margin-top:4px">${esc(sec.title)}</h4>` + sec.rows.map((r) => `<div class="rl"><code>${esc(r.code)}</code><span class="sp sub">${esc(r.text)}</span>${r.example != null ? `<button class="ghost" data-use="${esc(r.example)}" data-in="${i.id}" title="Put this in ${esc(i.label || 'Find')}">Use</button>` : ''}</div>`).join('')).join('')).join('');
  }
  if (popKey && popKey.startsWith('panel:')) {
    const p = panelOf(popKey.slice(6));
    if (!p) return '';
    let html = '';
    if (p.chips.length) html += `<div class="row">${p.chips.map((e) => btn(e, 'p add')).join('')}</div>`;
    if (p.cards.length > 1 && p.label === 'Options') {
      if (!p.cards.some((c) => c.title === optTab)) optTab = p.cards[0].title;
      html += `<div class="tabs" id="optTabs">${p.cards.map((c) => `<button data-tab="${esc(c.title)}" aria-selected="${c.title === optTab}">${esc(c.title)}</button>`).join('')}</div>`;
      html += cardHtml(p.cards.find((c) => c.title === optTab));
    } else html += p.cards.map(cardHtml).join('');
    if (p.label === 'Report') {
      const open = s.buttons.slice(1).find((e) => /report/i.test(e.label));
      html += `<div class="row">${open ? btn(open, 'primary') : '<button class="primary off" data-off="No report yet: one is written when a search finishes with HTML export on">Open report</button>'}<span class="sub">${open ? 'The report written by the last search.' : 'Written after a search finishes. Never opens by itself.'}</span></div>`;
    }
    return html;
  }
  return '';
}

// Inputs of a panel (the report folder) are persistent elements, so typing is not interrupted by the 100 ms echo.
function paintPop(s) {
  const el = $('pop');
  if (!popKey || !s) { el.classList.remove('open'); return; }
  const panel = popKey.startsWith('panel:') ? panelOf(popKey.slice(6)) : null;
  if (popKey.startsWith('panel:') && !panel) { closePop(); return; }
  if (el.dataset.k !== popKey) {
    el.dataset.k = popKey;
    el.innerHTML = '<div id="pIn" style="display:grid;gap:8px"></div><div id="pBody" style="display:contents"></div>';
    const inBox = $('pIn');
    for (const inp of panel ? panel.inputs : []) {
      const row = document.createElement('div');
      row.className = 'folder';
      row.innerHTML = `<input type="text" spellcheck="false" autocomplete="off" aria-label="${esc(inp.label)}"><span></span>`;
      row._id = inp.id;
      inBox.appendChild(row);
    }
  }
  if (panel) for (const row of $('pIn').children) {
    const inp = panel.inputs.find((i) => i.id === row._id);
    if (inp) { field(row.firstChild, inp); put(row.lastChild, inp.trailing ? btn(inp.trailing) : ''); }
  }
  put($('pBody'), popBody(s));
  placePop();
}
$('pop').addEventListener('click', (ev) => {
  const t = ev.target.closest('[data-tab]');
  if (t) { optTab = t.dataset.tab; paintPop(snap); return; }
  const u = ev.target.closest('[data-use]');
  if (u) {
    const f = $('find');
    f.value = u.dataset.use;
    host({ op: 'field', id: Number(u.dataset.in), text: u.dataset.use });
    closePop();
    return;
  }
  if (ev.target.closest('[data-close]')) closePop();
});

// ---- header, notices, insight, status strip ------------------------------------------------------------------
function paintHeader(s) {
  const proj = panelOf('Projects'), rep = panelOf('Report'), opt = panelOf('Options');
  $('bProjects').hidden = !proj; $('bOptions').hidden = !opt; $('bReport').hidden = !rep;
  put($('projBadge'), proj && proj.badge ? esc(proj.badge) : '');
  $('projBadge').hidden = !(proj && proj.badge);
  $('repBadge').hidden = !(rep && rep.badge);
  put($('repBadge'), rep && rep.badge ? esc(rep.badge) : '');
  $('bIndex').classList.toggle('busy', !!(opt && opt.progress != null));
  $('bGuide').hidden = !(findInput() && findInput().help);
}
function paintInsight(s) {
  const i = s.insight;
  $('insight').hidden = !i;
  if (!i) return;
  put($('insightBody'), `<h3><span>${esc(i.title)}</span></h3>` + (i.chips.length ? `<div class="row">${i.chips.map((e) => btn(e, 'p add')).join('')}</div>` : '') + `<div class="related">${dock(i.items)}</div>`);
}
function paintRibbon(s) {
  const r = s.ribbon;
  if (!r) { put($('status'), `<span>${esc(s.status || '')}</span>`); return; }
  put($('status'), `<span class="${r.tone === 'on' ? 'on' : r.tone === 'warn' ? 'w2' : ''}">● ${esc(r.state)}</span>`
    + r.facts.map((f) => `<span>${esc(f)}</span>`).join('')
    + (r.progress ? `<span class="rp"><span class="bar"><i style="width:${Math.round(Math.max(0, Math.min(1, r.progress.fraction)) * 100)}%"></i></span>${esc(r.progress.label)}</span>` : '')
    + (r.warning ? `<span class="w">⚠ ${esc(r.warning)}</span>` : ''));
}

// ---- dialogs: the typed-value card and the file-types modal ---------------------------------------------------
function syncDialog(dlg, on) {
  if (on && !dlg.open) { dlg.showModal(); const first = dlg.querySelector('input'); if (first) first.focus(); }
  if (!on && dlg.open) dlg.close();
}
let vcardKey = null;
function paintValueCard(s) {
  const c = s.valueCard, dlg = $('vcard');
  syncDialog(dlg, !!c);
  if (!c) { vcardKey = null; return; }
  // The inputs are built once per card (a different title or row set is a different card), so typing is not interrupted.
  const key = JSON.stringify([c.title, c.rows.map((r) => r.k + (r.label || '') + (r.index == null ? '' : r.index))]);
  if (key !== vcardKey) {
    vcardKey = key;
    $('vcBody').innerHTML = c.rows.map((r, k) => r.k === 'field'
      ? `<label class="opt"><span>${esc(r.label)}</span><span class="row" style="flex-wrap:nowrap"><input type="text" data-vc="${k}" spellcheck="false" autocomplete="off" style="width:200px">${r.unit ? `<span class="sub">${esc(r.unit)}</span>` : ''}</span></label>`
      : `<div class="sub" data-vt="${k}"></div>`).join('');
    dlg.querySelectorAll('[data-vc]').forEach((el) => { el.value = c.rows[Number(el.dataset.vc)].text; el.focus(); el.select(); });
  }
  put($('vcTitle'), esc(c.title));
  dlg.querySelectorAll('[data-vc]').forEach((el) => {
    const r = c.rows[Number(el.dataset.vc)];
    el._card = r.index; el._in = { submit: c.apply };
    if (document.activeElement !== el && el.value !== r.text) el.value = r.text;
  });
  dlg.querySelectorAll('[data-vt]').forEach((el) => { el.textContent = c.rows[Number(el.dataset.vt)].text; });
  put($('vcFoot'), `<button class="ghost" data-a="${c.cancel}">Cancel</button><button class="primary" data-a="${c.apply}">${esc(c.applyLabel || 'Apply')}</button>`);
}
function paintTypes(s) {
  const m = s.modal, dlg = $('typesDlg');
  syncDialog(dlg, !!m);
  if (!m) return;
  const items = m.card.items, fields = items.filter((i) => i.k === 'field' && i.action != null);
  const buttons = items.filter((i) => i.k === 'line' && i.action != null);
  put($('tyTitle'), esc(m.card.title));
  put($('tyClose'), `<button class="ghost" data-a="${m.close}">Close</button>`);
  put($('tyBody'), items.filter((i) => i.k === 'line' && i.action == null).map((i) => `<div class="sub tn-${esc(i.tone)}">${esc(i.text)}</div>`).join('')
    + `<div class="typegrid">${fields.map((i) => `<label data-a="${i.action}" style="cursor:pointer"><input type="checkbox" tabindex="-1" ${/^on$/i.test(i.value) ? 'checked' : ''}> ${esc(i.label)}</label>`).join('')}</div>`);
  put($('tyFoot'), buttons.map((i) => `<button class="${i.tone === 'title' ? 'primary' : ''}" data-a="${i.action}">${esc(i.text)}</button>`).join(''));
}
for (const [id, close] of [['vcard', (s) => s.valueCard && s.valueCard.cancel], ['typesDlg', (s) => s.modal && s.modal.close]]) {
  $(id).addEventListener('cancel', (ev) => { ev.preventDefault(); const a = snap && close(snap); if (a != null) act(a); });
}
// A click on the dimmed backdrop (the dialog element itself) is "outside the card".
for (const id of ['vcard', 'typesDlg']) $(id).addEventListener('mousedown', (ev) => { if (ev.target === $(id)) $(id).dispatchEvent(new Event('cancel', { cancelable: true })); });

// ---- the right-click menu of a result ------------------------------------------------------------------------
let ctxAt = null;
function showContext() {
  if (!ctxAt || !snap) return;
  const items = snap.contextMenu.map((i) => {
    if (i.k === 'sep') return '<hr style="border:0;border-top:1px solid var(--soft);margin:4px 0">';
    if (i.k === 'heading') return `<div class="sub" style="padding:3px 10px">${esc(i.text)}</div>`;
    const e = i.entry;
    return `<div role="button" tabindex="0" class="mi${e.enabled ? '' : ' off'}" data-a="${e.action}"${e.enabled ? '' : ` data-off="${esc(e.reason || 'Not available now')}"`}><span>${esc(e.label)}</span>${e.shortcut ? `<span>${esc(e.shortcut)}</span>` : ''}</div>`;
  }).join('');
  const menu = $('menu');
  menu.innerHTML = items;
  lastHtml.delete(menu);
  menu.style.left = Math.min(ctxAt.x, innerWidth - 260) + 'px';
  menu.style.top = Math.min(ctxAt.y, innerHeight - 40 - Math.min(menu.scrollHeight, 360)) + 'px';
  menu.classList.add('open');
  ctxAt = null;
}
document.addEventListener('contextmenu', (ev) => {
  const r = ev.target.closest('[data-row]');
  if (!r || !snap) return;
  ev.preventDefault();
  const i = Number(r.dataset.row);
  ctxAt = { x: ev.clientX, y: ev.clientY };
  if (snap.table.selected === i) showContext();
  else { host({ op: 'row', i, what: 'select' }); setTimeout(() => { if (ctxAt) showContext(); }, 400); }
});

// ---- movable cards: drag a card's grip to a side, drag the splitter, double-click it to reset ------------------
const FIRST = { detailFirst: false, stacked: false, split: 0.55 };
let L = { ...FIRST };
function applyLayout(l) {
  L = l ? { detailFirst: !!l.detailFirst, stacked: !!l.stacked, split: Math.min(0.85, Math.max(0.15, Number(l.split) || FIRST.split)) } : { ...FIRST };
  const work = $('work'), a = $(L.detailFirst ? 'pPrev' : 'pRes'), b = $(L.detailFirst ? 'pRes' : 'pPrev');
  work.classList.toggle('col', L.stacked);
  work.style.flexDirection = L.stacked ? 'column' : 'row';
  work.style.height = L.stacked ? '900px' : '';
  a.style.order = 0; $('split').style.order = 1; b.style.order = 2;
  a.style.flex = `${L.split} 1 0`; b.style.flex = `${1 - L.split} 1 0`;
}
const saveLayout = (l) => host({ op: 'layout', layout: l });
let gripDrag = null, splitDrag = false;
document.querySelectorAll('.ph[data-grip]').forEach((g) => g.addEventListener('pointerdown', (ev) => {
  if (ev.target.closest('input,button,select')) return;
  gripDrag = { id: g.dataset.grip, side: null };
  g.setPointerCapture(ev.pointerId);
  $('work').classList.add('dragging');
}));
addEventListener('pointermove', (ev) => {
  const work = $('work');
  if (gripDrag) {
    const r = work.getBoundingClientRect(), d = [ev.clientX - r.left, r.right - ev.clientX, ev.clientY - r.top, r.bottom - ev.clientY];
    const side = ['left', 'right', 'top', 'bottom'][d.indexOf(Math.min(...d))];
    gripDrag.side = side;
    const z = $('zone');
    Object.assign(z.style, { left: '0', top: '0', width: '100%', height: '100%' });
    if (side === 'left') z.style.width = '48%';
    if (side === 'right') { z.style.left = '52%'; z.style.width = '48%'; }
    if (side === 'top') z.style.height = '48%';
    if (side === 'bottom') { z.style.top = '52%'; z.style.height = '48%'; }
  }
  if (splitDrag) {
    const r = work.getBoundingClientRect();
    L.split = Math.min(0.85, Math.max(0.15, L.stacked ? (ev.clientY - r.top) / r.height : (ev.clientX - r.left) / r.width));
    // The share is of the first card; it is stored as dragged, so a detail-first page keeps what the hand did.
    applyLayout(L);
  }
});
addEventListener('pointerup', () => {
  if (gripDrag) {
    $('work').classList.remove('dragging');
    if (gripDrag.side) {
      const toFirst = gripDrag.side === 'left' || gripDrag.side === 'top';
      L = { ...L, detailFirst: gripDrag.id === 'pPrev' ? toFirst : !toFirst, stacked: gripDrag.side === 'top' || gripDrag.side === 'bottom' };
      applyLayout(L);
      saveLayout(L);
    }
    gripDrag = null;
  }
  if (splitDrag) { splitDrag = false; saveLayout(L); }
});
$('split').addEventListener('pointerdown', (ev) => { splitDrag = true; ev.target.setPointerCapture(ev.pointerId); });
$('split').addEventListener('dblclick', () => { applyLayout(null); saveLayout(null); });

// ---- the capsule's list of files being read can be folded -------------------------------------------------------
let flightOpen = true;
$('cExpand').addEventListener('click', () => {
  flightOpen = !flightOpen;
  $('cExpand').textContent = flightOpen ? 'Files being read ▾' : 'Files being read ▸';
  $('cExpand').setAttribute('aria-expanded', flightOpen);
  $('flight').hidden = !flightOpen;
});

// ---- called by app.js for every snapshot ------------------------------------------------------------------------
function paintFurniture(s) {
  paintHeader(s);
  paintPop(s);
  paintInsight(s);
  paintRibbon(s);
  paintValueCard(s);
  paintTypes(s);
  if (ctxAt && snap.table.selected != null) showContext();
}

// ---- start ---------------------------------------------------------------------------------------------------
// `ready` comes last, after app.js and this file are both loaded: the program answers it at once (`init` calls
// `applyLayout`), and WebView2 loads a second script later than the first.
host({ op: 'ready' });
