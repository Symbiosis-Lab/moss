// The "settings" surface: the moss window's Settings on its Install plugin page, and the App
// Settings window the app opens from it (app-settings.html). Scenes walk the path every plugin
// page names: the gear, App Settings, Preview features, back to the catalog.
import { setTheme, waitForReady } from './editor.js';

export { setTheme, waitForReady };

const PAGE_URL = new URL('../../app-settings.html', import.meta.url);
const LOCALES = new Set(['en', 'zh-hant', 'zh-hans']);

const TARGETS = {
  'settings.gear': (doc) => doc.querySelector('#moss-settings-button'),
  'settings.appSettings': (doc) => doc.querySelector('.moss-modal--settings.visible .moss-settings-tabs-bridge'),
  // The form's switches in order: crash reports, then Preview features.
  'appSettings.preview': (doc) => doc.querySelectorAll('.docs-app-settings-window:not([hidden]) .moss-toggle [role="switch"]')[1] ?? null,
  'appSettings.close': (doc) => doc.querySelector('.docs-app-settings-window:not([hidden]) .docs-app-settings-close'),
  'catalog.channels': (doc) => doc.querySelector('.moss-plugin-catalog-view[data-view="channels"]'),
  'catalog.plugin': (doc) => doc.querySelector('.moss-plugin-catalog-item[data-plugin-id="mastodon"]'),
  'catalog.tools': (doc) => doc.querySelector('.moss-plugin-catalog-view[data-view="tools"]'),
  'catalog.booking': (doc) => doc.querySelector('.moss-plugin-catalog-item[data-plugin-id="booking"]'),
  // The Services list: a short name for the service, Add service, then its row's fields.
  'booking.serviceId': (doc) => doc.querySelector('.moss-site-settings-map[data-map="services"] .moss-site-settings-add input'),
  'booking.addService': (doc) => doc.querySelector('.moss-site-settings-map[data-map="services"] [data-action="add"]'),
  'booking.serviceName': (doc) => doc.querySelector('[data-map="services"] .moss-disclosure [data-field="name"] input'),
  'booking.serviceRate': (doc) => doc.querySelector('[data-map="services"] .moss-disclosure [data-field="per_hour"] input'),
  'booking.serviceHoursTo': (doc) => doc.querySelector('[data-map="services"] .moss-disclosure [data-field="max"] input'),
  'booking.tab': (doc) => doc.querySelector('.moss-settings-tabs [role="tab"][data-section-id="booking"]'),
  'catalog.trust': (doc) => doc.querySelector('.moss-folder-trust-row button'),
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
