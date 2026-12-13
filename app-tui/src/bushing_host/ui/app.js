'use strict';
// The Bushing page: what is specific to it (the 3D picture with the two drawings, the through-wall drawer, the hero
// verdict and the three result tabs, the self test). The shell, the renderers and the input handling are html_kit's
// `panes.js`; the 3D picture and the drawings are `view.js`.
const PAGE = { name: 'Bushing', units: 'US customary: in · lbf · psi · °F' };
let rtab = 'results';

let plotOpen = false, lastSize = '', lastFocusSeq = 0;
function paintCenter(s) {
  const view = (e) => btn(e, '');
  const sw = s.switches || [];
  const named = (n) => sw.find((e) => e.label === n);
  const quarter = named('Quarter cut'), reset = named('Reset view');
  const tick = (label, attr, on, tip) => `<label${tip ? ` title="${esc(tip)}"` : ''}>${esc(label)} <input type="checkbox" ${attr}${on ? ' checked' : ''}></label>`;
  const is2d = s.show === 'sketch0' || s.show === 'sketch1';
  const pop = is2d ? '' : `<details class="pop" id="viewpop"${viewOpen ? ' open' : ''}><summary>3D Display ▾</summary><div class="popbody right">`
    + '<h6>Display</h6>'
    + (quarter ? tick(quarter.label, `data-a="${quarter.action}"`, quarter.checked) : '')
    + tick('Mesh edges', 'data-pic="mesh"', View.ui.mesh, 'Display tessellation, not FE (M)')
    + View.controls() + (reset ? btn(reset, '') : '') + '</div></details>';
  put($('float'), `<span class="seg" role="group" aria-label="View">${(s.views || []).map(view).join('')}</span>`
    + (!is2d && (s.fields || []).length ? `<span class="seg" role="group" aria-label="Colour by">${s.fields.map(view).join('')}</span>` : '')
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
    const tone = v && v.tone === 'err' ? 'err' : v && v.tone === 'warn' ? 'warn' : 'ok';
    hero = `<div class="hero ${tone}"><div class="eyebrow">${esc(verdict.title.toUpperCase())}</div>${v ? `<div class="big"><h2>${esc(v.headline)}</h2></div><div class="gov">${esc(v.detail)}</div><div class="acts">${v.actions.map((e) => btn(e, e.label.toLowerCase().startsWith('fix') ? 'primary' : '')).join('')}</div>` : ''}${more.length ? `<div class="whylist">${dock(more, false)}</div>` : ''}</div>`;
  }
  // The narrow-window tab carries the verdict, so it can be read with the results closed.
  const vitem = verdict && verdict.items.find((i) => i.k === 'verdict');
  const vtone = vitem ? (vitem.tone === 'err' ? 'err' : vitem.tone === 'warn' ? 'warn' : 'on') : '';
  const chip = $('edgeChip');
  chip.className = 'chip2' + (vtone ? ' tn-' + vtone : '');
  chip.textContent = verdict ? (vtone === 'on' ? 'PASS' : 'REVIEW') : '';
  put($('hero'), hero);
  // A box being typed into is never rebuilt under the caret (the cross-checks hold the CV fields).
  const pane = (el, html) => { if (typing(el)) repaintLater = true; else put(el, html); };
  pane($('tab-results'), rest.map((c) => card(c, false)).join(''));
  pane($('tab-fixes'), fixes ? card(fixes, false) : '<p class="sm">Nothing to fix.</p>');
  pane($('tab-cross'), cross.map((c) => card(c, false)).join(''));
  const running = cross.some((c) => c.tag === 'running'), stale = cross.some((c) => c.tagTone === 'warn'), cur = cross.some((c) => c.tag === 'current');
  const vstep = document.querySelector('.step[data-go="results"]');
  if (vstep) { vstep.classList.toggle('done', !!verdict && vtone === 'on'); vstep.classList.toggle('bad', !!verdict && vtone !== 'on'); }
  const cstep = document.querySelector('.step[data-go="cross"]');
  if (cstep) { cstep.classList.toggle('done', cur && !stale); cstep.classList.toggle('bad', stale); }
  const istep = document.querySelector('.step[data-go="inputs"]');
  if (istep) istep.classList.toggle('done', !!verdict);
  const fb = $('fixBadge');
  fb.hidden = !(fixes && fixes.tag);
  fb.textContent = fixes ? fixes.tag : '';
  const cb = $('crossBadge');
  cb.hidden = !(running || stale || cur);
  cb.textContent = running ? '…' : stale ? '!' : '✓';
  cb.className = 'badge' + (stale ? ' warn' : cur ? ' ok' : '');
  if (s.focusTab && s.focusTab.seq > lastFocusSeq) {
    lastFocusSeq = s.focusTab.seq;
    rtab = s.focusTab.tab;
    tabs();
    drawer('rightPane', true);
    const rs = $('rscroll'); if (rs) rs.scrollTop = 0;
  } else {
    tabs();
  }
}
function tabs() {
  document.querySelectorAll('[data-rtab]').forEach((b) => {
    const on = b.dataset.rtab === rtab;
    b.setAttribute('aria-selected', String(on));
    b.setAttribute('tabindex', on ? '0' : '-1');
  });
  ['results', 'fixes', 'cross'].forEach((k) => { $('tab-' + k).hidden = k !== rtab; });
  document.querySelectorAll('.step').forEach((b) => b.classList.toggle('on', b.dataset.go === rtab || (rtab === 'fixes' && b.dataset.go === 'results')));
}
function togglePlot() { plotOpen = !plotOpen; if (snap) paintCenter(snap); }
// The clicks and keys only this page uses; the shell calls these first.
function pageClick(ev) {
  const t = ev.target;
  if (t.closest('#plotHead')) { togglePlot(); return true; }
  if (t.dataset && t.dataset.std) { View.stdView(t.dataset.std); return true; }
  if (t.dataset && t.dataset.keyreset) { View.resetKey(); return true; }
  const tab = t.closest('[data-rtab]');
  if (tab) { closeMenu(); rtab = tab.dataset.rtab; tabs(); return true; }
  return false;
}
function pageKey(ev) {
  const el = ev.target;
  if (el && el.id === 'plotHead' && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); togglePlot(); return true; }
  if (el && el.dataset && el.dataset.rtab && (ev.key === 'ArrowLeft' || ev.key === 'ArrowRight')) {
    const list = [...document.querySelectorAll('[data-rtab]')];
    const i = list.indexOf(el), next = list[(i + (ev.key === 'ArrowRight' ? 1 : -1) + list.length) % list.length];
    if (next) { ev.preventDefault(); rtab = next.dataset.rtab; tabs(); next.focus(); return true; }
  }
  return false;
}
function pageStep(where) {
  if (where === 'results') { rtab = 'results'; tabs(); drawer('rightPane', true); }
  else if (where === 'cross') { rtab = 'cross'; tabs(); drawer('rightPane', true); }
  else if (where === 'send') {
    document.querySelectorAll('.step').forEach((b) => b.classList.remove('on'));
    const e = (snap.actions || []).find((x) => x.label.toLowerCase().startsWith('send'));
    if (e) { if (e.enabled) act(e.action); else toast(e.reason || 'Not available now'); }
  }
}

