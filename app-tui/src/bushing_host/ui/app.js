'use strict';
// The Bushing page. It holds no engineering: the program sends one snapshot of the whole case (`snap`: the inputs,
// the results, the menus, the picker and the dialog the native window would draw) and the palette (`pal`); the page
// sends back action numbers (`act`), typed field text (`field`), picker field text (`card`) and keys (`key`). Every
// snapshot carries a generation `g`, and a click names the generation it was drawn from, so it still means the right
// thing if a newer snapshot has arrived.
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const host = (m) => window.ipc.postMessage(JSON.stringify(m));
let snap = null, dark = true, selftest = false, rtab = 'results';
const lastHtml = new Map();
const opened = new Map(); // input card id -> open, as the person left it
const watch = [];

// Set an element's HTML only when it changed, so the 100 ms snapshots do not rebuild the page.
function put(el, html) {
  if (lastHtml.get(el) === html) return;
  lastHtml.set(el, html);
  el.innerHTML = html;
}
function toast(message) {
  const t = $('toast');
  $('toastText').textContent = message;
  t.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { t.hidden = true; }, 3200);
}
function act(i) { if (snap && i != null) host({ op: 'act', g: snap.g, i }); }

// ---- palette -------------------------------------------------------------------------------------------------
function palette(p) {
  const s = document.documentElement.style;
  const map = { bg: 'bg', panel: 'panel', raised: 'raised', line: 'line', side: 'field', text: 'text', dim: 'dim', muted: 'muted', accent: 'accent', link: 'accent2', select: 'select', onAccent: 'accentInk', good: 'ok', warn: 'warn', bad: 'err' };
  for (const k in map) if (p[k]) s.setProperty('--' + map[k], p[k]);
  s.setProperty('color-scheme', p.dark ? 'dark' : 'light');
  s.setProperty('--shadow', p.dark ? '0 10px 30px #0008' : '0 10px 30px #4a321a33');
  dark = p.dark;
  View.setDark(p.dark);
  $('bTheme').textContent = dark ? 'Light' : 'Dark';
}

// ---- small renderers -----------------------------------------------------------------------------------------
const tn = (t) => ` tn-${esc(t || 'normal')}`;
// A button for an entry: a disabled one still takes the click and says why.
function btn(e, cls, label) {
  const off = e.enabled ? '' : ` data-off="${esc(e.reason || 'Not available now')}"`;
  const pressed = e.checked == null ? '' : ` aria-pressed="${e.checked ? 'true' : 'false'}"`;
  const tip = e.shortcut ? ` title="${esc(e.shortcut)}"` : '';
  return `<button class="${cls || ''}${e.enabled ? '' : ' off'}" data-a="${e.action}" data-label="${esc(e.label)}"${off}${pressed}${tip}>${label == null ? esc(e.label) : label}</button>`;
}
const num = (x, d) => (typeof x === 'number' ? x.toFixed(d == null ? 2 : d) : '');
const PLOT = ['var(--accent)', 'var(--warn)', 'var(--ok)', 'var(--accent2)', 'var(--err)'];

function plot(p) {
  const pts = p.series.flatMap((s) => s.points);
  if (!pts.length) return '';
  let x0 = Math.min(...pts.map((q) => q[0])), x1 = Math.max(...pts.map((q) => q[0]));
  let y0 = Math.min(0, ...pts.map((q) => q[1])), y1 = Math.max(0, ...pts.map((q) => q[1]));
  if (x1 === x0) x1 = x0 + 1;
  if (y1 === y0) y1 = y0 + 1;
  const W = 760, H = 178, L = 58, R = 12, T = 12, B = 34;
  const X = (x) => L + (x - x0) / (x1 - x0) * (W - L - R), Y = (y) => T + (1 - (y - y0) / (y1 - y0)) * (H - T - B);
  let s = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(p.yLabel)} over ${esc(p.xLabel)}">`;
  for (const b of p.bands) {
    s += `<rect x="${X(b.x0).toFixed(1)}" y="${T}" width="${Math.max(1, X(b.x1) - X(b.x0)).toFixed(1)}" height="${H - T - B}" fill="var(--select)" opacity=".45"/>`;
    s += `<text x="${((X(b.x0) + X(b.x1)) / 2).toFixed(1)}" y="${T + 10}" text-anchor="middle">${esc(b.label)}</text>`;
  }
  s += `<line x1="${L}" y1="${Y(0).toFixed(1)}" x2="${W - R}" y2="${Y(0).toFixed(1)}" stroke="var(--line)"/><line x1="${L}" y1="${T}" x2="${L}" y2="${H - B}" stroke="var(--line)"/>`;
  s += `<text x="${L - 6}" y="${T + 8}" text-anchor="end">${num(y1, 0)}</text><text x="${L - 6}" y="${H - B}" text-anchor="end">${num(y0, 0)}</text>`;
  s += `<text x="${L}" y="${H - 6}">${num(x0, 3)}</text><text x="${W - R}" y="${H - 6}" text-anchor="end">${num(x1, 3)}</text>`;
  s += `<text x="${(L + W - R) / 2}" y="${H - 6}" text-anchor="middle">${esc(p.xLabel)}</text>`;
  p.series.forEach((se) => {
    const d = se.points.map((q, i) => (i ? 'L' : 'M') + X(q[0]).toFixed(1) + ' ' + Y(q[1]).toFixed(1)).join('');
    s += `<path d="${d}" fill="none" stroke="${PLOT[se.color % 5]}" stroke-width="2"${se.dashed ? ' stroke-dasharray="5 4"' : ''}/>`;
  });
  for (const m of p.marks) s += `<circle cx="${X(m.at[0]).toFixed(1)}" cy="${Y(m.at[1]).toFixed(1)}" r="3.5" fill="${PLOT[m.color % 5]}"/><text x="${(X(m.at[0]) + 6).toFixed(1)}" y="${(Y(m.at[1]) - 6).toFixed(1)}">${esc(m.text)}</text>`;
  s += '</svg>';
  const key = p.series.map((se) => `<span><i class="sw" style="background:${PLOT[se.color % 5]}"></i>${esc(se.label)}</span>`).join('');
  return `<div class="plotwrap">${s}<div class="plotkey sub">${key}<span>${esc(p.yLabel)}</span></div></div>`;
}

