/**
 * Harness for the channel-picker render gate: the SHIPPED `PluginCatalogSection`
 * in the settings modal's own classes, beside the toolbar lifted from
 * index.html, with the shipped `syncControlPanelHighlight` selecting the ＋.
 * The Tauri boundary is the only stub (`tauri-stub/catalog-core.ts`).
 * `?theme=dark` picks the theme; `?added=<id>` starts with that channel added;
 * `?tool=offered` or `?tool=withdrawn` installs the tool in that state;
 * `?chips` puts a selected and an unselected channel in the toolbar, at rest.
 */
(globalThis as unknown as { __TAURI__: { core: unknown } }).__TAURI__ = { core: {} };

import { PluginCatalogSection } from '../../../../app/settings/sections/plugin-catalog';
import type { CatalogView } from '../../../../app/settings/sections/plugin-catalog/views';
import { SettingsTabs, SETTINGS_TABS } from '../../../../app/settings/settings-tabs';
import { syncControlPanelHighlight } from '../../../../app/settings/control-panel-highlight';
import { channelBadge } from '../../../../app/workflows/publication/channel-badge';
import { createChannelIcon } from '@symbiosis-lab/moss-ui/ui/components/channel-icon';

const params = new URLSearchParams((globalThis as { __mossQuery?: string }).__mossQuery ?? '');
const theme = params.get('theme') === 'dark' ? 'dark' : 'light';
document.documentElement.setAttribute('data-theme', theme);
// The toolbar floats over the previewed page and takes its theme from it.
document.documentElement.setAttribute('data-chrome-theme', theme);

const row = (
  id: string,
  capabilities: string[],
  contributions: string[],
  display_name: string | null = null,
  source = 'plugin',
) => ({
  id,
  version: '1.0.0',
  description: '',
  icon_url: null,
  capabilities,
  contributions,
  installed: id === 'email' || id === params.get('added'),
  source,
  display_name,
});
// The registry's plugins as moss reads them: channels, hosts, and a tool.
(globalThis as { __mossRoster?: unknown }).__mossRoster = [
  row('email', ['syndicate'], ['channel'], null, 'builtin'),
  row('matters', ['process', 'syndicate', 'login'], ['channel', 'jobs', 'processor']),
  row('github', ['deploy'], ['deploy_target']),
  row('onionpress', ['deploy'], ['deploy_target', 'stack']),
  row('bluesky', ['syndicate'], ['channel'], 'Bluesky'),
  row('ipfs', ['deploy'], ['deploy_target'], 'IPFS'),
  row('linkedin', ['syndicate'], ['channel'], 'LinkedIn'),
  row('mastodon', ['syndicate'], ['channel'], 'Mastodon'),
  {
    ...row('pdf-ocr', [], ['derivations'], 'PDF OCR'),
    ...(params.get('tool') === 'offered' && { installed: true, update_available: '2.0.0' }),
    ...(params.get('tool') === 'withdrawn' && {
      installed: true,
      refusal: { kind: 'revoked', reason: 'it sends pages to a server' },
    }),
  },
  row('xcom', ['syndicate'], ['channel'], 'X'),
];

const modal = document.createElement('div');
// `visible` is the open state SettingsModal sets; without it modal.css keeps opacity 0.
modal.className = 'moss-modal moss-modal--settings visible';
const tabs = new SettingsTabs(() => {});
tabs.render(modal);
for (const tab of SETTINGS_TABS) tabs.setAvailable(tab.id, true);
tabs.setActiveItem(SETTINGS_TABS.find((tab) => tab.variant === 'catalog')!.id);
const content = document.createElement('div');
content.className = 'moss-settings-content';
modal.appendChild(content);
document.body.appendChild(modal);

const section = new PluginCatalogSection();
(globalThis as { __mossCatalog?: PluginCatalogSection }).__mossCatalog = section;
// Each door's call as `app.ts` makes it; the settings rail's entry makes none.
const doors: Record<string, () => void> = {
  toolbar: () => section.show('channels'),
  editor: () => section.show('channels'),
  'add-host': () => section.show('hosts', { adoptHosts: true }),
  rail: () => {},
};
// Opened as the toolbar's ＋ opens it, unless a test names a door or a view.
if (params.has('view')) section.show(params.get('view') as CatalogView);
else doors[params.get('door') ?? 'toolbar']();
if (params.has('chips')) {
  // A chip as the publication manager builds one: the shipped icon, the
  // shipped badge for its state, and a logo with a colour of its own.
  const logo = (fill: string): string =>
    `<svg viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="5" fill="${fill}"/></svg>`;
  for (const [platform, fill, selected] of [['bluesky', '#1185fe', true], ['mastodon', '#6364ff', false]] as const) {
    const chip = document.createElement('button');
    chip.className = 'moss-syndication-button';
    chip.dataset.platform = platform;
    chip.classList.toggle('enabled', selected);
    chip.setAttribute('aria-pressed', String(selected));
    chip.appendChild(createChannelIcon({
      iconSvg: logo(fill),
      fallbackLetter: platform,
      badge: channelBadge(selected ? 'pending' : 'off'),
    }));
    document.getElementById('moss-syndication-buttons')!.appendChild(chip);
  }
} else {
  syncControlPanelHighlight('channels');
}
void section.mount(content).then(() => content.setAttribute('data-mounted', ''));
