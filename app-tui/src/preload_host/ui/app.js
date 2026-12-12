'use strict';
// The Preload Analysis page: what is specific to it (the 3D joint or its section, the joint-curves drawer, the verdict
// hero over the result cards, the report step, the self test). The shell, the renderers and the input handling are
// html_kit's `panes.js`; the 3D picture and the section are `view.js`.
const PAGE = { name: 'Preload Analysis', units: 'US customary: in · lbf · psi' };

let plotOpen = false, lastSize = '';
function paintCenter(s) {
  const view = (e) => btn(e, '');
  const tick = (label, attr, on, tip) => `<label${tip ? ` title="${esc(tip)}"` : ''}>${esc(label)} <input type="checkbox" ${attr}${on ? ' checked' : ''}></label>`;
  const model = s.show === 'model';
  const pop = `<details class="pop" id="viewpop"${viewOpen ? ' open' : ''}><summary>View ▾</summary><div class="popbody right">`
    + tick('Mesh edges', 'data-pic="mesh"', View.ui.mesh, 'Display tessellation, not FE (M)') + View.controls() + '</div></details>';
  // Once the member model has answered, the joint can be coloured by each of its stresses; until then by part.
  const names = View.fieldNames(), ix = View.fieldIndex();
  const colour = model && names.length > 1
    ? `<label class="colourby">Colour by <select data-field aria-label="Colour by">${names.map((n, k) => `<option value="${k}"${k === ix ? ' selected' : ''}>${esc(n)}</option>`).join('')}</select></label>` : '';
  put($('float'), `<span class="seg" role="group" aria-label="View">${(s.views || []).map(view).join('')}</span>${colour}<span class="spacer"></span>${model ? pop : ''}`);
  $('views').dataset.show = s.show;
  $('ttl3').textContent = s.modelTitle || '';
  $('vfoot').textContent = [s.modelHint, s.viewNote].filter(Boolean).join(' · ');
  const curves = (s.under || []).find((c) => c.id === 'preload-curves');
  $('drawer').hidden = !curves;
  $('under').hidden = !plotOpen;
  $('plotHead').setAttribute('aria-expanded', String(plotOpen));
  $('plotToggle').textContent = plotOpen ? 'Collapse' : 'Expand';
  put($('under'), curves && plotOpen ? card(curves, false) : '');
  sendSize();
}
// The room the section has is the program's to lay out for: tell it whenever that changes.
function sendSize() {
  const z = View.sizes(), j = JSON.stringify(z);
  if (j === lastSize) return;
  lastSize = j;
  host({ op: 'size', panes: z.panes.map((p) => p || {}), charW: z.charW, lineH: z.lineH });
}
// The verdict is the hero; the other cards are the results, in the program's order. The report card is the dialog's.
function paintResults(s) {
  const all = s.results || [];
  const verdict = all.find((c) => c.id === 'preload-verdict');
  const v = verdict && verdict.items.find((i) => i.k === 'verdict');
  let hero = '';
  if (v) {
    const more = verdict.items.filter((i) => i !== v);
    hero = `<div class="hero ${v.tone === 'warn' ? 'warn' : 'ok'}"><div class="eyebrow">JOINT</div><div class="big"><h2>${esc(v.headline)}</h2></div><div class="gov">${esc(v.detail)}</div>${more.length ? `<div class="whylist">${dock(more, false)}</div>` : ''}</div>`;
  }
  // The narrow-window tab carries the verdict, so it can be read with the results closed.
  const chip = $('edgeChip');
  chip.className = 'chip2' + (v ? (v.tone === 'warn' ? ' tn-warn' : ' tn-on') : '');
  chip.textContent = v ? v.headline : '';
  put($('hero'), hero);
  // The step bar: the inputs make a joint; its margins hold; the case is saved.
  const done = (where, on) => document.querySelector(`.step[data-go="${where}"]`).classList.toggle('done', on);
  done('inputs', !!v && v.headline !== 'INVALID INPUT');
  done('results', !!v && v.headline === 'PASS');
  done('report', (s.chips || []).some((c) => c.text === 'saved'));
  const rest = all.filter((c) => c !== verdict && c.id !== 'preload-report');
  if (typing($('tab-results'))) repaintLater = true; else put($('tab-results'), rest.map((c) => card(c, false)).join(''));
  if ($('reportDlg').open) paintReport(s);
}
// The exported report's text, read before it is written.
function paintReport(s) {
  const report = (s.results || []).find((c) => c.id === 'preload-report');
  $('reportText').textContent = report ? report.items.map((i) => i.text).join('\n') : '';
  const save = (s.actions || []).find((e) => e.label === 'Export report');
  put($('reportActions'), (save ? btn(save, 'primary') : '') + '<button class="ghost" data-close-report>Close</button>');
}
function togglePlot() { plotOpen = !plotOpen; if (snap) paintCenter(snap); }
function pageClick(ev) {
  const t = ev.target;
  if (t.closest('#plotHead')) { togglePlot(); return true; }
  if (t.closest('[data-close-report]')) { $('reportDlg').close(); return true; }
  if (t.dataset && t.dataset.std) { View.stdView(t.dataset.std); return true; }
  if (t.dataset && t.dataset.keyreset) { View.resetKey(); return true; }
  return false;
}
function pageKey(ev) {
  const el = ev.target;
  if (el && el.id === 'plotHead' && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); togglePlot(); return true; }
  // The report dialog closes itself on Escape; the program has nothing to cancel.
  return ev.key === 'Escape' && $('reportDlg').open;
}
function pageStep(where) {
  if (where === 'results') drawer('rightPane', true);
  if (where === 'report' && snap) { paintReport(snap); $('reportDlg').showModal(); }
}
document.addEventListener('change', (ev) => {
  if (ev.target.matches && ev.target.matches('select[data-field]')) { View.setField(Number(ev.target.value)); repaintCenter(); }
});