function cell(c) {
  const go = c.action != null ? ` role="button" tabindex="0" data-a="${c.action}"` : '';
  if (c.k === 'chip') return `<span class="chipc${tn(c.tone)}">${esc(c.text)}</span>`;
  if (c.k === 'button') return `<button data-a="${c.action}">${esc(c.text)}</button>`;
  if (c.k === 'wall') {
    const f = c.max > 0 ? Math.max(0, Math.min(1, c.value / c.max)) : 0, cur = c.max > 0 ? Math.max(0, Math.min(1, c.current / c.max)) : 0;
    return `<span class="wall${tn(c.tone)}"><i style="width:${(f * 100).toFixed(0)}%"></i><b style="left:${(cur * 100).toFixed(0)}%"></b></span> ${esc(c.text)}`;
  }
  return `<span${go} class="${tn(c.tone)}${c.editing ? ' editing' : ''}">${esc(c.text)}</span>`;
}
function table(it) {
  const cols = it.columns;
  const head = `<tr>${cols.map((c) => `<th${c.right ? ' class="r"' : ''}>${esc(c.title)}</th>`).join('')}</tr>`;
  const rows = it.rows.map((r) => `<tr class="${r.governing ? 'gov' : ''}">${r.cells.map((c, i) => `<td${cols[i] && cols[i].right ? ' class="r"' : ''}>${cell(c)}</td>`).join('')}</tr>`).join('');
  return `<table class="mx"><thead>${head}</thead><tbody>${rows}</tbody></table>${it.hint ? `<p class="sm">${esc(it.hint)}</p>` : ''}${it.footer ? `<p class="sm${tn(it.footerTone)}">${esc(it.footer)}</p>` : ''}`;
}
function compare(it) {
  const head = `<tr>${it.heads.map((h, i) => `<th${i ? ' class="r"' : ''}>${esc(h)}</th>`).join('')}</tr>`;
  const rows = it.rows.map((r) => `<tr class="${r.governing ? 'gov' : ''}${r.dim ? ' dimrow' : ''}"><td>${esc(r.title)}${r.chip ? ` <span class="chipc${tn(r.chip.tone)}">${esc(r.chip.text)}</span>` : ''}${r.detail ? `<span class="role">${esc(r.detail)}</span>` : ''}</td>${r.values.map((v) => `<td class="r">${esc(v)}</td>`).join('')}</tr>`).join('');
  return `<table class="mx"><thead>${head}</thead><tbody>${rows}</tbody></table>${it.footer ? `<p class="sm">${esc(it.footer)}</p>` : ''}`;
}
function bars(it) {
  const span = it.hi - it.lo || 1, z = (0 - it.lo) / span * 100;
  return `<div class="bars">${it.rows.map((r) => {
    const v = Math.max(it.lo, Math.min(it.hi, r.value)), p = (v - it.lo) / span * 100;
    const left = Math.min(z, p), width = Math.abs(p - z);
    const bad = r.tone === 'warn' || r.value < 0;
    return `<div class="bar${bad ? ' f' : ''}"><span class="lb"${r.action != null ? ` role="button" tabindex="0" data-a="${r.action}"` : ''}>${esc(r.label)}${r.tag ? `<span class="gv">${esc(r.tag)}</span>` : ''}</span><span class="tr"><i style="left:${left.toFixed(1)}%;width:${width.toFixed(1)}%;background:${bad ? 'var(--warn)' : 'var(--ok)'}"></i><span class="zero" style="left:${z.toFixed(1)}%"></span></span><span class="vv">${esc(r.text)}</span></div>`;
  }).join('')}</div>`;
}

// One field of an input card: how it is drawn depends on what a click or an edit of it does (`kind`). A label that
// starts with "! " is one a failing check points at. A number's unit ("0.5000 in") is shown beside the box, not in it.
function inputRow(it) {
  const flagged = it.label.startsWith('! ');
  const label = flagged ? it.label.slice(2) : it.label;
  const cls = `irow${flagged || it.tone === 'warn' ? ' flag' : ''}${it.focused ? ' editing' : ''}`;
  const lab = `<span class="lab" title="${esc(label)}">${esc(label)}</span>`;
  if (it.action == null || it.kind === 'static') return `<div class="${cls}">${lab}<span class="val${tn(it.tone)}">${esc(it.value)}</span></div>`;
  if (it.kind === 'number' || it.kind === 'text') {
    const m = it.kind === 'number' ? /^([+-]?[\d.,]+)\s+(\S+)$/.exec(it.value) : null;
    const value = m ? m[1] : it.value, unit = m ? m[2] : '';
    const picker = it.pick ? `<button class="pk" data-a="${it.action}" title="Choose from a list" aria-label="Choose ${esc(label)} from a list">▾</button>` : '';
    return `<div class="${cls}">${lab}<span class="vbox${it.pick ? ' pick' : ''}${unit ? ' hasu' : ''}"><input data-f="${it.action}" data-v0="${esc(value)}" value="${esc(value)}" inputmode="${it.kind === 'number' ? 'decimal' : 'text'}" autocomplete="off" spellcheck="false" aria-label="${esc(label)}">${unit ? `<span class="u">${esc(unit)}</span>` : ''}${picker}</span></div>`;
  }
  if (it.kind === 'advanced') return `<button class="advtoggle" data-a="${it.action}"><span>${esc(it.label)}</span><span class="sub">${esc(it.value)}</span></button>`;
  return `<div class="${cls}">${lab}<button class="cyc${it.kind === 'pick' ? ' pickbtn' : ''}" data-a="${it.action}" title="${it.kind === 'pick' ? 'Choose' : 'Next choice'}"><span class="t">${esc(it.value)}</span><span class="u">${it.kind === 'pick' ? '▾' : '⟳'}</span></button></div>`;
}

