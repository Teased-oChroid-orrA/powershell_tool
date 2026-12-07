'use strict';
/* Taper Surface Workbench front end. All geometry and solving is done by the Rust program behind
   window.ipc; this file only edits the project and draws what comes back. */

const $ = id => document.getElementById(id);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const COL = ['#ff9f43', '#4fd6c4', '#e784d8'];
const AXES = ['X', 'Y', 'Z'];
const RULES = { ruled: 'ruled / blended', split13: 'split 1–3', split24: 'split 2–4' };
const STAT = { ok: ['ok', 'ON SURFACE'], extrapolated: ['warn', 'EXTRAPOLATED'], disagree: ['err', 'OFFSETS DISAGREE'], none: ['err', 'NO POINT'], blocked: ['err', 'MODEL ERRORS'], pending: ['warn', 'SOLVING'] };
const clone = v => JSON.parse(JSON.stringify(v));

/* ---------- bridge to the program ---------- */
let nextId = 1;
const waiting = new Map();
window.__taper = { reply(id, data) { const done = waiting.get(id); if (done) { waiting.delete(id); done(data); } } };
function call(request) {
  return new Promise((resolve, reject) => {
    const id = nextId++;
    waiting.set(id, r => (r.ok === false ? reject(new Error(r.error)) : resolve(r)));
    window.ipc.postMessage(JSON.stringify({ id, request }));
  });
}
const report = error => toast(String(error && error.message || error));

/* ---------- state ---------- */
let M = null;
const ui = { view: 'plan', tab: 'nodes', colorBy: 'z', contours: true, arrows: false, mesh: true, lines: 'sel', exag: 4, sel: null, draft: null, editing: null, pick: null, section: null, secPick: null, table: false, az: -0.7, el: 0.78, zoom: 1, pan: [0, 0], hover: null, busy: false };
let issues = [], surf = null, failed = null, loadedKey = null;
const results = new Map();      /* point id -> {key, result} */
let draftRes = null;            /* {key, result} */
const sourceInfo = new Map();   /* key -> {lines, sides, notes} | {error} | null while asked */
let sectionData = null;         /* {key, data} */
let undoStack = [], redoStack = [], run = 0, filePath = null, savedText = null;

const geoKey = () => JSON.stringify([M.nodes, M.patches, M.edges, M.curves, M.settings, M.unit]);
const pointKey = p => geoKey() + JSON.stringify([p.method, p.offsets, p.near, p.x, p.y, p.z_near, p.offset, p.pitch, p.count, p.start_margin, p.end_margin, p.reverse]);
const res = p => { const r = results.get(p.id); return r && r.key === pointKey(p) ? r.result : { status: 'pending', messages: [] }; };
const draftResult = () => (ui.draft && draftRes && draftRes.key === pointKey(ui.draft) ? draftRes.result : null);

/* ---------- numbers ---------- */
const dec = () => (M.unit === 'mm' ? 3 : 4);
const fmt = (v, d = dec()) => (Number.isFinite(v) ? v.toFixed(d) : '—');
const short = v => (Number.isFinite(v) ? String(+v.toFixed(dec() + 1)) : '');
/* Animated numbers. The panels are rebuilt through innerHTML, which would destroy a <number-flow> each time, so a flow is
   written as a placeholder and swapped for a persistent element (kept by key) after the rebuild. The text is the plain
   toFixed text, so the page reads the same before the library loads or if it is missing. The value handed to the element
   is the already-rounded number, so Intl prints exactly the digits fmt() would: dec() stays the one precision policy. */
const flowEls = new Map();
let flowsReady = false;
const flow = (key, v, d = dec()) => (Number.isFinite(v) ? `<span data-nf="${esc(key)}" data-d="${d}" data-v="${v.toFixed(d)}">${v.toFixed(d)}</span>` : '—');
function mountFlows(root) {
  if (!flowsReady) return;
  const scope = root.id + ':', seen = new Set();
  for (const ph of root.querySelectorAll('[data-nf]')) {
    const key = scope + ph.dataset.nf, d = +ph.dataset.d;
    let el = flowEls.get(key);
    if (!el) { el = document.createElement('number-flow'); el.locales = 'en-US'; flowEls.set(key, el); }
    if (el.format?.minimumFractionDigits !== d) el.format = { minimumFractionDigits: d, maximumFractionDigits: d, useGrouping: false };
    ph.replaceWith(el);
    el.update(+ph.dataset.v);
    seen.add(key);
  }
  for (const key of [...flowEls.keys()]) if (key.startsWith(scope) && !seen.has(key)) flowEls.delete(key);
}
document.addEventListener('numberflow-ready', () => { flowsReady = true; if (M) render(); });
const numberOr = el => { const v = el.value.trim() === '' ? NaN : Number(el.value); return Number.isFinite(v) ? v : NaN; };
const taperText = deg => { const r = Math.tan(deg * Math.PI / 180); return r < 1e-6 ? 'flat' : r > 100 ? 'upright' : '1 : ' + (1 / r).toFixed(1); };
const nodeById = id => M.nodes.find(n => n.id === id);
const nodePos = n => (n && [n.x, n.y, n.z].every(Number.isFinite) ? [n.x, n.y, n.z] : null);

/* ---------- point definitions ---------- */
const offsetsOf = p => (p.method === 'offsets' ? p.offsets : p.method === 'row' ? [p.offset] : []);
function modelSize() {
  const pts = M.nodes.map(nodePos).filter(Boolean);
  if (!pts.length) return 10;
  return Math.hypot(...[0, 1, 2].map(k => Math.max(...pts.map(p => p[k])) - Math.min(...pts.map(p => p[k])))) || 10;
}
function nice(v) { const p = 10 ** Math.floor(Math.log10(v)); return +([1, 2, 2.5, 5, 10].map(m => m * p).find(s => s >= v)).toPrecision(6); }
function middle(axis) { const v = M.nodes.map(nodePos).filter(Boolean).map(p => p[axis]); return v.length ? +((Math.min(...v) + Math.max(...v)) / 2).toFixed(dec()) : 0; }
function firstEdge() { const p = M.patches[0]; return p && p.nodes.length > 1 ? [p.nodes[0], p.nodes[1]] : M.nodes.slice(0, 2).map(n => n.id); }
const newOffset = source => ({ source, distance: nice(modelSize() * 0.05), side: 1, extend: true });
function nextPointId() { let n = 1; while (M.points.some(p => p.id === 'PT' + n)) n++; return 'PT' + n; }
function methodDefaults(method) {
  if (method === 'offsets') return { method, offsets: [newOffset({ type: 'path', nodes: firstEdge() }), newOffset({ type: 'cut', axis: 0, value: middle(0) })], near: null };
  if (method === 'xy') return { method, x: middle(0), y: middle(1), z_near: null };
  return { method, offset: newOffset({ type: 'path', nodes: firstEdge() }), pitch: nice(modelSize() * 0.04), count: 5, start_margin: 0, end_margin: 0, reverse: false, near: null };
}
const newDraft = (method = 'offsets') => ({ id: nextPointId(), name: '', show: true, ...methodDefaults(method) });
function withMethod(p, method) { return { id: p.id, name: p.name, show: p.show, ...methodDefaults(method) }; }

const sourceKey = o => geoKey() + JSON.stringify([o.source, o.extend]);
function info(offset) {
  const key = sourceKey(offset);
  if (!sourceInfo.has(key)) {
    if (sourceInfo.size > 300) sourceInfo.clear();
    sourceInfo.set(key, null);
    if (surf) call({ op: 'source', project: M, offset: { ...offset, distance: Number.isFinite(offset.distance) ? offset.distance : 0 } })
      .then(r => { sourceInfo.set(key, r); render(); })
      .catch(e => { sourceInfo.set(key, { error: e.message }); render(); });
  }
  return sourceInfo.get(key);
}
function sideLabels(o) { const i = info(o); return i && i.sides ? i.sides : [[1, 'left'], [-1, 'right']]; }
function sourceText(s) {
  if (s.type === 'path') return 'line ' + s.nodes.join('–');
  if (s.type === 'curve') { const c = M.curves.find(q => q.id === s.id); return c ? c.name : s.id; }
  if (s.type === 'node') return 'node ' + s.id;
  return 'cut ' + AXES[s.axis] + ' = ' + short(s.value);
}
function offsetText(o) {
  const d = short(o.distance) + ' ' + M.unit;
  if (o.source.type === 'node') return d + ' from ' + sourceText(o.source);
  if (o.distance === 0) return 'on ' + sourceText(o.source);
  const side = (sideLabels(o).find(s => s[0] === o.side) || [0, ''])[1];
  return d + ' from ' + sourceText(o.source) + ', ' + side;
}
function describe(p) {
  if (p.method === 'xy') return 'At X ' + short(p.x) + ', Y ' + short(p.y);
  if (p.method === 'row') return (p.pitch != null ? 'Row every ' + short(p.pitch) + ' ' + M.unit : 'Row of ' + p.count) + ' on <span style="color:' + COL[0] + '">●</span> ' + esc(offsetText(p.offset));
  return p.offsets.map((o, i) => `<span style="color:${COL[i]}">●</span> ${esc(offsetText(o))}`).join('<br>');
}
/* Why a definition cannot be sent for solving yet. */
function incomplete(p) {
  if (p.method === 'xy') return Number.isFinite(p.x) && Number.isFinite(p.y) ? null : 'Type X and Y.';
  for (const [i, o] of offsetsOf(p).entries()) {
    const s = o.source, who = p.method === 'row' ? 'The offset' : 'Offset ' + (i + 1);
    if (!Number.isFinite(o.distance) || o.distance < 0) return who + ' needs a distance of zero or more.';
    if (s.type === 'path' && s.nodes.length < 2) return who + ': pick an edge, or two nodes.';
    if (s.type === 'cut' && !Number.isFinite(s.value)) return who + ': give the cut value.';
    if ((s.type === 'curve' || s.type === 'node') && !s.id) return who + ': choose what to measure from.';
  }
  if (p.method === 'row') {
    if (p.pitch != null && !(p.pitch > 0)) return 'The spacing must be more than zero.';
    if (p.pitch == null && !(p.count >= 1)) return 'Give the number of points.';
    if (!(p.start_margin >= 0) || !(p.end_margin >= 0)) return 'Margins must be zero or more.';
  }
  return null;
}

/* ---------- solving ---------- */
function busy(text) { ui.busy = !!text; $('busy').hidden = !text; if (text) $('busyText').textContent = text; }
let queue = null;
function recompute() { clearTimeout(queue); const me = ++run; queue = setTimeout(() => solveAll(me).catch(e => { if (me === run) { busy(null); report(e); } }), 30); }
async function solveAll(me) {
  const key = geoKey();
  if (key !== loadedKey) {
    busy('Building the surface…');
    const r = await call({ op: 'load', project: M });
    if (me !== run) return;
    issues = r.issues; failed = r.failed; surf = r.surface ? prepare(r.surface) : null; loadedKey = key; meshes = null;
    render();
    await loadSection(me);
    if (me !== run) return;
    render();
  }
  const jobs = M.points.slice().sort((a, b) => (b.id === ui.sel) - (a.id === ui.sel));
  if (ui.draft) jobs.unshift(ui.draft);
  const started = performance.now();
  for (let i = 0; i < jobs.length; i++) {
    const p = jobs[i], draft = p === ui.draft, k = pointKey(p);
    if (draft ? draftRes && draftRes.key === k : results.get(p.id)?.key === k) continue;
    if (draft && incomplete(p)) continue;
    busy(`Solving ${draft ? 'preview' : p.id} · ${i + 1} of ${jobs.length}`);
    let result;
    try { result = (await call({ op: 'solve', project: M, point: p })).result; }
    catch (e) { result = { status: 'none', messages: [e.message], offsets: [], row: [], candidates: [] }; }
    if (me !== run) return;
    if (draft) draftRes = { key: k, result }; else results.set(p.id, { key: k, result });
    ui.ms = performance.now() - started;
    render();
  }
  busy(null);
  await loadSection(me);
  render();
}
async function loadSection(me) {
  if (!ui.section || !surf) return;
  const key = geoKey() + JSON.stringify(ui.section);
  if (sectionData?.key === key) return;
  const data = await call({ op: 'section', project: M, a: ui.section.a, b: ui.section.b });
  if (me === run) sectionData = { key, data };
}

/* ---------- history, files ---------- */
let autosaveT = null;
function autosave() { clearTimeout(autosaveT); autosaveT = setTimeout(async () => { try { const { text } = await call({ op: 'format', project: M }); await call({ op: 'host.autosave', text, path: filePath }); } catch (e) { report(e); } }, 700); }
function changed() { if (!M.points.some(p => p.id === ui.sel)) ui.sel = M.points[0]?.id ?? null; render(); recompute(); autosave(); }
function commit(fn) { undoStack.push(JSON.stringify(M)); if (undoStack.length > 100) undoStack.shift(); redoStack = []; fn(); changed(); }
const commitProject = p => commit(() => { M = p; });
function travel(from, to) { if (!from.length) return; to.push(JSON.stringify(M)); M = JSON.parse(from.pop()); results.clear(); draftRes = null; changed(); }
function adopt(project, path, saved) {
  M = project; filePath = path || null; savedText = saved ?? null; undoStack = []; redoStack = []; results.clear(); sourceInfo.clear(); draftRes = null; sectionData = null; loadedKey = null; surf = null;
  Object.assign(ui, { sel: project.points[0]?.id ?? null, draft: null, editing: null, pick: null, section: null, secPick: null, zoom: 1, pan: [0, 0] });
  changed();
}
async function openProject() {
  const f = await call({ op: 'host.open', kind: 'project' });
  if (f.cancelled) return;
  const { project } = await call({ op: 'parse', text: f.text });
  adopt(project, f.path, JSON.stringify(project)); toast('Opened ' + f.path);
}
async function saveProject(as) {
  const { text } = await call({ op: 'format', project: M });
  const snapshot = JSON.stringify(M);
  const f = await call({ op: 'host.save', kind: 'project', text, path: as ? null : filePath, name: (M.name || 'surface').replace(/[^\w.-]+/g, '_') + '.taper.json' });
  if (f.cancelled) return;
  filePath = f.path; savedText = snapshot; render(); autosave(); toast('Saved ' + f.path);
}
let toastT;
function toast(text) { $('toastText').textContent = text; $('toast').hidden = false; clearTimeout(toastT); toastT = setTimeout(() => { $('toast').hidden = true; }, 7000); }

