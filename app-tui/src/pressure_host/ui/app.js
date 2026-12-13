'use strict';
// The Pressure Vessel page: what is specific to it (the 3D vessel or the line run in the middle, the stress plot drawer,
// the verdict hero over the result cards, the report step, the self test). The shell, the renderers and the input
// handling are html_kit's `panes.js`; the 3D picture is `view.js`.
const PAGE = { name: 'Pressure Vessel', units: 'US customary: in · lbf · psi · ksi · deg F' };

let plotOpen = false;
const byId = (cards, id) => (cards || []).find((c) => c.id === id);
function paintCenter(s) {
  const line = s.show === 'sketch0';
  const tick = (label, attr, on, tip) => `<label${tip ? ` title="${esc(tip)}"` : ''}>${esc(label)} <input type="checkbox" ${attr}${on ? ' checked' : ''}></label>`;
  const views = (s.views || []).length ? `<span class="seg">${s.views.map((e) => btn(e)).join('')}</span>` : '';
  const pop = `<details class="pop" id="viewpop"${viewOpen ? ' open' : ''}><summary>View ▾</summary><div class="popbody right">`
    + tick('Mesh edges', 'data-pic="mesh"', View.ui.mesh, 'Display tessellation, not FE (M)') + View.controls() + '</div></details>';
  const names = View.fieldNames(), ix = View.fieldIndex();
  const colour = names.length > 1
    ? `<label class="colourby">Colour by <select data-field aria-label="Colour by">${names.map((n, k) => `<option value="${k}"${k === ix ? ' selected' : ''}>${esc(n)}</option>`).join('')}</select></label>` : '';
  put($('float'), `${views}${line ? '' : colour}<span class="spacer"></span>${line ? '' : pop}`);
  $('v3d').hidden = line;
  $('linePage').hidden = !line;
  const run = byId(s.under, 'vessel-line-page');
  if (typing($('linePage'))) repaintLater = true; else put($('linePage'), line && run ? card(run, false) : '');
  $('ttl3').textContent = s.modelTitle || '';
  $('vfoot').textContent = [s.modelHint, s.viewNote].filter(Boolean).join(' · ');
  const vs = s.viewStatus;
  $('viewStatus').hidden = !vs;
  put($('viewStatus'), vs ? `<span class="${tn(vs.tone).trim()}">${esc(vs.text)}</span>` : '');
  const plots = byId(s.under, 'vessel-curves');
  $('drawer').hidden = !plots || line;
  $('under').hidden = !plotOpen;
  $('plotHead').setAttribute('aria-expanded', String(plotOpen));
  $('plotToggle').textContent = plotOpen ? 'Collapse' : 'Expand';
  put($('under'), plots && plotOpen ? card(plots, false) : '');
}
// The verdict is the hero; every other card but the report's text is a result, in the program's order.
function paintResults(s) {
  const all = s.results || [];
  const verdict = byId(all, 'vessel-verdict');
  const v = verdict && verdict.items.find((i) => i.k === 'verdict');
  let hero = '';
  if (v) hero = `<div class="hero ${v.tone === 'warn' ? 'warn' : 'ok'}"><div class="eyebrow">RESULT</div><div class="big"><h2>${esc(v.headline)}</h2></div><div class="gov">${esc(v.detail)}</div></div>`;
  // The narrow-window tab carries the verdict, so it can be read with the results closed.
  const chip = $('edgeChip');
  chip.className = 'chip2' + (v ? (v.tone === 'warn' ? ' tn-warn' : ' tn-on') : '');
  chip.textContent = v ? v.headline : '';
  put($('hero'), hero);
  const done = (where, on) => document.querySelector(`.step[data-go="${where}"]`).classList.toggle('done', !!on);
  done('inputs', v && v.headline !== 'INVALID');
  done('results', v && v.headline === 'PASS');
  done('report', (s.chips || []).some((c) => c.text === 'saved'));
  const html = all.filter((c) => c !== verdict && c.id !== 'vessel-report').map((c) => card(c, false)).join('');
  if (typing($('tab-results'))) repaintLater = true; else put($('tab-results'), html);
  if ($('reportDlg').open) paintReport(s);
}
function paintReport(s) {
  const report = byId(s.results, 'vessel-report');
  $('reportText').textContent = report ? report.items.map((i) => i.text).join('\n') : '';
}
function togglePlot() { plotOpen = !plotOpen; if (snap) paintCenter(snap); }
function pageClick(ev) {
  const t = ev.target;
  if (t.closest('#plotHead')) { togglePlot(); return true; }
  if (t.closest('#reportExport')) {
    const e = snap && (snap.actions || []).find((a) => a.label === 'Export report');
    if (e) act(e.action);
    $('reportDlg').close();
    return true;
  }
  if (t.dataset && t.dataset.std) { View.stdView(t.dataset.std); return true; }
  if (t.dataset && t.dataset.keyreset) { View.resetKey(); return true; }
  return false;
}
function pageKey(ev) {
  const el = ev.target;
  if (el && el.id === 'plotHead' && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); togglePlot(); return true; }
  // The report dialog closes itself on Escape; the program has nothing to cancel then.
  return ev.key === 'Escape' && $('reportDlg').open;
}
function pageStep(where) {
  if (where === 'results') drawer('rightPane', true);
  if (where === 'report' && snap) { paintReport(snap); $('reportDlg').showModal(); }
}
document.addEventListener('change', (ev) => {
  if (ev.target.matches && ev.target.matches('select[data-field]')) { View.setField(Number(ev.target.value)); repaintCenter(); }
});

