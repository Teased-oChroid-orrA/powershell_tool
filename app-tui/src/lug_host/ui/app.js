'use strict';
// The Lug Analysis page: what is specific to it (one 3D picture of the flat lug, the plots drawer, the verdict hero over
// the check and result cards, the self test). The shell, the renderers and the input handling are html_kit's `panes.js`;
// the 3D picture is `view.js`.
const PAGE = { name: 'Lug Analysis', units: 'US customary: in · lbf · psi · deg F' };

let plotOpen = false;
function paintCenter(s) {
  const tick = (label, attr, on, tip) => `<label${tip ? ` title="${esc(tip)}"` : ''}>${esc(label)} <input type="checkbox" ${attr}${on ? ' checked' : ''}></label>`;
  const pop = `<details class="pop" id="viewpop"${viewOpen ? ' open' : ''}><summary>View ▾</summary><div class="popbody right">`
    + tick('Mesh edges', 'data-pic="mesh"', View.ui.mesh, 'Display tessellation, not FE (M)') + View.controls() + '</div></details>';
  // The solved lug can be coloured by each of its fields; before the field is in, the parts are coloured by the key.
  const names = View.fieldNames(), ix = View.fieldIndex();
  const colour = names.length > 1
    ? `<label class="colourby">Colour by <select data-field aria-label="Colour by">${names.map((n, k) => `<option value="${k}"${k === ix ? ' selected' : ''}>${esc(n)}</option>`).join('')}</select></label>` : '';
  put($('float'), `${colour}<span class="spacer"></span>${pop}`);
  $('ttl3').textContent = s.modelTitle || '';
  $('vfoot').textContent = [s.modelHint, s.viewNote].filter(Boolean).join(' · ');
  const vs = s.viewStatus;
  $('viewStatus').hidden = !vs;
  put($('viewStatus'), vs ? `<span class="${tn(vs.tone).trim()}">${esc(vs.text)}</span>` : '');
  const plots = s.under || [];
  $('drawer').hidden = !plots.length;
  $('under').hidden = !plotOpen;
  $('plotHead').setAttribute('aria-expanded', String(plotOpen));
  $('plotToggle').textContent = plotOpen ? 'Collapse' : 'Expand';
  put($('under'), plots.length && plotOpen ? plots.map((c) => card(c, false)).join('') : '');
}
// The verdict is the hero; every other card is a result, in the program's order.
function paintResults(s) {
  const all = s.results || [];
  const verdict = all.find((c) => c.id === 'lug-verdict');
  const v = verdict && verdict.items.find((i) => i.k === 'verdict');
  let hero = '';
  if (v) {
    const bad = v.tone === 'warn';
    hero = `<div class="hero ${bad ? 'warn' : v.tone === 'on' ? 'ok' : ''}"><div class="eyebrow">RESULT${verdict.tag === 'stale' ? ' · STALE' : ''}</div><div class="big"><h2>${esc(v.headline)}</h2></div><div class="gov">${esc(v.detail)}</div></div>`;
  }
  // The narrow-window tab carries the verdict, so it can be read with the results closed.
  const chip = $('edgeChip');
  chip.className = 'chip2' + (v && verdict.tag !== 'stale' ? (v.tone === 'warn' ? ' tn-warn' : v.tone === 'on' ? ' tn-on' : '') : '');
  chip.textContent = v ? v.headline : '';
  put($('hero'), hero);
  // The step bar: Inputs is always done, Results once the analysis of these inputs is in.
  document.querySelector('.step[data-go="inputs"]').classList.add('done');
  document.querySelector('.step[data-go="results"]').classList.toggle('done', !!(v && verdict.tag === 'current'));
  const rest = all.map((c) => (c === verdict ? { ...c, items: c.items.filter((i) => i.k !== 'verdict') } : c));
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

kit.listen('lug', (m) => {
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
async function runSelftest() {
  await kit.selftest(async (check) => {
    const press = (key, target) => (target || document).dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    check('page has the program\'s first snapshot', await until(() => snap, 20000));
    check('palette applied', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim().startsWith('#'), getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
    check('title names the case', snap.title.startsWith('Lug Analysis'), snap.title);
    const rows = document.querySelectorAll('#inputs input[data-f]').length;
    check('inputs are edit boxes', rows >= 8, rows + ' boxes');
    check('menus are listed', document.querySelectorAll('#menus button').length >= 3, document.querySelectorAll('#menus button').length + ' menus');
    check('rows carry their explanation as a tooltip', [...document.querySelectorAll('#inputs .lab')].some((e) => e.title.length > e.textContent.length + 20));
    check('Export report is offered with a reason while nothing is analysed', !!header('Export report'));

    // Typing a hole diameter reaches the program and shows back in the box; undo brings the old value back.
    const boxFor = (name) => [...document.querySelectorAll('#inputs input[data-f]')].find((b) => b.getAttribute('aria-label').includes(name));
    const before = find(snap.inputs, 'Hole Diameter').value;
    const box = boxFor('Hole Diameter');
    check('the hole diameter has an edit box', !!box);
    box.focus();
    box.value = '0.55';
    press('Enter', box);
    check('typed value reached the program', await until(() => find(snap.inputs, 'Hole Diameter').value.startsWith('0.5500'), 5000), before + ' -> ' + find(snap.inputs, 'Hole Diameter').value);
    const undo = header('Undo');
    check('undo is available after an edit', !!undo && !undo.classList.contains('off'));
    if (undo) undo.click();
    check('undo restores the value', await until(() => find(snap.inputs, 'Hole Diameter').value === before, 5000));
    // A non-number leaves the value and says why.
    const b2 = boxFor('Hole Diameter');
    b2.focus(); b2.value = '1e'; press('Enter', b2);
    check('a typed non-number leaves the value', await until(() => find(snap.inputs, 'Hole Diameter').value === before && /not a number/.test(snap.status), 3000), find(snap.inputs, 'Hole Diameter').value + ' / ' + snap.status);

    // The lug material is a searchable list: it opens as a modal, narrows as the person types, and Escape closes it.
    const pick = document.querySelector('#inputs button.pickbtn');
    check('the material button is on the page', !!pick);
    if (pick) {
      pick.click();
      check('the material list opens', await until(() => snap.valueCard && !$('overlay').hidden, 5000));
      check('the list shows the catalog', snap.valueCard.rows.filter((r) => r.k === 'choice').length >= 5);
      press('Escape');
      check('Escape closes the list', await until(() => !snap.valueCard && $('overlay').hidden, 5000));
    }
    // The Advanced settings fold is a toggle of the program's: it brings the mesh and analysis rows.
    const adv = document.querySelector('#inputs .advtoggle');
    check('the advanced settings toggle is there', !!adv);
    const rowsClosed = document.querySelectorAll('#inputs .irow').length;
    if (adv) {
      adv.click();
      check('advanced settings open more rows', await until(() => document.querySelectorAll('#inputs .irow').length > rowsClosed, 5000), rowsClosed + ' rows');
      document.querySelector('#inputs .advtoggle').click();
      check('advanced settings close again', await until(() => document.querySelectorAll('#inputs .irow').length === rowsClosed, 5000));
    }

    // The analysis follows the inputs by itself: the verdict, the 3D picture of the contoured lug, the plots.
    check('WebGL2 is available', View.webgl());
    check('the program sent the picture', await until(() => View.hasScene(), 20000));
    const stepDone = (w) => document.querySelector(`.step[data-go="${w}"]`).classList.contains('done');
    check('the verdict is the hero', await until(() => document.querySelector('#hero .hero h2'), 170000), (document.querySelector('#hero h2') || {}).textContent);
    const word = (document.querySelector('#hero h2') || {}).textContent;
    check('the verdict names PASS, REVIEW or FAIL', /PASS|REVIEW|FAIL/.test(word), word);
    check('the step bar: Results is done once the analysis is current', await until(() => stepDone('results'), 5000));
    check('the checks are listed with their margins', document.querySelectorAll('#tab-results .stat').length >= 4);
    check('the margins are drawn as bars', document.querySelectorAll('#tab-results .bars .bar').length >= 2);
    check('the picture is contoured: colour fields to choose from', await until(() => View.fieldNames().length > 1, 30000), View.fieldNames().join(', '));
    check('the picture is not blank', await until(() => View.probe() > 0.02, 8000), 'coverage ' + View.probe().toFixed(3));
    const select = document.querySelector('select[data-field]');
    if (select) {
      select.value = '1';
      select.dispatchEvent(new Event('change', { bubbles: true }));
      check('the colour field changes', View.fieldIndex() === 1, String(View.fieldIndex()));
    }
    const exp = header('Export report');
    check('Export report is enabled once the analysis is in', !!exp && !exp.classList.contains('off'));
    if (exp) {
      exp.click();
      check('the report is written beside the case', await until(() => /Report written/.test(snap.status), 5000), snap.status);
    }

    // A changed input makes the result stale and says so; the analysis starts again by itself.
    const b3 = boxFor('Pin Load');
    b3.focus(); b3.value = String(Number(find(snap.inputs, 'Pin Load').value.split(' ')[0]) + 50); press('Enter', b3);
    check('a changed input marks the verdict stale or analyses again', await until(() => /STALE/.test((document.querySelector('#hero .eyebrow') || {}).textContent || '') || /analysing/.test(snap.chips.map((c) => c.text).join(' ')), 5000));
    check('the new analysis comes in', await until(() => !/STALE/.test((document.querySelector('#hero .eyebrow') || {}).textContent || '') && !!document.querySelector('#hero h2'), 170000));
    header('Undo').click();
    check('the analysis follows the undo', await until(() => !/STALE/.test((document.querySelector('#hero .eyebrow') || {}).textContent || ''), 170000));

    // The plots are a drawer under the picture.
    check('the plots drawer is offered', await until(() => !$('drawer').hidden, 5000));
    $('plotHead').click();
    check('the plots drawer opens', await until(() => !$('under').hidden && $('under').querySelector('svg'), 3000));
    $('plotHead').click();
    check('the plots drawer closes', await until(() => $('under').hidden, 3000));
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