/* ---------- left panel ---------- */
function warpOf(p) {
  const s = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const u = s(p[1], p[0]), w = s(p[2], p[0]), n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]], L = Math.hypot(...n) || 1, d = s(p[3], p[0]);
  return Math.abs(n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) / L;
}
const option = (v, text, selected) => `<option value="${esc(v)}" ${String(v) === String(selected) ? 'selected' : ''}>${esc(text)}</option>`;
const nodeOptions = (selected, blank) => (blank ? option('', '—', selected) : '') + M.nodes.map(n => option(n.id, n.id, selected)).join('') + (selected && !nodeById(selected) ? option(selected, selected + ' (missing)', selected) : '');
function renderLeft() {
  const el = $('left'), top = el.scrollTop;
  document.querySelectorAll('[data-tab]').forEach(b => b.setAttribute('aria-selected', b.dataset.tab === ui.tab));
  const ne = issues.filter(i => i.severity === 'error').length, nw = issues.filter(i => i.severity === 'warning').length;
  const badge = $('checkBadge'); badge.textContent = ne || nw || '✓'; badge.className = 'badge ' + (ne ? 'err' : nw ? 'warn' : 'ok');
  const badN = new Set(), badP = new Set(); issues.forEach(i => { if (i.severity === 'error') { if (i.node != null) badN.add(i.node); if (i.patch != null) badP.add(i.patch); } });
  let h = '';
  if (ui.tab === 'nodes') {
    h = `<div class="row between" style="margin-bottom:6px"><span class="sub">${M.nodes.length} nodes · ${M.unit} · type, Tab, or paste a block into a cell</span></div>
    <table><thead><tr><th style="width:21%">ID</th><th>X</th><th>Y</th><th>Z</th><th style="width:22px"></th></tr></thead><tbody>` +
      M.nodes.map((n, i) => `<tr class="${badN.has(i) ? 'flag' : ''}">${['id', 'x', 'y', 'z'].map(k => `<td><input data-node="${i}" data-k="${k}" aria-label="node ${k}" value="${k === 'id' ? esc(n.id) : short(n[k])}"></td>`).join('')}<td><button class="ghost" data-delnode="${i}" title="Delete node">×</button></td></tr>`).join('') +
      `</tbody></table><div class="row" style="margin-top:8px"><button data-act="addNode">+ Node</button><button data-act="import">Import / paste…</button></div>`;
    if (!M.nodes.length) h += `<div class="note">Empty project. Import or paste nodes and patches, or <button data-act="sample">load the sample</button>.</div>`;
  } else if (ui.tab === 'patches') {
    h = `<div class="sub" style="margin-bottom:6px">3 or 4 node IDs, in order around the patch.</div>
    <table><thead><tr><th style="width:15%">ID</th><th>N1</th><th>N2</th><th>N3</th><th>N4</th><th style="width:22px"></th></tr></thead><tbody>` +
      M.patches.map((p, k) => {
        const pts = p.nodes.map(id => nodePos(nodeById(id)));
        const w = p.nodes.length === 4 && pts.every(Boolean) ? warpOf(pts) : 0;
        return `<tr class="${badP.has(k) ? 'flag' : ''}"><td><input data-patch="${k}" data-k="id" value="${esc(p.id)}" aria-label="patch id"></td>${[0, 1, 2, 3].map(j => `<td><input data-patch="${k}" data-k="${j}" aria-label="patch node ${j + 1}" value="${esc(p.nodes[j] ?? '')}" placeholder="—"></td>`).join('')}<td><button class="ghost" data-delpatch="${k}" title="Delete patch">×</button></td></tr>` +
          (p.nodes.length === 4 ? `<tr><td></td><td colspan="5" style="border:0"><select data-rule="${k}" aria-label="surface rule for ${esc(p.id)}">${Object.entries(RULES).map(([v, t]) => option(v, t + (w > 1e-4 ? ' · warp ' + fmt(w, 3) : ' · flat'), p.rule || 'ruled')).join('')}</select></td></tr>` : '');
      }).join('') +
      `</tbody></table><div class="row" style="margin-top:8px"><button data-act="addPatch">+ Patch</button></div>
    <div class="card" style="margin-top:10px"><h3>Curved edges</h3><div class="sub">Edges are straight unless listed here. An arc passes through one point; a smooth curve through one or more, in order from the first node to the second.</div>` +
      M.edges.map((e, k) => `<div class="con"><div class="row" style="flex-wrap:nowrap"><select data-edge="${k}" data-k="a" aria-label="edge start node">${nodeOptions(e.a, true)}</select>to<select data-edge="${k}" data-k="b" aria-label="edge end node">${nodeOptions(e.b, true)}</select><select data-edge="${k}" data-k="kind" aria-label="curve kind">${option('arc', 'arc', e.kind)}${option('spline', 'smooth', e.kind)}</select><button class="ghost" data-deledge="${k}" title="Make straight">×</button></div>
      <div class="sub" style="margin:5px 0 3px">Through points: X, Y, Z per line (${M.unit})</div><textarea data-through="${k}" rows="${e.kind === 'arc' ? 2 : 4}" spellcheck="false">${e.through.map(q => q.map(short).join(', ')).join('\n')}</textarea></div>`).join('') +
      `<div class="row" style="margin-top:6px"><button data-act="addEdge">+ Curved edge</button><button data-act="pickEdge" class="${ui.pick?.kind === 'curve-edge' ? 'armed' : ''}">Pick an edge on the map</button></div></div>`;
  } else if (ui.tab === 'curves') {
    h = M.curves.map((c, i) => {
      const data = info({ source: { type: 'curve', id: c.id }, extend: false, distance: 0, side: 1 });
      return `<div class="card"><div class="row between" style="flex-wrap:nowrap"><input data-cname="${i}" value="${esc(c.name)}" aria-label="curve name" style="flex:1"><button class="ghost" data-delcurve="${i}">Delete</button></div>
      <div class="sub" style="margin:5px 0 3px">${esc(c.id)} · one point per line: X, Y [, Z] (${M.unit}), or paste from Excel</div><textarea data-cpts="${i}" rows="6" spellcheck="false">${c.points.map(p => short(p.x) + ', ' + short(p.y) + (p.z != null ? ', ' + short(p.z) : '')).join('\n')}</textarea>${data?.error ? `<div class="note warn">${esc(data.error)}</div>` : ''}</div>`;
    }).join('') + `<button data-act="addCurve">+ Curve</button><div class="note">A curve lies <b>on</b> the surface: its points are placed on the patches and joined by the shortest line along the surface. Give Z only to choose between two layers or to place a point on a wall.</div>`;
  } else {
    const order = { error: 0, warning: 1, info: 2 }, cls = { error: 'err', warning: 'warn', info: 'info' };
    h = (ne ? `<div class="note err"><b>${ne} error${ne > 1 ? 's' : ''}.</b> Points cannot be solved until fixed. Nothing is deleted.</div>` : failed ? `<div class="note err">${esc(failed)}</div>` : `<div class="note ok"><b>Surface is usable.</b></div>`) +
      issues.map((i, k) => [i, k]).sort((a, b) => order[a[0].severity] - order[b[0].severity]).map(([i, k]) => `<div class="issue"><span class="dot ${cls[i.severity]}"></span><div style="flex:1"><b>${esc(i.title)}</b><div class="sub">${esc(i.text)}</div>${i.fix ? `<button data-fix="${k}" style="margin-top:5px">${i.fix.kind === 'deletenode' ? 'Delete unused node' : 'Reorder nodes'}</button>` : ''}</div></div>`).join('') +
      `<div class="card"><h3>Checked automatically</h3><div class="sub">Duplicate or unused node IDs · missing or repeated connectivity · coincident nodes · crossed or collapsed patches · edges shared by 3 or more patches · hanging nodes · warped quads · curved edges that cannot be built.</div></div>`;
  }
  el.innerHTML = h; el.scrollTop = top;
}

