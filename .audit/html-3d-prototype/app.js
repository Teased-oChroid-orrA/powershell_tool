// Prototype only (design measurement, not product code). WebGL2 port of app-tui/src/gpu_viewer/shader.wgsl plus a
// Canvas2D / SVG sketch canvas. Runs in any browser (mesh made here) and inside host/ (mesh and bridge from Rust).
'use strict';
const $ = id => document.getElementById(id);
const native = !!window.ipc;
const SIZES = [['5k vertices', 28], ['50k vertices', 91], ['160k vertices', 163], ['500k vertices', 288]];
const ENTS = [200, 2000, 20000];
SIZES.forEach(([name], i) => $('size').add(new Option(name, i)));
ENTS.forEach((n, i) => $('ents').add(new Option(n + ' entities', i)));

// ---------------------------------------------------------------- mesh
// Cube sphere: six patches with their own vertices (one surface id each), the same generator as host/src/main.rs.
function makeMesh(n, frames, fields) {
  const nv = 6 * (n + 1) * (n + 1), nt = 12 * n * n;
  const pos = new Float32Array(3 * nv), surf = new Float32Array(nv), idx = new Uint32Array(3 * nt);
  const samples = new Float32Array(4 * nv * frames), field = new Float32Array(nv * fields);
  let v = 0, t = 0;
  for (let f = 0; f < 6; f++) {
    const base = v;
    for (let j = 0; j <= n; j++) for (let i = 0; i <= n; i++) {
      const a = 2 * i / n - 1, b = 2 * j / n - 1, s = f % 2 ? 1 : -1, ax = f >> 1;
      const p = [0, 0, 0];
      p[ax] = s; p[(ax + 1) % 3] = a * (s > 0 ? 1 : -1); p[(ax + 2) % 3] = b;
      const l = Math.hypot(...p);
      pos.set([0.4 * p[0] / l, 0.25 * p[1] / l, 0.18 * p[2] / l], 3 * v);
      surf[v] = f;
      v++;
    }
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
      const q = base + j * (n + 1) + i;
      idx.set([q, q + 1, q + n + 2, q, q + n + 2, q + n + 1], t);
      t += 6;
    }
  }
  for (let fr = 0; fr < frames; fr++) for (let i = 0; i < nv; i++) {
    const x = pos[3 * i], k = Math.sin(2 * Math.PI * fr / frames);
    samples.set([0, k * x * x, 0, 0.5 + x], 4 * (fr * nv + i));
  }
  for (let k = 0; k < fields; k++) for (let i = 0; i < nv; i++) field[k * nv + i] = pos[3 * i + (k % 3)];
  return { nv, nt, frames, fields, pos, surf, idx, samples, field };
}

// Binary scene: u32 header length, JSON header (space padded to 4), then the sections in header order.
function parseScene(buf) {
  const len = new DataView(buf).getUint32(0, true);
  const h = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, len)));
  let at = 4 + len;
  const take = (C, n) => { const a = new C(buf, at, n); at += 4 * n; return a; };
  return { nv: h.nv, nt: h.nt, frames: h.frames, fields: h.fields,
    pos: take(Float32Array, 3 * h.nv), surf: take(Float32Array, h.nv), idx: take(Uint32Array, 3 * h.nt),
    samples: take(Float32Array, 4 * h.nv * h.frames), field: take(Float32Array, h.nv * h.fields) };
}

