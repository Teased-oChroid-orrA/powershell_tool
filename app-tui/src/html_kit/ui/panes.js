'use strict';
// html_kit panes: the shell of a three-pane workbench page (header with chips, actions and menus, the steps, the inputs
// on the left, views in the middle, results on the right, the status line, the value picker and the confirmation
// dialog), shared by the Bushing and Eccentric pages (ADR-030). Classic script: load after kit.js and view.js, before
// the page's own app.js. It holds no engineering: the program sends one snapshot of the whole case (`snap`: the inputs, the
// results, the menus, the picker and the dialog the native window would draw) and the palette (`pal`); the page sends
// back action numbers (`act`), typed field text (`field`), picker field text (`card`) and keys (`key`). Every snapshot
// carries a generation `g`, and a click names the generation it was drawn from, so it still means the right thing if a
// newer snapshot has arrived.
//
// The page (app.js) defines, as globals: `PAGE = { name, units }` (the title when the program sends none and the units
// text of the status line), `paintCenter(s)`, `paintResults(s)`, `pageClick(ev)` and `pageKey(ev)` (return true when
// they used the event), `pageStep(where)` (a step button other than "inputs"), and calls `panesMessage(m)` for the
// messages it does not own. `$`, `esc`, `host`, `put`, `until` and the self-test and palette helpers come from kit.js.
let snap = null, dark = true, selftest = false;
const opened = new Map(); // input card id -> open, as the person left it
const watch = [];
const genMap = new WeakMap();
function genOf(el) {
  for (let n = el; n; n = n.parentElement) {
    if (genMap.has(n)) return genMap.get(n);
  }
  return snap ? snap.g : 0;
}
let pointerDown = false, paintDeferred = false, pointerTimer = 0;
function releasePointer() {
  clearTimeout(pointerTimer);
  if (!pointerDown) return;
  setTimeout(() => {
    pointerDown = false;
    if (paintDeferred && snap) { paintDeferred = false; paint(); }
  }, 0);
}
document.addEventListener('pointerdown', (ev) => {
  if (ev.button !== 0 && ev.pointerType === 'mouse') return;
  if (ev.target && ev.target.tagName === 'SELECT') return;
  pointerDown = true;
  clearTimeout(pointerTimer);
  pointerTimer = setTimeout(() => { pointerDown = false; if (paintDeferred && snap) { paintDeferred = false; paint(); } }, 1500);
}, true);
document.addEventListener('pointerup', releasePointer, true);
document.addEventListener('pointercancel', releasePointer, true);
window.addEventListener('blur', releasePointer);

function toast(message) {
  const t = $('toast');
  $('toastText').textContent = message;
  t.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { t.hidden = true; }, 3200);
}
function act(i, el) { if (snap && i != null) host({ op: 'act', g: el ? genOf(el) : snap.g, i }); }

// ---- palette -------------------------------------------------------------------------------------------------
function palette(p) {
  dark = kit.palette(p);
  document.documentElement.style.setProperty('--shadow', p.dark ? '0 12px 32px #000a' : '0 10px 30px #0f172a24');
  View.setDark(p.dark);
  $('bTheme').textContent = dark ? 'Theme: Light' : 'Theme: Dark';
}

// ---- small renderers -----------------------------------------------------------------------------------------
const tn = (t) => ` tn-${esc(t || 'normal')}`;
// A button for an entry: a disabled one still takes the click and says why.
function btn(e, cls, label) {
  const off = e.enabled ? '' : ` aria-disabled="true" data-off="${esc(e.reason || 'Not available now')}"`;
  const pressed = e.checked == null ? '' : ` aria-pressed="${e.checked ? 'true' : 'false'}"`;
  const tip = e.shortcut ? ` title="${esc(e.shortcut)}"` : '';
  return `<button class="${cls || ''}${e.enabled ? '' : ' off'}" data-a="${e.action}" data-label="${esc(e.label)}"${off}${pressed}${tip}>${label == null ? esc(e.label) : label}</button>`;
}
const num = (x, d) => (typeof x === 'number' ? x.toFixed(d == null ? 2 : d) : '');
const PLOT = ['var(--accent)', 'var(--accent2)', 'var(--ok)', 'var(--err)', 'var(--dim)'];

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
  const key = p.series.map((se) => {
    const c = PLOT[se.color % 5];
    const sw = se.dashed ? `border-top:2px dashed ${c};background:transparent;height:0` : `background:${c}`;
    return `<span><i class="sw" style="${sw}"></i>${esc(se.label)}</span>`;
  }).join('');
  return `<div class="plotwrap">${s}<div class="plotkey sub">${key}<span>${esc(p.yLabel)}</span></div></div>`;
}