// What a card holds, as the program built it. `inputs`: fields are edit boxes.
function dock(items, inputs) {
  return items.map((it) => {
    switch (it.k) {
      case 'heading': return `<div class="subhead">${esc(it.text)}</div>`;
      case 'gap': return '<div class="gap"></div>';
      case 'line':
        if (it.action == null) return `<div class="ln${tn(it.tone)}">${esc(it.text)}</div>`;
        return it.text.startsWith('>')
          ? `<div class="rl optsel${tn(it.tone)}" role="button" tabindex="0" data-a="${it.action}">${esc(it.text.replace(/^>\s*/, ''))}</div>`
          : `<button class="lbtn" data-a="${it.action}">${esc(it.text)}</button>`;
      case 'field':
        // A result card's typed field (the cross-check's CV percent) is an edit box too: the program takes its text as keys.
        if (inputs || (it.action != null && (it.kind === 'number' || it.kind === 'text'))) return inputRow(it);
        return `<div class="stat${it.tone === 'warn' ? ' w' : ''}"><span class="l">${esc(it.label)}</span><span class="v${tn(it.tone)}"${it.action != null ? ` role="button" tabindex="0" data-a="${it.action}"` : ''}>${esc(it.value)}</span></div>`;
      case 'chips': return `<div class="keeps">${it.label ? `<span class="sm">${esc(it.label)}</span>` : ''}${it.chips.map((e) => btn(e)).join('')}</div>`;
      case 'segmented': return `<span class="seg wide">${it.items.map((e) => btn(e, '', esc(inputs ? e.label.replace(/ Fit$/, '') : e.label))).join('')}</span>`;
      case 'pills': return `<div class="row">${it.items.map((p) => `<span class="chipc${tn(p.tone)}${p.selected ? ' sel' : ''}"${p.action != null ? ` role="button" tabindex="0" data-a="${p.action}"` : ''}>${esc(p.text)}</span>`).join('')}</div>`;
      case 'verdict': return `<div class="banner${it.tone === 'warn' ? ' warn' : ''}"><span><b>${esc(it.headline)}</b> ${esc(it.detail)}</span>${it.actions.map((e) => btn(e)).join('')}</div>`;
      case 'figures': return `<div class="figs">${it.items.map((f) => `<div class="fig"><small>${esc(f.label)}</small><b>${esc(f.value)}</b> <span>${esc(f.unit)}</span>${[].concat(f.detail || []).map((d) => `<span class="d">${esc(d)}</span>`).join('')}</div>`).join('')}</div>`;
      case 'stat': {
        const w = it.noteTone === 'warn';
        return `<div class="stat${w ? ' w' : ''}"><span class="l">${esc(it.label)}</span><span class="v">${esc(it.value)}</span><span class="d">${esc(it.detail)}</span>${it.note ? `<span class="n"${it.action != null ? ` role="button" tabindex="0" data-a="${it.action}"` : ''}>${esc(it.note)}</span>` : ''}</div>`;
      }
      case 'bars': return bars(it);
      case 'plot': return plot(it);
      case 'table': return table(it);
      case 'compare': return compare(it);
      default: return '';
    }
  }).join('');
}
function card(c, inputs) {
  const tag = c.tag ? `<span class="tag2${c.tagTone === 'warn' ? ' warn' : c.tagTone === 'on' ? ' ok' : ''}">${esc(c.tag)}</span>` : '';
  if (inputs) {
    const on = opened.has(c.id) ? opened.get(c.id) : !c.folded;
    return `<details class="card sec" data-id="${esc(c.id)}"${on ? ' open' : ''}><summary>${esc(c.title)}${tag}</summary><div class="rows">${dock(c.items, true)}</div></details>`;
  }
  return `<section class="card" data-id="${esc(c.id)}"><h3>${esc(c.title)}${tag}</h3>${dock(c.items, false)}</section>`;
}

// ---- panes ---------------------------------------------------------------------------------------------------
// An input being typed into is never rebuilt under the caret; its pane is painted again once it loses focus.
const typing = (el) => el.contains(document.activeElement) && document.activeElement.tagName === 'INPUT' && !document.activeElement.readOnly;
let repaintLater = false;

