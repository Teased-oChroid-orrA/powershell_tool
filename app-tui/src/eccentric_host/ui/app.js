'use strict';
// The Eccentric Bushing page: what is specific to it (one 3D picture, the interface-pressure drawer, the verdict hero
// over the run cards, the self test). The shell, the renderers and the input handling are html_kit's `panes.js`; the 3D
// picture is `view.js`.
const PAGE = { name: 'Eccentric Bushing', units: 'US customary: in · lbf · psi' };

let plotOpen = false;
function paintCenter(s) {
  const view = (e) => btn(e, '');
  const tick = (label, attr, on, tip) => `<label${tip ? ` title="${esc(tip)}"` : ''}>${esc(label)} <input type="checkbox" ${attr}${on ? ' checked' : ''}></label>`;
  const pop = `<details class="pop" id="viewpop"${viewOpen ? ' open' : ''}><summary>View ▾</summary><div class="popbody right">`
    + tick('Mesh edges', 'data-pic="mesh"', View.ui.mesh, 'Display tessellation, not FE (M)') + View.controls() + '</div></details>';
  // The solved model can be coloured by each of its fields; the picture of the inputs is coloured by part.
  const names = View.fieldNames(), ix = View.fieldIndex();
  const colour = names.length > 1
    ? `<label class="colourby">Colour by <select data-field aria-label="Colour by">${names.map((n, k) => `<option value="${k}"${k === ix ? ' selected' : ''}>${esc(n)}</option>`).join('')}</select></label>` : '';
  put($('float'), `<span class="seg" role="group" aria-label="Picture">${(s.views || []).map(view).join('')}</span>${colour}<span class="spacer"></span>${pop}`);
  $('ttl3').textContent = s.modelTitle || '';
  $('vfoot').textContent = [s.modelHint, s.viewNote].filter(Boolean).join(' · ');
  const vs = s.viewStatus;
  $('viewStatus').hidden = !vs;
  put($('viewStatus'), vs ? `<span class="${tn(vs.tone).trim()}">${esc(vs.text)}</span>` : '');
  const profile = (s.under || []).find((c) => c.id === 'eccentric-profile');
  $('drawer').hidden = !profile;
  $('under').hidden = !plotOpen;
  $('plotHead').setAttribute('aria-expanded', String(plotOpen));
  $('plotToggle').textContent = plotOpen ? 'Collapse' : 'Expand';
  put($('under'), profile && plotOpen ? card(profile, false) : '');
}
// The spin check is the hero; every other card is a result or a run, in the program's order.
function paintResults(s) {
  const all = s.results || [];
  const verdict = all.find((c) => c.id === 'eccentric-verdict');
  const v = verdict && verdict.items.find((i) => i.k === 'verdict');
  let hero = '';
  if (v) {
    const bad = v.tone === 'warn';
    hero = `<div class="hero ${bad ? 'warn' : v.tone === 'on' ? 'ok' : ''}"><div class="eyebrow">SPIN CHECK${verdict.tag === 'stale' ? ' · STALE' : ''}</div><div class="big"><h2>${esc(v.headline)}</h2></div><div class="gov">${esc(v.detail)}</div>${v.actions.length ? `<div class="acts">${v.actions.map((e) => btn(e, '')).join('')}</div>` : ''}</div>`;
  }
  // The narrow-window tab carries the verdict, so it can be read with the results closed.
  const chip = $('edgeChip');
  chip.className = 'chip2' + (v && verdict.tag !== 'stale' ? (v.tone === 'warn' ? ' tn-warn' : v.tone === 'on' ? ' tn-on' : '') : '');
  chip.textContent = v ? v.headline : '';
  put($('hero'), hero);
  // The step bar: Inputs is always done, Analysis once the spin check is current (the session's own step state).
  document.querySelector('.step[data-go="inputs"]').classList.add('done');
  document.querySelector('.step[data-go="results"]').classList.toggle('done', !!(v && verdict.tag === 'current'));
  const rest = all.filter((c) => c.id !== 'eccentric-profile').map((c) => (c === verdict ? { ...c, items: c.items.filter((i) => i.k !== 'verdict') } : c));
  const html = rest.filter((c) => c.items.length).map((c) => card(c, false)).join('');
  if (typing($('tab-results'))) repaintLater = true; else put($('tab-results'), html);
}
function togglePlot() { plotOpen = !plotOpen; if (snap) paintCenter(snap); }
function pageClick(ev) {
  const t = ev.target;
  if (t.closest('#plotHead')) { togglePlot(); return true; }
  if (t.dataset && t.dataset.std) { View.stdView(t.dataset.std); return true; }
  if (t.dataset && t.dataset.keyreset) { View.resetKey(); return true; }
  return false;
}
function pageKey(ev) {
  const el = ev.target;
  if (el && el.id === 'plotHead' && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); togglePlot(); return true; }
  return false;
}
function pageStep(where) { if (where === 'results') drawer('rightPane', true); }
document.addEventListener('change', (ev) => {
  if (ev.target.matches && ev.target.matches('select[data-field]')) { View.setField(Number(ev.target.value)); repaintCenter(); }
});