// A supported line to scale: the tube, the supports under it, the loads above it, and the margin curve below with zero
// marked (nothing is drawn of a margin with no value).
function run(it) {
  const W = 760, L = 44, R = 24, len = it.length > 0 ? it.length : 1;
  const X = (x) => (L + x / len * (W - L - R)).toFixed(1);
  let s = `<svg viewBox="0 0 ${W} 270" role="img" aria-label="The run, its supports and loads, and the margin along it">`;
  s += `<rect x="${L}" y="62" width="${W - L - R}" height="14" rx="4" fill="var(--select)" stroke="var(--line)"/>`;
  s += `<text x="${L}" y="112">0</text><text x="${W - R}" y="112" text-anchor="end">${num(len, 1)} in</text>`;
  for (const [x, label] of it.supports) s += `<path d="M${X(x)} 76l-8 16h16z" fill="var(--accent)"/><text x="${X(x)}" y="106" text-anchor="middle">${esc(label)}</text>`;
  it.loads.forEach(([x, label, size], i) => {
    const y = 16 + (i % 2) * 18;
    s += `<path d="M${X(x)} ${y + 4}V60m-4-7l4 8l4-8" fill="none" stroke="var(--err)" stroke-width="1.6"/><text x="${X(x)}" y="${y}" text-anchor="middle">${esc(label)} ${esc(size)}</text>`;
  });
  const pts = it.curve.filter((q) => q[0] != null && q[1] != null);
  if (pts.length) {
    const y0 = Math.min(0, ...pts.map((q) => q[1])), y1 = Math.max(0, ...pts.map((q) => q[1])) || 1;
    const Y = (v) => (134 + (y1 - v) / (y1 - y0 || 1) * 116).toFixed(1);
    s += `<line x1="${L}" y1="${Y(0)}" x2="${W - R}" y2="${Y(0)}" stroke="var(--line)" stroke-dasharray="4 4"/><text x="${L - 4}" y="${Y(0)}" text-anchor="end">0</text>`;
    s += `<text x="${L - 4}" y="142" text-anchor="end">${num(y1, 2)}</text>${y0 < 0 ? `<text x="${L - 4}" y="250" text-anchor="end">${num(y0, 2)}</text>` : ''}`;
    s += `<path class="curve" d="${pts.map((q, i) => (i ? 'L' : 'M') + X(q[0]) + ' ' + Y(q[1])).join('')}" fill="none" stroke="var(--ok)" stroke-width="2"/>`;
    if (it.worst && it.worst[1] != null) s += `<circle cx="${X(it.worst[0])}" cy="${Y(it.worst[1])}" r="4" fill="var(--warn)"/><text x="${X(it.worst[0])}" y="${(Number(Y(it.worst[1])) - 8).toFixed(1)}" text-anchor="middle">lowest ${num(it.worst[1], 2)}</text>`;
  }
  s += `<text x="${(W / 2).toFixed(0)}" y="266" text-anchor="middle">${esc(it.curveLabel)}</text></svg>`;
  return `<div class="linerun">${s}${it.note ? `<p class="sm tn-warn">${esc(it.note)}</p>` : ''}</div>`;
}

