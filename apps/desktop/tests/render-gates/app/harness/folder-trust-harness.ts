/**
 * Mounts the shipped folder-trust question, the "Plugins off" chip and the
 * Settings → Plugins trust row over the shell's titlebar markup. The answer
 * is what `get_folder_trust` returns; the IPC boundary is the shared tauri stub.
 */

import type { CarriedPlugin } from '../../../../app/bindings';
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import {
  askAtOpen,
  initFolderTrust,
  resetFolderTrust,
  trustRow,
} from '../../../../app/workflows/folder-trust/folder-trust';

const plugins: CarriedPlugin[] = [
  { id: 'projektschau', display_name: 'Projektschau', deploys: false, waiting: true },
  { id: 'mastodon', display_name: 'Mastodon Cross-poster', deploys: false, waiting: true },
];

document.body.innerHTML = `
  <div class="moss-titlebar moss-glass-surface" id="moss-titlebar">
    <div class="moss-titlebar-traffic-light-space"></div>
    <span class="moss-env-chip moss-glass-pill" id="moss-env-chip" hidden></span>
    <button type="button" class="moss-plugins-chip moss-glass-pill" id="moss-plugins-chip" data-tooltip-position="bottom" hidden></button>
    <div class="moss-pill-cluster"><div class="moss-nav-pill moss-glass-pill"><span class="moss-url-text" id="moss-url-text">/</span></div></div>
  </div>
  <div class="moss-settings-section" id="settings" style="padding: 72px 16px 16px"></div>`;

initTooltips();
initFolderTrust(() => '/Users/someone/Sites/The Old Harbor');

function fresh(): void {
  document.querySelectorAll('.moss-modal, .moss-modal-backdrop').forEach((n) => n.remove());
  document.getElementById('settings')!.replaceChildren();
  resetFolderTrust();
}

const harness = {
  /** A folder never asked, whose plugins wait: the question at first open. */
  asked(): void {
    fresh();
    askAtOpen({ answer: null, plugins });
  },
  /** Answered no: the chip and the Settings row are what is left. */
  declined(): void {
    fresh();
    askAtOpen({ answer: false, plugins });
    document.getElementById('settings')!.append(trustRow()!);
  },
  trusted(): void {
    fresh();
    askAtOpen({ answer: true, plugins: plugins.map((p) => ({ ...p, waiting: false })) });
    document.getElementById('settings')!.append(trustRow()!);
  },
};

(window as unknown as { folderTrustHarness: typeof harness }).folderTrustHarness = harness;
