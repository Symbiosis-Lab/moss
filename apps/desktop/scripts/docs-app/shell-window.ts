// The shipped moss window in a page: title bar, preview, rail and divider, with a frame for the editor
// left of the divider. In the app the divider moves two native webviews; here `set_divider_position` is
// answered with the shell's own CSS inset, so the shipped drag code runs unchanged. Every other command is
// refused (answers.ts), and a refusal, here or posted by a pane, says beside the control just pressed what
// it needs (refusal.ts). window.ts shows sample pages in it, live-window.ts a site built in the page.
import { answer, invoke } from '../../tests/render-gates/app/harness/tauri-stub/core';
import './answers';
import { noteRefusals } from './refusal';
import { applyPreviewTiling, getDividerPosition, MOBILE_WIDTH, showDivider, updateDividerPosition } from '../../app/divider';
import { mountWebsiteGlobe } from '../../app/workflows/publication/publication-manager';
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { applyOwnTitlebarClass, installFullscreenBodyClass } from '@symbiosis-lab/moss-ui/ui/utils/fullscreen-class';
import { applyStaticStrings } from '@symbiosis-lab/moss-ui/ui/i18n/apply-static-strings';

declare const __SHELL_HTML__: string;

export const lang = new URLSearchParams(location.search).get('lang') ?? 'en';
setLocale(lang as AppLocale);

host.windowControls = 'none';
applyOwnTitlebarClass();
void installFullscreenBodyClass();
document.body.insertAdjacentHTML('afterbegin', __SHELL_HTML__);
applyStaticStrings();
// The app enables Publish once a folder is open, and the window shows one open.
document.querySelector('.moss-publish-button')?.removeAttribute('disabled');

export const editorFrame = document.getElementById('moss-docs-editor') as HTMLIFrameElement;
export const previewFrame = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;

/** Where the split sits: kept from the last drag, else the middle. */
export const clampSplit = (px: number): number =>
  Math.round(Math.max(MOBILE_WIDTH, Math.min(innerWidth - MOBILE_WIDTH, px)));

export function place(px: number): void {
  applyPreviewTiling(false, px);
  updateDividerPosition(px);
}

/** Shows both panes with the divider at `px`, or in the middle where it has no place yet. */
export function openSplit(px: number): void {
  showDivider();
  place(clampSplit(px || innerWidth / 2));
}

answer('get_divider_info', () => [getDividerPosition(), innerWidth]);
answer('set_divider_position', ({ position, commit }) => {
  // The divider already constrains drag positions. The closing sweep must reach the edge.
  const px = position as number;
  applyPreviewTiling(false, px);
  if (commit) updateDividerPosition(px);
});
// The rail's website button, with the globe a folder that has no channels still shows.
mountWebsiteGlobe();

// Every press or key, in the shell and in either pane, ends the last note and is where the next goes.
const watchInput = noteRefusals(lang);
for (const frame of [editorFrame, previewFrame]) frame.addEventListener('load', () => watchInput(frame.contentDocument));

/** Each control asks for what the app does on its press, and is refused. A command the app sends over IPC keeps
 *  its name; a control the app handles in its own page sends `in_app_page`, which no IPC command answers. */
export function refusePresses(controls: [selector: string, command: string][]): void {
  for (const [selector, command] of controls) {
    document.querySelector(selector)?.addEventListener('click', () => {
      invoke(command).catch(() => {});
    });
  }
}
refusePresses([
  ['.moss-publish-button', 'deploy_site'],
  ['#moss-add-plugin-button', 'get_available_channels'],
  ['#moss-settings-button', 'in_app_page'],
  ['.moss-syndication-button-primary', 'in_app_page'],
]);