function cell(c, title) {
  if (c.k === 'edit') return `<span class="vbox${c.editing ? ' editing' : ''}"><input data-f="${c.action}" data-v0="${esc(c.text)}" value="${esc(c.text)}" inputmode="${c.kind === 'number' ? 'decimal' : 'text'}" autocomplete="off" spellcheck="false" aria-label="${esc(title || '')}"></span>`;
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
  const rows = it.rows.map((r) => `<tr class="${r.governing ? 'gov' : ''}">${r.cells.map((c, i) => `<td${cols[i] && cols[i].right ? ' class="r"' : ''}>${cell(c, cols[i] && cols[i].title)}</td>`).join('')}</tr>`).join('');
  return `<table class="mx"><thead>${head}</thead><tbody>${rows}</tbody></table>${it.add ? `<button class="lbtn" data-a="${it.add.action}">${esc(it.add.text)}</button>` : ''}${it.hint ? `<p class="sm">${esc(it.hint)}</p>` : ''}${it.footer ? `<p class="sm${tn(it.footerTone)}">${esc(it.footer)}</p>` : ''}`;
}
function compare(it) {
  if (!it.rows || !it.rows.length) return it.footer ? `<p class="sm">${esc(it.footer)}</p>` : '';
  const head = `<tr>${it.heads.map((h, i) => `<th${i ? ' class="r"' : ''}>${esc(h)}</th>`).join('')}</tr>`;
  const rows = it.rows.map((r) => `<tr class="${r.governing ? 'gov' : ''}${r.dim ? ' dimrow' : ''}"><td>${esc(r.title)}${r.chip ? ` <span class="chipc${tn(r.chip.tone)}">${esc(r.chip.text)}</span>` : ''}${r.detail ? `<span class="role">${esc(r.detail)}</span>` : ''}</td>${r.values.map((v) => `<td class="r">${esc(v)}</td>`).join('')}</tr>`).join('');
  return `<table class="mx"><thead>${head}</thead><tbody>${rows}</tbody></table>${it.footer ? `<p class="sm">${esc(it.footer)}</p>` : ''}`;
}
// A search that has bracketed its answer: what is verified (0 to `lower`) and what is still open (`lower` to `upper`).
function bracket(it) {
  const hi = it.upper > 0 ? it.upper : 1, lo = Math.max(0, Math.min(it.lower, hi));
  return `<div class="bracket" role="img" aria-label="verified to ${num(lo, 4)}, unresolved up to ${num(hi, 4)}"><span class="held" style="width:${(lo / hi * 100).toFixed(1)}%"></span><span class="open"></span></div>`;
}
function bars(it) {
  const span = it.hi - it.lo || 1, z = (0 - it.lo) / span * 100;
  const ax = `<div class="bars-axis"><span></span><span class="ax"><span>${num(it.lo, 2)}</span><span>0</span><span>${num(it.hi, 2)}</span></span><span></span></div>`;
  return `<div class="bars">${ax}${it.rows.map((r) => {
    const has = typeof r.value === 'number' && Number.isFinite(r.value);
    const v = has ? Math.max(it.lo, Math.min(it.hi, r.value)) : 0, p = (v - it.lo) / span * 100;
    const left = has ? Math.min(z, p) : 0, width = has ? Math.abs(p - z) : 0;
    const fill = r.tone === 'err' ? 'var(--err)' : r.tone === 'warn' ? 'var(--warn)' : r.tone === 'dim' ? 'var(--accent2)' : 'var(--ok)';
    const bad = r.tone === 'err' || r.tone === 'warn' || (has && r.value < 0);
    return `<div class="bar${bad ? ' f' : ''}"><span class="lb"${r.action != null ? ` role="button" tabindex="0" data-a="${r.action}"` : ''}>${esc(r.label)}${r.tag ? `<span class="gv">${esc(r.tag)}</span>` : ''}</span><span class="tr"><i style="left:${left.toFixed(1)}%;width:${width.toFixed(1)}%;background:${fill}"></i><span class="zero" style="left:${z.toFixed(1)}%"></span></span><span class="vv">${esc(r.text)}</span></div>`;
  }).join('')}</div>`;
}

