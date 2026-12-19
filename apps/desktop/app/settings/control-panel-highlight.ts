/**
 * Control-panel button highlights, driven by the active settings section.
 *
 * When a section is active (modal open):
 *   - All syndication buttons + the add-plugin button + the settings gear get
 *     `settings-inactive`
 *   - The button matching the active section gets `settings-active` (and loses
 *     `settings-inactive`)
 *
 * When sectionId is null (modal closed):
 *   - All `settings-active` and `settings-inactive` classes are removed
 *
 * Section-to-button mapping:
 *   "deployment"   →  [data-platform="website"]
 *   "channels"     →  #moss-add-plugin-button
 *   any other id   →  [data-platform="${id}"] (syndicator/plugin match)
 *
 * It lives in a module, not on MossApp, so tests import the real mapping
 * rather than a hand-copied duplicate.
 *
 * It also sets the add-channel button's `aria-expanded`. The glyph stays a
 * plus while the catalog is open: a click outside the modal closes it, so a
 * close mark there would be a second way to say the same thing.
 *
 * DOM-reading but Tauri-free: it queries `document` for chrome the shell owns,
 * so it stays under settings/ rather than shared/ (which is pure).
 */

export function syncControlPanelHighlight(sectionId: string | null): void {
  const syndicationButtons = document.querySelectorAll('.moss-syndication-button');
  const addPluginButton = document.getElementById('moss-add-plugin-button');
  // The persistent gear dims with its siblings (no section maps to it — it is
  // the generic entry, not a section's button).
  const settingsButton = document.getElementById('moss-settings-button');
  const allButtons: Element[] = [...syndicationButtons];
  if (addPluginButton) allButtons.push(addPluginButton);
  if (settingsButton) allButtons.push(settingsButton);

  addPluginButton?.setAttribute('aria-expanded', String(sectionId === 'channels'));

  if (sectionId === null) {
    // Modal closed — remove all highlight classes
    for (const btn of allButtons) {
      btn.classList.remove('settings-active', 'settings-inactive');
    }
    return;
  }

  // Modal open with an active section — dim everything first
  for (const btn of allButtons) {
    btn.classList.remove('settings-active');
    btn.classList.add('settings-inactive');
  }

  // Find the matching button and highlight it
  let activeButton: Element | null = null;
  if (sectionId === 'deployment') {
    activeButton = document.querySelector('[data-platform="website"]');
  } else if (sectionId === 'channels') {
    activeButton = addPluginButton;
  } else {
    // Try matching a syndicator/plugin by data-platform
    activeButton = document.querySelector(`[data-platform="${sectionId}"]`);
  }

  if (activeButton) {
    activeButton.classList.remove('settings-inactive');
    activeButton.classList.add('settings-active');
  }
}
