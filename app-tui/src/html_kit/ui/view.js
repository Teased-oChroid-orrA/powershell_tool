'use strict';
// The centre of a workbench page: the 3D picture (WebGL2) and its dimensioned drawings (SVG). Both are the
// program's own data (`scene`, `sketch`); nothing here knows engineering. The camera matches the native viewer's
// (yaw about the vertical axis, then pitch; orthographic; x right, y up, z away), so a standard view looks the same.
const View = (() => {
  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const store = {
    get(k, d) { try { const v = localStorage.getItem('bushing.' + k); return v == null ? d : JSON.parse(v); } catch (e) { return d; } },
    set(k, v) { try { localStorage.setItem('bushing.' + k, JSON.stringify(v)); } catch (e) { /* no storage: the choice lasts this session */ } },
  };
  const colormap = (t) => {
    t = Math.max(0, Math.min(1, t));
    const c0 = [0.145, 0.388, 0.922], c1 = [0.796, 0.835, 0.882], c2 = [0.863, 0.149, 0.149];
    const [a, b, u] = t < 0.5 ? [c0, c1, t * 2] : [c1, c2, (t - 0.5) * 2];
    return [0, 1, 2].map((i) => a[i] + (b[i] - a[i]) * u);
  };
  const hex = (c) => '#' + c.map((v) => Math.round(Math.max(0, Math.min(1, v)) * 255).toString(16).padStart(2, '0')).join('');
  const unhex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  const DEFAULT_KEY = [0, 1, 2, 3].map((k) => colormap(k / 3));

  // What the person chose for the picture: kept between sessions, like the native window's display settings.
  const ui = { style: store.get('style', 'shaded'), bg: store.get('bg', 'theme'), mesh: store.get('mesh', false), legend: store.get('legend', 'tr'), key: store.get('key', null) || DEFAULT_KEY, yaw: 0, pitch: 0, zoom: 1, px: 0, py: 0, dark: true };
  const STYLES = [['shaded', 'Shaded'], ['edges', 'Shaded + edges'], ['hlv', 'Hidden lines visible'], ['hlr', 'Hidden lines removed'], ['wire', 'Wireframe']];
  const CORNERS = [['tr', 'Top right'], ['tl', 'Top left'], ['br', 'Bottom right'], ['bl', 'Bottom left']];
  const BACKS = [['theme', 'Theme'], ['black', 'Black'], ['white', 'White'], ['grey', 'Grey'], ['g2w', 'Grey to white'], ['b2g', 'Black to grey']];
  const GROUND = { black: [[0, 0, 0], [0, 0, 0]], white: [[1, 1, 1], [1, 1, 1]], grey: [[0.5, 0.5, 0.5], [0.5, 0.5, 0.5]], g2w: [[0.5, 0.5, 0.5], [1, 1, 1]], b2g: [[0, 0, 0], [0.5, 0.5, 0.5]] };
  const VIEWS = { front: [0, 0], back: [Math.PI, 0], left: [-Math.PI / 2, 0], right: [Math.PI / 2, 0], top: [0, -Math.PI / 2], bottom: [0, Math.PI / 2], isometric: [-Math.PI / 4, -0.6155] };

  let fieldIx = 0; // 0: the scene's own field, k: its k-th alternative
  let keys = [], scene = null, gl = null, glc = null, prog = {}, bufs = null, dirty = false, onSize = () => {};
  const stdView = (name) => { const v = VIEWS[name] || VIEWS.isometric; [ui.yaw, ui.pitch] = v; ui.zoom = 1; ui.px = 0; ui.py = 0; draw(); };
  stdView('isometric');

  // ---- WebGL -----------------------------------------------------------------------------------------------
  const VS = `#version 300 es
layout(location=0) in vec3 p; layout(location=1) in float v;
uniform vec4 uCam; uniform vec4 uView; uniform float uBias; uniform vec2 uRange;
out float vT; out vec3 vV;
void main(){
 float cy=uCam.x, sy=uCam.y, cp=uCam.z, sp=uCam.w;
 vec3 q=vec3(cy*p.x+sy*p.z, p.y, -sy*p.x+cy*p.z);
 vec3 r=vec3(q.x, cp*q.y-sp*q.z, sp*q.y+cp*q.z);
 gl_Position=vec4(r.x*uView.x+uView.z, r.y*uView.y+uView.w, r.z*0.5-uBias, 1.);
 vV=r; vT=(v-uRange.x)/max(uRange.y-uRange.x,1e-20);
}`;
  const FS_FILL = `#version 300 es
precision highp float;
in float vT; in vec3 vV; uniform vec3 uKey[4]; uniform float uParts; uniform float uAlpha; out vec4 o;
void main(){
 vec3 n=cross(dFdx(vV),dFdy(vV));
 float light=max(.12,1.-.42*(1.-abs(n.z)/max(length(n),1e-20)));
 float t=clamp(vT,0.,1.); vec3 c;
 if(uParts>.5){float x=t*3.; int i=int(min(floor(x),2.)); c=mix(uKey[i],uKey[i+1],x-float(i))*light;}
 else {
  vec3 c0=vec3(0.145,0.388,0.922), c1=vec3(0.796,0.835,0.882), c2=vec3(0.863,0.149,0.149);
  c=(t<.5?mix(c0,c1,t*2.):mix(c1,c2,(t-.5)*2.))*light;
 }
 o=vec4(c*uAlpha,uAlpha);
}`;
  const FS_LINE = `#version 300 es
precision highp float;
in float vT; in vec3 vV; uniform vec3 uColor; out vec4 o;
void main(){ o=vec4(uColor,1.); }`;

  function program(fs) {
    const sh = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) console.error(gl.getShaderInfoLog(s)); return s; };
    const p = gl.createProgram();
    gl.attachShader(p, sh(gl.VERTEX_SHADER, VS)); gl.attachShader(p, sh(gl.FRAGMENT_SHADER, fs)); gl.linkProgram(p);
    const u = {};
    for (const n of ['uCam', 'uView', 'uBias', 'uRange', 'uKey', 'uParts', 'uColor', 'uAlpha']) u[n] = gl.getUniformLocation(p, n);
    return { p, u };
  }
  function setup() {
    glc = $('gl3d');
    gl = glc.getContext('webgl2', { antialias: true, premultipliedAlpha: true });
    if (!gl) return;
    prog = { fill: program(FS_FILL), line: program(FS_LINE) };
    glc.addEventListener('webglcontextlost', (e) => e.preventDefault());
    glc.addEventListener('webglcontextrestored', () => { setup(); bufs = null; upload(); draw(); });
  }
  const bytes = (b64) => { const s = atob(b64), a = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) a[i] = s.charCodeAt(i); return a.buffer; };

  // Edges of the picture: the outline and creases (an edge with one face, or two that meet at more than 30 degrees),
  // and every triangle edge for the "Mesh edges" switch (display tessellation, not finite elements).
  function edges(pos, tri) {
    const key = new Map(), weld = new Uint32Array(pos.length / 3);
    for (let i = 0; i < weld.length; i++) {
      const k = `${Math.round(pos[3 * i] * 2e5)},${Math.round(pos[3 * i + 1] * 2e5)},${Math.round(pos[3 * i + 2] * 2e5)}`;
      if (!key.has(k)) key.set(k, i);
      weld[i] = key.get(k);
    }
    const seen = new Map(), all = [];
    for (let t = 0; t < tri.length; t += 3) {
      const a = tri[t], b = tri[t + 1], c = tri[t + 2];
      const ux = pos[3 * b] - pos[3 * a], uy = pos[3 * b + 1] - pos[3 * a + 1], uz = pos[3 * b + 2] - pos[3 * a + 2];
      const vx = pos[3 * c] - pos[3 * a], vy = pos[3 * c + 1] - pos[3 * a + 1], vz = pos[3 * c + 2] - pos[3 * a + 2];
      let nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
      const len = Math.hypot(nx, ny, nz);
      if (len < 1e-14) continue;
      nx /= len; ny /= len; nz /= len;
      for (const [p, q] of [[a, b], [b, c], [c, a]]) {
        const wp = weld[p], wq = weld[q];
        if (wp === wq) continue;
        const k = wp < wq ? wp * 4294967296 + wq : wq * 4294967296 + wp;
        const e = seen.get(k);
        if (e) { e.n.push([nx, ny, nz]); } else { seen.set(k, { p, q, n: [[nx, ny, nz]] }); all.push(k); }
      }
    }
    const feature = [], mesh = [];
    for (const k of all) {
      const e = seen.get(k);
      mesh.push(e.p, e.q);
      const sharp = e.n.length === 1 || e.n.length > 2 || e.n[0][0] * e.n[1][0] + e.n[0][1] * e.n[1][1] + e.n[0][2] * e.n[1][2] < 0.866;
      if (sharp) feature.push(e.p, e.q);
    }
    return { feature: new Uint32Array(feature), mesh: new Uint32Array(mesh) };
  }

  // The field the picture is coloured by: the scene's own, or one of its alternatives (a solved model has several).
  const current = () => {
    const f = fieldIx > 0 && scene.fields && scene.fields[fieldIx - 1];
    return f ? { label: f.label, range: f.range, val: f.val, unit: f.unit || '', parts: false } : { label: scene.field, range: scene.range, val: scene.val, unit: scene.unit || '', parts: !!scene.parts };
  };
  function upload() {
    if (!gl || !scene || scene.empty) { bufs = null; return; }
    if (bufs) { gl.deleteVertexArray(bufs.vao); for (const b of bufs.b) gl.deleteBuffer(b); }
    const pos = new Float32Array(bytes(scene.pos)), val = new Float32Array(bytes(current().val)), tri = new Uint32Array(bytes(scene.tri));
    const vao = gl.createVertexArray(); gl.bindVertexArray(vao);
    const mk = (target, data) => { const b = gl.createBuffer(); gl.bindBuffer(target, b); gl.bufferData(target, data, gl.STATIC_DRAW); return b; };
    const bp = mk(gl.ARRAY_BUFFER, pos); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    const bv = mk(gl.ARRAY_BUFFER, val); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 1, gl.FLOAT, false, 0, 0);
    const bt = mk(gl.ELEMENT_ARRAY_BUFFER, tri);
    const e = edges(pos, tri);
    const be = mk(gl.ELEMENT_ARRAY_BUFFER, e.feature), bm = mk(gl.ELEMENT_ARRAY_BUFFER, e.mesh);
    let radius = 0;
    for (let i = 0; i < pos.length; i += 3) radius = Math.max(radius, Math.hypot(pos[i], pos[i + 1], pos[i + 2]));
    bufs = { vao, b: [bp, bv, bt, be, bm], tri: bt, feature: be, mesh: bm, nTri: tri.length, nFeature: e.feature.length, nMesh: e.mesh.length, radius: radius || 1, seeThrough: scene.translucent || null };
  }

  // The colour of the lines: dark on a light ground, light on a dark one (the native viewer's rule).
  function ground() {
    const g = GROUND[ui.bg];
    const [top, bottom] = g || (ui.dark ? [[0.07, 0.08, 0.11], [0.07, 0.08, 0.11]] : [[0.93, 0.94, 0.96], [0.93, 0.94, 0.96]]);
    const mean = [0, 1, 2].map((k) => (top[k] + bottom[k]) / 2);
    const luma = 0.2126 * mean[0] + 0.7152 * mean[1] + 0.0722 * mean[2];
    const visible = luma < 0.45 ? [0.93, 0.95, 0.98] : [0.05, 0.07, 0.1];
    const toward = (t) => visible.map((v, k) => v + (mean[k] - v) * t);
    return { top, bottom, visible, hidden: toward(0.72), mesh: toward(0.5), themed: !g };
  }

  function draw() {
    if (!gl || !glc) return;
    const d = window.devicePixelRatio || 1, W = glc.clientWidth, H = glc.clientHeight;
    const w = Math.max(1, Math.round(W * d)), h = Math.max(1, Math.round(H * d));
    if (glc.width !== w || glc.height !== h) { glc.width = w; glc.height = h; }
    const g = ground();
    glc.style.background = g.themed ? '' : `linear-gradient(${hex(g.top)},${hex(g.bottom)})`;
    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (!bufs || W < 2 || H < 2) return;
    const base = (0.85 / bufs.radius) * Math.min(1, W / H), ky = base * ui.zoom, kx = ky * H / W;
    const parts = current().parts;
    const cam = [Math.cos(ui.yaw), Math.sin(ui.yaw), Math.cos(ui.pitch), Math.sin(ui.pitch)];
    const use = (pr, bias) => {
      gl.useProgram(pr.p);
      gl.uniform4f(pr.u.uCam, ...cam); gl.uniform4f(pr.u.uView, kx, ky, ui.px, ui.py);
      gl.uniform1f(pr.u.uBias, bias); gl.uniform2f(pr.u.uRange, current().range[0], current().range[1]);
    };
    const key = ui.key.flat();
    gl.bindVertexArray(bufs.vao);
    const fill = (colour) => {
      use(prog.fill, 0);
      gl.uniform3fv(prog.fill.u.uKey, key); gl.uniform1f(prog.fill.u.uParts, parts ? 1 : 0);
      gl.colorMask(colour, colour, colour, colour);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, bufs.tri);
      // Triangles from `first` on are see-through (what they enclose shows): solid ones first, then those blended
      // over them without writing depth. A depth-only pass (hidden lines) takes them all as solid.
      const see = colour && bufs.seeThrough;
      const solid = see ? Math.min(bufs.nTri, 3 * see.first) : bufs.nTri;
      gl.uniform1f(prog.fill.u.uAlpha, 1);
      gl.drawElements(gl.TRIANGLES, solid, gl.UNSIGNED_INT, 0);
      if (solid < bufs.nTri) {
        gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
        gl.uniform1f(prog.fill.u.uAlpha, see.opacity);
        gl.drawElements(gl.TRIANGLES, bufs.nTri - solid, gl.UNSIGNED_INT, 4 * solid);
        gl.disable(gl.BLEND); gl.depthMask(true);
      }
      gl.colorMask(true, true, true, true);
    };
    const lines = (buffer, n, colour, depthFunc, bias) => {
      if (!n) return;
      use(prog.line, bias);
      gl.uniform3fv(prog.line.u.uColor, colour);
      if (depthFunc) { gl.enable(gl.DEPTH_TEST); gl.depthFunc(depthFunc); } else gl.disable(gl.DEPTH_TEST);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buffer);
      gl.drawElements(gl.LINES, n, gl.UNSIGNED_INT, 0);
    };
    gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LESS);
    const st = ui.style;
    if (st === 'shaded' || st === 'edges') fill(true); else if (st === 'hlv' || st === 'hlr') fill(false);
    const bias = 6e-5, solid = st !== 'wire';
    if (st === 'hlv') lines(bufs.feature, bufs.nFeature, g.hidden, gl.GREATER, bias);
    if (ui.mesh) lines(bufs.mesh, bufs.nMesh, g.mesh, solid ? gl.LEQUAL : 0, bias);
    if (st !== 'shaded') lines(bufs.feature, bufs.nFeature, g.visible, solid ? gl.LEQUAL : 0, bias * 2);
    gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LESS);
  }
  function later() { if (!dirty) { dirty = true; requestAnimationFrame(() => { dirty = false; draw(); }); } }

  // ---- camera ----------------------------------------------------------------------------------------------
  function attach() {
    const el = glc;
    let drag = null;
    el.addEventListener('pointerdown', (e) => { try { el.setPointerCapture(e.pointerId); } catch (err) { /* a synthetic pointer: nothing to capture */ } drag = { x: e.clientX, y: e.clientY, pan: e.button === 2 || e.shiftKey }; });
    el.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
      drag.x = e.clientX; drag.y = e.clientY;
      if (drag.pan) { ui.px += 2 * dx / el.clientWidth; ui.py -= 2 * dy / el.clientHeight; } else { ui.yaw += dx * 0.008; ui.pitch = Math.max(-Math.PI / 2, Math.min(Math.PI / 2, ui.pitch + dy * 0.008)); }
      later();
    });
    const up = () => { drag = null; };
    el.addEventListener('pointerup', up); el.addEventListener('pointercancel', up);
    el.addEventListener('contextmenu', (e) => e.preventDefault());
    el.addEventListener('wheel', (e) => { e.preventDefault(); ui.zoom = Math.max(0.2, Math.min(12, ui.zoom * Math.exp(-e.deltaY * 0.0015))); later(); }, { passive: false });
    el.addEventListener('dblclick', () => stdView('isometric'));
    el.addEventListener('keydown', (e) => {
      const k = e.key;
      if (k === 'ArrowLeft' || k === 'ArrowRight' || k === 'ArrowUp' || k === 'ArrowDown') {
        const dx = k === 'ArrowLeft' ? -1 : k === 'ArrowRight' ? 1 : 0;
        const dy = k === 'ArrowUp' ? -1 : k === 'ArrowDown' ? 1 : 0;
        if (e.shiftKey) { ui.px += dx * 0.08; ui.py -= dy * 0.08; }
        else { ui.yaw += dx * 0.12; ui.pitch = Math.max(-Math.PI / 2, Math.min(Math.PI / 2, ui.pitch + dy * 0.12)); }
        e.preventDefault(); later();
      } else if (k === '+' || k === '=') {
        ui.zoom = Math.max(0.2, Math.min(12, ui.zoom * 1.15)); e.preventDefault(); later();
      } else if (k === '-' || k === '_') {
        ui.zoom = Math.max(0.2, Math.min(12, ui.zoom / 1.15)); e.preventDefault(); later();
      } else if (k === '0' || k === 'Home') {
        e.preventDefault(); stdView('isometric');
      }
    });
    new ResizeObserver(() => { later(); onSize(); }).observe($('v3d'));
  }

  // ---- legend and the controls that belong to the picture ----------------------------------------------------
  const fmt = (v) => (Math.abs(v) >= 1e5 ? v.toExponential(2) : Math.abs(v) >= 100 || v === 0 ? Math.round(v).toLocaleString('en-US') : Number(v.toPrecision(3)).toString());
  function legend(keyLabels) {
    const el = $('vlegend');
    if (!scene || scene.empty) { el.hidden = true; return; }
    el.hidden = false;
    const cur = current(), parts = cur.parts;
    let html;
    if (!parts) {
      const stops = [0, 0.25, 0.5, 0.75, 1].map((t) => hex(colormap(t))).join(',');
      const mid = cur.range[0] < 0 && cur.range[1] > 0 ? '0' : fmt((cur.range[0] + cur.range[1]) / 2);
      html = `<div><b>${esc(cur.label)}</b> ${cur.unit ? `<span class="sub">${esc(cur.unit)}</span>` : ''}</div><div class="gb" style="background:linear-gradient(90deg,${stops})"></div><div class="row2"><span>${fmt(cur.range[0])}</span><span>${mid}</span><span>${fmt(cur.range[1])}</span></div>`;
    } else {
      html = `<div><b>Colour key</b></div><div class="key">${keyLabels.map((l, i) => `<label><input type="color" data-key="${i}" value="${hex(ui.key[i])}" aria-label="${esc(l)} colour">${esc(l)}</label>`).join('')}</div><button class="ghost" data-keyreset="1">Reset colours</button>`;
    }
    el.dataset.pos = ui.legend;
    if (el.dataset.html !== html) { el.dataset.html = html; el.innerHTML = html; }
  }

  function controls() {
    const opt = (list, v) => list.map(([k, t]) => `<option value="${k}"${k === v ? ' selected' : ''}>${t}</option>`).join('');
    return `<label>Style <select data-pic="style">${opt(STYLES, ui.style)}</select></label><label>Background <select data-pic="bg">${opt(BACKS, ui.bg)}</select></label><label>Legend <select data-pic="legend">${opt(CORNERS, ui.legend)}</select></label>`
      + '<h6>Camera</h6>'
      + `<div class="seg wide">${['front', 'back', 'left', 'right'].map((n) => `<button data-std="${n}">${n[0].toUpperCase() + n.slice(1)}</button>`).join('')}</div>`
      + `<div class="seg wide">${['top', 'bottom', 'isometric'].map((n) => `<button data-std="${n}">${n === 'isometric' ? 'Isometric' : n[0].toUpperCase() + n.slice(1)}</button>`).join('')}</div>`;
  }

  // ---- the drawings --------------------------------------------------------------------------------------------
  const INK = {
    outline: 'stroke="var(--dim)" stroke-width="1.4" fill="none"',
    thin: 'stroke="var(--dim)" stroke-width="1" fill="none" opacity=".85"',
    center: 'stroke="var(--accent)" stroke-width="1" stroke-dasharray="8 3 2 3" fill="none"',
    ghost: 'stroke="var(--warn)" stroke-width="1.3" stroke-dasharray="5 4" fill="none"',
    load: 'stroke="var(--accent2)" stroke-width="2.4" fill="none"',
  };
  const FILL = { housing: 'var(--soft)', bushing: 'color-mix(in srgb,var(--accent) 16%,var(--soft))', hole: 'var(--view)' };
  const inside = (poly, [x, y]) => { let c = false; for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) { const a = poly[i], b = poly[j]; if ((a[1] > y) !== (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]) c = !c; } return c; };
  function sketchSvg(l) {
    const n = (v) => (typeof v === 'number' ? v.toFixed(1) : v);
    const path = (p, close) => 'M' + p.map((q) => n(q[0]) + ' ' + n(q[1])).join('L') + (close ? 'Z' : '');
    let s = `<svg viewBox="0 0 ${l.w} ${l.h}" width="${l.w}" height="${l.h}" role="img" aria-label="${esc(l.title)}">`;
    for (const r of l.regions) s += `<path d="${path(r.p, true)}" fill="${FILL[r.fill]}" stroke="none"/>`;
    for (const t of l.strokes) {
      if (t.hatch) {
        const mid = [(t.p[0][0] + t.p[1][0]) / 2, (t.p[0][1] + t.p[1][1]) / 2];
        const r = l.regions.find((q) => q.fill !== 'hole' && inside(q.p, mid));
        s += `<path d="${path(t.p)}" stroke="${r && r.fill === 'bushing' ? 'var(--accent)' : 'var(--muted)'}" stroke-width="1" opacity=".7" fill="none"/>`;
      }
    }
    // An opening is painted over what is under it, so the hatching of the housing does not run through the bore.
    for (const r of l.regions) if (r.fill === 'hole') s += `<path d="${path(r.p, true)}" fill="var(--view)" stroke="none"/>`;
    for (const t of l.strokes) if (!t.hatch) s += `<path d="${path(t.p)}" ${INK[t.ink] || INK.thin} stroke-linejoin="round"/>`;
    for (const h of l.heads) {
      const [x, y] = h.tip, [dx, dy] = h.dir, b = [x - dx * 7, y - dy * 7], p = [-dy * 3.2, dx * 3.2];
      s += `<path d="M${n(x)} ${n(y)}L${n(b[0] + p[0])} ${n(b[1] + p[1])}L${n(b[0] - p[0])} ${n(b[1] - p[1])}Z" fill="${h.ink === 'load' ? 'var(--err)' : h.ink === 'ghost' ? 'var(--warn)' : 'var(--dim)'}" stroke="none"/>`;
    }
    for (const t of l.labels) s += `<text class="${t.ink}" x="${n(t.x)}" y="${n(t.y)}" text-anchor="middle" dominant-baseline="central">${esc(t.text)}</text>`;
    return s + '</svg>';
  }
  function sketches(m) {
    ['skAxial', 'skCross'].forEach((id, i) => {
      const box = $(id), pane = m.panes[i];
      if (!box) return; // a page with one drawing
      const svg = box.querySelector('.svgbox');
      const html = pane ? sketchSvg(pane) : `<div class="nodraw">${m.any ? '' : 'Nothing to draw: the inputs describe no bushing in a housing yet.'}</div>`;
      if (svg.dataset.html !== html) { svg.dataset.html = html; svg.innerHTML = html; }
      box.querySelector('.ttl').textContent = pane ? `${pane.title} · ${pane.caption}` : '';
    });
  }

  // The room each drawing has, for the program to lay it out in (none while it is not on show).
  function sizes() {
    const room = (id) => { const b = $(id); if (!b || b.offsetParent === null) return null; const r = b.querySelector('.svgbox').getBoundingClientRect(); return r.width > 40 && r.height > 40 ? { w: Math.round(r.width), h: Math.round(r.height) } : null; };
    const probe = document.createElement('span');
    probe.style.cssText = 'position:absolute;visibility:hidden;white-space:pre;font:10.5px -apple-system,"Segoe UI",system-ui,sans-serif';
    probe.textContent = 'Ø0.5000 in bore e/D 0.750 free edge 12345';
    document.body.appendChild(probe);
    const r = probe.getBoundingClientRect(), cw = r.width / probe.textContent.length, lh = Math.ceil(r.height);
    probe.remove();
    return { panes: [room('skAxial'), room('skCross')], charW: Math.round(cw * 100) / 100, lineH: lh };
  }

  return {
    ui, STYLES, BACKS, controls, sketches, sizes, stdView, draw: later,
    init(sizeCallback) { onSize = sizeCallback; setup(); if (gl) attach(); },
    webgl: () => !!gl,
    // The fields the picture can be coloured by, the current one first-selected: [label,...] (empty without a scene).
    fieldNames: () => (scene && !scene.empty && !scene.parts ? [scene.field, ...(scene.fields || []).map((f) => f.label)] : []),
    fieldIndex: () => fieldIx,
    setField(k) { if (!scene || k === fieldIx || k < 0 || k > (scene.fields || []).length) return; fieldIx = k; upload(); legend(keys); later(); },
    scene(m) { scene = m; if (fieldIx > (m.fields || []).length) fieldIx = 0; keys = m.keys || keys; $('empty3d').classList.toggle('on', !!m.empty); $('empty3d').textContent = m.empty ? m.label : ''; upload(); legend(keys); later(); },
    hasScene: () => !!scene,
    setDark(d) { ui.dark = d; later(); },
    set(k, v) { ui[k] = v; if (k === 'style' || k === 'bg' || k === 'mesh' || k === 'legend') store.set(k, v); if (k === 'legend') legend(keys); later(); },
    key(i, hexValue) { ui.key[i] = unhex(hexValue); store.set('key', ui.key); later(); },
    resetKey() { ui.key = DEFAULT_KEY.map((c) => c.slice()); store.set('key', ui.key); legend(keys); later(); },
    // Draw now and say what share of the canvas has something on it (the self test's proof that the picture is not blank).
    probe() {
      if (!gl || !bufs) return 0;
      draw();
      const px = new Uint8Array(glc.width * glc.height * 4);
      gl.readPixels(0, 0, glc.width, glc.height, gl.RGBA, gl.UNSIGNED_BYTE, px);
      let on = 0;
      for (let i = 3; i < px.length; i += 4) if (px[i] > 0) on++;
      return on / (glc.width * glc.height);
    },
    info: () => (bufs ? { triangles: bufs.nTri / 3, feature: bufs.nFeature / 2, mesh: bufs.nMesh / 2, radius: bufs.radius } : null),
  };
})();
