// The moss window for the docs: the shipped title bar, rail and divider, with the editor (the
// demo editor page) left of the divider and the page preview right of it. In the app the divider
// moves two native webviews; here `set_divider_position` is answered with the shell's own CSS
// inset, so the shipped drag code runs unchanged. Every other command is refused (answers.ts), and a
// refusal, here or posted by a pane, says beside the control just pressed what it needs (refusal.ts).
import { answer, invoke } from '../../tests/render-gates/app/harness/tauri-stub/core';
import './answers';
import { noteRefusals } from './refusal';
import { scrollToSourceLine, type ScrollRequest } from '../../../../crates/moss-build/src/js-src/bridge/scroll-interpolate';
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
import { mountWebsiteGlobe } from '../../app/workflows/publication/publication-manager';
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { applyStaticStrings } from '@symbiosis-lab/moss-ui/ui/i18n/apply-static-strings';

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

// The rail's website button, with the globe a folder that has no channels still shows.
mountWebsiteGlobe();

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

// Every press or key, in the shell and in either pane, ends the last note and is where the next goes.
const watchInput = noteRefusals(lang);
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

// The editor's scroll moves the preview, one way, as in the app, and only while the preview shows
// the editor's file. The page renders in an inner pane whose own scripts are off, so the window
// scrolls it from here.
addEventListener('message', (event) => {
  if (event.origin !== location.origin || event.source !== editorFrame.contentWindow) return;
  const sync = (event.data as { mossScrollSync?: ScrollRequest & { line: number; sourceFile?: string | null } } | null)?.mossScrollSync;
  const preview = previewFrame.contentWindow as (Window & { __mossPreview?: { paneFor(sourceFile: string | null | undefined): Window | null } }) | null;
  const pane = sync && preview?.__mossPreview?.paneFor(sync.sourceFile);
  if (sync && pane) scrollToSourceLine(pane, sync.line, sync);
});

// The page that shows this window loads both panes, so a replay can reload the editor alone.
previewFrame.removeAttribute('src');
Object.assign(window, { __docsWindow: { editorFrame, previewFrame } });
document.documentElement.dataset.ready = '1';
