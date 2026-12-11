// The moss window for the docs: the shipped title bar, rail and divider, with the editor (the
// demo editor page) left of the divider and the page preview right of it. In the app the divider
// moves two native webviews; here `set_divider_position` is answered with the shell's own CSS
// inset, so the shipped drag code runs unchanged. Every other command is refused, and a refusal says
// beside the control just pressed that it needs the app, until the reader's next input.
import { answer, invoke, onRefusal } from '../../tests/render-gates/app/harness/tauri-stub/core';
import {
  applyPreviewTiling,
  getDividerPosition,
  initializeDivider,
  MOBILE_WIDTH,
  setOnSnapClose,
  setOnSnapFull,
  showDivider,
  TWO_PANE_MIN_WIDTH,
  updateDividerPosition,
} from '../../app/divider';
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { applyStaticStrings } from '@symbiosis-lab/moss-ui/ui/i18n/apply-static-strings';
import { string } from '../../../../site/home/ui/demo/strings.js';

declare const __SHELL_HTML__: string;

const params = new URLSearchParams(location.search);
const lang = params.get('lang') ?? 'en';
setLocale(lang as AppLocale);

document.body.classList.add('own-titlebar');
document.body.insertAdjacentHTML('afterbegin', __SHELL_HTML__);
applyStaticStrings();
// The app enables Publish once a folder is open, and the window shows one open.
document.querySelector('.moss-publish-button')?.removeAttribute('disabled');

const editorFrame = document.getElementById('moss-docs-editor') as HTMLIFrameElement;
const previewFrame = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;

/** Where the split sits: kept from the last drag, else the middle. */
const clampSplit = (px: number): number =>
  Math.round(Math.max(MOBILE_WIDTH, Math.min(innerWidth - MOBILE_WIDTH, px)));

function place(px: number): void {
  applyPreviewTiling(false, px);
  updateDividerPosition(px);
}

answer('get_divider_info', () => [getDividerPosition(), innerWidth]);
answer('set_divider_position', ({ position, commit }) => {
  const px = clampSplit(position as number);
  applyPreviewTiling(false, px);
  if (commit) updateDividerPosition(px);
});
// The bump and the edge hairline are drawn inside the editor's own webview in the app.
answer('update_action_panel_bump', () => undefined);
answer('set_action_panel_edge', () => undefined);

// Released past either end, the app closes a pane. Here the window keeps both panes.
const keepSplit = (): void => place(clampSplit(getDividerPosition()));
setOnSnapClose(keepSplit);
setOnSnapFull(keepSplit);

initializeDivider();
showDivider();

/** Two panes side by side where they fit; below that the window stacks them, as on a phone. */
function layout(): void {
  const stacked = innerWidth < TWO_PANE_MIN_WIDTH;
  document.body.classList.toggle('docs-window-stacked', stacked);
  if (!stacked) place(clampSplit(getDividerPosition() || innerWidth / 2));
}
addEventListener('resize', layout);
layout();

let pressed: Element | null = null;
let refusal: HTMLElement | null = null;

/** Every press or key, in the shell and in either pane, ends the last note and is where the next goes. */
function watchInput(doc: Document | null): void {
  const input = (event: Event): void => {
    refusal?.remove();
    refusal = null;
    pressed = event.target as Element;
  };
  doc?.addEventListener('pointerdown', input, { capture: true });
  doc?.addEventListener('keydown', input, { capture: true });
}
watchInput(document);
for (const frame of [editorFrame, previewFrame]) frame.addEventListener('load', () => watchInput(frame.contentDocument));

// Each app control asks for what the app does on its press. The window answers none of them, so
// each press is refused. A command the app sends over IPC keeps its name; a control the app
// handles in its own page sends `in_app_page`, which no IPC command answers.
const IN_APP: [selector: string, command: string][] = [
  ['.moss-publish-button', 'deploy_site'],
  // The window shows the editor open, so the pencil would close it.
  ['#moss-edit-button', 'close_editor_panel'],
  ['#moss-add-plugin-button', 'get_available_channels'],
  ['#moss-settings-button', 'in_app_page'],
  ['.moss-syndication-button-primary', 'in_app_page'],
  ['.moss-device-toggle', 'in_app_page'],
  ['#btn-nav-back', 'in_app_page'],
  ['#btn-nav-forward', 'in_app_page'],
];
for (const [selector, command] of IN_APP) {
  document.querySelector(selector)?.addEventListener('click', () => {
    invoke(command).catch(() => {});
  });
}

/** Says beside the pressed control that it needs the app. */
onRefusal(() => {
  const control = pressed?.closest?.(IN_APP.map(([selector]) => selector).join(', '));
  if (!control || control.ownerDocument !== document) return;
  refusal?.remove();
  refusal = document.createElement('div');
  refusal.className = 'docs-window-refusal';
  refusal.setAttribute('role', 'status');
  refusal.textContent = string(lang, 'onlyInApp');
  document.body.append(refusal);
  const box = control.getBoundingClientRect();
  const left = Math.min(Math.max(8, box.left + box.width / 2 - refusal.offsetWidth / 2), innerWidth - refusal.offsetWidth - 8);
  refusal.style.left = `${left}px`;
  const below = box.bottom + 6;
  refusal.style.top = `${below + refusal.offsetHeight <= innerHeight ? below : box.top - 6 - refusal.offsetHeight}px`;
});

// The page that shows this window loads both panes, so a replay can reload the editor alone.
previewFrame.removeAttribute('src');
Object.assign(window, { __docsWindow: { editorFrame, previewFrame } });
document.documentElement.dataset.ready = '1';
