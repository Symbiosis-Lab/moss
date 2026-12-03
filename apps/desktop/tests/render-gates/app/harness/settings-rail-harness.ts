/**
 * Harness for the settings-rail render gate: mounts the SHIPPED SettingsTabs
 * controller inside a stand-in for the settings modal, so what the gate
 * measures is the real DOM the real CSS styles — not markup written by hand.
 */
import { SettingsTabs } from '../../../../app/settings/settings-tabs';

const modal = document.createElement('div');
// `.visible` is how BaseModal turns on opacity + pointer-events; without it
// the rail is unhittable and every hover assertion times out against a modal
// that is technically still closed.
modal.className = 'moss-modal moss-modal--settings visible';
// The centring transform and the drop shadow are not under test; pin geometry
// so a screenshot crops to the rail rather than to a floating dialog.
modal.style.cssText =
  'position:static;transform:none;box-shadow:none;width:820px;height:520px;';
document.body.appendChild(modal);

const tabs = new SettingsTabs(
  (id) => { tabs.setActiveItem(id); document.body.dataset.selected = id; },
  () => { document.body.dataset.appSettings = 'opened'; },
);
tabs.render(modal);
for (const id of ['deployment', 'services', 'analytics', 'email', 'channels']) {
  tabs.setAvailable(id, true);
}
tabs.setActiveItem('deployment');
tabs.updateDot('deployment', 'current');

// The gate flips this to photograph / measure the selected catalog.
(window as unknown as { selectCatalog(): void }).selectCatalog = () =>
  tabs.setActiveItem('channels');
