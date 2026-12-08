/* Loads the vendored NumberFlow web component (`vendor/`, MIT) and tells the page it can use <number-flow>. */
import { canAnimate, prefersReducedMotion } from './vendor/index.mjs';
window.numberFlowMotion = { canAnimate, reduce: prefersReducedMotion }; /* what the library will do: read by the self test */
document.dispatchEvent(new Event('numberflow-ready'));