/* ---------- right panel ---------- */
function sourceFields(o, i) {
  const s = o.source, type = s.type === 'cut' ? 'cut' + s.axis : s.type;
  let h = `<span>From</span><select data-o="${i}" data-k="type">${option('path', 'Edge / line between nodes', type)}${M.curves.length ? option('curve', 'Typed or imported curve', type) : ''}${option('node', 'A node (circle on surface)', type)}${option('cut0', 'Cut at constant X', type)}${option('cut1', 'Cut at constant Y', type)}${option('cut2', 'Cut at constant Z', type)}</select>`;
  const armed = ui.pick?.kind === 'source' && ui.pick.index === i;
  const pick = `<button data-picksource="${i}" class="${armed ? 'armed' : ''}">${armed ? 'Done picking' : 'Pick on map'}</button>`;
  if (s.type === 'path') h += `<span>Line</span><div><div class="chain">${s.nodes.map((n, j) => `<span class="chip">${esc(n)} <button class="ghost" data-unchain="${i}:${j}" title="Remove node">×</button></span>`).join('→') || '<span class="sub">nothing picked</span>'}</div><div class="row" style="margin-top:4px">${pick}<select data-o="${i}" data-k="append" aria-label="add node to line" style="width:96px">${option('', '+ node', '')}${M.nodes.map(n => option(n.id, n.id, '')).join('')}</select></div></div>`;
  if (s.type === 'node') h += `<span>Node</span><div class="row" style="flex-wrap:nowrap"><select data-o="${i}" data-k="id" style="flex:1">${nodeOptions(s.id)}</select>${pick}</div>`;
  if (s.type === 'curve') h += `<span>Curve</span><div class="row" style="flex-wrap:nowrap"><select data-o="${i}" data-k="id" style="flex:1">${M.curves.map(c => option(c.id, c.id + ' · ' + c.name, s.id)).join('')}</select>${pick}</div>`;
  if (s.type === 'cut') h += `<span>${AXES[s.axis]} =</span><div class="row" style="flex-wrap:nowrap"><input data-o="${i}" data-k="value" inputmode="decimal" value="${short(s.value)}" style="flex:1">${pick}</div>`;
  return h;
}
function offsetCard(o, i, title, removable) {
  const data = info(o);
  let h = `<div class="con" style="border-left-color:${COL[i]}"><div class="row between"><b style="color:${COL[i]}">${title}</b>${removable ? '<button class="ghost" data-act="delOffset">remove</button>' : ''}</div><div class="grid">` + sourceFields(o, i) +
    `<span>Distance</span><div class="row" style="flex-wrap:nowrap"><input data-o="${i}" data-k="distance" inputmode="decimal" value="${short(o.distance)}" style="flex:1" class="${o.distance >= 0 ? '' : 'bad'}"><span class="sub">${M.unit} along surface</span></div>`;
  if (o.source.type !== 'node') h += `<span>Side</span><select data-o="${i}" data-k="side" ${o.distance === 0 ? 'disabled' : ''}>${sideLabels(o).map(s => option(s[0], s[1], o.side)).join('')}</select>`;
  if (o.source.type === 'path' || o.source.type === 'curve') h += `<span>Ends</span><label class="row"><input type="checkbox" data-o="${i}" data-k="extend" ${o.extend ? 'checked' : ''} style="width:auto"> carry straight on</label>`;
  h += '</div>';
  if (data?.error) h += `<div class="note warn">${esc(data.error)}</div>`;
  else if (data?.notes?.length) h += `<div class="sub" style="margin-top:4px">${data.notes.map(esc).join('<br>')}</div>`;
  return h + '</div>';
}
function rowForm(d) {
  const byPitch = d.pitch != null;
  return offsetCard(d.offset, 0, 'Row lies on this offset line', false) + `<div class="con" style="border-left-color:var(--accent)"><div class="grid">
  <span>Spacing</span><span class="seg"><button data-spacing="pitch" aria-pressed="${byPitch}">Fixed pitch</button><button data-spacing="count" aria-pressed="${!byPitch}">Number of points</button></span>
  ${byPitch ? `<span>Pitch</span><input data-row="pitch" inputmode="decimal" value="${short(d.pitch)}">` : `<span>Points</span><input data-row="count" inputmode="numeric" value="${d.count}">`}
  <span>Start margin</span><input data-row="start_margin" inputmode="decimal" value="${short(d.start_margin)}">
  <span>End margin</span><input data-row="end_margin" inputmode="decimal" value="${short(d.end_margin)}">
  <span>Direction</span><label class="row"><input type="checkbox" data-row="reverse" ${d.reverse ? 'checked' : ''} style="width:auto"> start from the other end</label>
  </div><div class="row" style="margin-top:6px"><button data-act="pickPiece" class="${ui.pick?.kind === 'piece' ? 'armed' : ''}">Choose piece on map</button>${d.near ? '<button class="ghost" data-act="clearNear">use longest piece</button>' : ''}</div></div>`;
}
function resultBlock(p, r, who) {
  if (!r) { const why = incomplete(p); return why ? `<div class="note warn">${esc(why)}</div>` : '<div class="sub">Solving…</div>'; }
  if (r.status === 'pending') return '<div class="sub">Solving…</div>';
  let h = '';
  if (r.at) h += `<div class="xyz">${AXES.map((a, k) => `<div><small>${a} ${M.unit}</small><b>${who === 'draft' ? fmt(r.at.xyz[k]) : flow(who + '.' + a, r.at.xyz[k])}</b></div>`).join('')}</div>`;
  if (r.row?.length) h += `<div class="sub" style="margin-top:5px">${r.row.length} points on a line ${fmt(r.row_length)} ${M.unit} long</div><div class="rowlist"><table><thead><tr><th>#</th><th>Along</th><th>X</th><th>Y</th><th>Z</th></tr></thead><tbody>${r.row.map((q, i) => `<tr><td>${i + 1}</td><td>${fmt(q.along, 3)}</td>${q.at.xyz.map(v => `<td>${fmt(v)}</td>`).join('')}</tr>`).join('')}</tbody></table></div>`;
  const bad = r.status === 'none' || r.status === 'blocked' || r.status === 'disagree';
  h += (r.messages || []).map((m, i) => `<div class="note ${bad && i === 0 ? 'err' : 'warn'}">${esc(m)}</div>`).join('');
  if (r.candidates?.length) h += `<div class="row" style="margin-top:4px">${r.candidates.map((c, i) => `<button data-candidate="${i}" data-for="${who}">Use ${String.fromCharCode(66 + i)} · ${c.map(v => fmt(v, 2)).join(', ')}</button>`).join('')}</div>`;
  return h;
}
function detail(p, r) {
  if (!r || (!r.at && !r.row?.length)) return '';
  let h = '';
  if (r.at) h += `<table style="margin-top:6px"><tbody><tr><td class="sub">Patch</td><td>${esc(r.at.patch)}${r.at.outside > 1e-6 ? ' (continued)' : ''}</td></tr><tr><td class="sub">Local taper</td><td>${r.at.slope.toFixed(3)}° · ${taperText(r.at.slope)}</td></tr><tr><td class="sub">Surface normal</td><td class="mono">${r.at.normal.map(v => v.toFixed(5)).join(', ')}</td></tr></tbody></table>`;
  if (p.method === 'offsets') h += `<table style="margin-top:6px"><thead style="position:static"><tr><th>Offset</th><th>Asked</th><th>Measured along surface</th></tr></thead><tbody>${(r.offsets || []).map((o, i) => `<tr><td style="color:${COL[i]}">● ${i + 1}</td><td>${fmt(o.wanted)}</td><td>${fmt(o.distance)}</td></tr>`).join('')}</tbody></table>`;
  if (r.spread != null) h += `<div class="sub">Three-offset spread ${fmt(r.spread)} ${M.unit}.</div>`;
  if (p.method !== 'xy') h += `<div class="sub">${r.error == null ? 'Accuracy not confirmed.' : r.error === 0 ? 'Exact on this surface.' : 'Last mesh refinement moved it ' + r.error.toExponential(1) + ' ' + M.unit + (r.accurate ? ' (within target).' : ' (over target).')}</div>`;
  return h;
}
function renderRight() {
  const el = $('right'), top = el.scrollTop, d = ui.draft;
  let h = '';
  if (d) {
    h += `<div class="card" style="border-color:var(--accent)"><div class="row between"><h3 style="margin:0">${ui.editing ? 'Edit ' + esc(ui.editing) : 'New point ' + esc(d.id)}</h3><button class="ghost" data-act="cancel">Cancel</button></div>
    <div class="row" style="margin:7px 0"><input id="dname" placeholder="Name (optional)" value="${esc(d.name)}" style="flex:1"></div>
    <span class="seg"><button data-method="offsets" aria-pressed="${d.method === 'offsets'}">Cross offsets</button><button data-method="row" aria-pressed="${d.method === 'row'}">Point row</button><button data-method="xy" aria-pressed="${d.method === 'xy'}">At X, Y</button></span>`;
    if (d.method === 'offsets') {
      h += d.offsets.map((o, i) => offsetCard(o, i, 'Offset ' + (i + 1), i === 2)).join('');
      if (d.offsets.length < 3) h += `<button data-act="addOffset">+ Third offset (cross-check)</button>`;
    } else if (d.method === 'row') h += rowForm(d);
    else h += `<div class="con" style="border-left-color:var(--accent)"><div class="grid"><span>X</span><input data-xy="x" inputmode="decimal" value="${short(d.x)}"><span>Y</span><input data-xy="y" inputmode="decimal" value="${short(d.y)}"><span>Z near</span><input data-xy="z_near" inputmode="decimal" placeholder="only for two layers" value="${short(d.z_near)}"></div><div class="sub">Reads Z, normal and taper there. Double-click the map to probe.</div></div>`;
    const r = draftResult();
    h += `<div style="margin-top:8px"><b class="sub">Live preview</b>${resultBlock(d, r, 'draft')}</div>
    <div class="row savebar"><button class="primary" data-act="save" ${r && (r.at || r.row.length) ? '' : 'disabled'}>${ui.editing ? 'Update point' : d.method === 'row' ? 'Add row' : 'Add point'}</button></div></div>`;
  } else h += `<div class="row" style="margin-bottom:10px"><button class="primary" data-act="new" style="flex:1">+ New point</button></div>`;
  h += `<div class="row between" style="margin:2px 0 7px"><b>Points (${flow('count', M.points.length, 0)})</b><span><button class="ghost" data-act="showAll">show all</button><button class="ghost" data-act="hideAll">hide all</button></span></div>`;
  if (!M.points.length) h += `<div class="note">No points yet. “New point” crosses two offset lines on the surface, spaces a row along one, or reads the surface at X, Y.</div>`;
  for (const p of M.points) {
    const r = res(p), st = STAT[r.status], sel = p.id === ui.sel;
    h += `<div class="point ${sel ? 'sel' : ''} ${p.show ? '' : 'hidden'}" data-point="${esc(p.id)}" tabindex="0"><div class="row between" style="flex-wrap:nowrap"><b>${esc(p.id)}${p.name ? ' · ' + esc(p.name) : ''}</b><span class="tag ${st[0]}">${st[1]}</span></div><div class="sub">${describe(p)}</div>`;
    if (sel) h += resultBlock(p, r, p.id) + detail(p, r) + `<div class="row" style="margin-top:7px"><button data-act="edit">Edit</button><button data-act="dup">Duplicate</button><button data-act="eye">${p.show ? 'Hide' : 'Show'}</button><span class="spacer"></span><button data-act="del" style="color:var(--err)">Delete</button></div>`;
    else if (r.at) h += `<div class="mono">${AXES.map((a, k) => a + ' ' + fmt(r.at.xyz[k])).join(' · ')}</div>`;
    else if (r.row?.length) h += `<div class="mono">${r.row.length} points</div>`;
    h += '</div>';
  }
  el.innerHTML = h; mountFlows(el); el.scrollTop = top;
}

/* ---------- table, steps ---------- */
function renderTable() {
  const rows = [];
  let flagged = 0;
  for (const p of M.points) {
    const r = res(p);
    if (r.status !== 'ok') flagged++;
    const list = r.row?.length ? r.row.map((q, i) => [p.id + '.' + (i + 1), q.at]) : [[p.id, r.at]];
    for (const [id, at] of list) rows.push(`<tr data-point="${esc(p.id)}" class="${p.id === ui.sel ? 'hl' : ''}"><td><input type="checkbox" data-show="${esc(p.id)}" ${p.show ? 'checked' : ''} aria-label="show ${esc(p.id)}" style="width:auto"></td><td>${esc(id)}</td><td>${esc(p.name)}</td>${[0, 1, 2].map(k => `<td>${at ? fmt(at.xyz[k]) : '—'}</td>`).join('')}<td>${at ? at.slope.toFixed(2) + '°' : '—'}</td><td>${at ? esc(at.patch) : '—'}</td><td><span class="tag ${STAT[r.status][0]}">${STAT[r.status][1]}</span></td></tr>`);
  }
  $('tableSum').innerHTML = flow('points', M.points.length, 0) + ' points' + (flagged ? ' · ' + flow('flagged', flagged, 0) + ' flagged' : '') + (ui.ms ? ' · last solve ' + flow('ms', ui.ms / 1000, 2) + ' s' : '');
  mountFlows($('tableSum'));
  $('tableBody').hidden = !ui.table; $('tableToggle').textContent = ui.table ? 'Collapse' : 'Expand'; $('tableToggle').setAttribute('aria-expanded', ui.table);
  $('tableBody').innerHTML = ui.table ? `<table><thead><tr><th>Show</th><th>ID</th><th>Name</th><th>X ${M.unit}</th><th>Y ${M.unit}</th><th>Z ${M.unit}</th><th>Taper</th><th>Patch</th><th>Status</th></tr></thead><tbody>${rows.join('')}</tbody></table>` : '';
}
function renderSteps() {
  const ne = issues.filter(i => i.severity === 'error').length, steps = [...document.querySelectorAll('.step')];
  const done = [M.nodes.length && M.patches.length, !ne && surf, M.points.length && !ne, false], current = ne ? 1 : 2;
  steps.forEach((b, i) => { b.className = 'step' + (done[i] ? ' done' : '') + (i === 1 && ne ? ' bad' : '') + (i === current ? ' on' : ''); });
  const pickHint = ui.pick && ({ source: 'Click an edge, node or curve on the map. Shift-click adds to the line. Esc finishes.', piece: 'Click near the piece of the offset line the row should use.', 'curve-edge': 'Click the patch edge to curve.' })[ui.pick.kind];
  $('hint').textContent = pickHint || (ne ? 'Fix the errors in the Check tab to continue.' : ui.secPick ? 'Section: click the ' + (ui.secPick.length ? 'end' : 'start') + ' on the plan map.' : ui.draft ? 'The preview updates as you change the definition.' : M.points.length ? 'Select a point to see how it was measured.' : 'Add your first point on the right.');
  $('fileName').textContent = (filePath ? filePath.split(/[\\/]/).pop() : 'not saved') + (savedText === JSON.stringify(M) ? '' : ' •');
}

/* ---------- colour and drawing data ---------- */
const STOPS = { z: [[68, 1, 84], [59, 82, 139], [33, 145, 140], [94, 201, 98], [253, 231, 37]], slope: [[32, 18, 60], [112, 31, 112], [190, 55, 90], [240, 120, 60], [252, 225, 150]] };
STOPS.ratio = STOPS.slope;
const ramp = t => { const s = STOPS[ui.colorBy]; t = Math.max(0, Math.min(1, t)) * (s.length - 1); const i = Math.min(s.length - 2, Math.floor(t)), f = t - i; return [0, 1, 2].map(k => Math.round(s[i][k] + f * (s[i + 1][k] - s[i][k]))); };
function valueOf(v) {
  if (ui.colorBy === 'z') return v.p[2];
  const nz = Math.min(1, Math.abs(v.n[2]));
  return ui.colorBy === 'slope' ? Math.acos(nz) * 180 / Math.PI : Math.min(10, Math.hypot(v.n[0], v.n[1]) / Math.max(nz, 1e-9));
}
function prepare(s) {
  const faces = [], lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity], uses = new Map();
  for (let f = 0; f < s.ext.length; f++) {
    const v = [0, 1, 2].map(k => { const i = 3 * f + k; return { p: s.pos.slice(3 * i, 3 * i + 3), n: s.nrm.slice(3 * i, 3 * i + 3), out: s.outside[i] }; });
    const face = { v, ext: !!s.ext[f], patch: s.patch[f] };
    faces.push(face);
    if (face.ext) continue;
    for (let k = 0; k < 3; k++) {
      for (let a = 0; a < 3; a++) { lo[a] = Math.min(lo[a], v[k].p[a]); hi[a] = Math.max(hi[a], v[k].p[a]); }
      const a = v[k].p, b = v[(k + 1) % 3].p, key = [a.join(), b.join()].sort().join('|');
      const e = uses.get(key); if (e) e.n++; else uses.set(key, { n: 1, a, b });
    }
  }
  const size = Math.hypot(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) || 1;
  return { faces, lo, hi, size, centre: [0, 1, 2].map(k => (lo[k] + hi[k]) / 2), boundary: [...uses.values()].filter(e => e.n === 1), edges: s.edges, oneSided: s.oneSided };
}
function valueRange() {
  let a = Infinity, b = -Infinity;
  for (const f of surf.faces) if (!f.ext) for (const v of f.v) { const x = valueOf(v); a = Math.min(a, x); b = Math.max(b, x); }
  if (!(b - a > 1e-9)) b = a + 1e-9;
  return [a, b];
}
const niceStep = r => { const raw = r / 12, p = 10 ** Math.floor(Math.log10(raw)); return [1, 2, 2.5, 5, 10].map(m => m * p).find(s => s >= raw); };

/* ---------- GPU surface ---------- */
const glc = $('gl'), gl = glc.getContext('webgl2', { antialias: true, premultipliedAlpha: true });
const VS = `#version 300 es
layout(location=0) in vec3 p;layout(location=1) in vec3 n;layout(location=2) in vec2 a;
uniform vec4 uCam;uniform vec3 uCen;uniform vec2 uOff,uSize;uniform float uK,uExag,uMode3,uDepth;
out vec3 vN;out float vZ,vV,vO;
void main(){vec3 q=p-uCen;float sx,sy,d;
 if(uMode3<.5){sx=q.x*uK+uOff.x;sy=-q.y*uK+uOff.y;d=-q.z*uDepth;}
 else{float u=q.x*uCam.x-q.y*uCam.y,v=q.x*uCam.y+q.y*uCam.x,Z=q.z*uExag;sx=u*uK+uOff.x;sy=uOff.y-(v*uCam.w+Z*uCam.z)*uK;d=(v*uCam.z-Z*uCam.w)*uDepth/max(1.,uExag*.5);}
 gl_Position=vec4(sx/uSize.x*2.-1.,1.-sy/uSize.y*2.,clamp(d,-.999,.999),1.);
 vN=normalize(vec3(n.x*uExag,n.y*uExag,n.z));vZ=p.z;vV=a.x;vO=a.y;}`;