// One field of an input card: how it is drawn depends on what a click or an edit of it does (`kind`). A label that
// starts with "! " is one a failing check points at. A number's unit ("0.5000 in") is shown beside the box, not in it.
function inputRow(it) {
  const flagged = it.label.startsWith('! ');
  const label = flagged ? it.label.slice(2) : it.label;
  const isBad = flagged || it.tone === 'warn' || it.tone === 'err';
  const cls = `irow${isBad ? ' flag' : ''}${it.focused ? ' editing' : ''}`;
  // The row's longer explanation (the program's own hint for it) is its tooltip; without one the name is.
  const hint = snap && snap.hints && snap.hints[label];
  const tip = hint ? `${label}: ${hint}` : label;
  if (it.action == null || it.kind === 'static') return `<div class="${cls}"><span class="lab" title="${esc(tip)}">${esc(label)}</span><span class="val${tn(it.tone)}">${esc(it.value)}</span></div>`;
  const id = `inp-${it.action}`;
  const lab = `<label class="lab" for="${id}" title="${esc(tip)}">${esc(label)}</label>`;
  if (it.kind === 'number' || it.kind === 'text') {
    const m = it.kind === 'number' ? /^([+-]?[\d.,]+)\s+(\S+)$/.exec(it.value) : null;
    const value = m ? m[1] : it.value, unit = m ? m[2] : '';
    const box = `<span class="vbox${unit ? ' hasu' : ''}"><input id="${id}" data-f="${it.action}" data-v0="${esc(value)}" value="${esc(value)}" inputmode="${it.kind === 'number' ? 'decimal' : 'text'}" autocomplete="off" spellcheck="false" aria-label="${esc(label)}"${isBad ? ' aria-invalid="true"' : ''}>${unit ? `<span class="u">${esc(unit)}</span>` : ''}</span>`;
    if (it.pick) return `<div class="${cls}">${lab}<span class="vboxwrap">${box}<button class="pk" data-a="${it.action}" title="Choose from a list" aria-label="Choose ${esc(label)} from a list">▾</button></span></div>`;
    return `<div class="${cls}">${lab}${box}</div>`;
  }
  if (it.kind === 'advanced') return `<button class="advtoggle" data-a="${it.action}"><span>${esc(it.label)}</span><span class="sub">${esc(it.value)}</span></button>`;
  return `<div class="${cls}">${lab}<button id="${id}" class="cyc${it.kind === 'pick' ? ' pickbtn' : ''}" data-a="${it.action}" title="${it.kind === 'pick' ? 'Choose' : 'Next choice'}"><span class="t">${esc(it.value)}</span><span class="u">${it.kind === 'pick' ? '▾' : '⟳'}</span></button></div>`;
}

// What a card holds, as the program built it. `inputs`: fields are edit boxes.
function dock(items, inputs) {
  return items.map((it) => {
    switch (it.k) {
      case 'heading': return `<div class="subhead">${esc(it.text)}</div>`;
      case 'gap': return '<div class="gap"></div>';
      case 'line':
        if (it.action == null) return `<div class="ln${tn(it.tone)}">${esc(it.text)}</div>`;
        if (it.text.startsWith('>')) return `<div class="opt sel rl${tn(it.tone)}" role="button" tabindex="0" data-a="${it.action}"><span class="s">${esc(it.text.replace(/^>\s*/, ''))}</span></div>`;
        if (it.text.startsWith(' ')) return `<button class="opt lbtn" data-a="${it.action}" style="width:100%;text-align:left"><span class="s">${esc(it.text.trim())}</span></button>`;
        return `<button class="lbtn${it.tone === 'title' && it.text.startsWith('Apply') ? ' primary' : ''}" data-a="${it.action}">${esc(it.text)}</button>`;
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
      case 'bracket': return bracket(it);
      case 'plot': return plot(it);
      case 'table': return table(it);
      case 'run': return run(it);
      case 'compare': return compare(it);
      default: return '';
    }
  }).join('');
}
function card(c, inputs) {
  const running = c.tag === 'running';
  const tagCls = running ? ' run' : c.tagTone === 'err' ? ' err' : c.tagTone === 'warn' ? ' warn' : c.tagTone === 'on' ? ' ok' : '';
  const tag = c.tag ? `<span class="tag2${tagCls}">${esc(c.tag)}</span>` : '';
  const prog = running ? '<div class="progress" aria-label="Running"><i></i></div>' : '';
  if (inputs) {
    const on = opened.has(c.id) ? opened.get(c.id) : !c.folded;
    return `<details class="card sec" data-id="${esc(c.id)}"${on ? ' open' : ''}><summary>${esc(c.title)}${tag}</summary><div class="rows">${dock(c.items, true)}${prog}</div></details>`;
  }
  return `<section class="card" data-id="${esc(c.id)}"><h3>${esc(c.title)}${tag}</h3>${dock(c.items, false)}${prog}</section>`;
}

