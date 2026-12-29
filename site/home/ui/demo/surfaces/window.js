// The window's named targets, for the driver: the editor's (surfaces/editor.js) and the shell's own controls.
import { TARGET_NAMES as EDITOR_NAMES } from './editor.js';
export { findTarget } from './editor.js';

const controls = {
  'window.edit': doc => doc.querySelector('#moss-edit-button'),
  'window.phone': doc => doc.querySelector('.moss-device-toggle'),
  'window.divider': doc => doc.querySelector('.moss-webview-divider'),
  'window.left': doc => ({ getBoundingClientRect: () => new DOMRect(30, doc.defaultView.innerHeight / 2, 0, 0) }),
};
export const findControl = (doc, name) => controls[name](doc);
export const TARGET_NAMES = new Set([...EDITOR_NAMES, ...Object.keys(controls)]);