const FS = `#version 300 es
precision highp float;in vec3 vN;in float vZ,vV,vO;out vec4 o;
uniform vec3 uStops[5];uniform vec2 uRange;uniform float uStep,uLim,uKind,uByZ,uMode3;
void main(){
 if(uKind>1.5){o=vec4(mix(vec3(.13,.10,.08),vec3(.36,.28,.21),clamp(vV,0.,1.)),1.);return;}
 if(uKind>.5&&vO>uLim)discard;
 float val=uByZ>.5?vZ:vV,t=clamp((val-uRange.x)/(uRange.y-uRange.x),0.,1.)*4.;int i=int(min(floor(t),3.));vec3 c=mix(uStops[i],uStops[i+1],t-float(i));
 vec3 N=normalize(vN);if(!gl_FrontFacing&&uMode3>.5)N=-N;
 vec3 L=normalize(vec3(-.45,.35,.82));float dif=max(dot(N,L),0.);
 if(uMode3>.5){vec3 h=normalize(L+vec3(.2,-.6,.78));c=c*(.42+.72*dif)+pow(max(dot(N,h),0.),42.)*.16;}else c*=.80+.25*abs(dif);
 if(uStep>0.){float f=vZ/uStep,w=fwidth(f),l=1.-smoothstep(.55,1.45,abs(fract(f-.5)-.5)/max(w,1e-6));if(w<.4&&w>1e-7)c=mix(c,vec3(1.),l*.5);}
 float al=1.;if(uKind>.5){float s=step(.55,fract((gl_FragCoord.x+gl_FragCoord.y)/11.));al=mix(.20,.58,s);}
 o=vec4(c*al,al);}`;
let prog = null, U = {}, meshes = null, meshKey = '';
function setupGL() {
  const shader = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) console.error(gl.getShaderInfoLog(s)); return s; };
  prog = gl.createProgram(); gl.attachShader(prog, shader(gl.VERTEX_SHADER, VS)); gl.attachShader(prog, shader(gl.FRAGMENT_SHADER, FS)); gl.linkProgram(prog);
  for (const n of ['uCam', 'uCen', 'uOff', 'uSize', 'uK', 'uExag', 'uMode3', 'uStops', 'uRange', 'uStep', 'uLim', 'uKind', 'uByZ', 'uDepth']) U[n] = gl.getUniformLocation(prog, n);
}
if (gl) {
  setupGL();
  glc.addEventListener('webglcontextlost', e => e.preventDefault());
  glc.addEventListener('webglcontextrestored', () => { setupGL(); meshes = null; draw(); });
}
function buffer(data) {
  const vao = gl.createVertexArray(); gl.bindVertexArray(vao);
  const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
  [[0, 3, 0], [1, 3, 12], [2, 2, 24]].forEach(([i, n, o]) => { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, n, gl.FLOAT, false, 32, o); });
  return { vao, b, n: data.length / 8 };
}
function buildMeshes() {
  if (meshes && meshes.s === surf && meshKey === ui.colorBy) return meshes;
  if (meshes) for (const m of [meshes.patch, meshes.ext, meshes.skirt]) { gl.deleteBuffer(m.b); gl.deleteVertexArray(m.vao); }
  const P = [], E = [], K = [];
  for (const f of surf.faces) for (const v of f.v) (f.ext ? E : P).push(...v.p, ...v.n, valueOf(v), v.out);
  const base = surf.lo[2] - Math.max(surf.hi[2] - surf.lo[2], surf.size * 0.02) * 0.35;
  for (const e of surf.boundary) {
    const V = (p, z, s) => [p[0], p[1], z, 0, 0, 1, s, 0];
    K.push(...V(e.a, e.a[2], 1), ...V(e.b, e.b[2], 1), ...V(e.a, base, 0), ...V(e.b, e.b[2], 1), ...V(e.b, base, 0), ...V(e.a, base, 0));
  }
  meshKey = ui.colorBy;
  return (meshes = { s: surf, patch: buffer(P), ext: buffer(E), skirt: buffer(K) });
}
function drawGL(range, step) {
  if (!gl) return;
  const d = devicePixelRatio || 1, w = Math.round(W * d), h = Math.round(H * d);
  if (glc.width !== w || glc.height !== h) { glc.width = w; glc.height = h; }
  gl.viewport(0, 0, w, h); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  if (!surf) return;
  const m = buildMeshes(), three = ui.view === '3d';
  gl.useProgram(prog); gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  gl.uniform3fv(U.uCen, surf.centre); gl.uniform2f(U.uSize, W, H); gl.uniform1f(U.uK, view.k); gl.uniform1f(U.uMode3, three ? 1 : 0); gl.uniform1f(U.uExag, three ? ui.exag : 1);
  gl.uniform2f(U.uOff, view.ox, view.oy); gl.uniform4f(U.uCam, Math.cos(ui.az), Math.sin(ui.az), Math.cos(ui.el), Math.sin(ui.el));
  gl.uniform1f(U.uDepth, 0.6 / (surf.size + 2 * M.settings.margin));
  gl.uniform3fv(U.uStops, STOPS[ui.colorBy].flat().map(v => v / 255)); gl.uniform2f(U.uRange, range[0], range[1]); gl.uniform1f(U.uByZ, ui.colorBy === 'z' ? 1 : 0); gl.uniform1f(U.uStep, step); gl.uniform1f(U.uLim, M.settings.margin * 1.02);
  const go = (mesh, kind) => { if (!mesh.n) return; gl.uniform1f(U.uKind, kind); gl.bindVertexArray(mesh.vao); gl.drawArrays(gl.TRIANGLES, 0, mesh.n); };
  if (three) go(m.skirt, 2);
  go(m.patch, 0);
  if (M.settings.extrapolate) { gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(2, 2); go(m.ext, 1); gl.disable(gl.POLYGON_OFFSET_FILL); }
}

