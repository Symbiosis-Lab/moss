/** Harness for the editor-close render gate: the shipped module, driven directly instead of by Rust's signals. */

import { dryClosingDrop, hideClosingDrop, showClosingDrop } from '../../../../app/editor/closing-drop';

declare global {
  interface Window { showClosingDrop(): void; dryClosingDrop(): void; hideClosingDrop(): void }
}

window.showClosingDrop = showClosingDrop;
window.dryClosingDrop = dryClosingDrop;
window.hideClosingDrop = hideClosingDrop;