function paintHeader(s) {
  document.title = s.title || 'Bushing';
  put($('title'), esc(s.title || 'Bushing'));
  put($('chips'), (s.chips || []).map((c) => `<span class="chip2${tn(c.tone)}">${esc(c.text)}</span>`).join(''));
  const acts = s.actions || [];
  put($('actions'), acts.map((e, i) => btn(e, i === acts.length - 1 ? 'primary' : '')).join(''));
  put($('menus'), (s.menus || []).map((m, i) => `<button data-menu="${i}" aria-haspopup="true">${esc(m.title)} ▾</button>`).join(''));
}
function paintInputs(s) {
  const el = $('inputs');
  if (typing(el)) { repaintLater = true; return; }
  const html = (s.inputs || []).map((c) => card(c, true)).join('') + (s.inputsNote ? `<p class="hintline">${esc(s.inputsNote)}</p>` : '');
  put(el, html);
}
let viewOpen = false, plotOpen = false, lastSize = '';
function paintCenter(s) {
  const view = (e) => btn(e, '');
  const sw = s.switches || [];
  const named = (n) => sw.find((e) => e.label === n);
  const quarter = named('Quarter cut'), reset = named('Reset view');
  const tick = (label, attr, on, tip) => `<label${tip ? ` title="${esc(tip)}"` : ''}>${esc(label)} <input type="checkbox" ${attr}${on ? ' checked' : ''}></label>`;
  const pop = `<details class="pop" id="viewpop"${viewOpen ? ' open' : ''}><summary>View ▾</summary><div class="popbody right">`
    + (quarter ? tick(quarter.label, `data-a="${quarter.action}"`, quarter.checked) : '')
    + tick('Mesh edges', 'data-pic="mesh"', View.ui.mesh, 'Display tessellation, not FE (M)')
    + View.controls() + (reset ? btn(reset, '') : '') + '</div></details>';
  put($('float'), `<span class="seg" role="group" aria-label="View">${(s.views || []).map(view).join('')}</span>`
    + ((s.fields || []).length ? `<span class="seg" role="group" aria-label="Colour by">${s.fields.map(view).join('')}</span>` : '')
    + '<span class="spacer"></span>' + pop);
  const v = $('views');
  v.dataset.show = s.show || 'split';
  v.className = 'views ' + (s.show === 'split' ? 'split' : 'one');
  $('ttl3').textContent = s.modelTitle || '';
  $('vfoot').textContent = [s.modelHint, s.viewNote].filter(Boolean).join(' · ');
  const vs = s.viewStatus;
  $('viewStatus').hidden = !vs;
  put($('viewStatus'), vs ? `<span class="${tn(vs.tone).trim()}">${esc(vs.text)}</span>` : '');
  // The through-wall plot is a drawer under the views (the program offers it under the 3D view or with the results).
  const tw = [...(s.under || []), ...(s.results || [])].find((c) => c.id === 'bushing-through-wall');
  $('drawer').hidden = !tw;
  $('under').hidden = !plotOpen;
  $('plotHead').setAttribute('aria-expanded', String(plotOpen));
  $('plotToggle').textContent = plotOpen ? 'Collapse' : 'Expand';
  put($('under'), tw && plotOpen ? card(tw, false) : '');
  sendSize();
}
// The room each drawing has is the program's to lay out for: tell it whenever that changes.
function sendSize() {
  const z = View.sizes(), j = JSON.stringify(z);
  if (j === lastSize) return;
  lastSize = j;
  host({ op: 'size', panes: z.panes.map((p) => p || {}), charW: z.charW, lineH: z.lineH });
}
// The verdict card is the hero; the fixes and the cross-checks have a tab each; the rest are the results.
function paintResults(s) {
  const all = s.results || [];
  const verdict = all.find((c) => c.id === 'bushing-verdict');
  const fixes = all.find((c) => c.id === 'bushing-fixes');
  const cross = all.filter((c) => c.id === 'bushing-edge-check' || c.id === 'bushing-quick-fe');
  const rest = all.filter((c) => c !== verdict && c !== fixes && !cross.includes(c) && c.id !== 'bushing-through-wall');
  let hero = '';
  if (verdict) {
    const v = verdict.items.find((i) => i.k === 'verdict');
    const more = verdict.items.filter((i) => i.k !== 'verdict');
    const bad = v && v.tone === 'warn';
    hero = `<div class="hero ${bad ? 'warn' : 'ok'}"><div class="eyebrow">${esc(verdict.title.toUpperCase())}</div>${v ? `<div class="big"><h2>${esc(v.headline)}</h2></div><div class="gov">${esc(v.detail)}</div><div class="acts">${v.actions.map((e) => btn(e, e.label.toLowerCase().startsWith('fix') ? 'primary' : '')).join('')}</div>` : ''}${more.length ? `<div class="whylist">${dock(more, false)}</div>` : ''}</div>`;
  }
  // The narrow-window tab carries the verdict, so it can be read with the results closed.
  const bad = verdict && verdict.items.some((i) => i.k === 'verdict' && i.tone === 'warn');
  const chip = $('edgeChip');
  chip.className = 'chip2' + (verdict ? (bad ? ' tn-warn' : ' tn-on') : '');
  chip.textContent = verdict ? (bad ? 'REVIEW' : 'PASS') : '';
  put($('hero'), hero);
  // A box being typed into is never rebuilt under the caret (the cross-checks hold the CV fields).
  const pane = (el, html) => { if (typing(el)) repaintLater = true; else put(el, html); };
  pane($('tab-results'), rest.map((c) => card(c, false)).join(''));
  pane($('tab-fixes'), fixes ? card(fixes, false) : '<p class="sm">Nothing to fix.</p>');
  pane($('tab-cross'), cross.map((c) => card(c, false)).join(''));
  const fb = $('fixBadge');
  fb.hidden = !(fixes && fixes.tag);
  fb.textContent = fixes ? fixes.tag : '';
  const cb = $('crossBadge');
  const stale = cross.some((c) => c.tagTone === 'warn');
  cb.hidden = !cross.some((c) => c.tag === 'current' || stale);
  cb.textContent = stale ? '!' : '✓';
  tabs();
}
function tabs() {
  document.querySelectorAll('[data-rtab]').forEach((b) => b.setAttribute('aria-selected', String(b.dataset.rtab === rtab)));
  ['results', 'fixes', 'cross'].forEach((k) => { $('tab-' + k).hidden = k !== rtab; });
}
function paintStatus(s) {
  const fix = s.fix ? `<button class="primary" data-a="${s.fix.action}">${esc(s.fix.label)}</button>` : '';
  put($('status'), `<span id="statusText">${esc(s.status || 'Ready')}</span>${fix}<span class="sp"></span><span class="sub">US customary: in · lbf · psi · °F</span>`);
}