// ---------------------------------------------------------------- renderer
const VS = `#version 300 es
layout(location=0) in vec3 pos; layout(location=1) in vec4 sa; layout(location=2) in vec4 sb;
layout(location=3) in float surf; uniform vec4 cam; uniform vec2 pan; uniform vec2 blend; uniform float lift;
out float value; out vec3 view; flat out float sid;
void main(){
  vec4 s = mix(sa, sb, blend.x); vec3 p = pos + s.xyz * blend.y;
  float cy=cos(cam.x), sy=sin(cam.x), cp=cos(cam.y), sp=sin(cam.y);
  vec3 q = vec3(cy*p.x+sy*p.z, p.y, -sy*p.x+cy*p.z);
  vec3 r = vec3(q.x, cp*q.y-sp*q.z, sp*q.y+cp*q.z);
  gl_Position = vec4(r.x*cam.z/cam.w+pan.x, r.y*cam.z+pan.y, r.z*0.5 - lift, 1.0);
  view = r; value = s.w; sid = surf;
}`;
const FS = `#version 300 es
precision highp float; in float value; in vec3 view; flat in float sid;
uniform int mode; uniform float hot; out vec4 o;
void main(){
  if (mode == 2) { o = vec4(0.05, 0.05, 0.05, 1.0); return; }
  if (mode == 1) { o = vec4((sid + 1.0) / 255.0, 0.0, 0.0, 1.0); return; }
  vec3 n = cross(dFdx(view), dFdy(view));
  float light = max(0.12, 1.0 - 0.42 * (1.0 - abs(n.z) / max(length(n), 1e-20)));
  float t = clamp(value, 0.0, 1.0);
  vec3 c = vec3(t, 0.3 + 0.6 * (1.0 - abs(2.0 * t - 1.0)), 1.0 - t);
  if (abs(sid - hot) < 0.5) c = mix(c, vec3(1.0, 0.25, 0.2), 0.7);
  o = vec4(c * light, 1.0);
}`;

const gl = $('gl').getContext('webgl2', { antialias: true, preserveDrawingBuffer: false });
let prog, U, mesh, bufs = {}, vao, edgeCount = 0, pickFbo, pickDirty = true, hot = -1;
const cam = { yaw: -0.785, pitch: -0.615, zoom: 1.6, pan: [0, 0] };

function setupGl() {
  const sh = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
  prog = gl.createProgram();
  gl.attachShader(prog, sh(gl.VERTEX_SHADER, VS)); gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, FS)); gl.linkProgram(prog);
  U = Object.fromEntries(['cam', 'pan', 'blend', 'lift', 'mode', 'hot'].map(n => [n, gl.getUniformLocation(prog, n)]));
  pickFbo = gl.createFramebuffer();
  const color = gl.createRenderbuffer(), depth = gl.createRenderbuffer();
  gl.bindRenderbuffer(gl.RENDERBUFFER, color); gl.renderbufferStorage(gl.RENDERBUFFER, gl.RGBA8, gl.canvas.width, gl.canvas.height);
  gl.bindRenderbuffer(gl.RENDERBUFFER, depth); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, gl.canvas.width, gl.canvas.height);
  gl.bindFramebuffer(gl.FRAMEBUFFER, pickFbo);
  gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, color);
  gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
}

function upload(m) {
  Object.values(bufs).forEach(b => gl.deleteBuffer(b));
  if (vao) gl.deleteVertexArray(vao);
  mesh = m; pickDirty = true;
  const make = (target, data) => { const b = gl.createBuffer(); gl.bindBuffer(target, b); gl.bufferData(target, data, gl.STATIC_DRAW); return b; };
  vao = gl.createVertexArray(); gl.bindVertexArray(vao);
  const edges = new Uint32Array(6 * m.nt);
  for (let t = 0; t < m.nt; t++) { const a = m.idx[3 * t], b = m.idx[3 * t + 1], c = m.idx[3 * t + 2]; edges.set([a, b, b, c, c, a], 6 * t); }
  edgeCount = edges.length;
  bufs = { pos: make(gl.ARRAY_BUFFER, m.pos) };
  gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
  bufs.surf = make(gl.ARRAY_BUFFER, m.surf);
  gl.enableVertexAttribArray(3); gl.vertexAttribPointer(3, 1, gl.FLOAT, false, 0, 0);
  bufs.samples = make(gl.ARRAY_BUFFER, m.samples);
  gl.enableVertexAttribArray(1); gl.enableVertexAttribArray(2);
  bufs.tris = make(gl.ELEMENT_ARRAY_BUFFER, m.idx);
  gl.bindVertexArray(null);
  bufs.edges = make(gl.ELEMENT_ARRAY_BUFFER, edges);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, null);
}

