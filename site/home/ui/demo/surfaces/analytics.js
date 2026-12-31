// The "analytics" surface: the app's Analytics tab in its settings dialog
// (site/home/ui/app-analytics.html), over invented visits. Theme and readiness work as the editor's.
import { setTheme, waitForReady } from './editor.js';

export { setTheme, waitForReady };

const URL_ = new URL('../../app-analytics.html', import.meta.url);
const LOCALES = new Set(['en', 'zh-hant', 'zh-hans']);

const TARGETS = {
  // The period chips head the section: 7d, 30d, 90d, 6m.
  'analytics.period': (doc) => doc.querySelectorAll('.moss-settings-content .moss-btn--small')[2] ?? null,
  // The United Kingdom's row in the list beside the map, by its country code; pressing it shows only its visits.
  'analytics.country': (doc) => doc.querySelector('.moss-geo-list .moss-geo-row[data-iso2="GB"]'),
};

export function findTarget(doc, name) {
  const find = TARGETS[name];
  if (!find) throw new Error(`Unknown click target: "${name}"`);
  return find(doc) ?? null;
}

export const TARGET_NAMES = new Set(Object.keys(TARGETS));

export function frameUrl(locale) {
  const url = new URL(URL_);
  if (LOCALES.has(locale)) url.searchParams.set('lang', locale);
  return url.href;
}
