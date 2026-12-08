'use strict';
// html_kit page glue, shared by every HTML workbench window (ADR-030). A classic script: load it first, before the page's
// own scripts, and do not declare `$`, `esc`, `host`, `put`, `until` or `kit` again. It holds no engineering and no
// layout; each page keeps its own renderers.
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
// Post a message to the program (`window.ipc` is WebView2's / WKWebView's bridge, set by the window).
const host = (m) => window.ipc.postMessage(JSON.stringify(m));
const until = (ok, ms) => new Promise((res) => {
  const t0 = Date.now();
  const iv = setInterval(() => { if (ok() || Date.now() - t0 > ms) { clearInterval(iv); res(ok()); } }, 40);
});

// A script error would otherwise leave a self test silent until its time limit. The program ignores `selftest` outside
// `--selftest`, so this is safe to send always. A page's own `window.onerror` is not needed.
addEventListener('error', (e) => host({ op: 'selftest', ok: false, lines: [`page error: ${e.message} (${String(e.filename).split('/').pop()}:${e.lineno})`] }));
addEventListener('unhandledrejection', (e) => host({ op: 'selftest', ok: false, lines: [`page error: ${e.reason}`] }));

// Set an element's HTML only when it changed, so frequent snapshots do not rebuild the page. A figure written with
// `kit.flow` is mounted after the rebuild (see below).
const lastHtml = new Map();
function put(el, html) {
  if (lastHtml.get(el) === html) return;
  lastHtml.set(el, html);
  el.innerHTML = html;
  if (kit.mountFlows && html.includes('data-nf=')) kit.mountFlows(el);
}

const kit = {
  /** The program's palette message (`pal`, built by `html_kit::window::palette_message`) as the page's base colour
   *  variables; `extra` maps more palette keys to variable names. Returns whether it is dark. Derived colours stay the
   *  page's own CSS (`color-mix` of these). */
  palette(p, extra) {
    const s = document.documentElement.style;
    const map = { bg: 'bg', panel: 'panel', raised: 'raised', line: 'line', side: 'field', text: 'text', dim: 'dim', muted: 'muted', accent: 'accent', link: 'accent2', select: 'select', onAccent: 'accentInk', good: 'ok', warn: 'warn', bad: 'err', ...extra };
    for (const k in map) if (p[k]) s.setProperty('--' + map[k], p[k]);
    s.setProperty('color-scheme', p.dark ? 'dark' : 'light');
    return !!p.dark;
  },

  /** The program calls `window.__<name>.recv(message)` for everything it sends (the protocol constant `Spec::recv`). */
  listen(name, recv) { window['__' + name] = { recv }; },

  /** Close a `<dialog>` from any `[data-close]` inside it. */
  closeDialogs() {
    document.addEventListener('click', (ev) => {
      const d = ev.target.closest && ev.target.closest('dialog');
      if (d && ev.target.closest('[data-close]')) d.close();
    });
  },

  /** Run a self test (`--selftest`): `run(check)` drives the page the way a person would and `check(name, pass, detail)`
   *  records what it saw. The result goes to the program, which prints it, writes the report and exits. A thrown error
   *  is reported as a failing check, never swallowed. `extra` lines (information only) can be pushed to `lines`. */
  async selftest(run) {
    const lines = [];
    let ok = true;
    const check = (name, pass, detail) => { lines.push(`host.selftest ${name}: ${pass ? 'ok' : 'FAILED'}${detail ? ' (' + detail + ')' : ''}`); if (!pass) ok = false; return !!pass; };
    try { await run(check, lines); } catch (e) { check('no script error', false, String(e && e.stack || e)); }
    host({ op: 'selftest', ok, lines });
  },

  // ---- animated numbers (NumberFlow, one vendored copy in `vendor/`, MIT) -------------------------------------
  // A figure the program formats ("18,402", "41.3s", "-12.3456") is written with `kit.flow(key, text)` as a placeholder
  // carrying that text; after the HTML is set (`put` does it), `mountFlows` swaps each placeholder for the one persistent
  // <number-flow> kept per key and gives it the number, so the digits roll instead of the element being rebuilt. The
  // program's text stays the fallback (library not loaded, or a figure that is not a plain number such as "1m 20s"). The
  // number handed over is parsed from that text, so the digits printed are the digits the program formatted: a page does
  // no rounding of its own.
  //   scoped  keys are per container (`root.id`) and a container's unseen keys are dropped on each mount
  //   gap     least milliseconds between updates of one element (a counter ticking every 100 ms would never settle; the
  //           last value is always delivered)
  flows({ scoped = false, gap = 0, onReady } = {}) {
    const els = new Map(), at = new Map();
    const state = { ready: false };
    const FIGURE = /^(-?)(\d[\d,]*)(\.\d+)?(\s?[a-zA-Z%]{0,3})$/;
    const flow = (key, text) => {
      const m = FIGURE.exec(String(text == null ? '' : text).trim());
      if (!m) return esc(text);
      const value = Number(m[1] + m[2].replace(/,/g, '') + (m[3] || ''));
      return `<span data-nf="${esc(key)}" data-v="${value}" data-d="${m[3] ? m[3].length - 1 : 0}" data-g="${m[2].includes(',') ? 1 : 0}" data-s="${esc(m[4])}">${esc(text)}</span>`;
    };
    const update = (el, v) => {
      const now = Date.now(), a = at.get(el) || { t: 0, timer: null };
      at.set(el, a);
      clearTimeout(a.timer);
      const wait = a.t + gap - now;
      if (wait <= 0 || el.value == null) { a.t = now; el.update(v); } else a.timer = setTimeout(() => { a.t = Date.now(); el.update(v); }, wait);
    };
    const mount = (root) => {
      if (!state.ready) return;
      const scope = scoped ? root.id + ':' : '', seen = new Set();
      for (const ph of root.querySelectorAll('[data-nf]')) {
        const key = scope + ph.dataset.nf, d = +ph.dataset.d, g = ph.dataset.g === '1';
        let el = els.get(key);
        if (!el) { el = document.createElement('number-flow'); el.locales = 'en-US'; els.set(key, el); }
        if (el.format?.minimumFractionDigits !== d || el.format?.useGrouping !== g) el.format = { minimumFractionDigits: d, maximumFractionDigits: d, useGrouping: g };
        el.numberSuffix = ph.dataset.s || '';
        ph.replaceWith(el);
        update(el, +ph.dataset.v);
        seen.add(key);
      }
      if (scoped) for (const key of [...els.keys()]) if (key.startsWith(scope) && !seen.has(key)) els.delete(key);
    };
    kit.mountFlows = mount;
    // `numberflow.js` (a module) fires this when the library is loaded.
    document.addEventListener('numberflow-ready', () => { state.ready = true; lastHtml.clear(); if (onReady) onReady(); });
    return { flow, mount, state };
  },
};