function draw(frame, mix, target, mode, meshLines) {
  gl.bindFramebuffer(gl.FRAMEBUFFER, target);
  gl.viewport(0, 0, gl.canvas.width, gl.canvas.height);
  gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL);
  gl.clearColor(mode === 1 ? 0 : 0.11, mode === 1 ? 0 : 0.1, mode === 1 ? 0 : 0.09, 1);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.useProgram(prog); gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, bufs.samples);
  // Two frames of the one sample buffer are two attributes: changing frame moves an offset, nothing is re-uploaded.
  gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 16, 16 * mesh.nv * (frame % mesh.frames));
  gl.vertexAttribPointer(2, 4, gl.FLOAT, false, 16, 16 * mesh.nv * ((frame + 1) % mesh.frames));
  gl.uniform4f(U.cam, cam.yaw, cam.pitch, cam.zoom, gl.canvas.width / gl.canvas.height);
  gl.uniform2f(U.pan, ...cam.pan); gl.uniform2f(U.blend, mix, 0.3); gl.uniform1f(U.lift, 0);
  gl.uniform1i(U.mode, mode); gl.uniform1f(U.hot, hot);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, bufs.tris);
  gl.drawElements(gl.TRIANGLES, 3 * mesh.nt, gl.UNSIGNED_INT, 0);
  if (meshLines) {
    gl.uniform1i(U.mode, 2); gl.uniform1f(U.lift, 2e-5);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, bufs.edges);
    gl.drawElements(gl.LINES, edgeCount, gl.UNSIGNED_INT, 0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, bufs.tris);
  }
  gl.bindVertexArray(null);
}
const flush = () => { const px = new Uint8Array(4); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); };