// An input being typed into is never rebuilt under the caret; its pane is painted again once it loses focus.
const typing = (el) => el.contains(document.activeElement) && document.activeElement.tagName === 'INPUT' && !document.activeElement.readOnly;
let repaintLater = false;

function paintHeader(s) {
  document.title = s.title || PAGE.name;
  const rawTitle = s.title || PAGE.name;
  const isDirty = rawTitle.endsWith(' *');
  put($('title'), esc(isDirty ? rawTitle.slice(0, -2) : rawTitle) + (isDirty ? ' <span class="dirty" title="Unsaved changes">Unsaved</span>' : ''));
  put($('chips'), (s.chips || []).map((c) => `<span class="chip2${tn(c.tone)}">${esc(c.text)}</span>`).join(''));
  const acts = s.actions || [];
  put($('actions'), acts.map((e) => btn(e, e.primary ? 'primary' : '')).join(''));
  unitsSeg.querySelectorAll('button').forEach((b) => b.setAttribute('aria-pressed', String((b.dataset.si === '1') === !!s.si)));
  put($('menus'), (s.menus || []).map((m, i) => `<button data-menu="${i}" aria-haspopup="menu" aria-expanded="false">${esc(m.title)} ▾</button>`).join(''));
}
function paintInputs(s) {
  const el = $('inputs');
  if (typing(el)) { repaintLater = true; return; }
  const html = (s.inputs || []).map((c) => card(c, true)).join('') + (s.inputsNote ? `<p class="hintline">${esc(s.inputsNote)}</p>` : '');
  put(el, html);
}
let viewOpen = false;
function positionViewPop() {
  const pop = $('viewpop');
  if (!pop || !pop.open) return;
  const body = pop.querySelector('.popbody'), sum = pop.querySelector('summary');
  if (!body || !sum) return;
  const r = sum.getBoundingClientRect();
  const bw = body.offsetWidth || 268, bh = body.offsetHeight || 240;
  let left = r.right - bw;
  if (left < 8) left = r.left;
  left = Math.max(8, Math.min(left, innerWidth - bw - 8));
  let top = r.bottom + 8;
  if (top + bh > innerHeight - 8) top = Math.max(8, r.top - bh - 8);
  body.style.left = Math.round(left) + 'px';
  body.style.top = Math.round(top) + 'px';
}
window.addEventListener('resize', positionViewPop);
function repaintCenter() { lastHtml.delete($('float')); if (snap) { paintCenter(snap); if (viewOpen) positionViewPop(); } }
function paintStatus(s) {
  const fix = s.fix ? `<button class="primary" data-a="${s.fix.action}">${esc(s.fix.label)}</button>` : '';
  put($('status'), `<span id="statusText">${esc(s.status || 'Ready')}</span>${fix}<span class="sp"></span><span class="sub">${esc(s.units || PAGE.units)}</span>`);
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
let overlayTitle = '', lastFocused = null;
function paintOverlay(s) {
  const ov = $('overlay');
  const wasOpen = !ov.hidden;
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
    const opts = `<div role="radiogroup" aria-label="Model type">${d.options.map((o) => `<div class="optrow${o.on ? ' on' : ''}${o.enabled ? '' : ' off'}"${o.action != null && o.enabled ? ` role="radio" aria-checked="${o.on ? 'true' : 'false'}" tabindex="0" data-a="${o.action}"` : ''}><i></i><span><b>${esc(o.label)}</b><br><span class="sm">${esc(o.detail)}</span></span></div>`).join('')}</div>`;
    html = `<div class="dlg" role="dialog" aria-modal="true" aria-label="${esc(d.title)}"><div class="dh"><strong>${esc(d.title)}</strong></div><div class="db">${d.intro ? `<p class="sub">${esc(d.intro)}</p>` : ''}<div class="kv">${d.rows.map((r) => `<b>${esc(r.label)}</b><span>${esc(r.text)}</span>`).join('')}</div>${opts}${d.note ? `<p class="sm">${esc(d.note)}</p>` : ''}</div><div class="df">${btn(d.cancel)}${btn(d.confirm, 'primary')}</div></div>`;
  }
  if (typing(ov) && html && patchOverlay(ov, html)) return;
  if (!wasOpen && html) lastFocused = document.activeElement;
  ov.hidden = !html;
  put(ov, html);
  if (wasOpen && !html && lastFocused && lastFocused.isConnected) {
    lastFocused.focus();
    lastFocused = null;
  }
  // Focus search input in pickers, or the first interactive control in confirmation dialogs.
  const title = c ? c.title : (d ? d.title : '');
  if (title && title !== overlayTitle) {
    const first = ov.querySelector('input[data-card]') || ov.querySelector('button:not([disabled]), [tabindex="0"], select, input');
    if (first) {
      first.focus();
      if (first.setSelectionRange && first.value) first.setSelectionRange(first.value.length, first.value.length);
    }
  }
  overlayTitle = title;
}

