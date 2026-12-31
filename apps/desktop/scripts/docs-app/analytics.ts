// The Analytics tab for the docs: the shipped settings rail and Analytics section in the settings
// dialog, over the invented visits answers.ts gives. Periods and the map's countries work as in
// the app; another tab, or anything else the stub refuses, says beside the press that it needs the
// app (refusal.ts), until the next input.
import { invoke, onRefusal } from '../../tests/render-gates/app/harness/tauri-stub/core';
import './answers';
import { showRefusal, type Note } from './refusal';
import { SettingsTabs } from '../../app/settings/settings-tabs';
import { AnalyticsSection } from '../../app/settings/sections/analytics';
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';

const lang = new URLSearchParams(location.search).get('lang') ?? 'en';
setLocale(lang as AppLocale);

const modal = document.createElement('div');
modal.className = 'moss-modal moss-modal--settings visible docs-analytics';
document.body.append(modal);

const tabs = new SettingsTabs(() => {
  tabs.setActiveItem('analytics');
  invoke('in_app_page').catch(() => {});
}, () => {
  invoke('in_app_page').catch(() => {});
});
tabs.render(modal);
for (const id of ['deployment', 'services', 'ai', 'analytics', 'email', 'channels']) tabs.setAvailable(id, true);
tabs.setActiveItem('analytics');

const content = document.createElement('div');
content.className = 'moss-settings-content';
modal.append(content);

let pressed: Element | null = null;
let note: Note | null = null;
const input = (event: Event): void => {
  note?.remove();
  note = null;
  pressed = event.target as Element;
};
document.addEventListener('pointerdown', input, { capture: true });
document.addEventListener('keydown', input, { capture: true });
onRefusal((r) => {
  if (pressed?.isConnected) note = showRefusal(r.kind, pressed, lang);
});

void new AnalyticsSection().mount(content).then(() => {
  document.documentElement.dataset.ready = '1';
});