kit.listen('bushing', (m) => {
  if (panesMessage(m)) return;
  if (m.t === 'init') { selftest = !!m.selftest; if (selftest) runSelftest(); }
  else if (m.t === 'sketch') { View.sketches(m); sendSize(); }
});

// ---- self test (--selftest): drives the page the way a person would and reports what it saw -------------------
const find = (items, label) => (items || []).flatMap((c) => c.items || []).find((i) => i.label && i.label.toLowerCase().includes(label.toLowerCase()));
async function runSelftest() {
  await kit.selftest(async (check) => {
  const press = (key, target) => (target || document).dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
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
    // Clicking a Fixes button opens the Ways to fix tab automatically.
    const fixBtn = document.querySelector('#hero .acts button');
    if (fixBtn) {
      fixBtn.click();
      check('fixes button opens Ways to fix tab', await until(() => !$('tab-fixes').hidden, 5000));
      document.querySelector('[data-rtab="results"]').click();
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
    const checkTopDock = (tag) => {
      const hb = document.querySelector('header').getBoundingClientRect(), sb = document.querySelector('.steps').getBoundingClientRect();
      check(`header sits above the steps (${tag})`, hb.bottom <= sb.top + 1, Math.round(hb.bottom) + ' / ' + Math.round(sb.top));
      const dockItems = [...document.querySelectorAll('header #chips .chip2, header #actions button, header #menus button, header #bUnits button, header #bHelp, header #bTheme, .steps .step')];
      const dockOverflow = dockItems.filter((e) => {
        if (e.offsetParent === null) return false;
        const r = e.getBoundingClientRect();
        return r.right > innerWidth + 0.5 || r.left < -0.5 || (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis');
      }).map((e) => `${e.tagName}.${e.className}#${e.id}:${e.textContent.trim()}(${Math.round(e.scrollWidth)}/${Math.round(e.clientWidth)})`);
      check(`top dock items fit their boxes (${tag})`, dockOverflow.length === 0, dockOverflow.join('; '));
    };
    const realClick = async (el) => {
      const r = el.getBoundingClientRect(), cx = r.left + r.width / 2, cy = r.top + r.height / 2;
      const opts = { bubbles: true, cancelable: true, clientX: cx, clientY: cy, button: 0, buttons: 1, pointerId: 1, pointerType: 'mouse' };
      el.dispatchEvent(new PointerEvent('pointerdown', opts));
      el.dispatchEvent(new MouseEvent('mousedown', opts));
      const ae = document.activeElement;
      if (ae && ae !== el && ae.tagName === 'INPUT') {
        if (ae.dataset && ae.dataset.f != null && ae.value !== ae.dataset.v0) ae.dispatchEvent(new Event('change', { bubbles: true }));
        ae.blur();
      }
      await new Promise((res) => setTimeout(res, 40));
      el.dispatchEvent(new PointerEvent('pointerup', { ...opts, buttons: 0 }));
      el.dispatchEvent(new MouseEvent('mouseup', { ...opts, buttons: 0 }));
      el.click();
    };
    checkTopDock('US');
    // Single-click activation while an input is focused & edited (without pressing Enter first).
    const edBoxNow = () => [...document.querySelectorAll('#inputs input[data-f]')].find((b) => b.getAttribute('aria-label').includes('Edge Distance'));
    const fitBtn = (lbl) => [...document.querySelectorAll('#inputs .seg button')].find((b) => b.dataset.label === lbl);
    const shrinkBtn = fitBtn('Shrink Fit');
    check('Shrink Fit button present', !!shrinkBtn);
    if (edBoxNow() && shrinkBtn) {
      edBoxNow().focus();
      edBoxNow().value = '1.05';
      await realClick(shrinkBtn);
      check('single click activates Fit Type while input focused', await until(() => (fitBtn('Shrink Fit') || {}).getAttribute?.('aria-pressed') === 'true' && find(snap.inputs, 'Edge Distance').value.startsWith('1.05'), 5000));
      const pressBtn = fitBtn('Press Fit');
      if (pressBtn) { await realClick(pressBtn); await until(() => (fitBtn('Press Fit') || {}).getAttribute?.('aria-pressed') === 'true', 5000); }
    }
    if (edBoxNow()) {
      edBoxNow().focus();
      edBoxNow().value = '0.95';
      const siBtn = document.querySelector('#bUnits button[data-si="1"]');
      if (siBtn) {
        await realClick(siBtn);
        check('single click activates SI units while input focused', await until(() => !!snap.si && siBtn.getAttribute('aria-pressed') === 'true', 5000));
        checkTopDock('SI');
        const usBtn = document.querySelector('#bUnits button[data-si="0"]');
        if (usBtn) { await realClick(usBtn); await until(() => !snap.si, 5000); }
      }
      const fileMenuBtn = document.querySelector('#menus button[data-menu="0"]');
      if (fileMenuBtn) {
        await realClick(fileMenuBtn);
        check('single click opens File menu', !$('menu').hidden);
        press('Escape');
      }
    }
    // Single-click Why?, Advanced settings, and a cycle button.
    const whyBtn = document.querySelector('#hero button[data-label="Why?"]');
    if (whyBtn) {
      await realClick(whyBtn);
      check('single click toggles Why? checks', await until(() => !!document.querySelector('#hero button[data-label="Hide checks"]'), 3000));
      const hideBtn = document.querySelector('#hero button[data-label="Hide checks"]');
      if (hideBtn) { await realClick(hideBtn); await until(() => !!document.querySelector('#hero button[data-label="Why?"]'), 3000); }
    }
    const advBtn = document.querySelector('#inputs button.advtoggle');
    if (advBtn) {
      await realClick(advBtn);
      check('single click toggles Advanced settings', await until(() => find(snap.inputs, 'Advanced settings').value === 'shown', 3000));
      const advBtn2 = document.querySelector('#inputs button.advtoggle');
      if (advBtn2) { await realClick(advBtn2); await until(() => find(snap.inputs, 'Advanced settings').value === 'hidden', 3000); }
    }
    const cycBtn = document.querySelector('#inputs button.cyc:not(.pickbtn)');
    if (cycBtn) {
      const was = cycBtn.textContent;
      await realClick(cycBtn);
      check('single click cycles choice button', await until(() => (document.querySelector('#inputs button.cyc:not(.pickbtn)') || {}).textContent !== was, 3000));
    }
    // Single-click choice in Bore picker while search box is focused.
    const borePickBtn = document.querySelector('#inputs button.pk');
    if (borePickBtn) {
      await realClick(borePickBtn);
      await until(() => snap.valueCard && document.querySelector('#overlay .ch'), 5000);
      const searchInp = document.querySelector('#overlay input[data-card]');
      const choiceBtn = document.querySelector('#overlay .ch:not(.cur)');
      if (searchInp && choiceBtn) {
        searchInp.focus();
        await realClick(choiceBtn);
        check('single click picks Bore entry while search focused', await until(() => !snap.valueCard && $('overlay').hidden, 5000));
      } else { press('Escape'); }
    }
    // 3D Display popover opens on screen, not hidden behind left dock, and controls work.
    const viewSum = document.querySelector('#viewpop summary');
    if (viewSum) {
      await realClick(viewSum);
      await until(() => $('viewpop') && $('viewpop').open, 3000);
      const popBody = document.querySelector('#viewpop .popbody');
      const pr = popBody ? popBody.getBoundingClientRect() : null;
      const lr = $('leftPane').getBoundingClientRect();
      const visible = !!pr && pr.width > 100 && pr.left >= lr.right - 1 && pr.right <= innerWidth && pr.top >= 0 && pr.bottom <= innerHeight;
      check('3D Display dropdown is clear of left dock and in viewport', visible, pr ? `left:${Math.round(pr.left)} leftPaneRight:${Math.round(lr.right)} right:${Math.round(pr.right)}` : 'missing');
      const frontBtn = popBody && popBody.querySelector('button[data-std="front"]');
      if (frontBtn) await realClick(frontBtn);
      await realClick(document.querySelector('#title'));
      check('clicking outside closes 3D Display dropdown', await until(() => !$('viewpop') || !$('viewpop').open, 3000));
    }
    // Theme toggle + Why + Advanced + Fixes + Cross-checks + Undo/Redo.
    await realClick($('bTheme'));
    await until(() => document.documentElement.style.getPropertyValue('color-scheme').trim() === 'light' || document.documentElement.style.getPropertyValue('color-scheme').trim() === 'dark', 3000);
    checkTopDock('ThemeToggle');
    await realClick($('bTheme'));
    const wide = [...document.querySelectorAll('body *')].filter((e) => e.offsetParent !== null && e.getBoundingClientRect().right > innerWidth + 0.5).slice(0, 4).map((e) => `${e.tagName}.${e.className}#${e.id}:${Math.round(e.getBoundingClientRect().right)}`);
    check('no sideways scroll', document.documentElement.scrollWidth <= innerWidth + 1, document.documentElement.scrollWidth + ' of ' + innerWidth + (wide.length ? '; ' + wide.join(' ') : ''));
    const clipped = [...document.querySelectorAll('#inputs .lab')].filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.textContent);
    check('no input label is cut off', clipped.length === 0, clipped.join(', '));
  });
}

View.init(sendSize);
new ResizeObserver(sendSize).observe($('views'));
if (!View.webgl()) { $('empty3d').classList.add('on'); $('empty3d').textContent = 'WebGL2 is not available here, so the 3D picture cannot be shown. The drawings and every number are unaffected.'; }
host({ op: 'ready' });