function paint() {
  if (pointerDown) { paintDeferred = true; return; }
  const s = snap;
  paintHeader(s);
  paintInputs(s);
  paintCenter(s);
  if (viewOpen) positionViewPop();
  paintResults(s);
  paintStatus(s);
  paintOverlay(s);
  for (const id of ['actions', 'menus', 'inputs', 'float', 'under', 'hero', 'tab-results', 'tab-fixes', 'tab-cross', 'results', 'linePage', 'status', 'overlay']) {
    const el = $(id);
    if (el) genMap.set(el, s.g);
  }
}

// ---- menus ---------------------------------------------------------------------------------------------------
let openMenuIndex = -1;
function closeMenu() {
  $('menu').hidden = true;
  openMenuIndex = -1;
  document.querySelectorAll('[data-menu]').forEach((b) => b.setAttribute('aria-expanded', 'false'));
}
function openMenu(btnEl, index) {
  if (openMenuIndex === index && !$('menu').hidden) { closeMenu(); return; }
  const m = snap.menus[index], menu = $('menu');
  menu.innerHTML = m.items.map((i) => {
    if (i.separator) return '<hr>';
    if (i.heading) return `<h6>${esc(i.heading)}</h6>`;
    const off = i.enabled ? '' : ` aria-disabled="true" data-off="${esc(i.reason || 'Not available now')}"`;
    return `<button role="menuitem" class="${i.enabled ? '' : 'off'}" data-a="${i.action}"${off}><span>${i.checked ? '✓ ' : ''}${esc(i.label)}</span>${i.shortcut ? `<kbd>${esc(i.shortcut)}</kbd>` : ''}</button>`;
  }).join('');
  openMenuIndex = index;
  genMap.set(menu, snap.g);
  document.querySelectorAll('[data-menu]').forEach((b) => b.setAttribute('aria-expanded', String(Number(b.dataset.menu) === index)));
  const r = btnEl.getBoundingClientRect();
  menu.hidden = false;
  menu.style.top = r.bottom + 6 + 'px';
  menu.style.left = Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8)) + 'px';
  const first = menu.querySelector('[role="menuitem"]');
  if (first) first.focus();
}

