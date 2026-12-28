/**
 * Harness for the plugin-site-settings render gate: the SHIPPED `PluginSection`
 * over the booking plugin's `site_settings`, inside the settings modal's own
 * classes at its real size. The Tauri boundary is the only stub
 * (`tauri-stub/site-settings-core.ts`); the form, its rows and i18n are the
 * shipped modules. `?theme=dark` and `?locale=zh-hans` pick the variant; `?version=<v>` has the
 * catalog answer that the plugin is installed at that version, once the spec calls `__mossRelease()`, and `&update=<v>` that a newer one is offered.
 * `?plugin=<id>` draws that channel's block on Channels, `&email` with the email channel's line above it.
 * `&line` draws the plugin's catalog line instead of its page, under a stand-in tile.
 * `?secret=held` holds Connect's answer until the spec calls `__mossSecretRelease()`,
 * `?secret=refused` has the service refuse it, `?secret=pattern` moss refuse its form,
 * `?secret=status-fails` the status read fail, and `?secret=connected` start connected.
 * `?live` has the plugin's service apply some settings as they are saved; the spec sets what it answers on
 * `__mossLive`, and `__mossFileChanged()` tells the page the settings file changed.
 */
(globalThis as unknown as { __TAURI__: { core: unknown } }).__TAURI__ = { core: {} };

import { ChannelsSection, PluginSection } from '../../../../app/settings/sections/plugin';
import { AddedLines } from '../../../../app/settings/sections/plugin-catalog/line';
import { SettingsTabs } from '../../../../app/settings/settings-tabs';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { PluginConfigInfo } from '../../../../app/bindings';
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { listen, __fireTauriEvent } from './tauri-stub/event';
import fixture from './fixtures/booking-site-settings.json';
// Registry manifests and SVGs, captured; no fabricated login capability.
import accounts from './fixtures/plugin-accounts.json';

const params = new URLSearchParams((globalThis as { __mossQuery?: string }).__mossQuery ?? '');
document.documentElement.setAttribute('data-theme', params.get('theme') === 'dark' ? 'dark' : 'light');
setLocale((params.get('locale') ?? 'en') as Parameters<typeof setLocale>[0]);
(globalThis as { __mossSiteValues?: unknown }).__mossSiteValues = fixture.values;
if (params.has('version')) {
  const g = globalThis as { __mossChannels?: unknown[]; __mossChannelsHeld?: Promise<void>; __mossRelease?: () => void };
  g.__mossChannels = [{ id: 'booking', installed: true, version: params.get('version'), update_available: params.get('update'), capabilities: [] }];
  g.__mossChannelsHeld = new Promise((release) => (g.__mossRelease = release));
}

// The calendar link as booking 0.5.0 declares it.
const CALENDAR = { id: 'calendar', label: 'iCal address', group: 'Calendar', service: 'commerce', path: '/sites/{site}/calendar', placeholder: 'https://calendar.google.com/…/basic.ics', pattern: '^(https|webcal)://', pattern_message: "Paste the calendar's secret address in iCal format." };
const secretMode = params.get('secret');
{
  const g = globalThis as { __mossSecret?: unknown; __mossSecretHeld?: Promise<void>; __mossSecretRelease?: () => void; __mossSecretRefusal?: string; __mossSecretStatusFails?: string };
  if (secretMode === 'held') g.__mossSecretHeld = new Promise((release) => (g.__mossSecretRelease = release));
  if (secretMode === 'refused') g.__mossSecretRefusal = 'The calendar address answered 404 Not Found';
  if (secretMode === 'pattern') g.__mossSecretRefusal = 'pattern';
  if (secretMode === 'connected') g.__mossSecret = { connected: true, host: 'calendar.google.com', read_at: Math.floor(Date.now() / 1000) - 180, error: null };
  if (secretMode === 'status-fails') g.__mossSecretStatusFails = 'Cannot reach the booking service';
}

// The engine's events over the stubbed bus; nothing else of the desktop host is read here.
host.engine = {
  ...host.engine,
  on: (channel, handler) => listen(channel, (e) => handler((e as { payload: never }).payload)),
};