/* ---------- canvas overlay ---------- */
const cv = $('cv'), ctx = cv.getContext('2d');
let W = 0, H = 0, view = null;
function size() { const r = $('stage').getBoundingClientRect(), d = devicePixelRatio || 1; W = r.width; H = r.height; cv.width = W * d; cv.height = H * d; ctx.setTransform(d, 0, 0, d, 0, 0); if (M) draw(); }
new ResizeObserver(size).observe($('stage'));
function makeView() {
  const c = surf.centre, pad = M.settings.extrapolate ? 2 * M.settings.margin : surf.size * 0.03;
  const w = surf.hi[0] - surf.lo[0] + pad, h = surf.hi[1] - surf.lo[1] + pad;
  if (ui.view === 'plan') {
    const k = Math.min(Math.max(80, W - 190) / Math.max(w, 1e-9), Math.max(80, H - 140) / Math.max(h, 1e-9)) * ui.zoom, ox = (W - 120) / 2 + ui.pan[0], oy = H / 2 + 14 + ui.pan[1];
    return { k, ox, oy, to: p => [(p[0] - c[0]) * k + ox, -(p[1] - c[1]) * k + oy, -p[2]], from: (x, y) => [(x - ox) / k + c[0], -(y - oy) / k + c[1]] };
  }
  const dia = Math.hypot(w, h, (surf.hi[2] - surf.lo[2]) * ui.exag), k = Math.min(Math.max(80, W - 130), Math.max(80, H - 60) * 1.5) / (dia * 1.05) * ui.zoom, ox = (W - 60) / 2 + ui.pan[0], oy = H / 2 + ui.pan[1];
  const ca = Math.cos(ui.az), sa = Math.sin(ui.az), ce = Math.cos(ui.el), se = Math.sin(ui.el);
  return { k, ox, oy, to: p => { const X = p[0] - c[0], Y = p[1] - c[1], Z = (p[2] - c[2]) * ui.exag, u = X * ca - Y * sa, v = X * sa + Y * ca; return [u * k + ox, oy - (v * se + Z * ce) * k, v * ce - Z * se]; } };
}
const css = v => getComputedStyle(document.documentElement).getPropertyValue(v).trim();
function trace(points) { ctx.beginPath(); points.forEach((p, i) => { const q = view.to(p); if (i) ctx.lineTo(q[0], q[1]); else ctx.moveTo(q[0], q[1]); }); ctx.stroke(); }
function segments(list) { ctx.beginPath(); for (const [a, b] of list) { const p = view.to(a), q = view.to(b); ctx.moveTo(p[0], p[1]); ctx.lineTo(q[0], q[1]); } ctx.stroke(); }
function halo(paint, color, width, dash, alpha = 1) { ctx.save(); ctx.lineCap = 'round'; ctx.globalAlpha = alpha * 0.6; ctx.strokeStyle = '#000'; ctx.lineWidth = width + 1.8; ctx.setLineDash(dash || []); paint(); ctx.globalAlpha = alpha; ctx.strokeStyle = color; ctx.lineWidth = width; paint(); ctx.restore(); }
const chips = [];
function chip(x, y, text, color) { ctx.save(); ctx.font = '11px system-ui'; const w = ctx.measureText(text).width + 10; for (let t = 0; t < 4; t++) { if (!chips.some(c => Math.abs(c[0] - x) < (c[2] + w) / 2 && Math.abs(c[1] - y) < 17)) break; y += 18; } chips.push([x, y, w]); ctx.fillStyle = '#16110dee'; ctx.beginPath(); ctx.roundRect(x - w / 2, y - 8.5, w, 17, 5); ctx.fill(); ctx.strokeStyle = color; ctx.lineWidth = 1; ctx.stroke(); ctx.fillStyle = '#fff'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.fillText(text, x, y + 0.5); ctx.restore(); }
function ring(p, color, radius = 8) { const q = view.to(p); halo(() => { ctx.beginPath(); ctx.arc(q[0], q[1], radius, 0, 7); ctx.stroke(); }, color, 1.8); }
function label(text, x, y) { ctx.lineWidth = 3.5; ctx.strokeStyle = '#14100cdd'; ctx.strokeText(text, x, y); ctx.fillStyle = '#fff'; ctx.fillText(text, x, y); }
function marker(p, text, status, selected) {
  const q = view.to(p), ex = status === 'extrapolated', r = selected ? 7 : 5.5;
  ctx.save(); ctx.lineWidth = selected ? 2.5 : 1.8; ctx.strokeStyle = '#14100c'; ctx.fillStyle = status === 'disagree' ? '#ff7a62' : ex ? '#f3c453' : '#fff';
  ctx.beginPath(); if (ex) { ctx.moveTo(q[0], q[1] - r - 1.5); ctx.lineTo(q[0] + r + 1.5, q[1] + r); ctx.lineTo(q[0] - r - 1.5, q[1] + r); ctx.closePath(); } else ctx.arc(q[0], q[1], r, 0, 7); ctx.fill(); ctx.stroke();
  if (selected) { ctx.strokeStyle = '#fff'; ctx.lineWidth = 1.2; ctx.setLineDash(ex ? [3, 3] : []); ctx.beginPath(); ctx.arc(q[0], q[1], r + 6, 0, 7); ctx.stroke(); ctx.setLineDash([]); }
  ctx.font = (selected ? '700 ' : '600 ') + '11.5px system-ui'; ctx.textAlign = 'left'; ctx.textBaseline = 'bottom'; label(text + (ex ? ' ⚠ extrap.' : ''), q[0] + 9, q[1] - 7); ctx.restore();
}
function rowMarks(r, id, selected) {
  r.row.forEach((q, i) => {
    const p = view.to(q.at.xyz);
    ctx.save(); ctx.beginPath(); ctx.arc(p[0], p[1], selected ? 4.5 : 3.5, 0, 7); ctx.fillStyle = '#fff'; ctx.strokeStyle = '#14100c'; ctx.lineWidth = 1.6; ctx.fill(); ctx.stroke();
    ctx.font = '600 10px system-ui'; ctx.textAlign = 'left'; ctx.textBaseline = 'bottom';
    if (i === 0) label(id + '.1', p[0] + 5, p[1] - 4); else if (selected && r.row.length <= 40) label(String(i + 1), p[0] + 4, p[1] - 3);
    ctx.restore();
  });
}
function construction(r, faint) {
  (r.offsets || []).forEach((o, i) => {
    if (!faint) for (const line of o.source) { if (line.every(p => p.join() === line[0].join())) ring(line[0], COL[i]); else halo(() => trace(line), COL[i], 5, null, 0.42); }
    halo(() => { for (const line of o.line) trace(line); }, COL[i], faint ? 0.9 : 2, null, faint ? 0.4 : 1);
    if (!faint && o.path.length > 1) { halo(() => trace(o.path), COL[i], 1.2, [2, 4]); const q = view.to(o.path[Math.floor(o.path.length / 2)]); chip(q[0], q[1], fmt(o.distance, 3), COL[i]); }
  });
}
function contourSegments(level) {
  const out = [];
  for (const f of surf.faces) {
    if (f.ext) continue;
    const ends = [];
    for (let k = 0; k < 3; k++) { const a = f.v[k].p, b = f.v[(k + 1) % 3].p; if ((a[2] >= level) !== (b[2] >= level)) { const t = (level - a[2]) / (b[2] - a[2]); ends.push([0, 1, 2].map(i => a[i] + t * (b[i] - a[i]))); } }
    if (ends.length === 2) out.push(ends);
  }
  return out;
}
function arrows() {
  const cell = 46, seen = new Set(), len = 20;
  for (const f of surf.faces) {
    if (f.ext) continue;
    const c = [0, 1, 2].map(k => (f.v[0].p[k] + f.v[1].p[k] + f.v[2].p[k]) / 3), n = f.v[0].n, q = view.to(c), key = Math.round(q[0] / cell) + ',' + Math.round(q[1] / cell);
    const up = n[2] < 0 ? -1 : 1, hx = n[0] * up, hy = n[1] * up, r = Math.hypot(hx, hy);
    if (r < 1e-5 || seen.has(key)) continue;
    seen.add(key);
    const d = len / view.k / 2, ux = hx / r, uy = hy / r, rise = -r / Math.max(Math.abs(n[2]), 0.05);
    const tip = [c[0] + ux * d, c[1] + uy * d, c[2] + rise * d], tail = [c[0] - ux * d, c[1] - uy * d, c[2] - rise * d], b = 0.45 * d;
    halo(() => { trace([tail, tip]); trace([[tip[0] - ux * b - uy * b * 0.6, tip[1] - uy * b + ux * b * 0.6, tip[2]], tip, [tip[0] - ux * b + uy * b * 0.6, tip[1] - uy * b - ux * b * 0.6, tip[2]]]); }, '#fff', 1, null, 0.75);
  }
}
/* Without a surface: the plan of the nodes and connectivity, so the fault can be seen. */
function drawOutline() {
  const pts = M.nodes.map(nodePos).filter(Boolean);
  ctx.textAlign = 'center';
  if (loadedKey && pts.length > 1) {
    const lo = [0, 1].map(k => Math.min(...pts.map(p => p[k]))), hi = [0, 1].map(k => Math.max(...pts.map(p => p[k])));
    const k = Math.min((W - 120) / Math.max(hi[0] - lo[0], 1e-9), (H - 160) / Math.max(hi[1] - lo[1], 1e-9)) * 0.9;
    const to = p => [W / 2 + (p[0] - (lo[0] + hi[0]) / 2) * k, H / 2 - (p[1] - (lo[1] + hi[1]) / 2) * k];
    const badP = new Set(issues.filter(i => i.severity === 'error').map(i => i.patch));
    ctx.lineWidth = 1.2;
    M.patches.forEach((q, i) => {
      const c = q.nodes.map(id => nodePos(nodeById(id))).filter(Boolean).map(to);
      ctx.strokeStyle = css(badP.has(i) ? '--err' : '--muted'); ctx.setLineDash(c.length < q.nodes.length ? [5, 4] : []);
      ctx.beginPath(); c.forEach((p, j) => (j ? ctx.lineTo(...p) : ctx.moveTo(...p))); ctx.closePath(); ctx.stroke();
    });
    ctx.setLineDash([]); ctx.font = '11px system-ui'; ctx.fillStyle = css('--text');
    for (const n of M.nodes) { const p = nodePos(n); if (!p) continue; const q = to(p); ctx.fillRect(q[0] - 2.5, q[1] - 2.5, 5, 5); if (M.nodes.length <= 300) ctx.fillText(n.id, q[0], q[1] + 14); }
  }
  ctx.fillStyle = css('--muted'); ctx.font = '14px system-ui';
  ctx.fillText(loadedKey ? 'The surface cannot be built: see the Check tab.' : M.patches.length ? 'Building the surface…' : 'No surface yet: add or import nodes and patches.', W / 2, H - 52);
}
function draw() {
  if (!W) return;
  ctx.clearRect(0, 0, W, H); ctx.lineJoin = 'round'; chips.length = 0;
  $('stage').classList.toggle('picking', !!(ui.pick || ui.secPick));
  if (!surf) { drawGL(); drawOutline(); $('legend').hidden = true; return; }
  const [a, b] = valueRange();
  view = makeView();
  const levels = [], dz = surf.hi[2] - surf.lo[2], step = dz > 1e-9 * surf.size ? niceStep(dz) : 0;
  if (ui.contours && step) for (let v = Math.ceil(surf.lo[2] / step) * step; v <= surf.hi[2] + 1e-9; v += step) levels.push(v);
  drawGL([a, b], ui.contours ? step : 0);
  if (!gl) { ctx.fillStyle = css('--warn'); ctx.textAlign = 'center'; ctx.fillText('WebGL2 is unavailable: the surface colour cannot be shown.', W / 2, H - 40); }
  if (ui.contours && ui.view === 'plan') { ctx.save(); ctx.font = '600 10px system-ui'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; levels.forEach((v, n) => { if (n % 2) return; const s = contourSegments(v); if (!s.length) return; const q = view.to(s[Math.floor(s.length * 0.62)][0]); label(short(v), q[0], q[1]); }); ctx.restore(); }
  if (ui.arrows) arrows();
  if (ui.mesh) {
    ctx.save(); ctx.strokeStyle = '#14100c'; ctx.globalAlpha = 0.65; ctx.lineWidth = 1.1;
    for (const e of surf.edges) trace(e.points);
    ctx.globalAlpha = 1; ctx.lineWidth = 2; segments(surf.boundary.map(e => [e.a, e.b]));
    ctx.font = '10.5px system-ui'; ctx.textAlign = 'center'; ctx.textBaseline = 'top';
    for (const n of M.nodes) { const p = nodePos(n); if (!p) continue; const q = view.to(p); ctx.fillStyle = '#fff'; ctx.strokeStyle = '#14100c'; ctx.lineWidth = 1.5; ctx.fillRect(q[0] - 2.5, q[1] - 2.5, 5, 5); ctx.strokeRect(q[0] - 2.5, q[1] - 2.5, 5, 5); if (M.nodes.length <= 300) label(n.id, q[0], q[1] + 5); }
    if (ui.view === 'plan' && M.patches.length <= 200) for (const p of M.patches) { const pts = p.nodes.map(id => nodePos(nodeById(id))); if (!pts.every(Boolean) || !pts.length) continue; const q = view.to([0, 1, 2].map(k => pts.reduce((s, v) => s + v[k], 0) / pts.length)); ctx.globalAlpha = 0.75; label(p.id, q[0], q[1] - 6); ctx.globalAlpha = 1; }
    ctx.restore();
  }
  if (ui.hover != null) { const p = nodePos(M.nodes[ui.hover]); if (p) ring(p, '#ffbd70', 11); }
  if (ui.tab === 'curves') for (const c of M.curves) { const data = sourceInfo.get(sourceKey({ source: { type: 'curve', id: c.id }, extend: false })); if (data?.lines) halo(() => data.lines.forEach(trace), '#fff', 1.6, [7, 4]); }
  const sp = M.points.find(p => p.id === ui.sel);
  if (ui.lines === 'all' && !ui.draft) for (const p of M.points) if (p.show && p !== sp) construction(res(p), true);
  if (ui.draft) {
    const r = draftResult();
    if (r) construction(r, false);
    else for (const o of offsetsOf(ui.draft)) { const data = sourceInfo.get(sourceKey(o)); if (data?.lines) data.lines.forEach(line => halo(() => trace(line), '#ff9f43', 4, null, 0.4)); }
    if (ui.pick?.kind === 'source') { const o = offsetsOf(ui.draft)[ui.pick.index]; if (o?.source.type === 'path') o.source.nodes.forEach(id => { const p = nodePos(nodeById(id)); if (p) ring(p, COL[ui.pick.index], 9); }); }
  } else if (sp && sp.show && ui.lines !== 'none') construction(res(sp), false);
  if (ui.section && ui.view === 'plan') { const z = surf.hi[2], line = [[...ui.section.a, z], [...ui.section.b, z]]; halo(() => trace(line), '#fff', 1, [10, 4, 2, 4], 0.8); line.forEach((p, i) => { const q = view.to(p); chip(q[0], q[1], i ? 'S′' : 'S', '#fff'); }); }
  for (const p of M.points) {
    const r = res(p);
    if (!p.show || (ui.draft && ui.editing === p.id)) continue;
    if (r.at) marker(r.at.xyz, p.id, r.status, p.id === ui.sel && !ui.draft);
    if (r.row?.length) rowMarks(r, p.id, p.id === ui.sel && !ui.draft);
  }
  const d = draftResult();
  if (d?.at) marker(d.at.xyz, ui.draft.id + ' preview', d.status, true);
  if (d?.row?.length) rowMarks(d, ui.draft.id, true);
  const active = ui.draft ? d : sp && res(sp);
  active?.candidates?.forEach((c, i) => { const q = view.to(c); ring(c, '#fff', 5); chip(q[0] + 14, q[1] - 12, String.fromCharCode(66 + i) + ' ?', '#fff'); });
  /* legend and footer */
  $('legend').hidden = false;
  const stops = [0, 0.25, 0.5, 0.75, 1].map(t => `rgb(${ramp(t)}) ${t * 100}%`).join(',');
  const f = v => (ui.colorBy === 'z' ? fmt(v, M.unit === 'mm' ? 2 : 3) : ui.colorBy === 'slope' ? v.toFixed(2) + '°' : v.toFixed(4));
  $('legendBody').innerHTML = `<div class="sub" style="margin-bottom:5px">${ui.colorBy === 'z' ? 'Z (' + M.unit + ')' : ui.colorBy === 'slope' ? 'degrees from XY' : 'rise / run'}</div><div class="row" style="flex-wrap:nowrap;gap:0"><div class="bar" style="background:linear-gradient(to top,${stops})"></div><div class="ticks">${[1, 0.75, 0.5, 0.25, 0].map(t => `<span>${f(a + t * (b - a))}</span>`).join('')}</div></div>${ui.contours && levels.length > 1 ? `<div class="sub" style="margin-top:5px">Z contour ${short(step)}</div>` : ''}`;
  $('foot').innerHTML = (ui.view === 'plan' ? '<span>Drag pan · wheel zoom · double-click probe</span>' : `<span>Drag orbit · Shift-drag pan · Z × ${ui.exag}</span>`) + (M.settings.extrapolate ? '<span>▨ extrapolated</span>' : '') + '<span><span class="swatch" style="color:#ff9f43;border-top-width:5px;opacity:.45"></span>measured from</span><span><span class="swatch" style="color:#ff9f43"></span>offset line</span><span>··· measured path</span>' + (surf.oneSided ? '<span>⚠ surface has no consistent top side: check left / right</span>' : '');
}

/* ---------- picking ---------- */
function surfaceAt(x, y) {
  if (!surf || !view) return null;
  let best = null;
  for (const f of surf.faces) {
    if (f.ext && (!M.settings.extrapolate || Math.max(f.v[0].out, f.v[1].out, f.v[2].out) > M.settings.margin * 1.05)) continue;
    const [a, b, c] = f.v.map(v => view.to(v.p));
    const den = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if (Math.abs(den) < 1e-9) continue;
    const s = ((x - a[0]) * (c[1] - a[1]) - (y - a[1]) * (c[0] - a[0])) / den, t = ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])) / den;
    if (s < -1e-6 || t < -1e-6 || s + t > 1 + 1e-6) continue;
    const w = [1 - s - t, s, t], depth = w[0] * a[2] + w[1] * b[2] + w[2] * c[2] + (f.ext ? 1e9 : 0);
    if (best && depth >= best.depth) continue;
    const mix = get => [0, 1, 2].map(k => w[0] * get(f.v[0])[k] + w[1] * get(f.v[1])[k] + w[2] * get(f.v[2])[k]);
    best = { depth, p: mix(v => v.p), n: mix(v => v.n), out: w[0] * f.v[0].out + w[1] * f.v[1].out + w[2] * f.v[2].out, patch: M.patches[f.patch]?.id };
  }
  return best;
}
function segmentPixels(x, y, a, b) { const dx = b[0] - a[0], dy = b[1] - a[1], l = dx * dx + dy * dy, t = l ? Math.max(0, Math.min(1, ((x - a[0]) * dx + (y - a[1]) * dy) / l)) : 0; return Math.hypot(x - a[0] - t * dx, y - a[1] - t * dy); }
function polylinePixels(x, y, points) { const q = points.map(view.to); let best = Infinity; for (let i = 1; i < q.length; i++) best = Math.min(best, segmentPixels(x, y, q[i - 1], q[i])); return best; }
function nearest(list, distance, limit) { let best = null; for (const item of list) { const d = distance(item); if (d < limit) { limit = d; best = item; } } return best; }
const nodeAt = (x, y) => nearest(M.nodes.filter(nodePos), n => { const q = view.to(nodePos(n)); return Math.hypot(q[0] - x, q[1] - y); }, 9);
const edgeAt = (x, y) => nearest(surf.edges, e => polylinePixels(x, y, e.points), 9);
const curveAt = (x, y) => nearest(M.curves, c => { const data = sourceInfo.get(sourceKey({ source: { type: 'curve', id: c.id }, extend: false })); return data?.lines ? Math.min(...data.lines.map(l => polylinePixels(x, y, l))) : Infinity; }, 10);
/* Grow the node chain with a clicked edge: join at whichever end of the chain it touches or is nearer. */
function chainEdge(nodes, a, b) {
  const first = nodes[0], last = nodes[nodes.length - 1];
  if (!nodes.length) return [a, b];
  if (last === a) return [...nodes, b];
  if (last === b) return [...nodes, a];
  if (first === a) return [b, ...nodes];
  if (first === b) return [a, ...nodes];
  const from = nodePos(nodeById(last)), d = id => { const p = nodePos(nodeById(id)); return from && p ? Math.hypot(...[0, 1, 2].map(k => p[k] - from[k])) : 0; };
  return d(a) <= d(b) ? [...nodes, a, b] : [...nodes, b, a];
}
function pickOnMap(x, y, add) {
  if (ui.pick.kind === 'curve-edge') {
    const e = edgeAt(x, y); if (!e) return;
    ui.pick = null;
    if (M.edges.some(q => (q.a === e.a && q.b === e.b) || (q.a === e.b && q.b === e.a))) { toast('That edge is already curved: edit it in the list.'); render(); return; }
    const a = nodePos(nodeById(e.a)), b = nodePos(nodeById(e.b));
    commit(() => M.edges.push({ a: e.a, b: e.b, kind: 'arc', through: [[0, 1, 2].map(k => +((a[k] + b[k]) / 2 + (k === 2 ? modelSize() * 0.02 : 0)).toFixed(dec()))] }));
    return;
  }
  const d = ui.draft; if (!d) { ui.pick = null; return; }
  if (ui.pick.kind === 'piece') { const at = surfaceAt(x, y); if (at) { d.near = at.p; ui.pick = null; render(); recompute(); } return; }
  const o = offsetsOf(d)[ui.pick.index]; if (!o) { ui.pick = null; return; }
  const node = nodeAt(x, y), edge = edgeAt(x, y), curve = curveAt(x, y), s = o.source;
  if (s.type === 'cut') { const at = surfaceAt(x, y); const p = node ? nodePos(node) : at?.p; if (!p) return; s.value = +p[s.axis].toFixed(dec()); }
  else if (node && s.type === 'node') s.id = node.id;
  else if (node && s.type === 'path') { s.nodes = add || s.nodes.length === 1 ? (s.nodes[s.nodes.length - 1] === node.id ? s.nodes : [...s.nodes, node.id]) : [node.id]; }
  else if (curve && s.type === 'curve') s.id = curve.id;
  else if (edge) o.source = { type: 'path', nodes: add && s.type === 'path' ? chainEdge(s.nodes, edge.a, edge.b) : [edge.a, edge.b] };
  else if (curve) o.source = { type: 'curve', id: curve.id };
  else if (node) o.source = { type: 'node', id: node.id };
  else { toast('Nothing to pick there: click an edge, a node or a curve.'); return; }
  d.near = null; render(); recompute();
}
function useCandidate(p, c) { if (p.method === 'xy') p.z_near = c[2]; else p.near = c; }

