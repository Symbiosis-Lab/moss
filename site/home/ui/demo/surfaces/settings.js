// The "settings" surface: the moss window's Settings on its Install plugin page (app-settings.html).
// Its scenes install Booking from the catalog and add a service in its tab.
import { setTheme, waitForReady } from './editor.js';

export { setTheme, waitForReady };

const PAGE_URL = new URL('../../app-settings.html', import.meta.url);
const LOCALES = new Set(['en', 'zh-hant', 'zh-hans']);

const TARGETS = {
  'settings.gear': (doc) => doc.querySelector('#moss-settings-button'),
  'catalog.tools': (doc) => doc.querySelector('.moss-plugin-catalog-view[data-view="tools"]'),
  'catalog.booking': (doc) => doc.querySelector('.moss-plugin-catalog-item[data-plugin-id="booking"]'),
  // The Services list: a short name for the service, Add service, then its row's fields.
  'booking.serviceId': (doc) => doc.querySelector('.moss-site-settings-map[data-map="services"] .moss-site-settings-add input'),
  'booking.addService': (doc) => doc.querySelector('.moss-site-settings-map[data-map="services"] [data-action="add"]'),
  'booking.serviceName': (doc) => doc.querySelector('[data-map="services"] .moss-disclosure [data-field="name"] input'),
  'booking.serviceRate': (doc) => doc.querySelector('[data-map="services"] .moss-disclosure [data-field="per_hour"] input'),
  'booking.tab': (doc) => doc.querySelector('.moss-settings-tabs [role="tab"][data-section-id="booking"]'),
};

export function findTarget(doc, name) {
  const find = TARGETS[name];
  if (!find) throw new Error(`Unknown click target: "${name}"`);
  return find(doc) ?? null;
}

export const TARGET_NAMES = new Set(Object.keys(TARGETS));

export function frameUrl(locale) {
  const url = new URL(PAGE_URL);
  if (LOCALES.has(locale)) url.searchParams.set('lang', locale);
  return url.href;
}