const live = params.has('live') ? { keys: ['timezone', 'open', 'start_every', 'notice_hours', 'horizon_days'] } : null;
(globalThis as { __mossFileChanged?: () => void }).__mossFileChanged = () =>
  __fireTauriEvent('moss-event', { kind: 'SourceContentChanged', payload: { paths: ['.moss/config.toml'] } });
// The booking plugin has its time zone typed, so the live variant does too.
const settings = live ? fixture.site_settings.settings.map((f) => (f.key === 'timezone' ? { ...f, format: undefined } : f)) : fixture.site_settings.settings;

let config = {
  plugin_id: 'booking',
  plugin_name: fixture.plugin_name,
  settings: [],
  config_values: {},
  declared_credentials: [],
  login_capable: false,
  runs_binaries: [],
  runs_any_binary: false,
  site_settings: { ...fixture.site_settings, settings, secrets: [CALENDAR], live },
  translations: fixture.translations,
} as unknown as PluginConfigInfo;

const account = accounts.find((a) => a.manifest.name === params.get('plugin'));
if (account) {
  document.body.classList.add('own-titlebar');
  const manifest = account.manifest;
  const channel = manifest.contributes.channel;
  const settings = channel.setup.settings;
  const values = Object.fromEntries(settings.filter((f) => 'default' in f).map((f) => [f.key, 'default' in f ? f.default : null]));
  config = {
    ...config, plugin_id: manifest.name, plugin_name: manifest.display_name,
    login_capable: 'login' in channel && channel.login === true,
    settings: settings.filter((f) => !('at_sign_in' in f)), sign_in_asks: settings.filter((f) => 'at_sign_in' in f),
    config_values: values, site_settings: 'site_settings' in manifest.contributes ? manifest.contributes.site_settings : null, translations: {},
    declared_credentials: settings.filter((f) => f.type === 'secret' && !('hidden' in f && f.hidden)).map((f) => ({
      key: f.key, label: 'label' in f ? f.label : f.key, stored: false, help_url: null,
    })),
  } as unknown as PluginConfigInfo;
  const g = globalThis as unknown as {
    __mossConfig: unknown; __mossIcon: string; __mossChannels: unknown[];
    __mossFinishLogin: (name?: string, fail?: boolean) => void;
  };
  (globalThis as { __mossSiteValues?: unknown }).__mossSiteValues = {};
  g.__mossConfig = values;
  g.__mossIcon = account.icon;
  g.__mossChannels = [{ id: manifest.name, installed: true, version: manifest.version, update_available: params.get('update'), capabilities: [] }];
}

const modal = document.createElement('div');
// `visible` is the open state SettingsModal sets; without it modal.css keeps opacity 0.
modal.className = 'moss-modal moss-modal--settings visible';
const tabs = new SettingsTabs(() => {});
tabs.render(modal);
const content = document.createElement('div');
content.className = 'moss-settings-content';
modal.appendChild(content);
document.body.appendChild(modal);
const name = config.plugin_name;
if (params.has('line')) {
  tabs.setActiveItem('channels');
  const tile = document.createElement('button');
  tile.className = 'moss-plugin-catalog-item';
  tile.textContent = name;
  const list = document.createElement('div');
  list.append(tile);
  content.append(list);
  const lines = new AddedLines({ tileOf: () => tile, openPlugin: () => {}, partLabel: () => (account ? 'Channels' : name), remove: () => {} });
  lines.setPluginConfigs([config]);
  lines.show(config.plugin_id, name);
  content.setAttribute('data-mounted', '');
} else {
  const section = account ? new ChannelsSection([config], { email: params.has('email') }) : new PluginSection(config);
  if (section instanceof PluginSection) tabs.ensureItem(section.id, section.tabLabel);
  tabs.setAvailable(section.id, true);
  tabs.setActiveItem(section.id);
  void section.mount(content).then(() => content.setAttribute('data-mounted', ''));
}