/* ---------- section ---------- */
function renderSection() {
  const el = $('section');
  if (!ui.section || !surf) { el.innerHTML = ''; return; }
  const head = `<div class="head"><strong>Section S–S′</strong><span class="sub">Z against distance along the plan line · vertical scale stretched · every layer shown</span><span class="spacer"></span><button class="ghost" data-act="secClose">Close</button></div>`;
  if (!sectionData) { el.innerHTML = head + '<div class="body sub">Reading…</div>'; return; }
  const { samples, length } = sectionData.data, all = samples.flatMap(s => s.sheets.map(q => q.z));
  if (!all.length) { el.innerHTML = head + '<div class="body sub">That line does not cross the surface.</div>'; return; }
  const w = Math.max(480, $('stage').clientWidth - 20), h = 150, l = 58, r = 12, t = 26, bottom = 22;
  let z0 = Math.min(...all), z1 = Math.max(...all); const pad = (z1 - z0) * 0.12 || 0.1; z0 -= pad; z1 += pad;
  const X = v => l + v / (length || 1) * (w - l - r), Y = v => t + (z1 - v) / (z1 - z0) * (h - t - bottom);
  let g = '';
  for (let i = 0; i <= 3; i++) { const v = z0 + (z1 - z0) * i / 3; g += `<line x1="${l}" x2="${w - r}" y1="${Y(v)}" y2="${Y(v)}" stroke="var(--soft)"/><text x="${l - 6}" y="${Y(v) + 3}" text-anchor="end">${fmt(v, 3)}</text>`; }
  let solid = '', dashed = '', lastPatch = null, lastLabel = -100;
  for (let i = 1; i < samples.length; i++) {
    for (const q of samples[i].sheets) {
      const p = nearest(samples[i - 1].sheets, s => Math.abs(s.z - q.z) + (s.patch === q.patch ? 0 : (z1 - z0) * 0.02), (z1 - z0) * 0.25);
      if (!p) continue;
      const seg = `M${X(samples[i - 1].s).toFixed(1)} ${Y(p.z).toFixed(1)}L${X(samples[i].s).toFixed(1)} ${Y(q.z).toFixed(1)}`;
      if (q.ext) dashed += seg; else solid += seg;
    }
    const top = samples[i].sheets[0];
    if (top && top.patch !== lastPatch) { lastPatch = top.patch; const x = X(samples[i].s); g += `<line x1="${x}" x2="${x}" y1="${t - 6}" y2="${h - bottom}" stroke="var(--line)" stroke-dasharray="3 3"/>`; if (x - lastLabel > 30) { lastLabel = x; g += `<text x="${x + 3}" y="14" style="fill:var(--text)">${top.ext ? '⚠ ' : ''}${esc(top.patch)}</text>`; } }
  }
  el.innerHTML = head + `<div class="body"><svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" font-size="10" fill="var(--muted)">${g}<path d="${solid}" fill="none" stroke="var(--accent)" stroke-width="2"/><path d="${dashed}" fill="none" stroke="var(--warn)" stroke-width="2" stroke-dasharray="5 4"/><text x="${l}" y="${h - 7}">0</text><text x="${w - r}" y="${h - 7}" text-anchor="end">${fmt(length, 3)} ${M.unit}</text></svg></div>`;
}

/* ---------- render ---------- */
function render() {
  if (!M) return;
  document.querySelectorAll('[data-unit]').forEach(b => b.setAttribute('aria-pressed', b.dataset.unit === M.unit));
  document.querySelectorAll('[data-view]').forEach(b => b.setAttribute('aria-pressed', b.dataset.view === ui.view));
  document.querySelectorAll('[data-u]').forEach(e => { e.textContent = M.unit; });
  if (document.activeElement !== $('margin')) $('margin').value = short(M.settings.margin);
  $('extrap').checked = M.settings.extrapolate; $('exagWrap').style.display = ui.view === '3d' ? '' : 'none'; $('secBtn').hidden = ui.view !== 'plan';
  $('undo').disabled = !undoStack.length; $('redo').disabled = !redoStack.length;
  /* Rebuilding a panel must not steal the field being typed in. */
  const a = document.activeElement, focus = a && (a.closest('#left') || a.closest('#right')) ? { root: a.closest('#left') ? 'left' : 'right', data: JSON.stringify(a.dataset), id: a.id, tag: a.tagName, start: a.selectionStart, end: a.selectionEnd, value: a.value } : null;
  renderLeft(); renderRight(); renderTable(); renderSteps(); renderSection(); draw();
  if (focus) {
    const el = focus.id ? $(focus.id) : [...$(focus.root).querySelectorAll(focus.tag)].find(e => JSON.stringify(e.dataset) === focus.data);
    if (el) { if ((el.tagName === 'INPUT' && el.type === 'text') || el.tagName === 'TEXTAREA') { el.value = focus.value; el.focus(); try { el.setSelectionRange(focus.start, focus.end); } catch { /* not a text field */ } } else el.focus(); }
  }
}

/* ---------- events: header, view ---------- */
$('unitSeg').addEventListener('click', e => { const u = e.target.dataset.unit; if (u && u !== M.unit) call({ op: 'convert', project: M, unit: u }).then(r => { ui.draft = null; ui.pick = null; ui.section = null; commitProject(r.project); }).catch(report); });
$('theme').onclick = () => { const light = document.documentElement.dataset.theme !== 'light'; document.documentElement.dataset.theme = light ? 'light' : 'dark'; $('theme').textContent = light ? 'Dark' : 'Light'; try { localStorage.setItem('theme', light ? 'light' : 'dark'); } catch { /* storage off */ } render(); };
$('newBtn').onclick = () => { commitProject({ schema: 1, name: '', revision: '', unit: M.unit, nodes: [], patches: [], edges: [], curves: [], points: [], settings: clone(M.settings) }); filePath = null; savedText = null; ui.draft = null; ui.tab = 'nodes'; render(); toast('New empty project.'); };
$('openBtn').onclick = () => openProject().catch(report);
$('saveBtn').onclick = () => saveProject(false).catch(report);
$('saveAsBtn').onclick = () => saveProject(true).catch(report);
$('undo').onclick = () => travel(undoStack, redoStack);
$('redo').onclick = () => travel(redoStack, undoStack);
$('toastUndo').onclick = () => { travel(undoStack, redoStack); $('toast').hidden = true; };
document.querySelector('.tabs').addEventListener('click', e => { const b = e.target.closest('[data-tab]'); if (b) { ui.tab = b.dataset.tab; render(); } });
document.querySelector('.steps').addEventListener('click', e => { const b = e.target.closest('[data-step]'); if (!b) return; const s = b.dataset.step; if (s === 'nodes') ui.tab = 'nodes'; if (s === 'check') ui.tab = 'check'; if (s === 'locate') { startDraft(); return; } if (s === 'export') { openExport().catch(report); return; } render(); });
$('viewSeg').addEventListener('click', e => { const v = e.target.dataset.view; if (v) { ui.view = v; ui.zoom = 1; ui.pan = [0, 0]; ui.secPick = null; render(); } });
$('colorBy').onchange = e => { ui.colorBy = e.target.value; draw(); };
document.addEventListener('pointerdown', e => { if (!$('layers').contains(e.target)) $('layers').open = false; });
for (const k of ['contours', 'arrows', 'mesh']) $(k).onchange = e => { ui[k] = e.target.checked; draw(); };
$('lines').onchange = e => { ui.lines = e.target.value; draw(); };
$('extrap').onchange = e => commit(() => { M.settings.extrapolate = e.target.checked; });
$('margin').onchange = e => { const v = numberOr(e.target); if (!(v >= 0)) { render(); return; } commit(() => { M.settings.margin = v; }); };
$('exag').oninput = e => { ui.exag = +e.target.value; $('exagOut').textContent = ui.exag; draw(); };
$('fit').onclick = () => { ui.zoom = 1; ui.pan = [0, 0]; ui.az = -0.7; ui.el = 0.78; draw(); };
function showSection() { sectionData = null; render(); recompute(); }
$('secBtn').onclick = () => { if (!surf) return; if (!ui.section && !ui.secPick) { const lo = surf.lo, w = surf.hi[0] - lo[0], h = surf.hi[1] - lo[1]; ui.section = { a: [lo[0] + 0.012 * w, lo[1] + 0.22 * h], b: [lo[0] + 0.988 * w, lo[1] + 0.66 * h] }; showSection(); } else { ui.secPick = []; render(); } };
$('section').addEventListener('click', e => { if (e.target.dataset.act === 'secClose') { ui.section = null; ui.secPick = null; render(); } });
$('tableToggle').onclick = () => { ui.table = !ui.table; renderTable(); };
$('tableBody').addEventListener('click', e => { const id = e.target.dataset.show; if (id) { commit(() => { M.points.find(q => q.id === id).show = e.target.checked; }); return; } const r = e.target.closest('tr[data-point]'); if (r) { ui.sel = r.dataset.point; render(); } });

/* ---------- events: geometry ---------- */
function renameNode(i, to) {
  const old = M.nodes[i].id;
  M.nodes[i].id = to;
  if (M.nodes.some(n => n.id === old)) return;
  const swap = x => (x === old ? to : x);
  M.patches.forEach(p => { p.nodes = p.nodes.map(swap); });
  M.edges.forEach(e => { e.a = swap(e.a); e.b = swap(e.b); });
  for (const p of M.points) for (const o of offsetsOf(p)) { if (o.source.type === 'path') o.source.nodes = o.source.nodes.map(swap); if (o.source.type === 'node') o.source.id = swap(o.source.id); }
}
function nextNodeId() { let n = Math.max(0, ...M.nodes.map(q => parseInt(q.id, 10)).filter(Number.isFinite)) + 1; while (nodeById(String(n))) n++; return String(n); }
function freeId(prefix, list) { let n = 1; while (list.some(q => q.id === prefix + n)) n++; return prefix + n; }
$('left').addEventListener('change', e => {
  const t = e.target, d = t.dataset;
  if (d.node != null) {
    if (d.k === 'id') { const v = t.value.trim(); if (!v) { render(); return; } commit(() => renameNode(+d.node, v)); }
    else { const v = numberOr(t); commit(() => { M.nodes[d.node][d.k] = Number.isFinite(v) ? v : null; }); }
  } else if (d.patch != null) commit(() => { const p = M.patches[d.patch]; if (d.k === 'id') p.id = t.value.trim() || p.id; else { const n = [0, 1, 2, 3].map(j => p.nodes[j] ?? ''); n[+d.k] = t.value.trim(); p.nodes = n.filter(v => v !== ''); } });
  else if (d.rule != null) commit(() => { M.patches[d.rule].rule = t.value; });
  else if (d.edge != null) commit(() => { const q = M.edges[d.edge]; q[d.k] = t.value; if (d.k === 'kind' && t.value === 'arc') q.through = q.through.slice(0, 1); });
  else if (d.through != null) {
    const rows = t.value.trim().split(/\n+/).filter(Boolean).map(l => l.trim().split(/[,\t; ]+/).filter(Boolean).map(Number));
    if (rows.some(r => r.length !== 3 || r.some(v => !Number.isFinite(v)))) { t.classList.add('bad'); toast('Edge not changed: each line needs numeric X, Y, Z.'); return; }
    commit(() => { M.edges[d.through].through = rows; });
  } else if (d.cname != null) commit(() => { M.curves[d.cname].name = t.value; });
  else if (d.cpts != null) call({ op: 'curve', text: t.value.replace(/^\s*([^\n\t,;]+) +([^\n\t,;]+)$/gm, '$1,$2') }).then(r => { if (r.errors.length) { t.classList.add('bad'); toast('Curve not changed: line ' + r.errors[0].line + '. ' + r.errors[0].message); return; } commit(() => { M.curves[d.cpts].points = r.points; }); }).catch(report);
});
$('left').addEventListener('paste', e => {
  const t = e.target, d = t.dataset; if (d.node == null) return;
  const text = e.clipboardData.getData('text'); if (!/[\t\n]/.test(text.trim())) return;
  e.preventDefault();
  const rows = text.trim().split(/\r?\n/).map(r => r.split(/\t|,/).map(c => c.trim())), keys = ['id', 'x', 'y', 'z'], c0 = keys.indexOf(d.k);
  if (rows.some(r => r.some((v, j) => keys[c0 + j] !== 'id' && (v === '' || !Number.isFinite(Number(v)))))) { toast('Paste rejected: not all coordinate cells are numbers.'); return; }
  commit(() => rows.forEach((r, i) => { const k = +d.node + i; if (!M.nodes[k]) M.nodes[k] = { id: nextNodeId(), x: null, y: null, z: null }; r.forEach((v, j) => { const key = keys[c0 + j]; if (key === 'id') renameNode(k, v); else if (key) M.nodes[k][key] = Number(v); }); }));
  toast('Pasted ' + rows.length + ' rows.');
});
$('left').addEventListener('click', e => {
  const t = e.target.closest('button'); if (!t) return;
  const d = t.dataset;
  if (d.delnode != null) { const n = M.nodes[d.delnode], use = M.patches.filter(p => p.nodes.includes(n.id)).length; commit(() => M.nodes.splice(+d.delnode, 1)); toast('Node ' + n.id + ' deleted' + (use ? '; ' + use + ' patch(es) now need fixing' : '') + '.'); }
  if (d.delpatch != null) { const id = M.patches[d.delpatch].id; commit(() => M.patches.splice(+d.delpatch, 1)); toast('Patch ' + id + ' deleted.'); }
  if (d.deledge != null) commit(() => M.edges.splice(+d.deledge, 1));
  if (d.delcurve != null) { const id = M.curves[d.delcurve].id; commit(() => M.curves.splice(+d.delcurve, 1)); toast('Curve ' + id + ' deleted; points using it stay listed.'); }
  if (d.fix != null) call({ op: 'fix', project: M, fix: issues[+d.fix].fix }).then(r => commitProject(r.project)).catch(report);
  if (d.act === 'addNode') commit(() => M.nodes.push({ id: nextNodeId(), x: null, y: null, z: null }));
  if (d.act === 'addPatch') commit(() => M.patches.push({ id: freeId('P', M.patches), nodes: [], rule: 'ruled' }));
  if (d.act === 'addEdge') { const [a, b] = firstEdge(); const pa = nodePos(nodeById(a)), pb = nodePos(nodeById(b)); if (!pa || !pb) { toast('Add patches first.'); return; } commit(() => M.edges.push({ a, b, kind: 'arc', through: [[0, 1, 2].map(k => +((pa[k] + pb[k]) / 2 + (k === 2 ? modelSize() * 0.02 : 0)).toFixed(dec()))] })); }
  if (d.act === 'pickEdge') { ui.pick = ui.pick ? null : { kind: 'curve-edge' }; render(); }
  if (d.act === 'addCurve') { const x = middle(0), y = middle(1), s = nice(modelSize() * 0.1); commit(() => M.curves.push({ id: freeId('C', M.curves), name: 'New curve', points: [{ x: x - s, y, z: null }, { x: x + s, y, z: null }] })); }
  if (d.act === 'import') openImport();
  if (d.act === 'sample') call({ op: 'sample' }).then(r => commitProject(r.project)).catch(report);
});
$('left').addEventListener('focusin', e => { const d = e.target.dataset; ui.hover = d.node != null ? +d.node : null; draw(); });
$('left').addEventListener('focusout', () => { ui.hover = null; draw(); });

