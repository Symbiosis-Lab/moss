// The moss window for the Plugins page: the shipped title bar and rail, whose gear opens the
// shipped Settings modal on its Install plugin page, and the shipped App Settings form, which the
// app opens in its own window and this page opens in a small window over the main one. Turning on
// Preview features there lists the preview plugins in the catalog behind it (answers.ts). Adding
// a plugin and trusting the folder are refused, and the refusal says so beside the control.
import { __fireTauriEvent, listen } from '../../tests/render-gates/app/harness/tauri-stub/event';
import { answer, invoke, onRefusal } from '../../tests/render-gates/app/harness/tauri-stub/core';
import { answerPluginSettings } from './answers';
import { showRefusal } from './refusal';
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { applyStaticStrings } from '@symbiosis-lab/moss-ui/ui/i18n/apply-static-strings';
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { SettingsModal } from '../../app/settings/settings-modal';
import { SETTINGS_TABS } from '../../app/settings/settings-tabs';
import { PluginCatalogSection } from '../../app/settings/sections/plugin-catalog';
import { PluginSection } from '../../app/settings/sections/plugin';
import { homeOf } from '../../app/settings/sections/plugin-catalog/views';
import { commands } from '../../app/bindings';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { mountAppSettings, type AppSettingsController } from '../../app/launcher/app-settings';
import { askAtOpen, initFolderTrust } from '../../app/workflows/folder-trust/folder-trust';
import { getFolderTrust } from '../../app/platform/plugin-trust';
import { mountWebsiteGlobe } from '../../app/workflows/publication/publication-manager';
import { openProject } from '../../../../packages/moss-ui/src/demo/fixtures';

declare const __SHELL_HTML__: string;

const lang = new URLSearchParams(location.search).get('lang') ?? 'en';
setLocale(lang as AppLocale);

host.engine = {
  call: () => Promise.reject(new Error('no engine in the docs window')),
  on: (name, handler) => listen(name, (e) => handler((e as { payload: never }).payload)),
};
answerPluginSettings((on) => __fireTauriEvent('moss-event', { kind: 'PreviewFeatures', payload: { on } }));

document.body.classList.add('own-titlebar');
document.body.insertAdjacentHTML('afterbegin', __SHELL_HTML__);
applyStaticStrings();
initTooltips();
// The website button, with the globe a folder that has no channels still shows.
mountWebsiteGlobe();
// The preview pane shows the sample site's home page, as the app does for an open folder. The page
// around this window loads the renderer into the pane (moss-settings-demo.js) and hands it the folder.
const previewFrame = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
previewFrame.removeAttribute('src');
const { vault } = openProject(lang);
Object.assign(window, {
  __docsWindow: { previewFrame, folder: { root: vault.root, rootName: vault.rootName, texts: vault.texts(), path: `${vault.rootName}.md` } },
});

initFolderTrust(() => '/Users/someone/Sites/Field notes');
void getFolderTrust().then((r) => r.status === 'ok' && askAtOpen(r.data));

// App Settings: the launcher's form, in a window of its own over the main one.
const appWindow = document.createElement('main');
appWindow.className = 'launcher docs-app-settings-window';
appWindow.hidden = true;
appWindow.innerHTML = '<div class="docs-app-settings-close" role="button" tabindex="0"></div><div class="launcher__settings"></div>';
document.body.append(appWindow);
let form: AppSettingsController | null = null;
async function openAppSettings(): Promise<void> {
  appWindow.hidden = false;
  form ??= await mountAppSettings(appWindow.querySelector<HTMLElement>('.launcher__settings')!);
}
answer('open_app_settings', () => void openAppSettings());
const closeAppSettings = (): void => { appWindow.hidden = true; };
appWindow.querySelector('.docs-app-settings-close')!.addEventListener('click', closeAppSettings);

const modal = new SettingsModal({ onOpenAppSettings: () => void openAppSettings() });
const catalog = new PluginCatalogSection();
modal.registerSection(catalog, 'channels');
// The rail as the app draws it for an open folder; its other pages are the app's alone.
const tabs = modal.getTabs();
for (const tab of SETTINGS_TABS) {
  if (tab.id === 'channels' || tab.id === 'channel-accounts') continue;
  tabs.setAvailable(tab.id, true);
}
// A plugin with a settings page of its own gets its tab once installed, as app.ts draws it.
eventBus.on(Events.PLUGIN_INSTALLED, async () => {
  const result = await commands.getInstalledPluginConfigs();
  const configs = result.status === 'ok' ? result.data : [];
  await modal.reregister(() => {
    for (const config of configs.filter((c) => homeOf(c) === c.plugin_id)) {
      modal.registerSection(new PluginSection(config));
      tabs.setAvailable(config.plugin_id, true);
    }
    catalog.lines.setPluginConfigs(configs);
  });
});
document.querySelector('.moss-settings-tabs')?.addEventListener('click', (event) => {
  const tab = (event.target as Element).closest<HTMLElement>('[role="tab"]');
  if (tab && !modal.hasSection(tab.dataset.sectionId ?? tab.id)) invoke('in_app_page').catch(() => {});
});

document.getElementById('moss-settings-button')?.addEventListener('click', () => void modal.open('channels'));
document.getElementById('moss-add-plugin-button')?.addEventListener('click', () => void modal.open('channels'));
for (const selector of ['.moss-publish-button', '#moss-edit-button', '.moss-device-toggle', '#btn-nav-back', '#btn-nav-forward']) {
  document.querySelector(selector)?.addEventListener('click', () => invoke('in_app_page').catch(() => {}));
}

let pressed: Element | null = null;
let before: Element | null = null;
let refusal: HTMLElement | null = null;
const input = (event: Event): void => {
  refusal?.remove();
  refusal = null;
  before = pressed;
  pressed = event.target as Element;
};
document.addEventListener('pointerdown', input, { capture: true });
document.addEventListener('keydown', input, { capture: true });
// A dialog's button is gone once the dialog answers, so its refusal stands by the control that
// opened the dialog.
onRefusal((r) => {
  const at = [pressed, before].find((el) => el?.isConnected);
  if (!at) return;
  refusal?.remove();
  refusal = showRefusal(r.kind, at, lang);
});

document.documentElement.dataset.ready = '1';