kit.listen('eccentric', (m) => {
  if (panesMessage(m)) {
    // The colour choices follow the picture the program sends last.
    if (m.t === 'scene' && snap) repaintCenter();
    return;
  }
  if (m.t === 'init') { selftest = !!m.selftest; if (selftest) runSelftest(); }
});

// ---- self test (--selftest): drives the page the way a person would and reports what it saw -------------------
const find = (items, label) => (items || []).flatMap((c) => c.items || []).find((i) => i.label && i.label.toLowerCase().includes(label.toLowerCase()));
const header = (label) => document.querySelector(`#actions button[data-label="${label}"]`);
const chipBtn = (label) => [...document.querySelectorAll('#tab-results .keeps button')].find((b) => b.dataset.label === label);
async function runSelftest() {
  await kit.selftest(async (check) => {
    const press = (key, target) => (target || document).dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    check('page has the program\'s first snapshot', await until(() => snap, 20000));
    check('palette applied', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim().startsWith('#'), getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
    check('title names the case', snap.title.startsWith('Eccentric bushing'), snap.title);
    const rows = document.querySelectorAll('#inputs input[data-f]').length;
    check('inputs are edit boxes', rows >= 4, rows + ' boxes');
    check('menus are listed', document.querySelectorAll('#menus button').length >= 3, document.querySelectorAll('#menus button').length + ' menus');
    check('the run chips are on the page', !!chipBtn('Analyse') && !!chipBtn('Maximum offset') && !!chipBtn('Sweep'));
    check('no verdict before a run', !document.querySelector('#hero .hero'));

    // Typing an offset reaches the program and shows back in the box; undo brings the old value back.
    const boxFor = (name) => [...document.querySelectorAll('#inputs input[data-f]')].find((b) => b.getAttribute('aria-label').includes(name));
    const before = find(snap.inputs, 'Offset e').value;
    const box = boxFor('Offset e');
    check('the offset has an edit box', !!box);
    box.focus();
    box.value = '0.031';
    press('Enter', box);
    check('typed value reached the program', await until(() => find(snap.inputs, 'Offset e').value.startsWith('0.0310'), 5000), before + ' -> ' + find(snap.inputs, 'Offset e').value);
    check('the box shows the program\'s value', await until(() => document.activeElement !== boxFor('Offset e') && find(snap.inputs, 'Offset e').value.startsWith(boxFor('Offset e').value), 3000));
    const undo = header('Undo');
    check('undo is available after an edit', !!undo && !undo.classList.contains('off'));
    if (undo) undo.click();
    check('undo restores the value', await until(() => find(snap.inputs, 'Offset e').value === before, 5000));
    // A non-number leaves the value and says why.
    const b2 = boxFor('Offset e');
    b2.focus(); b2.value = '1e'; press('Enter', b2);
    check('a typed non-number leaves the value', await until(() => find(snap.inputs, 'Offset e').value === before, 3000), find(snap.inputs, 'Offset e').value);

    // The Bushing case picker opens as a modal, and Escape closes it.
    const pick = [...document.querySelectorAll('#inputs button')].find((b) => /Choose the Bushing case/.test(b.textContent));
    check('the case picker button is on the page', !!pick);
    if (pick) {
      pick.click();
      check('the picker opens', await until(() => snap.valueCard && !$('overlay').hidden, 5000));
      press('Escape');
      check('Escape closes the picker', await until(() => !snap.valueCard && $('overlay').hidden, 5000));
    }
    // The Advanced settings fold is a toggle of the program's.
    const adv = document.querySelector('#inputs .advtoggle');
    check('the advanced settings toggle is there', !!adv);

    // A run: Analyse gives the verdict, the 3D scene and the solved model.
    check('WebGL2 is available', View.webgl());
    check('the program sent the picture of the inputs', await until(() => View.hasScene(), 20000));
    const cover0 = View.probe();
    check('the picture of the inputs is not blank', cover0 > 0.02, 'coverage ' + cover0.toFixed(3));
    const solved = () => [...document.querySelectorAll('#float button[data-label]')].find((e) => e.dataset.label === 'Solved model');
    const stepDone = (w) => document.querySelector(`.step[data-go="${w}"]`).classList.contains('done');
    check('the step bar: Inputs done, Analysis still to do', stepDone('inputs') && !stepDone('results'));
    check('the solved model is not offered before an analysis', !!solved() && solved().classList.contains('off'));
    // A disabled entry still takes the click and says why in a toast.
    solved().click();
    check('a disabled entry says why', !$('toast').hidden && /analyse these inputs first/.test($('toastText').textContent), $('toastText').textContent);
    header('Analyse').click();
    check('a run shows in the status', await until(() => /analysis|field export|\(\d+ s\)/.test(snap.status), 15000), snap.status);
    check('the verdict is the hero', await until(() => document.querySelector('#hero .hero h2'), 170000), (document.querySelector('#hero h2') || {}).textContent);
    const word = (document.querySelector('#hero h2') || {}).textContent;
    check('the verdict names HOLDS, SPINS, THIN WALL or no torque', /HOLDS|SPINS|THIN WALL|NO SPIN TORQUE/.test(word), word);
    check('the Analyse button is back', await until(() => !!header('Analyse'), 5000));
    check('the step bar: Analysis is done once the spin check is current', stepDone('results'));
    check('the spin check lists its numbers', document.querySelectorAll('#tab-results .stat').length >= 4);
    solved().click();
    check('the solved model is offered after an analysis', await until(() => !solved().classList.contains('off'), 3000));
    check('the solved model shows', await until(() => /solved model/.test($('ttl3').textContent), 15000), $('ttl3').textContent);
    check('the solved model has colour fields', await until(() => View.fieldNames().length > 1, 15000), View.fieldNames().join(', '));
    check('the solved model is not blank', await until(() => View.probe() > 0.02, 8000), 'coverage ' + View.probe().toFixed(3));
    const select = document.querySelector('select[data-field]');
    if (select) {
      select.value = '1';
      select.dispatchEvent(new Event('change', { bubbles: true }));
      check('the colour field changes', View.fieldIndex() === 1, String(View.fieldIndex()));
    }
    // A changed input makes the result stale and says so.
    const b3 = boxFor('Offset e');
    b3.focus(); b3.value = '0.033'; press('Enter', b3);
    check('a changed input marks the verdict stale', await until(() => /STALE/.test((document.querySelector('#hero .eyebrow') || {}).textContent || ''), 5000));
    undo.click();

    // A long run can be cancelled.
    chipBtn('Maximum offset').click();
    check('the maximum offset starts', await until(() => /maximum offset/.test(snap.status), 15000), snap.status);
    check('Cancel replaces Analyse', await until(() => !!header('Cancel'), 5000));
    header('Cancel').click();
    check('the run cancels', await until(() => !!header('Analyse') && !/maximum offset/.test(snap.status), 60000), snap.status);

    // The pressure profile is a drawer under the picture.
    const prof = chipBtn('Pressure profile');
    if (prof && !prof.classList.contains('off')) {
      if (prof.getAttribute('aria-pressed') !== 'true') prof.click();
      check('the profile drawer is offered', await until(() => !$('drawer').hidden, 5000));
      $('plotHead').click();
      check('the profile drawer opens', await until(() => !$('under').hidden && $('under').querySelector('svg'), 3000));
      $('plotHead').click();
      check('the profile drawer closes', await until(() => $('under').hidden, 3000));
    }
    const yaw = View.ui.yaw, canvas = $('gl3d'), at = canvas.getBoundingClientRect();
    const ptr = (type, dx) => canvas.dispatchEvent(new PointerEvent(type, { clientX: at.left + 40 + dx, clientY: at.top + 40, pointerId: 7, bubbles: true, button: 0, buttons: 1 }));
    ptr('pointerdown', 0); ptr('pointermove', 30); ptr('pointerup', 30);
    check('dragging the 3D picture orbits it', View.ui.yaw !== yaw, yaw.toFixed(3) + ' -> ' + View.ui.yaw.toFixed(3));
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
  });
}

View.init(() => {});
if (!View.webgl()) { $('empty3d').classList.add('on'); $('empty3d').textContent = 'WebGL2 is not available here, so the 3D picture cannot be shown. Every number is unaffected.'; }
host({ op: 'ready' });