/* ---------- events: points ---------- */
function startDraft(p) { ui.draft = p ? clone(p) : newDraft(); ui.editing = p ? p.id : null; draftRes = null; ui.pick = null; $('right').scrollTop = 0; render(); recompute(); }
function endDraft() { ui.draft = null; ui.editing = null; draftRes = null; ui.pick = null; }
function redraft() { render(); recompute(); }
$('right').addEventListener('input', e => { if (e.target.id === 'dname' && ui.draft) ui.draft.name = e.target.value; });
$('right').addEventListener('change', e => {
  const t = e.target, d = t.dataset, dr = ui.draft; if (!dr || t.id === 'dname') return;
  if (d.xy) { const v = numberOr(t); dr[d.xy] = Number.isFinite(v) ? v : d.xy === 'z_near' ? null : NaN; redraft(); return; }
  if (d.row) {
    if (d.row === 'reverse') dr.reverse = t.checked; else if (d.row === 'count') dr.count = Math.max(0, Math.round(numberOr(t) || 0)); else dr[d.row] = numberOr(t);
    redraft(); return;
  }
  if (d.o == null) return;
  const o = offsetsOf(dr)[d.o], s = o.source;
  if (d.k === 'type') {
    if (t.value.startsWith('cut')) { const axis = +t.value[3]; o.source = { type: 'cut', axis, value: middle(axis) }; }
    else o.source = t.value === 'path' ? { type: 'path', nodes: firstEdge() } : t.value === 'curve' ? { type: 'curve', id: M.curves[0]?.id } : { type: 'node', id: M.nodes[0]?.id };
  } else if (d.k === 'distance') o.distance = numberOr(t);
  else if (d.k === 'side') o.side = +t.value;
  else if (d.k === 'extend') o.extend = t.checked;
  else if (d.k === 'append') { if (t.value && s.nodes[s.nodes.length - 1] !== t.value) s.nodes.push(t.value); }
  else if (d.k === 'value') s.value = numberOr(t);
  else if (d.k === 'id') s.id = t.value;
  dr.near = null; redraft();
});
$('right').addEventListener('click', e => {
  const b = e.target.closest('button'), card = e.target.closest('[data-point]');
  if (b) {
    const d = b.dataset, p = M.points.find(q => q.id === ui.sel);
    if (d.candidate != null) {
      if (d.for === 'draft') { useCandidate(ui.draft, draftResult().candidates[+d.candidate]); redraft(); }
      else { const q = M.points.find(x => x.id === d.for), c = res(q).candidates[+d.candidate]; commit(() => useCandidate(q, c)); }
      return;
    }
    if (d.method) { if (ui.draft.method !== d.method) { ui.draft = withMethod(ui.draft, d.method); ui.pick = null; redraft(); } return; }
    if (d.picksource != null) { const i = +d.picksource; ui.pick = ui.pick?.kind === 'source' && ui.pick.index === i ? null : { kind: 'source', index: i }; M.curves.forEach(c => info({ source: { type: 'curve', id: c.id }, extend: false, distance: 0, side: 1 })); render(); return; }
    if (d.unchain != null) { const [i, j] = d.unchain.split(':').map(Number); offsetsOf(ui.draft)[i].source.nodes.splice(j, 1); ui.draft.near = null; redraft(); return; }
    if (d.spacing) { if (d.spacing === 'pitch') ui.draft.pitch = nice(modelSize() * 0.04); else ui.draft.pitch = null; redraft(); return; }
    switch (d.act) {
      case 'new': startDraft(); break;
      case 'cancel': endDraft(); render(); break;
      case 'addOffset': ui.draft.offsets.push(newOffset({ type: 'node', id: M.nodes[0]?.id })); redraft(); break;
      case 'delOffset': ui.draft.offsets.pop(); ui.pick = null; redraft(); break;
      case 'pickPiece': ui.pick = ui.pick ? null : { kind: 'piece' }; render(); break;
      case 'clearNear': ui.draft.near = null; redraft(); break;
      case 'save': {
        const draft = ui.draft, editing = ui.editing, solved = draftRes;
        endDraft();
        if (solved) results.set(draft.id, solved);
        commit(() => { const i = M.points.findIndex(q => q.id === editing); if (i >= 0) M.points[i] = draft; else M.points.push(draft); ui.sel = draft.id; });
        break;
      }
      case 'edit': startDraft(p); break;
      case 'dup': commit(() => { const c = clone(p); c.id = nextPointId(); c.name = (p.name ? p.name + ' ' : '') + 'copy'; M.points.push(c); ui.sel = c.id; }); break;
      case 'eye': commit(() => { p.show = !p.show; }); break;
      case 'del': { const id = p.id; commit(() => { M.points = M.points.filter(q => q !== p); }); toast(id + ' deleted.'); break; }
      case 'showAll': commit(() => M.points.forEach(q => { q.show = true; })); break;
      case 'hideAll': commit(() => M.points.forEach(q => { q.show = false; })); break;
    }
    return;
  }
  if (card && !e.target.closest('input,select,textarea,.rowlist')) { ui.sel = card.dataset.point; render(); }
});
$('right').addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.dataset.point) { ui.sel = e.target.dataset.point; render(); } });

/* ---------- events: map ---------- */
let drag = null;
cv.addEventListener('pointerdown', e => { drag = { x: e.offsetX, y: e.offsetY, x0: e.offsetX, y0: e.offsetY }; try { cv.setPointerCapture(e.pointerId); } catch { /* no capture */ } });
cv.addEventListener('pointerup', e => {
  const click = drag && Math.hypot(e.offsetX - drag.x0, e.offsetY - drag.y0) < 4; drag = null;
  if (!click || !surf) return;
  const x = e.offsetX, y = e.offsetY;
  if (ui.secPick && ui.view === 'plan') { ui.secPick.push(view.from(x, y)); if (ui.secPick.length === 2) { ui.section = { a: ui.secPick[0], b: ui.secPick[1] }; ui.secPick = null; showSection(); } else render(); return; }
  if (ui.pick) { pickOnMap(x, y, e.shiftKey); return; }
  const sp = ui.draft || M.points.find(p => p.id === ui.sel), r = ui.draft ? draftResult() : sp && res(sp);
  const c = r?.candidates && nearest(r.candidates, q => { const s = view.to(q); return Math.hypot(s[0] - x, s[1] - y); }, 12);
  if (c) { if (ui.draft) { useCandidate(ui.draft, c); redraft(); } else commit(() => useCandidate(sp, c)); return; }
  const hits = M.points.filter(p => p.show).flatMap(p => { const q = res(p); return [...(q.at ? [[p.id, q.at.xyz]] : []), ...(q.row || []).map(s => [p.id, s.at.xyz])]; });
  const hit = nearest(hits, h => { const s = view.to(h[1]); return Math.hypot(s[0] - x, s[1] - y); }, 14);
  if (hit) { ui.sel = hit[0]; render(); }
});
cv.addEventListener('pointercancel', () => { drag = null; });
cv.addEventListener('pointermove', e => {
  if (!surf) return;
  if (drag) { const dx = e.offsetX - drag.x, dy = e.offsetY - drag.y; drag.x = e.offsetX; drag.y = e.offsetY; if (ui.view === '3d' && !e.shiftKey) { ui.az += dx * 0.008; ui.el = Math.max(0.05, Math.min(1.55, ui.el + dy * 0.008)); } else { ui.pan[0] += dx; ui.pan[1] += dy; } draw(); return; }
  const at = surfaceAt(e.offsetX, e.offsetY);
  $('readout').hidden = !at;
  if (!at) return;
  const slope = Math.acos(Math.min(1, Math.abs(at.n[2]) / (Math.hypot(...at.n) || 1))) * 180 / Math.PI;
  $('readout').innerHTML = `<b>X ${fmt(at.p[0], 3)} · Y ${fmt(at.p[1], 3)} · Z ${fmt(at.p[2], 3)}</b> ${M.unit}<br><span class="sub">${esc(at.patch)} · taper ${slope.toFixed(2)}° · ${taperText(slope)} · approximate readout</span>${at.out > 1e-4 ? `<br><span style="color:var(--warn)">⚠ extrapolated ${fmt(at.out, 2)} past edge</span>` : ''}`;
});
cv.addEventListener('pointerleave', () => { $('readout').hidden = true; });
cv.addEventListener('dblclick', e => {
  if (!surf || ui.secPick || ui.pick) return;
  const at = surfaceAt(e.offsetX, e.offsetY); if (!at) return;
  const d = newDraft('xy'); d.x = +at.p[0].toFixed(dec()); d.y = +at.p[1].toFixed(dec()); d.z_near = +at.p[2].toFixed(dec());
  ui.draft = d; ui.editing = null; draftRes = null; $('right').scrollTop = 0; redraft();
});
cv.addEventListener('wheel', e => { e.preventDefault(); if (!surf) return; const f = Math.exp(-e.deltaY * 0.0012), z = Math.max(0.3, Math.min(40, ui.zoom * f)), k = z / ui.zoom, cx = (W - (ui.view === 'plan' ? 120 : 60)) / 2, cy = H / 2 + (ui.view === 'plan' ? 14 : 0); ui.pan = [(ui.pan[0] + cx - e.offsetX) * k + e.offsetX - cx, (ui.pan[1] + cy - e.offsetY) * k + e.offsetY - cy]; ui.zoom = z; draw(); }, { passive: false });
document.addEventListener('keydown', e => {
  const mod = e.ctrlKey || e.metaKey, key = e.key.toLowerCase();
  if (mod && key === 's') { e.preventDefault(); saveProject(e.shiftKey).catch(report); return; }
  if (mod && key === 'o') { e.preventDefault(); openProject().catch(report); return; }
  if (e.key === 'Escape' && (ui.pick || ui.secPick)) { ui.pick = null; ui.secPick = null; render(); return; }
  if (/INPUT|TEXTAREA|SELECT/.test(e.target.tagName)) return;
  if (mod && key === 'z') { e.preventDefault(); if (e.shiftKey) travel(redoStack, undoStack); else travel(undoStack, redoStack); }
});

/* ---------- import ---------- */
let imported = null, impT = null, impRun = 0;
function openImport() { impCheck().catch(report); $('importDlg').showModal(); }
async function impCheck() {
  const me = ++impRun, unit = $('impUnit').value, nodes = $('impN').value, patches = $('impP').value, empty = !nodes.trim() && !patches.trim();
  imported = null; $('impGo').disabled = true;
  if (empty || !unit) { $('impReport').innerHTML = !empty ? '<div class="note err">Choose the units of these numbers. They are never guessed.</div>' : ''; $('impSum').textContent = empty ? 'Paste or choose a file.' : ''; return; }
  const r = await call({ op: 'import', project: M, unit, mode: $('impMode').value, nodes, patches });
  if (me !== impRun) return;
  let h = r.errors.map(e => `<div class="note err">${e.table === 'nodes' ? 'Nodes' : 'Patches'} line ${e.line}: ${esc(e.message)}</div>`).join('');
  h += r.issues.filter(i => i.severity !== 'info').map(i => `<div class="note ${i.severity === 'error' ? 'err' : 'warn'}">${esc(i.title)}. ${esc(i.text)}</div>`).join('');
  if (r.project) { imported = r.project; if (!r.issues.some(i => i.severity === 'error')) h += `<div class="note ok">Ready: ${r.nodes} nodes, ${r.patches} patches. Existing points are kept and re-solved.</div>`; }
  $('impReport').innerHTML = h; $('impSum').textContent = `${r.nodes} node rows · ${r.patches} patch rows · ${r.errors.length} unreadable`; $('impGo').disabled = !imported;
}
$('importBtn').onclick = openImport;
for (const id of ['impN', 'impP', 'impUnit', 'impMode']) $(id).addEventListener('input', () => { clearTimeout(impT); $('impGo').disabled = true; impT = setTimeout(() => impCheck().catch(report), 250); });
for (const [f, t] of [['fileN', 'impN'], ['fileP', 'impP']]) $(f).onchange = async e => { if (e.target.files[0]) { $(t).value = await e.target.files[0].text(); impCheck().catch(report); } };
$('impFill').onclick = () => { $('impUnit').value = M.unit; $('impN').value = 'ID,X,Y,Z\n' + M.nodes.map(n => [n.id, short(n.x), short(n.y), short(n.z)].join(',')).join('\n'); $('impP').value = 'ID,N1,N2,N3,N4\n' + M.patches.map(p => [p.id, ...p.nodes].join(',')).join('\n'); impCheck().catch(report); };
$('impGo').onclick = () => { const p = imported; if (!p) return; $('importDlg').close(); endDraft(); ui.zoom = 1; ui.pan = [0, 0]; ui.section = null; commitProject(p); toast('Imported ' + p.nodes.length + ' nodes.'); };