// ---- modals: the Send dialog and the value picker ------------------------------------------------------------
// The box being typed into keeps its element (and the caret) while everything around it is replaced: the picker's list
// follows the search text as it is typed, which is what the native window does.
function patchOverlay(ov, html) {
  const live = document.activeElement, index = live.dataset.card;
  const next = document.createElement('div');
  next.innerHTML = html;
  const row = index != null && live.closest('.frow'), fresh = row && next.querySelector(`[data-card="${index}"]`);
  const list = row && row.parentElement, nlist = fresh && fresh.closest('.frow').parentElement;
  if (!list || !nlist || next.querySelector('.dlg').getAttribute('aria-label') !== ov.querySelector('.dlg').getAttribute('aria-label')) return false;
  const mine = fresh.closest('.frow'), kids = [...nlist.children], at = kids.indexOf(mine);
  [...list.children].forEach((k) => { if (k !== row) k.remove(); });
  row.before(...kids.slice(0, at));
  row.after(...kids.slice(at + 1));
  lastHtml.set(ov, html);
  return true;
}
let overlayTitle = '';
function paintOverlay(s) {
  const ov = $('overlay');
  const d = s.dialog, c = s.valueCard;
  let html = '';
  if (c) {
    const rows = c.rows.map((r) => {
      if (r.k === 'select') return `<label class="frow"><span>${esc(r.label)}</span><select data-sel="1">${r.options.map((o) => `<option value="${o.action}"${o.text === r.selected ? ' selected' : ''}>${esc(o.text)}</option>`).join('')}</select></label>`;
      if (r.k === 'toggle') return `<label class="frow"><span>${esc(r.label)}</span><input type="checkbox" data-a="${r.action}"${r.on ? ' checked' : ''}></label>`;
      if (r.k === 'field') return `<label class="frow"><span>${esc(r.label)}</span><span class="vbox"><input data-card="${r.index}" value="${esc(r.text)}" autocomplete="off" spellcheck="false">${r.unit ? `<span class="u">${esc(r.unit)}</span>` : ''}</span></label>`;
      if (r.k === 'text') return `<p class="sm">${esc(r.text)}</p>`;
      return `<button class="ch${r.current ? ' cur' : ''}" data-a="${r.action}"><span>${esc(r.label)}<small>${esc(r.detail)}</small></span></button>`;
    }).join('');
    html = `<div class="dlg pk" role="dialog" aria-modal="true" aria-label="${esc(c.title)}"><div class="dh"><strong>${esc(c.title)}</strong>${c.tag ? `<span class="chip2">${esc(c.tag)}</span>` : ''}<button class="ghost" data-a="${c.cancel}">Close</button></div><div class="db"><div class="list">${rows}</div></div>${c.applyLabel ? `<div class="df"><button class="primary" data-a="${c.apply}">${esc(c.applyLabel)}</button></div>` : ''}</div>`;
  } else if (d) {
    const opts = d.options.map((o) => `<div class="optrow${o.on ? ' on' : ''}${o.enabled ? '' : ' off'}"${o.action != null && o.enabled ? ` role="button" tabindex="0" data-a="${o.action}"` : ''}><i></i><span><b>${esc(o.label)}</b><br><span class="sm">${esc(o.detail)}</span></span></div>`).join('');
    html = `<div class="dlg" role="dialog" aria-modal="true" aria-label="${esc(d.title)}"><div class="dh"><strong>${esc(d.title)}</strong></div><div class="db">${d.intro ? `<p class="sub">${esc(d.intro)}</p>` : ''}<div class="kv">${d.rows.map((r) => `<b>${esc(r.label)}</b><span>${esc(r.text)}</span>`).join('')}</div>${opts}${d.note ? `<p class="sm">${esc(d.note)}</p>` : ''}</div><div class="df">${btn(d.cancel)}${btn(d.confirm, 'primary')}</div></div>`;
  }
  if (typing(ov) && html && patchOverlay(ov, html)) return;
  ov.hidden = !html;
  put(ov, html);
  // A picker or form that has just opened takes the caret in its first box (the search field), as a person expects.
  const title = c ? c.title : '';
  if (title && title !== overlayTitle) { const first = ov.querySelector('input[data-card]'); if (first) { first.focus(); first.setSelectionRange(first.value.length, first.value.length); } }
  overlayTitle = title;
}

function paint() {
  const s = snap;
  paintHeader(s);
  paintInputs(s);
  paintCenter(s);
  paintResults(s);
  paintStatus(s);
  paintOverlay(s);
}

// ---- menus ---------------------------------------------------------------------------------------------------
function closeMenu() { $('menu').hidden = true; }
function openMenu(btnEl, index) {
  const m = snap.menus[index], menu = $('menu');
  menu.innerHTML = m.items.map((i) => {
    if (i.separator) return '<hr>';
    if (i.heading) return `<h6>${esc(i.heading)}</h6>`;
    const off = i.enabled ? '' : ` data-off="${esc(i.reason || 'Not available now')}"`;
    return `<button class="${i.enabled ? '' : 'off'}" data-a="${i.action}"${off}><span>${i.checked ? '✓ ' : ''}${esc(i.label)}</span>${i.shortcut ? `<kbd>${esc(i.shortcut)}</kbd>` : ''}</button>`;
  }).join('');
  const r = btnEl.getBoundingClientRect();
  menu.hidden = false;
  menu.style.top = r.bottom + 6 + 'px';
  menu.style.left = Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8)) + 'px';
}

