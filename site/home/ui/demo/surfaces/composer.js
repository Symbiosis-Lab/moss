// The "composer" surface: the app's email composer (site/home/ui/app-composer.html), the letter a
// writer sends to every subscriber. Same interface as surfaces/editor.js, whose theme switch, ready
// check and text end it shares: its body is the editor's CodeMirror.
import { setTheme, textEnd, waitForReady } from './editor.js';

export { setTheme, waitForReady };

const COMPOSER_URL = new URL('../../app-composer.html', import.meta.url);
const LOCALES = new Set(['en', 'zh-hant', 'zh-hans']);

const TARGETS = {
  'composer.bodyEnd': textEnd,
  // "Send → 248": opens the recap of who it goes to; only the recap's own button sends.
  'composer.send': (doc) => doc.querySelector('[data-action="send-now"]'),
};

export function findTarget(doc, name) {
  const find = TARGETS[name];
  if (!find) throw new Error(`Unknown composer target: "${name}"`);
  return find(doc) ?? null;
}

export const TARGET_NAMES = new Set(Object.keys(TARGETS));

export function frameUrl(locale) {
  const url = new URL(COMPOSER_URL);
  if (LOCALES.has(locale)) url.searchParams.set('lang', locale);
  return url.href;
}