kit.listen('preload', (m) => {
  if (panesMessage(m)) {
    // The colour choices follow the picture the program sends last.
    if (m.t === 'scene' && snap) repaintCenter();
    return;
  }
  if (m.t === 'sketch') { View.sketches(m); return; }
  if (m.t === 'init') { selftest = !!m.selftest; if (selftest) runSelftest(); }
});

// ---- self test (--selftest): drives the page the way a person would and reports what it saw -------------------
const find = (items, label) => (items || []).flatMap((c) => c.items || []).find((i) => i.label && i.label.toLowerCase().includes(label.toLowerCase()));
const header = (label) => document.querySelector(`#actions button[data-label="${label}"]`);
async function runSelftest() {
  await kit.selftest(async (check) => {
    const press = (key, target) => (target || document).dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    check('page has the program\'s first snapshot', await until(() => snap, 20000));
    check('palette applied', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim().startsWith('#'), getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
    check('title names the case', snap.title.startsWith('Preload Analysis'), snap.title);
    const rows = document.querySelectorAll('#inputs input[data-f]').length;
    check('inputs are edit boxes', rows >= 10, rows + ' boxes');
    check('menus are listed', document.querySelectorAll('#menus button').length >= 3, document.querySelectorAll('#menus button').length + ' menus');
    const hero = () => (document.querySelector('#hero h2') || {}).textContent;
    check('the verdict is the hero', await until(() => /PASS|REVIEW/.test(hero()), 5000), hero());
    const stepDone = (w) => document.querySelector(`.step[data-go="${w}"]`).classList.contains('done');
    check('the step bar: Inputs done, the case not yet saved', stepDone('inputs') && !stepDone('report'));

    // Typing a torque reaches the program and shows back in the box; the preload follows; undo brings both back.
    const boxFor = (name) => [...document.querySelectorAll('#inputs input[data-f]')].find((b) => b.getAttribute('aria-label').includes(name));
    const before = find(snap.inputs, 'Applied Torque').value;
    const governing = () => document.querySelector('#hero .gov').textContent;
    const answer = governing();
    const box = boxFor('Applied Torque');
    check('the torque has an edit box', !!box);
    box.focus();
    box.value = '480';
    press('Enter', box);
    check('typed value reached the program', await until(() => find(snap.inputs, 'Applied Torque').value.startsWith('480'), 5000), before + ' -> ' + find(snap.inputs, 'Applied Torque').value);
    check('the results follow the edit', await until(() => governing() !== answer, 5000), governing());
    const undo = header('Undo');
    check('undo is available after an edit', !!undo && !undo.classList.contains('off'));
    if (undo) undo.click();
    check('undo restores the value', await until(() => find(snap.inputs, 'Applied Torque').value === before, 5000));
    // A non-number is refused, and says so.
    const b2 = boxFor('Applied Torque');
    b2.focus(); b2.value = '1/4'; press('Enter', b2);
    check('a typed non-number is refused', await until(() => /not a number/.test(snap.status) && find(snap.inputs, 'Applied Torque').value === before, 3000), snap.status);
    check('a row explains itself on hover', [...document.querySelectorAll('#inputs [title]')].some((e) => e.title.length > 40));

    // The bolt picker opens as a modal, searches, and Escape closes it.
    const pick = (label) => [...document.querySelectorAll('#menus button')].find((b) => b.textContent.startsWith(label));
    const tool = async (menu, name) => {
      pick(menu).click();
      const b = [...document.querySelectorAll('#menu button')].find((e) => e.textContent.trim().startsWith(name));
      if (b) b.click();
      return !!b;
    };
    check('Tools > Bolt is there', await tool('Tools', 'Bolt'));
    check('the bolt picker opens', await until(() => snap.valueCard && !$('overlay').hidden, 5000));
    check('the picker lists bolts', document.querySelectorAll('#overlay .ch').length > 3);
    press('Escape');
    check('Escape closes the picker', await until(() => !snap.valueCard && $('overlay').hidden, 5000));

    // The advanced section folds, and a switch steps through its choices.
    const adv = document.querySelector('#inputs .advtoggle');
    check('the advanced settings toggle is there', !!adv);
    if (adv) { adv.click(); check('the advanced rows show', await until(() => !!find(snap.inputs, 'Member Stiffness'), 3000)); }

    // The picture: the joint in 3D, coloured by the member model's stress once it has answered.
    check('WebGL2 is available', View.webgl());
    check('the program sent the joint', await until(() => View.hasScene(), 20000));
    check('the 3D joint is not blank', await until(() => View.probe() > 0.02, 8000), 'coverage ' + View.probe().toFixed(3));
    check('the member model answers and its stresses colour the joint', await until(() => View.fieldNames().length > 1, 30000), View.fieldNames().join(', '));
    check('the cross-check is listed', await until(() => !!find(snap.results, 'FE C_m'), 5000));
    const yaw = View.ui.yaw, canvas = $('gl3d'), at = canvas.getBoundingClientRect();
    const ptr = (type, dx) => canvas.dispatchEvent(new PointerEvent(type, { clientX: at.left + 40 + dx, clientY: at.top + 40, pointerId: 7, bubbles: true, button: 0, buttons: 1 }));
    ptr('pointerdown', 0); ptr('pointermove', 30); ptr('pointerup', 30);
    check('dragging the 3D picture orbits it', View.ui.yaw !== yaw, yaw.toFixed(3) + ' -> ' + View.ui.yaw.toFixed(3));

    // The section: the same joint, dimensioned, with no two labels on top of each other.
    const viewButton = (name) => [...document.querySelectorAll('#float button[data-label]')].find((e) => e.dataset.label === name);
    viewButton('Section').click();
    check('the section shows', await until(() => $('views').dataset.show === 'sketch0', 5000), $('views').dataset.show);
    const labels = () => [...document.querySelectorAll('#skAxial text')].map((e) => e.getBoundingClientRect());
    check('the section has its dimensions', await until(() => labels().length >= 3, 10000), labels().length + ' labels');
    const l = labels();
    const clash = l.some((a, i) => l.some((b, j) => j > i && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1));
    check('section labels do not overlap', !clash);
    viewButton('3D joint').click();
    check('the 3D joint is back', await until(() => $('views').dataset.show === 'model', 5000));

    // The curves are a drawer under the picture.
    check('the curves drawer is offered', !$('drawer').hidden);
    $('plotHead').click();
    check('the curves drawer opens with both plots', await until(() => !$('under').hidden && $('under').querySelectorAll('svg').length >= 2, 3000));
    $('plotHead').click();
    check('the curves drawer closes', await until(() => $('under').hidden, 3000));

    // Saving marks the report step; the report is read in its dialog and exported.
    header('Save').click();
    check('the case saves', await until(() => stepDone('report'), 5000), snap.status);
    document.querySelector('.step[data-go="report"]').click();
    check('the report step shows the report', $('reportDlg').open && $('reportText').textContent.includes('Preload Analysis Report'));
    const exportBtn = $('reportActions').querySelector('button[data-label="Export report"]');
    check('the report can be exported', !!exportBtn);
    if (exportBtn) exportBtn.click();
    check('the report is written', await until(() => /Report written/.test(snap.status), 5000), snap.status);
    $('reportDlg').close();

    $('bHelp').click();
    check('Help opens', $('helpDlg').open && $('helpDlg').querySelectorAll('kbd').length >= 4);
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

View.init(() => { if (snap) sendSize(); });
if (!View.webgl()) { $('empty3d').classList.add('on'); $('empty3d').textContent = 'WebGL2 is not available here, so the 3D picture cannot be shown. Every number is unaffected.'; }
host({ op: 'ready' });