// ---- input -------------------------------------------------------------------------------------------------
let awaitSnap = false;
// A typed value goes to the program once it is committed (Enter or leaving the box); an unchanged one goes nowhere.
function commit(el) {
  if (el.dataset.f == null || el.value === el.dataset.v0) return;
  host({ op: 'field', g: snap.g, i: Number(el.dataset.f), text: el.value });
  el.dataset.v0 = el.value;
  // If the program does not change the snapshot (a bad value), the box would keep what was typed: paint it again.
  clearTimeout(commit.timer);
  commit.timer = setTimeout(() => { lastHtml.delete($('inputs')); if (snap) paintInputs(snap); }, 600);
}
document.addEventListener('change', (ev) => {
  const el = ev.target;
  if (el.dataset && el.dataset.f != null) commit(el);
  else if (el.dataset && el.dataset.sel != null) act(Number(el.value));
  else if (el.dataset && el.dataset.pic != null) { View.set(el.dataset.pic, el.type === 'checkbox' ? el.checked : el.value); repaintCenter(); }
  else if (el.type === 'checkbox' && el.dataset.a != null) act(Number(el.dataset.a));
});
function repaintCenter() { lastHtml.delete($('float')); if (snap) paintCenter(snap); }
document.addEventListener('input', (ev) => {
  const el = ev.target;
  if (el.dataset && el.dataset.card != null) host({ op: 'card', index: Number(el.dataset.card), text: el.value });
  else if (el.dataset && el.dataset.key != null) View.key(Number(el.dataset.key), el.value);
});
document.addEventListener('focusout', () => {
  setTimeout(() => { if (repaintLater && snap) { repaintLater = false; paint(); } }, 0);
});
document.addEventListener('toggle', (ev) => {
  const d = ev.target;
  if (d.tagName === 'DETAILS' && d.dataset.id) opened.set(d.dataset.id, d.open);
  if (d.id === 'viewpop') viewOpen = d.open;
}, true);
document.addEventListener('keydown', (ev) => {
  const el = ev.target, inField = el && (el.tagName === 'INPUT' || el.tagName === 'SELECT' || el.tagName === 'TEXTAREA');
  const ctrl = ev.ctrlKey || ev.metaKey;
  const modal = !$('overlay').hidden;
  if (inField && el.dataset && el.dataset.f != null && !ctrl) {
    if (ev.key === 'Enter') { ev.preventDefault(); commit(el); el.blur(); return; }
    if (ev.key === 'Escape') { ev.preventDefault(); el.value = el.dataset.v0; el.blur(); return; }
  }
  if (ev.key === 'Escape' && !$('menu').hidden) { closeMenu(); return; }
  if (!inField && !ctrl && !ev.altKey && ev.key.toLowerCase() === 'm' && !modal) { ev.preventDefault(); View.set('mesh', !View.ui.mesh); repaintCenter(); return; }
  if (el && el.id === 'plotHead' && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); togglePlot(); return; }
  if (el && el.getAttribute && el.getAttribute('role') === 'button' && (ev.key === 'Enter' || ev.key === ' ') && el.dataset.a != null) { ev.preventDefault(); act(Number(el.dataset.a)); return; }
  const k = ev.key.toLowerCase();
  const chord = ctrl && (k === 's' || k === 'z' || k === 'y' || ev.key === 'Enter');
  const forward = (ev.key === 'Escape' && (modal || !inField)) || (chord && !(inField && (k === 'z' || k === 'y'))) || (modal && ev.key === 'Enter' && !inField);
  if (forward) {
    ev.preventDefault();
    host({ op: 'key', key: ev.key.length === 1 ? k : ev.key, ctrl, shift: ev.shiftKey });
  }
});
function togglePlot() { plotOpen = !plotOpen; if (snap) paintCenter(snap); }
document.addEventListener('click', (ev) => {
  const t = ev.target;
  if (viewOpen && !t.closest('#viewpop')) { viewOpen = false; repaintCenter(); }
  if (t.closest('#plotHead')) { togglePlot(); return; }
  if (t.dataset && t.dataset.std) { View.stdView(t.dataset.std); return; }
  if (t.dataset && t.dataset.keyreset) { View.resetKey(); return; }
  const a = t.closest('[data-a]');
  if (a && a.tagName !== 'INPUT') {
    closeMenu();
    if (a.dataset.off) toast(a.dataset.off); else act(Number(a.dataset.a));
    return;
  }
  const m = t.closest('[data-menu]');
  if (m) { openMenu(m, Number(m.dataset.menu)); return; }
  if (!t.closest('#menu')) closeMenu();
  if (t.closest('#edgeTab')) { const on = $('rightPane').classList.toggle('open'); $('edgeTab').setAttribute('aria-expanded', String(on)); return; }
  if (t.closest('#leftTab')) { const on = $('leftPane').classList.toggle('open'); $('leftTab').setAttribute('aria-expanded', String(on)); return; }
  const tab = t.closest('[data-rtab]');
  if (tab) { rtab = tab.dataset.rtab; tabs(); return; }
  const go = t.closest('[data-go]');
  if (go) step(go.dataset.go);
});
// Below 1100 px the results are a drawer behind an edge tab, below 700 px the inputs are too: a step opens the one it names.
function drawer(id, on) { $(id).classList.toggle('open', on); $(id === 'rightPane' ? 'edgeTab' : 'leftTab').setAttribute('aria-expanded', String(on)); }
function step(where) {
  document.querySelectorAll('.step').forEach((b) => b.classList.toggle('on', b.dataset.go === where));
  if (where === 'inputs') { drawer('leftPane', true); const i = document.querySelector('#inputs input'); if (i) i.focus(); }
  else if (where === 'results') { rtab = 'results'; tabs(); drawer('rightPane', true); }
  else if (where === 'cross') { rtab = 'cross'; tabs(); drawer('rightPane', true); }
  else if (where === 'send') {
    const e = (snap.actions || []).find((x) => x.label.toLowerCase().startsWith('send'));
    if (e) { if (e.enabled) act(e.action); else toast(e.reason || 'Not available now'); }
  }
}
// A tap outside an open drawer closes it.
document.addEventListener('pointerdown', (ev) => {
  if (!ev.target.closest('#rightPane,#edgeTab')) drawer('rightPane', false);
  if (!ev.target.closest('#leftPane,#leftTab')) drawer('leftPane', false);
});
$('bHelp').addEventListener('click', () => $('helpDlg').showModal());
document.addEventListener('click', (ev) => { const d = ev.target.closest && ev.target.closest('dialog'); if (d && ev.target.closest('[data-close]')) d.close(); });
$('bTheme').addEventListener('click', () => host({ op: 'theme', dark: !dark }));