// ---- input -------------------------------------------------------------------------------------------------
// A typed value goes to the program once it is committed (Enter or leaving the box); an unchanged one goes nowhere.
const commitTimers = new Map();
function commit(el) {
  if (el.dataset.f == null || el.value === el.dataset.v0) return;
  const key = el.dataset.f;
  host({ op: 'field', g: genOf(el), i: Number(key), text: el.value });
  el.dataset.v0 = el.value;
  // If the program does not change the snapshot (a bad value), the box would keep what was typed: paint it again.
  const pane = el.closest('#inputs, #linePage, #tab-results, #tab-cross');
  clearTimeout(commitTimers.get(key));
  commitTimers.set(key, setTimeout(() => { commitTimers.delete(key); if (pane) lastHtml.delete(pane); if (pointerDown) { paintDeferred = true; return; } if (snap) paint(); }, 600));
}
document.addEventListener('change', (ev) => {
  const el = ev.target;
  if (el.dataset && el.dataset.f != null) commit(el);
  else if (el.dataset && el.dataset.sel != null) act(Number(el.value), el);
  else if (el.dataset && el.dataset.pic != null) { View.set(el.dataset.pic, el.type === 'checkbox' ? el.checked : el.value); repaintCenter(); }
  else if (el.type === 'checkbox' && el.dataset.a != null) act(Number(el.dataset.a), el);
});
document.addEventListener('input', (ev) => {
  const el = ev.target;
  if (el.dataset && el.dataset.f != null) {
    el.classList.remove('bad');
    el.removeAttribute('aria-invalid');
    const row = el.closest('.irow');
    const err = row && row.querySelector('.ferr');
    if (err) err.remove();
  }
  if (el.dataset && el.dataset.card != null) host({ op: 'card', index: Number(el.dataset.card), text: el.value });
  else if (el.dataset && el.dataset.key != null) View.key(Number(el.dataset.key), el.value);
});
document.addEventListener('focusout', () => {
  setTimeout(() => {
    if (pointerDown) { if (repaintLater) { repaintLater = false; paintDeferred = true; } return; }
    if (repaintLater && snap) { repaintLater = false; paint(); }
  }, 0);
});
document.addEventListener('toggle', (ev) => {
  const d = ev.target;
  if (d.tagName === 'DETAILS' && d.dataset.id) opened.set(d.dataset.id, d.open);
  if (d.id === 'viewpop') { viewOpen = d.open; if (d.open) positionViewPop(); }
}, true);
document.addEventListener('keydown', (ev) => {
  const el = ev.target, inField = el && (el.tagName === 'INPUT' || el.tagName === 'SELECT' || el.tagName === 'TEXTAREA');
  const ctrl = ev.ctrlKey || ev.metaKey;
  const modal = !$('overlay').hidden;
  if (inField && el.dataset && el.dataset.f != null && !ctrl) {
    if (ev.key === 'Enter') { ev.preventDefault(); commit(el); el.blur(); return; }
    if (ev.key === 'Escape') { ev.preventDefault(); el.value = el.dataset.v0; el.blur(); return; }
  }
  if (ev.key === 'Escape' && !$('menu').hidden) { const b = document.querySelector(`[data-menu="${openMenuIndex}"]`); closeMenu(); if (b) b.focus(); return; }
  if (!$('menu').hidden && (ev.key === 'ArrowDown' || ev.key === 'ArrowUp')) {
    const items = [...$('menu').querySelectorAll('[role="menuitem"]')];
    if (items.length) {
      ev.preventDefault();
      const idx = items.indexOf(document.activeElement);
      items[(idx + (ev.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus();
      return;
    }
  }
  if (!inField && !ctrl && !ev.altKey && ev.key.toLowerCase() === 'm' && !modal) { ev.preventDefault(); View.set('mesh', !View.ui.mesh); repaintCenter(); return; }
  if (modal && ev.key === 'Tab') {
    const focusables = [...$('overlay').querySelectorAll('button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])')].filter((n) => n.offsetParent !== null);
    if (focusables.length) {
      const first = focusables[0], last = focusables[focusables.length - 1];
      if (ev.shiftKey && (document.activeElement === first || !$('overlay').contains(document.activeElement))) { ev.preventDefault(); last.focus(); return; }
      if (!ev.shiftKey && (document.activeElement === last || !$('overlay').contains(document.activeElement))) { ev.preventDefault(); first.focus(); return; }
    }
  }
  if (pageKey(ev)) return;
  if (el && el.getAttribute && (el.getAttribute('role') === 'button' || el.getAttribute('role') === 'radio') && (ev.key === 'Enter' || ev.key === ' ') && el.dataset.a != null) { ev.preventDefault(); act(Number(el.dataset.a), el); return; }
  const k = ev.key.toLowerCase();
  const inNativeBtn = el && el.closest && !!el.closest('button, a, summary');
  const chord = ctrl && (k === 's' || k === 'z' || k === 'y' || ev.key === 'Enter');
  const forward = (ev.key === 'Escape' && (modal || !inField)) || (chord && !(inField && (k === 'z' || k === 'y'))) || (modal && ev.key === 'Enter' && !inField && !inNativeBtn);
  if (forward) {
    ev.preventDefault();
    host({ op: 'key', key: ev.key.length === 1 ? k : ev.key, ctrl, shift: ev.shiftKey });
  }
});
document.addEventListener('click', (ev) => {
  const t = ev.target;
  if (t === $('overlay') && !$('overlay').hidden) {
    host({ op: 'key', key: 'Escape', ctrl: false, shift: false });
    return;
  }
  if (viewOpen && !t.closest('#viewpop')) { viewOpen = false; repaintCenter(); }
  if (pageClick(ev)) return;
  const a = t.closest('[data-a]');
  if (a && a.tagName !== 'INPUT') {
    closeMenu();
    if (a.dataset.off) toast(a.dataset.off); else act(Number(a.dataset.a), a);
    return;
  }
  const m = t.closest('[data-menu]');
  if (m) { openMenu(m, Number(m.dataset.menu)); return; }
  if (!t.closest('#menu')) closeMenu();
  if (t.closest('#edgeTab')) { const on = $('rightPane').classList.toggle('open'); $('edgeTab').setAttribute('aria-expanded', String(on)); return; }
  if (t.closest('#leftTab')) { const on = $('leftPane').classList.toggle('open'); $('leftTab').setAttribute('aria-expanded', String(on)); return; }
  const go = t.closest('[data-go]');
  if (go) step(go.dataset.go);
});
// Below 1100 px the results are a drawer behind an edge tab, below 700 px the inputs are too: a step opens the one it names.
function drawer(id, on) { $(id).classList.toggle('open', on); $(id === 'rightPane' ? 'edgeTab' : 'leftTab').setAttribute('aria-expanded', String(on)); }
function step(where) {
  document.querySelectorAll('.step').forEach((b) => b.classList.toggle('on', b.dataset.go === where));
  if (where === 'inputs') { drawer('leftPane', true); const i = document.querySelector('#inputs input'); if (i) i.focus(); }
  else pageStep(where);
}
// A tap outside an open drawer closes it.
document.addEventListener('pointerdown', (ev) => {
  if (!ev.target.closest('#rightPane,#edgeTab,#steps')) drawer('rightPane', false);
  if (!ev.target.closest('#leftPane,#leftTab,#steps')) drawer('leftPane', false);
});
$('bHelp').addEventListener('click', () => $('helpDlg').showModal());
kit.closeDialogs();
$('bTheme').addEventListener('click', () => host({ op: 'theme', dark: !dark }));
// US customary or SI: segmented control showing current unit system; the case file stays US.
const unitsSeg = document.createElement('span');
unitsSeg.id = 'bUnits';
unitsSeg.className = 'seg';
unitsSeg.setAttribute('role', 'group');
unitsSeg.setAttribute('aria-label', 'Display units');
unitsSeg.title = 'Show and type values in US customary or SI units. The case file and reports stay US customary.';
unitsSeg.innerHTML = '<button data-si="0" aria-pressed="true">US</button><button data-si="1" aria-pressed="false">SI</button>';
$('bTheme').before(unitsSeg);
unitsSeg.addEventListener('click', (ev) => {
  const b = ev.target.closest('button[data-si]');
  if (b) host({ op: 'units', si: b.dataset.si === '1' });
});

// The messages every page takes the same way; returns true when it used `m`.
function panesMessage(m) {
  if (m.t === 'pal') palette(m);
  else if (m.t === 'scene') View.scene(m);
  else if (m.t === 'view') View.stdView(m.name);
  else if (m.t === 'fieldError') {
    const inp = document.querySelector(`input[data-f="${m.action}"]`);
    if (inp) {
      inp.classList.add('bad');
      inp.setAttribute('aria-invalid', 'true');
      const row = inp.closest('.irow');
      if (row) {
        let err = row.querySelector('.ferr');
        if (!err) { err = document.createElement('div'); err.className = 'ferr'; err.setAttribute('role', 'alert'); row.appendChild(err); }
        err.textContent = m.message || 'Invalid value';
      }
    }
  } else if (m.t === 'snap') {
    const prevStatus = snap && snap.status;
    snap = m;
    paint();
    if (m.status && m.status !== prevStatus && (m.status.startsWith('Report written to ') || m.status.startsWith('Exported report to ') || m.status.startsWith('Save conflict'))) toast(m.status);
    watch.forEach((f) => f(snap));
  } else return false;
  return true;
}

// The drawers open under the header and the steps, however many lines those take at this width.
const dockTop = () => document.documentElement.style.setProperty('--dtop', Math.round(document.querySelector('.steps').getBoundingClientRect().bottom) + 'px');
new ResizeObserver(dockTop).observe(document.querySelector('header'));
dockTop();
