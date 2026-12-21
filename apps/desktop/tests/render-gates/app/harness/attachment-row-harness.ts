/**
 * Harness for the attachment-row render gate: mounts the SHIPPED
 * `ServicesSection` so the gate measures the real DOM the real CSS styles.
 *
 * Everything the section asks the backend for is answered by one stub. The
 * subject is a settings row's GEOMETRY, so the only answers that matter are the
 * attachment folder itself and enough shape that `mount()` resolves.
 */
// As the app's pages do: the desktop's host record before any UI module reads it.
import '../../../../app/platform/desktop-host';
import { ServicesSection } from '../../../../app/settings/sections/services';

/** Set by the gate before this bundle runs: a stored site-wide folder, and
 *  whether the host has a folder dialog (the app) or not (the browser). */
const variant = (window as unknown as { rowVariant?: { stored: string; picker: boolean } }).rowVariant
  ?? { stored: '', picker: false };

interface Internals { invoke(cmd: string, args?: unknown): Promise<unknown>; transformCallback(): number }

// The platform seam (app/platform/invoke.ts) only routes to
// __TAURI_INTERNALS__ when it believes it is inside Tauri — otherwise it
// reaches for the HTTP carrier, whose relative fetch cannot even parse under
// page.setContent(). Claim the shell so the stub below stays the backend.
(window as unknown as { __TAURI__: { core: object } }).__TAURI__ = { core: {} };
(window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__ = {
  invoke: (cmd: string, args?: unknown) => {
    switch (cmd) {
      case 'get_features_toggle':
        return Promise.resolve({ comments: false, rss_footer: false });
      case 'get_attachment_folder_setting':
        return Promise.resolve(variant.stored);
      case 'save_attachment_folder_setting':
        return Promise.resolve({ kind: 'stored', folder: (args as { value: string }).value });
      default:
        return Promise.resolve(null);
    }
  },
  transformCallback: () => 0,
};

const modal = document.createElement('div');
// The real settings shell, abbreviated to what decides this row's width: a
// fixed-width modal (min(80%, 960px) — 960 at the default window) whose 180px
// rail sits beside a `.moss-settings-content` column. The column is what the
// section actually lives in, and its `overflow-y: auto` is load-bearing here:
// a scroll container's automatic minimum size is 0, so an over-wide row
// shrinks inside the column instead of stretching the modal. A harness that
// mounted the section straight into the modal would report a widening dialog
// that the real app cannot have.
modal.className = 'moss-modal moss-modal--settings visible';
modal.style.cssText =
  'position:static;transform:none;box-shadow:none;width:960px;height:680px;';

const rail = document.createElement('div');
rail.style.cssText = 'width:180px;min-width:180px;flex:0 0 180px;';
modal.appendChild(rail);

const content = document.createElement('div');
content.className = 'moss-settings-content';
modal.appendChild(content);
document.body.appendChild(modal);

const section = new ServicesSection({
  projectPath: '/p',
  pickFolder: variant.picker ? () => Promise.resolve(null) : undefined,
});
void section.mount(content).then(() => {
  document.body.dataset.mounted = 'yes';
});

// The gate drives the select through the shipped change handler rather than
// setting state directly — a placement that only holds still when set the
// wrong way is not held still.
(window as unknown as { choose(i: number): void }).choose = (i: number) => {
  const select = document.querySelector<HTMLSelectElement>('.moss-attachments__mode')!;
  select.selectedIndex = i;
  select.dispatchEvent(new Event('change'));
};