// ---------------------------------------------------------------- picking: GPU id pass and CPU BVH
function gpuPick(x, y) {
  if (pickDirty) { const h = hot; hot = -1; draw(0, 0, pickFbo, 1, false); hot = h; pickDirty = false; }
  gl.bindFramebuffer(gl.FRAMEBUFFER, pickFbo);
  const px = new Uint8Array(4);
  gl.readPixels(x, gl.canvas.height - 1 - y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  return px[0] - 1;
}
// Model-space BVH: built once per mesh, independent of the camera.
function buildBvh(m) {
  const order = new Uint32Array(m.nt).map((_, i) => i), c = new Float32Array(3 * m.nt), box = new Float32Array(6 * m.nt);
  for (let t = 0; t < m.nt; t++) for (let k = 0; k < 3; k++) {
    let lo = Infinity, hi = -Infinity;
    for (let e = 0; e < 3; e++) { const v = m.pos[3 * m.idx[3 * t + e] + k]; lo = Math.min(lo, v); hi = Math.max(hi, v); }
    box[6 * t + k] = lo; box[6 * t + 3 + k] = hi; c[3 * t + k] = (lo + hi) / 2;
  }
  const nodes = [];
  const build = (a, b) => {
    const bb = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
    for (let i = a; i < b; i++) for (let k = 0; k < 3; k++) { bb[k] = Math.min(bb[k], box[6 * order[i] + k]); bb[k + 3] = Math.max(bb[k + 3], box[6 * order[i] + 3 + k]); }
    const node = { bb, a, b, l: null, r: null };
    if (b - a > 8) {
      const axis = [0, 1, 2].reduce((p, k) => bb[k + 3] - bb[k] > bb[p + 3] - bb[p] ? k : p, 0), mid = (a + b) >> 1;
      // nth_element (quickselect) on centroids
      let lo = a, hi = b - 1;
      while (lo < hi) {
        const pivot = c[3 * order[(lo + hi) >> 1] + axis]; let i = lo, j = hi;
        while (i <= j) { while (c[3 * order[i] + axis] < pivot) i++; while (c[3 * order[j] + axis] > pivot) j--;
          if (i <= j) { const s = order[i]; order[i] = order[j]; order[j] = s; i++; j--; } }
        if (mid <= j) hi = j; else if (mid >= i) lo = i; else break;
      }
      node.l = build(a, mid); node.r = build(mid, b);
    }
    return node;
  };
  nodes.push(build(0, m.nt));
  return { root: nodes[0], order };
}
function rayOf(x, y) {
  const nx = 2 * x / gl.canvas.width - 1, ny = 1 - 2 * y / gl.canvas.height;
  const rx = (nx - cam.pan[0]) * (gl.canvas.width / gl.canvas.height) / cam.zoom, ry = (ny - cam.pan[1]) / cam.zoom;
  const un = (r) => { const cy = Math.cos(cam.yaw), sy = Math.sin(cam.yaw), cp = Math.cos(cam.pitch), sp = Math.sin(cam.pitch);
    const q = [r[0], cp * r[1] + sp * r[2], -sp * r[1] + cp * r[2]]; return [cy * q[0] - sy * q[2], q[1], sy * q[0] + cy * q[2]]; };
  return { o: un([rx, ry, -10]), d: un([0, 0, 1]) };
}
function bvhPick(bvh, x, y) {
  const { o, d } = rayOf(x, y), inv = d.map(v => 1 / v), m = mesh;
  let best = Infinity, tri = -1;
  const hitBox = bb => { let t0 = 0, t1 = best;
    for (let k = 0; k < 3; k++) { let a = (bb[k] - o[k]) * inv[k], b = (bb[k + 3] - o[k]) * inv[k]; if (a > b) [a, b] = [b, a]; t0 = Math.max(t0, a); t1 = Math.min(t1, b); }
    return t0 <= t1; };
  const P = (t, e) => { const v = 3 * m.idx[3 * t + e]; return [m.pos[v], m.pos[v + 1], m.pos[v + 2]]; };
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const walk = n => {
    if (!hitBox(n.bb)) return;
    if (n.l) { walk(n.l); walk(n.r); return; }
    for (let i = n.a; i < n.b; i++) {
      const t = bvh.order[i], a = P(t, 0), e1 = sub(P(t, 1), a), e2 = sub(P(t, 2), a), p = cross(d, e2), det = dot(e1, p);
      if (Math.abs(det) < 1e-14) continue;
      const s = sub(o, a), u = dot(s, p) / det, q = cross(s, e1), v = dot(d, q) / det, dist = dot(e2, q) / det;
      if (u >= 0 && v >= 0 && u + v <= 1 && dist > 0 && dist < best) { best = dist; tri = t; }
    }
  };
  walk(bvh.root);
  return tri < 0 ? -1 : m.surf[m.idx[3 * tri]];
}

// ---------------------------------------------------------------- sketch canvas
const sk = $('sk').getContext('2d');
function makeSketch(n) {
  const out = [], side = Math.ceil(Math.sqrt(n));
  for (let i = 0; i < n; i++) {
    const x = (i % side) * 1200 / side, y = Math.floor(i / side) * 800 / side, s = 0.7 * 1200 / side;
    out.push(i % 4 === 3 ? { c: [x + s / 2, y + s / 2], r: s / 3 } : { a: [x, y + (i % 3) * s / 3], b: [x + s, y + s / 2] });
  }
  return out;
}
let sketch = makeSketch(200), view = { x: 0, y: 0, k: 1 }, snap = null, hover = -1;
function drawSketch() {
  sk.setTransform(1, 0, 0, 1, 0, 0); sk.clearRect(0, 0, 1200, 800);
  sk.setTransform(view.k, 0, 0, view.k, view.x, view.y);
  sk.lineWidth = 1.5 / view.k; sk.strokeStyle = '#cfe3ff';
  // One path for all unselected entities, one stroke call.
  sk.beginPath();
  for (const e of sketch) {
    if (e.r) { sk.moveTo(e.c[0] + e.r, e.c[1]); sk.arc(e.c[0], e.c[1], e.r, 0, 2 * Math.PI); } else { sk.moveTo(...e.a); sk.lineTo(...e.b); }
  }
  sk.stroke();
  if (hover >= 0) { const e = sketch[hover]; sk.beginPath(); sk.strokeStyle = '#ff5a47'; sk.lineWidth = 3 / view.k;
    if (e.r) sk.arc(e.c[0], e.c[1], e.r, 0, 2 * Math.PI); else { sk.moveTo(...e.a); sk.lineTo(...e.b); } sk.stroke(); }
  if (snap) { sk.fillStyle = '#ffd166'; sk.fillRect(snap[0] - 4 / view.k, snap[1] - 4 / view.k, 8 / view.k, 8 / view.k); }
}
function hitSketch(x, y, r) {
  let best = r, at = -1;
  for (let i = 0; i < sketch.length; i++) {
    const e = sketch[i]; let d;
    if (e.r) d = Math.abs(Math.hypot(x - e.c[0], y - e.c[1]) - e.r);
    else { const dx = e.b[0] - e.a[0], dy = e.b[1] - e.a[1], t = Math.max(0, Math.min(1, ((x - e.a[0]) * dx + (y - e.a[1]) * dy) / (dx * dx + dy * dy)));
      d = Math.hypot(x - e.a[0] - t * dx, y - e.a[1] - t * dy); }
    if (d < best) { best = d; at = i; }
  }
  return at;
}
// SVG twin of the same sketch, to compare a retained DOM against redraw-everything canvas.
function svgBench(frames) {
  const ns = 'http://www.w3.org/2000/svg', svg = document.createElementNS(ns, 'svg'), g = document.createElementNS(ns, 'g');
  svg.setAttribute('width', 600); svg.setAttribute('height', 400); svg.setAttribute('viewBox', '0 0 1200 800'); svg.append(g);
  const t0 = performance.now();
  for (const e of sketch) {
    const el = document.createElementNS(ns, e.r ? 'circle' : 'line');
    const at = e.r ? { cx: e.c[0], cy: e.c[1], r: e.r } : { x1: e.a[0], y1: e.a[1], x2: e.b[0], y2: e.b[1] };
    for (const k in at) el.setAttribute(k, at[k]);
    el.setAttribute('stroke', '#cfe3ff'); el.setAttribute('fill', 'none'); g.append(el);
  }
  document.body.append(svg); svg.getBoundingClientRect();
  const build = performance.now() - t0;
  return new Promise(done => {
    let i = 0; const times = []; let last = null;
    const step = now => {
      if (last !== null) times.push(now - last); last = now;
      g.setAttribute('transform', `translate(${i},0)`);
      if (++i <= frames) requestAnimationFrame(step); else { svg.remove(); done({ build_ms: round(build), frame_ms: median(times) }); }
    };
    requestAnimationFrame(step);
    setTimeout(() => { if (i <= frames) { i = Infinity; svg.remove(); done({ build_ms: round(build), frame_ms: null }); } }, 4000);
  });
}

// ---------------------------------------------------------------- bridge
let nextId = 1; const waiting = new Map();
window.__proto = (id, data) => { const f = waiting.get(id); if (f) { waiting.delete(id); f(data); } };
const call = msg => new Promise(done => { const id = nextId++; waiting.set(id, done); window.ipc.postMessage(JSON.stringify({ id, ...msg })); });

// ---------------------------------------------------------------- benchmark
const round = v => v === null ? null : Math.round(v * 1000) / 1000;
const median = a => { if (!a.length) return null; const s = [...a].sort((x, y) => x - y); return round(s[s.length >> 1]); };
const sleep = ms => new Promise(r => setTimeout(r, ms));
function rafFrames(count, body) {
  return new Promise(done => {
    let i = 0, last = null; const times = [];
    const stop = setTimeout(() => { i = Infinity; done({ median: median(times), frames: times.length, note: 'timed out: window hidden or slow frames' }); }, 5000);
    const step = now => { if (i === Infinity) return; if (last !== null) times.push(now - last); last = now; body(i);
      if (++i <= count) requestAnimationFrame(step); else { clearTimeout(stop); done({ median: median(times), p95: round([...times].sort((a, b) => a - b)[Math.floor(times.length * 0.95)]), frames: times.length }); } };
    requestAnimationFrame(step);
  });
}
async function benchMesh(tier) {
  const n = SIZES[tier][1], r = { tier: SIZES[tier][0] };
  let m;
  if (native) {
    // Binary over the custom protocol against the same data as JSON and as base64.
    for (const [kind, frames, fields] of [['static', 1, 11], ['animated', 24, 0]]) {
      if (kind === 'animated' && tier > 2) continue;
      let t = performance.now();
      const buf = await (await fetch(`/scene?n=${n}&frames=${frames}&fields=${fields}`)).arrayBuffer();
      const fetched = performance.now() - t; t = performance.now();
      const scene = parseScene(buf);
      r['binary_' + kind] = { megabytes: round(buf.byteLength / 1048576), fetch_ms: round(fetched), parse_ms: round(performance.now() - t) };
      t = performance.now(); upload(scene); draw(0, 0, null, 0, false); flush();
      r['binary_' + kind].upload_and_first_frame_ms = round(performance.now() - t);
      if (kind === 'static') m = scene;
    }
    if (tier <= 2) {
      for (const enc of ['json', 'b64']) {
        let t = performance.now();
        const text = await (await fetch(`/scene?n=${n}&frames=1&fields=11&enc=${enc}`)).text();
        const fetched = performance.now() - t; t = performance.now();
        if (enc === 'json') { const j = JSON.parse(text); parseArrays(j); } else { const raw = atob(text); const u = new Uint8Array(raw.length); for (let i = 0; i < raw.length; i++) u[i] = raw.charCodeAt(i); parseScene(u.buffer); }
        r[enc + '_static'] = { megabytes: round(text.length / 1048576), fetch_ms: round(fetched), decode_ms: round(performance.now() - t) };
        // The push direction used by the current pages: the program calls evaluate_script with the data in the source.
        t = performance.now();
        await call({ op: 'push', n, enc });
        r[enc + '_static'].evaluate_script_push_ms = round(performance.now() - t);
      }
    }
    upload(m);
  } else {
    let t = performance.now(); m = makeMesh(n, 24, 1); r.generate_ms = round(performance.now() - t);
    t = performance.now(); upload(m); draw(0, 0, null, 0, false); flush(); r.upload_and_first_frame_ms = round(performance.now() - t);
  }
  r.vertices = m.nv; r.triangles = m.nt;
  for (const [name, lines] of [['frame', false], ['frame_with_mesh_lines', true]]) {
    draw(0, 0, null, 0, lines); flush();
    const t = performance.now(); let frames = 0;
    while (frames < 60 && performance.now() - t < 2500) { cam.yaw += 0.01; draw(frames, 0.5, null, 0, lines); if (++frames % 5 === 0) flush(); }
    flush(); r[name + '_gpu_ms'] = round((performance.now() - t) / frames);
    r[name + '_raf_ms'] = await rafFrames(45, i => { cam.yaw += 0.01; draw(i, 0.5, null, 0, lines); });
  }
  pickDirty = true;
  const at = i => [400 + (i * 37) % 400, 200 + (i * 71) % 400];
  let t = performance.now(); gpuPick(600, 400); r.gpu_pick_first_ms = round(performance.now() - t);
  t = performance.now(); for (let i = 0; i < 40; i++) gpuPick(...at(i)); r.gpu_pick_ms = round((performance.now() - t) / 40);
  t = performance.now(); const bvh = buildBvh(m); r.bvh_build_ms = round(performance.now() - t);
  t = performance.now(); const cpu = []; for (let i = 0; i < 1000; i++) cpu.push(bvhPick(bvh, ...at(i))); r.bvh_pick_ms = round((performance.now() - t) / 1000);
  let same = 0; for (let i = 0; i < 40; i++) same += gpuPick(...at(i)) === cpu[i]; r.gpu_and_bvh_agree = `${same}/40`;
  if (native) {
    await call({ op: 'load', n });
    t = performance.now(); let agree = 0;
    for (let i = 0; i < 100; i++) { const [x, y] = at(i); const s = await call({ op: 'pick', x, y, w: gl.canvas.width, h: gl.canvas.height, yaw: cam.yaw, pitch: cam.pitch, zoom: cam.zoom }); agree += s === cpu[i]; }
    r.rust_pick_roundtrip_ms = round((performance.now() - t) / 100); r.rust_and_bvh_agree = `${agree}/100`;
  }
  return r;
}
function parseArrays(j) {
  return [new Float32Array(j.pos), new Float32Array(j.surf), new Uint32Array(j.idx), new Float32Array(j.samples), new Float32Array(j.field)];
}
async function benchSketch(count) {
  sketch = makeSketch(count); view = { x: 0, y: 0, k: 1 }; hover = -1;
  const r = { entities: count };
  let t = performance.now(); for (let i = 0; i < 20; i++) { view.x = i; drawSketch(); sk.getImageData(0, 0, 1, 1); } r.canvas_redraw_ms = round((performance.now() - t) / 20);
  r.canvas_raf_ms = await rafFrames(45, i => { view.x = i; drawSketch(); });
  t = performance.now(); for (let i = 0; i < 200; i++) hitSketch((i * 37) % 1200, (i * 71) % 800, 6); r.js_hit_ms = round((performance.now() - t) / 200);
  r.svg = await svgBench(45);
  if (native) {
    // What a thin page would do on every pointer move: send the pointer, get snap and preview geometry back.
    for (const reply of [1, 50, 2000]) {
      t = performance.now();
      for (let i = 0; i < 100; i++) await call({ op: 'move', x: i, y: i, reply });
      r[`pointer_roundtrip_${reply}_segments_ms`] = round((performance.now() - t) / 100);
    }
  }
  return r;
}
async function bench() {
  const report = { engine: navigator.userAgent, native, canvas: [gl.canvas.width, gl.canvas.height], meshes: [], sketches: [] };
  const info = gl.getExtension('WEBGL_debug_renderer_info');
  report.renderer = info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
  report.webgpu = !!navigator.gpu;
  for (let tier = 0; tier < SIZES.length; tier++) {
    $('out').textContent = 'Mesh ' + SIZES[tier][0] + '...';
    await sleep(50);
    try { report.meshes.push(await benchMesh(tier)); } catch (e) { report.meshes.push({ tier: SIZES[tier][0], error: String(e) }); }
    if (native) await call({ op: 'progress', report });
  }
  for (const n of ENTS) { report.sketches.push(await benchSketch(n)); if (native) await call({ op: 'progress', report }); }
  $('out').textContent = JSON.stringify(report, null, 1);
  window.__report = report;
  if (native) window.ipc.postMessage(JSON.stringify({ op: 'done', report }));
  return report;
}

// ---------------------------------------------------------------- interaction
let drag = null, bvh = null;
function redraw() { draw(0, 0, null, 0, false); }
function show() { const m = makeMesh(SIZES[$('size').value][1], 1, 0); upload(m); bvh = buildBvh(m); redraw(); drawSketch(); }
$('size').onchange = show;
$('ents').onchange = () => { sketch = makeSketch(ENTS[$('ents').value]); hover = -1; drawSketch(); };
$('bench').onclick = bench;
$('gl').onpointerdown = e => { drag = [e.clientX, e.clientY]; $('gl').setPointerCapture(e.pointerId); };
$('gl').onpointerup = () => { drag = null; };
$('gl').onpointermove = e => {
  if (drag) { cam.yaw += (e.clientX - drag[0]) * 0.008; cam.pitch += (e.clientY - drag[1]) * 0.008; drag = [e.clientX, e.clientY]; pickDirty = true; }
  else { const r = $('gl').getBoundingClientRect(); hot = bvhPick(bvh, (e.clientX - r.left) * 2, (e.clientY - r.top) * 2); $('hit').textContent = hot < 0 ? 'No surface under the pointer.' : 'Surface ' + (hot + 1); }
  redraw();
};
$('gl').onwheel = e => { e.preventDefault(); cam.zoom *= Math.exp(-e.deltaY * 0.001); pickDirty = true; redraw(); };
$('sk').onpointermove = e => {
  const r = $('sk').getBoundingClientRect(), x = ((e.clientX - r.left) * 2 - view.x) / view.k, y = ((e.clientY - r.top) * 2 - view.y) / view.k;
  hover = hitSketch(x, y, 8 / view.k); snap = [Math.round(x / 20) * 20, Math.round(y / 20) * 20]; drawSketch();
};
$('sk').onwheel = e => { e.preventDefault(); view.k *= Math.exp(-e.deltaY * 0.001); drawSketch(); };
if (!gl) {
  $('out').textContent = 'WebGL2 is not available.';
  if (native) window.ipc.postMessage(JSON.stringify({ op: 'done', report: { engine: navigator.userAgent, webgl2: false } }));
} else {
  setupGl(); show();
  if (native) setTimeout(bench, 500);
}