window.__bushing = {
  recv(m) {
    if (m.t === 'pal') palette(m);
    else if (m.t === 'init') { selftest = !!m.selftest; if (selftest) runSelftest(); }
    else if (m.t === 'scene') View.scene(m);
    else if (m.t === 'sketch') { View.sketches(m); sendSize(); }
    else if (m.t === 'view') View.stdView(m.name);
    else if (m.t === 'snap') {
      snap = m;
      paint();
      watch.forEach((f) => f(snap));
    }
  },
};

// ---- self test (--selftest): drives the page the way a person would and reports what it saw -------------------
const until = (ok, ms) => new Promise((res) => {
  const t0 = Date.now();
  const iv = setInterval(() => { if (ok() || Date.now() - t0 > ms) { clearInterval(iv); res(ok()); } }, 40);
});
const find = (items, label) => (items || []).flatMap((c) => c.items || []).find((i) => i.label && i.label.toLowerCase().includes(label.toLowerCase()));
async function runSelftest() {
  const lines = [];
  let ok = true;
  const check = (name, pass, detail) => { lines.push(`host.selftest ${name}: ${pass ? 'ok' : 'FAILED'}${detail ? ' (' + detail + ')' : ''}`); if (!pass) ok = false; };
  const press = (key, target) => (target || document).dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  try {
    check('page has the program\'s first snapshot', await until(() => snap, 20000));
    check('palette applied', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim().startsWith('#'), getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
    check('title names the case', snap.title.startsWith('Bushing'), snap.title);
    const rows = document.querySelectorAll('#inputs input[data-f]').length;
    check('inputs are edit boxes', rows >= 5, rows + ' boxes');
    check('the verdict is the hero', !!document.querySelector('#hero .hero h2') && document.querySelector('#hero h2').textContent.length > 0, (document.querySelector('#hero h2') || {}).textContent);
    check('menus are listed', document.querySelectorAll('#menus button').length >= 3, document.querySelectorAll('#menus button').length + ' menus');
    // Typing into an input reaches the program, changes the verdict and shows back in the box.
    const edge = find(snap.inputs, 'Edge Distance');
    const box = [...document.querySelectorAll('#inputs input[data-f]')].find((b) => b.getAttribute('aria-label').includes('Edge Distance'));
    const before = edge.value;
    box.focus();
    box.value = '1.2';
    press('Enter', box);
    check('typed value reached the program', await until(() => find(snap.inputs, 'Edge Distance').value.startsWith('1.2'), 5000), before + ' -> ' + find(snap.inputs, 'Edge Distance').value);
    const boxNow = () => [...document.querySelectorAll('#inputs input[data-f]')].find((b) => b.getAttribute('aria-label').includes('Edge Distance'));
    check('the box shows the program\'s value', await until(() => document.activeElement !== boxNow() && find(snap.inputs, 'Edge Distance').value.startsWith(boxNow().value), 3000), boxNow().value);
    // Undo is an action of the header and brings the old value back.
    const undo = document.querySelector('#actions button[data-label="Undo"]');
    check('undo is available after an edit', !!undo && !undo.classList.contains('off'));
    if (undo) undo.click();
    check('undo restores the value', await until(() => find(snap.inputs, 'Edge Distance').value === before, 5000));
    // The bore picker opens as a modal, and Escape closes it.
    const pick = document.querySelector('#inputs button.pk');
    check('a picker button is on the page', !!pick);
    if (pick) {
      pick.click();
      check('picker opens', await until(() => snap.valueCard && !$('overlay').hidden && document.querySelector('#overlay .ch'), 5000));
      // The search box has the caret, and the list follows what is typed into it without the box losing it.
      const search = document.querySelector('#overlay input[data-card]');
      check('the picker\'s search box has the caret', !!search && document.activeElement === search);
      const listed = document.querySelectorAll('#overlay .ch').length;
      if (search) {
        search.value = 'zzzzqq';
        search.dispatchEvent(new Event('input', { bubbles: true }));
        check('typing in the search narrows the list', await until(() => document.querySelectorAll('#overlay .ch').length < listed, 5000), listed + ' -> ' + document.querySelectorAll('#overlay .ch').length);
        check('the search box keeps the caret while the list changes', document.activeElement === document.querySelector('#overlay input[data-card]') && document.querySelector('#overlay input[data-card]').value === 'zzzzqq');
      }
      press('Escape');
      check('Escape closes the picker', await until(() => !snap.valueCard && $('overlay').hidden, 5000));
    }
    // The tabs switch.
    document.querySelector('[data-rtab="cross"]').click();
    check('cross-checks tab shows', !$('tab-cross').hidden && $('tab-results').hidden);
    // The uncertainty fields are edit boxes whose text the program takes as keys.
    const cv = () => [...document.querySelectorAll('#tab-cross input[data-f]')].find((b) => /CV/.test(b.getAttribute('aria-label')));
    check('the CV fields are edit boxes', !!cv());
    if (cv()) {
      const was = cv().value, want = was === '17' ? '18' : '17';
      cv().focus();
      cv().value = want;
      press('Enter', cv());
      check('a typed CV reaches the program', await until(() => cv() && cv().value === want && document.activeElement !== cv(), 5000), was + ' -> ' + (cv() || {}).value);
    }
    check('the edge tab names the verdict', $('edgeChip').textContent === 'PASS' || $('edgeChip').textContent === 'REVIEW', $('edgeChip').textContent);
    document.querySelector('[data-rtab="results"]').click();
    // The Send dialog opens and cancels.
    const send = document.querySelector('#actions button[data-label^="Send"]');
    if (send) {
      send.click();
      check('Send dialog opens', await until(() => snap.dialog && !$('overlay').hidden, 5000));
      press('Escape');
      check('Send dialog closes', await until(() => !snap.dialog, 5000));
    }
    // The drawings: WebGL2 draws the 3D joint, and the sketches carry text that does not run into each other.
    check('WebGL2 is available', View.webgl());
    check('the program sent the 3D scene', await until(() => View.hasScene(), 10000));
    const cover = View.probe();
    check('the 3D picture is not blank', cover > 0.02, 'coverage ' + cover.toFixed(3));
    const overlaps = (id) => {
      const boxes = [...document.querySelectorAll(`#${id} svg text`)].map((t) => { const b = t.getBBox(); return { t: t.textContent, x0: b.x, y0: b.y, x1: b.x + b.width, y1: b.y + b.height }; });
      const clash = [];
      for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) {
        const a = boxes[i], b = boxes[j];
        if (a.x0 < b.x1 - 0.5 && b.x0 < a.x1 - 0.5 && a.y0 < b.y1 - 0.5 && b.y0 < a.y1 - 0.5) clash.push(a.t + ' / ' + b.t);
      }
      return { n: boxes.length, clash };
    };
    for (const id of ['skAxial', 'skCross']) {
      check(`${id} has its labels`, await until(() => overlaps(id).n > 0, 10000), overlaps(id).n + ' labels');
      const o = overlaps(id);
      check(`${id} labels do not overlap`, o.clash.length === 0, o.clash.slice(0, 3).join('; '));
    }
    const shown = () => $('views').dataset.show;
    for (const [name, want] of [['axial', 'sketch0'], ['cross', 'sketch1'], ['3d', 'model'], ['split', 'split']]) {
      const b = [...document.querySelectorAll('#float button[data-label]')].find((e) => e.dataset.label.toLowerCase().includes(name));
      check(`a ${name} view button is there`, !!b);
      if (b) {
        b.click();
        check(`${name} view shows`, await until(() => shown() === want, 5000), shown());
      }
    }
    const yaw = View.ui.yaw, canvas = $('gl3d'), at = canvas.getBoundingClientRect();
    const ptr = (type, dx) => canvas.dispatchEvent(new PointerEvent(type, { clientX: at.left + 40 + dx, clientY: at.top + 40, pointerId: 7, bubbles: true, button: 0, buttons: 1 }));
    ptr('pointerdown', 0); ptr('pointermove', 30); ptr('pointerup', 30);
    check('dragging the 3D picture orbits it', View.ui.yaw !== yaw, yaw.toFixed(3) + ' -> ' + View.ui.yaw.toFixed(3));
    if (!$('drawer').hidden) {
      $('plotHead').click();
      check('the through-wall drawer opens', await until(() => !$('under').hidden && $('under').children.length > 0, 3000));
      $('plotHead').click();
      check('the through-wall drawer closes', await until(() => $('under').hidden, 3000));
    }
    // Help is a dialog the page owns.
    $('bHelp').click();
    check('Help opens', $('helpDlg').open && $('helpDlg').querySelectorAll('kbd').length >= 5);
    $('helpDlg').querySelector('[data-close]').click();
    check('Help closes', !$('helpDlg').open);
    // Layout: nothing spills sideways and the header does not wrap over the steps.
    const wide = [...document.querySelectorAll('body *')].filter((e) => e.offsetParent !== null && e.getBoundingClientRect().right > innerWidth + 0.5).slice(0, 4).map((e) => `${e.tagName}.${e.className}#${e.id}:${Math.round(e.getBoundingClientRect().right)}`);
    check('no sideways scroll', document.documentElement.scrollWidth <= innerWidth + 1, document.documentElement.scrollWidth + ' of ' + innerWidth + (wide.length ? '; ' + wide.join(' ') : ''));
    const hb = document.querySelector('header').getBoundingClientRect(), sb = document.querySelector('.steps').getBoundingClientRect();
    check('header sits above the steps', hb.bottom <= sb.top + 1, Math.round(hb.bottom) + ' / ' + Math.round(sb.top));
    const clipped = [...document.querySelectorAll('#inputs .lab')].filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.textContent);
    check('no input label is cut off', clipped.length === 0, clipped.join(', '));
  } catch (e) {
    check('no script error', false, String(e));
  }
  host({ op: 'selftest', ok, lines });
}

View.init(sendSize);
new ResizeObserver(sendSize).observe($('views'));
// The drawers open under the header and the steps, however many lines those take at this width.
const dockTop = () => document.documentElement.style.setProperty('--dtop', Math.round(document.querySelector('.steps').getBoundingClientRect().bottom) + 'px');
new ResizeObserver(dockTop).observe(document.querySelector('header'));
dockTop();
if (!View.webgl()) { $('empty3d').classList.add('on'); $('empty3d').textContent = 'WebGL2 is not available here, so the 3D picture cannot be shown. The drawings and every number are unaffected.'; }
host({ op: 'ready' });
