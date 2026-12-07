/* Loads the vendored NumberFlow web component (`vendor/`, MIT) and tells the page it can use <number-flow>. */
import './vendor/index.mjs';
document.dispatchEvent(new Event('numberflow-ready'));
