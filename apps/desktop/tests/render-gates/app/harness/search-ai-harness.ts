/**
 * Harness for the Search & AI tab render gate: the SHIPPED rail and section
 * inside a stand-in for the settings modal. The spec answers the two commands
 * through Tauri's IPC global, with the robots.txt the build writes when every
 * use is asked not to (the build's own text, copied from its tests).
 */
import { SettingsTabs } from '../../../../app/settings/settings-tabs';
import { SearchAiSection } from '../../../../app/settings/sections/search-ai';

const modal = document.createElement('div');
modal.className = 'moss-modal moss-modal--settings visible';
modal.style.cssText = 'position:static;transform:none;box-shadow:none;margin:auto;';
document.body.appendChild(modal);

const tabs = new SettingsTabs((id) => tabs.setActiveItem(id));
tabs.render(modal);
for (const id of ['deployment', 'services', 'ai', 'analytics', 'email', 'channels']) tabs.setAvailable(id, true);
tabs.setActiveItem('ai');

const content = document.createElement('div');
content.className = 'moss-settings-content';
modal.appendChild(content);

(window as unknown as { mountAi(): Promise<void> }).mountAi = async () => {
  await new SearchAiSection('/site').mount(content);
};