kit.listen('vessel', (m) => {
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
    const boxFor = (name) => [...document.querySelectorAll('#inputs input[data-f]')].find((b) => b.getAttribute('aria-label').includes(name));
    const value = (name) => (find(snap.inputs, name) || {}).value || '';
    const type = (box, text) => { box.focus(); box.value = text; press('Enter', box); };
    const hero = () => (document.querySelector('#hero h2') || {}).textContent;
    const menu = async (title, label) => {
      const at = snap.menus.findIndex((m) => m.title === title);
      document.querySelector(`#menus button[data-menu="${at}"]`).click();
      [...document.querySelectorAll('#menu button')].find((b) => b.textContent.includes(label)).click();
    };

    check('page has the program\'s first snapshot', await until(() => snap, 20000));
    check('palette applied', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim().startsWith('#'));
    check('title names the case', snap.title.startsWith('Pressure Vessel'), snap.title);
    const rows = document.querySelectorAll('#inputs input[data-f]').length;
    check('inputs are edit boxes', rows >= 10, rows + ' boxes');
    check('menus are listed', document.querySelectorAll('#menus button').length >= 3);
    check('rows carry their explanation as a tooltip', [...document.querySelectorAll('#inputs .lab')].some((e) => e.title.length > e.textContent.length + 10));
    check('the verdict is the hero', await until(() => /PASS|REVIEW/.test(hero()), 5000), hero());
    check('WebGL2 is available', View.webgl());
    check('the program sent the picture', await until(() => View.hasScene(), 20000));
    check('the vessel can be coloured by five stresses', await until(() => View.fieldNames().length === 5, 5000), View.fieldNames().join(', '));

    const before = value('Outer Diameter');
    type(boxFor('Outer Diameter'), '8');
    check('a typed value reaches the program', await until(() => value('Outer Diameter').startsWith('8.0000'), 5000), value('Outer Diameter'));
    const undo = header('Undo');
    check('undo is offered after an edit', !!undo && !undo.classList.contains('off'));
    undo.click();
    check('undo restores the value', await until(() => value('Outer Diameter') === before, 5000));
    type(boxFor('Outer Diameter'), '-1');
    check('a refused value keeps what was typed and says why', await until(() => value('Outer Diameter') === '-1' && /greater than zero/.test(snap.status), 3000), value('Outer Diameter') + ' / ' + snap.status);
    type(boxFor('Outer Diameter'), '6');
    check('typing again applies', await until(() => value('Outer Diameter') === before, 5000), value('Outer Diameter'));

    const ends = value('End Condition');
    [...document.querySelectorAll('#inputs .irow')].find((r) => r.textContent.includes('End Condition')).querySelector('button').click();
    check('the end condition flips', await until(() => value('End Condition') !== ends, 5000), value('End Condition'));

    const pick = document.querySelector('#inputs button.pickbtn');
    check('the material button is on the page', !!pick);
    pick.click();
    check('the material list opens', await until(() => snap.valueCard && !$('overlay').hidden, 5000));
    press('Escape');
    check('Escape closes the list', await until(() => !snap.valueCard && $('overlay').hidden, 5000));

    $('plotHead').click();
    check('the stress plot opens', await until(() => document.querySelector('#under .plotwrap svg'), 3000));
    $('plotHead').click();

    await menu('Tools', 'Line run');
    check('the line run takes the middle', await until(() => snap.show === 'sketch0' && !$('linePage').hidden, 5000), snap.show);
    check('the run is drawn', await until(() => document.querySelector('#linePage .linerun svg'), 5000));
    check('the walls are solved and the margin curve drawn', await until(() => document.querySelector('#linePage .linerun path.curve'), 60000));
    const addAt = () => [...document.querySelectorAll('#linePage button')].find((b) => b.textContent.includes('Add requirement'));
    const count = () => document.querySelectorAll('#linePage table.mx')[document.querySelectorAll('#linePage table.mx').length - 1].querySelectorAll('tbody tr').length;
    const had = count();
    addAt().click();
    check('a requirement row is added from the table', await until(() => count() === had + 1, 5000), had + ' -> ' + count());
    const factor = document.querySelector('#linePage table.mx input[data-f]');
    check('table cells are edit boxes', !!factor);
    type(factor, 'Proof');
    check('a typed label reaches the table', await until(() => [...document.querySelectorAll('#linePage table.mx input')].some((i) => i.value === 'Proof'), 5000));
    [...document.querySelectorAll('#float button')].find((b) => b.textContent.includes('3D vessel')).click();
    check('the 3D vessel comes back', await until(() => snap.show === 'model' && !$('v3d').hidden, 5000), snap.show);

    document.querySelector('.step[data-go="report"]').click();
    check('the report opens with its text', await until(() => $('reportDlg').open && $('reportText').textContent.length > 200, 3000));
    $('reportExport').click();
    check('the report is written', await until(() => /Report written/.test(snap.status), 5000), snap.status);
  });
}

View.init(() => {});
if (!View.webgl()) { $('empty3d').classList.add('on'); $('empty3d').textContent = 'WebGL2 is not available here, so the 3D picture cannot be shown. Every number is unaffected.'; }
host({ op: 'ready' });