/* ---------- export ---------- */
const exportOptions = () => ({ decimals: +$('expDec').value, normal: $('expNormal').checked, definition: $('expDef').checked });
async function fillExport() {
  $('expText').value = 'Solving…'; $('expSave').disabled = $('expCopy').disabled = true;
  const { csv } = await call({ op: 'export', project: M, options: exportOptions() });
  $('expText').value = csv; $('expSave').disabled = $('expCopy').disabled = false;
  const flagged = M.points.filter(p => res(p).status !== 'ok').length;
  $('expSum').textContent = flagged ? flagged + ' point(s) are flagged or still solving. Review before release.' : 'All points on the surface.';
}
async function openExport() { $('exportDlg').showModal(); await fillExport(); }
$('exportBtn').onclick = () => openExport().catch(report);
for (const id of ['expDec', 'expNormal', 'expDef']) $(id).onchange = () => fillExport().catch(report);
async function copy(text, say, field) { try { await navigator.clipboard.writeText(text); say.textContent = 'Copied.'; } catch { field?.select(); say.textContent = 'Press Ctrl/Cmd+C to copy.'; } }
$('expCopy').onclick = () => copy($('expText').value, $('expSum'), $('expText'));
$('expSave').onclick = () => call({ op: 'host.save', kind: 'csv', text: $('expText').value, path: null, name: 'surface-points.csv' }).then(f => { if (!f.cancelled) $('expSum').textContent = 'Saved ' + f.path; }).catch(report);

/* ---------- revision compare ---------- */
let comparison = null;
async function openCompare() {
  const f = await call({ op: 'host.open', kind: 'project' });
  if (f.cancelled) return;
  $('cmpBody').innerHTML = '<div class="sub">Solving both revisions…</div>'; $('compareDlg').showModal();
  try { comparison = (await call({ op: 'compare', project: M, text: f.text })).comparison; }
  catch (e) { $('cmpBody').innerHTML = `<div class="note err">${esc(e.message)}</div>`; return; }
  const c = comparison, xyz = p => (p ? p.map(v => fmt(v)).join(', ') : '—');
  const moved = c.points.filter(p => p.moved == null || p.moved > 1e-6 || p.old_status !== p.new_status);
  $('cmpBody').innerHTML = `<p class="sub" style="margin-top:0">Old: revision ${esc(c.old_revision || '(unnamed)')} from</p><div class="path">${esc(f.path)}</div><p class="sub">New: the open project, revision ${esc(c.new_revision || '(unnamed)')}. Both are solved with the open project’s point definitions. Units ${c.unit}.</p>
  <h4>Nodes (${c.nodes.length} changed)</h4>${c.nodes.length ? `<table class="diff"><thead><tr><th>Node</th><th>Change</th><th>Old X, Y, Z</th><th>New X, Y, Z</th><th>Moved</th></tr></thead><tbody>${c.nodes.map(n => `<tr><td>${esc(n.id)}</td><td>${n.kind}</td><td>${xyz(n.old)}</td><td>${xyz(n.new)}</td><td>${fmt(n.moved)}</td></tr>`).join('')}</tbody></table>` : '<div class="sub">No node changed.</div>'}
  ${c.patches.length ? '<h4>Connectivity</h4><ul>' + c.patches.map(p => `<li>${esc(p)}</li>`).join('') + '</ul>' : ''}
  <h4>Points (${moved.length} of ${c.points.length} changed)</h4>${moved.length ? `<table class="diff"><thead><tr><th>Point</th><th>Moved</th><th>Old X, Y, Z</th><th>New X, Y, Z</th><th>Status</th></tr></thead><tbody>${moved.sort((a, b) => (b.moved ?? Infinity) - (a.moved ?? Infinity)).map(p => `<tr><td>${esc(p.id)}${p.name ? ' · ' + esc(p.name) : ''}</td><td>${fmt(p.moved)}</td><td>${xyz(p.old)}</td><td>${xyz(p.new)}</td><td>${p.old_status === p.new_status ? p.new_status : p.old_status + ' → ' + p.new_status}</td></tr>`).join('')}</tbody></table>` : '<div class="sub">No point moved.</div>'}`;
  $('cmpSum').textContent = `${c.nodes.length} node change(s), ${moved.length} point(s) affected.`;
}
$('compareBtn').onclick = () => openCompare().catch(report);
$('cmpCopy').onclick = () => { if (!comparison) return; const lines = ['ID,Moved,Old_X,Old_Y,Old_Z,New_X,New_Y,New_Z,Old_status,New_status', ...comparison.points.map(p => [p.id, p.moved ?? '', ...(p.old || ['', '', '']), ...(p.new || ['', '', '']), p.old_status, p.new_status].join(','))]; copy(lines.join('\n'), $('cmpSum')); };

/* ---------- options, help ---------- */
function showRuntime(o) {
  $('optRuntime').innerHTML = (o.supported ? '' : '<div class="note">This setting only has an effect on Windows.</div>') +
    `<div class="sub">In use now</div><div class="path">${esc(o.active)}</div><div class="sub">Chosen folder</div><div class="path">${o.folder ? esc(o.folder) : 'automatic: a Microsoft.WebView2.FixedVersionRuntime folder next to the program, else the installed runtime'}</div>` +
    (o.problem ? `<div class="note warn">${esc(o.problem)}</div>` : '') +
    `<div class="row" style="margin-top:6px"><button data-host="pick">Choose folder…</button><button data-host="auto" ${o.folder ? '' : 'disabled'}>Use automatic</button></div>
    <p class="sub">A change takes effect the next time this window is opened.</p>` +
    (o.commands.length ? `<p class="sub">On Windows 10, a copied runtime folder needs read access for app containers. These commands grant it (no administrator rights are needed for a folder you own):</p><div class="path mono">${o.commands.map(esc).join('<br>')}</div><button data-host="grant">Run these commands now</button>` : '');
}
async function openOptions() {
  $('optName').value = M.name; $('optRev').value = M.revision; $('optTol').value = M.settings.tolerance;
  $('optionsDlg').showModal();
  showRuntime(await call({ op: 'host.options' }));
}
$('optionsBtn').onclick = () => openOptions().catch(report);
$('optName').onchange = e => commit(() => { M.name = e.target.value; });
$('optRev').onchange = e => commit(() => { M.revision = e.target.value; });
$('optTol').onchange = e => { const v = numberOr(e.target); if (!(v > 0)) { e.target.value = M.settings.tolerance; return; } commit(() => { M.settings.tolerance = v; }); };
$('optRuntime').addEventListener('click', e => { const h = e.target.dataset.host; if (!h) return; const op = { pick: { op: 'host.pickFolder' }, auto: { op: 'host.setFolder', folder: null }, grant: { op: 'host.grant' } }[h]; call(op).then(r => { showRuntime(r); if (r.said) toast(r.said); }).catch(report); });
$('helpBtn').onclick = () => $('helpDlg').showModal();
document.querySelectorAll('[data-close]').forEach(b => { b.onclick = () => b.closest('dialog').close(); });

/* ---------- start ---------- */
async function start() {
  try { if (localStorage.getItem('theme') === 'light') $('theme').click(); } catch { /* storage off */ }
  size();
  const saved = await call({ op: 'host.restore' });
  let project = null;
  if (saved.text) { try { project = (await call({ op: 'parse', text: saved.text })).project; } catch (e) { report('The autosaved project could not be read: ' + e.message); } }
  if (project) { adopt(project, saved.path, null); toast('Restored your last session.'); }
  else adopt((await call({ op: 'sample' })).project, null, null);
  if (saved.problem) report(saved.problem);
  if (saved.selftest) selftest().catch(e => call({ op: 'host.selftest', ok: false, lines: [String(e && e.stack || e)] }));
}

/* ---------- self test: drives the page and reports to the program ---------- */
const failures = [];
window.addEventListener('error', e => { failures.push(e.message + ' at ' + e.lineno); });
window.addEventListener('unhandledrejection', e => { failures.push(String(e.reason)); });
async function selftest() {
  const lines = [];
  let ok = true;
  const check = (name, pass, extra = '') => { ok = ok && !!pass; lines.push((pass ? 'ok   ' : 'FAIL ') + name + (extra ? ' · ' + extra : '')); };
  const pause = ms => new Promise(r => setTimeout(r, ms));
  const settle = async () => { for (let i = 0; i < 600; i++) { await pause(100); if (!ui.busy && surf && M.points.every(p => res(p).status !== 'pending') && (!ui.draft || draftResult())) return true; } return false; };
  const started = performance.now();
  adopt((await call({ op: 'sample' })).project, null, null);
  check('sample solves', await settle(), ((performance.now() - started) / 1000).toFixed(2) + ' s');
  check('four points on the surface', M.points.every(p => ['ok', 'extrapolated'].includes(res(p).status)), M.points.map(p => p.id + ' ' + res(p).status).join(', '));
  check('fastener row has points', res(M.points[2]).row.length > 4);
  check('NumberFlow element is defined', flowsReady && !!customElements.get('number-flow'));
  ui.sel = M.points[0].id; render();
  const flows = [...$('right').querySelectorAll('.xyz number-flow')], at0 = res(M.points[0]).at;
  check('selected point shows three animated coordinates', flows.length === 3, flows.length + ' elements');
  check('animated coordinates print exactly the fmt() digits', at0 && flows.every((el, k) => el._data?.valueAsString === fmt(at0.xyz[k])), flows.map(el => el._data?.valueAsString).join(' / ') + ' vs ' + (at0 ? at0.xyz.map(v => fmt(v)).join(' / ') : '-'));
  const kept = flows[0]; render();
  check('the same element survives a panel rebuild', $('right').querySelector('.xyz number-flow') === kept);
  check('summary line is animated', $('tableSum').querySelector('number-flow') && $('tableSum').textContent.includes('points'));
  check('WebGL2 surface', !!gl && gl.getError() === 0);
  ui.view = '3d'; render(); check('3D view draws', gl && gl.getError() === 0); ui.view = 'plan'; render();
  startDraft(); await settle(); check('draft preview', draftResult()?.at, draftResult()?.status);
  ui.pick = { kind: 'source', index: 0 };
  const edge = surf.edges.find(e => e.a === '301' || e.b === '301');
  const mid = view.to(edge.points[Math.floor(edge.points.length / 2)]);
  pickOnMap(mid[0], mid[1], false);
  check('edge picked on the map', ui.draft.offsets[0].source.type === 'path' && ui.draft.offsets[0].source.nodes.includes(edge.a) && ui.draft.offsets[0].source.nodes.includes(edge.b), ui.draft.offsets[0].source.nodes.join('-'));
  endDraft(); render();
  ui.section = { a: [0, 2], b: [24, 2] }; showSection(); await settle(); await pause(300); check('section profile', $('section').querySelector('path'));
  let maxAnim = 0;
  const sampler = setInterval(() => { maxAnim = Math.max(maxAnim, [...document.querySelectorAll('number-flow')].reduce((n, el) => n + (el.shadowRoot?.getAnimations().length || 0), 0)); }, 16);
  $('unitSeg').querySelector('[data-unit=mm]').click(); await pause(200); await settle(); await pause(300); clearInterval(sampler);
  /* The library skips animation when the system asks for reduced motion (a hosted Windows runner may), when the browser lacks
     what it needs, or when the document is hidden. Report which, and assert what that state means: no animation and the
     right digits when motion is off, running animations when it is on. */
  const mo = window.numberFlowMotion, reduced = !!mo?.reduce?.matches;
  lines.push('info NumberFlow environment · canAnimate ' + mo?.canAnimate + ' · prefers-reduced-motion ' + reduced + ' · ' + matchMedia('(prefers-reduced-motion: reduce)').matches + ' · visibility ' + document.visibilityState);
  if (reduced) {
    const q = res(M.points[0]).at, shown = [...$('right').querySelectorAll('.xyz number-flow')].map(el => el._data?.valueAsString);
    check('reduced motion: no animation, digits still right', maxAnim === 0 && q && shown.length === 3 && shown.every((t, k) => t === fmt(q.xyz[k])), maxAnim + ' animations · ' + shown.join(' / '));
  } else check('numbers animate when the solve changes them', mo?.canAnimate === true && document.visibilityState === 'visible' && maxAnim > 0, maxAnim + ' running animations at the peak');
  check('millimetres', M.unit === 'mm' && Math.abs(M.nodes[3].x - 609.6) < 1e-9);
  travel(undoStack, redoStack); await settle(); check('undo', M.unit === 'in');
  const { csv } = await call({ op: 'export', project: M }); check('CSV export', csv.includes('PT3.1'));
  openImport(); $('impFill').click(); await pause(600); check('import dialog accepts its own table', !$('impGo').disabled, $('impSum').textContent); $('importDlg').close();
  await openOptions(); await pause(200); check('options', $('optRuntime').textContent.includes('In use now')); $('optionsDlg').close();
  check('no script errors', !failures.length, failures.join(' | '));
  await call({ op: 'host.selftest', ok, lines });
}
start().catch(report);
