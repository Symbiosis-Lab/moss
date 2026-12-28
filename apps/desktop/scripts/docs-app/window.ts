// The moss window for the docs: the shipped window (shell-window.ts) with the demo editor page and the
// page preview in its two panes, both always open.
import { clampSplit, editorFrame, openSplit, place, previewFrame, refusePresses } from './shell-window';
import { scrollToSourceLine, type ScrollRequest } from '../../../../crates/moss-build/src/js-src/bridge/scroll-interpolate';
import { getDividerPosition, initializeDivider, setOnSnapClose, setOnSnapFull, TWO_PANE_MIN_WIDTH } from '../../app/divider';

// Released past either end, the app closes a pane. Here the window keeps both panes.
const keepSplit = (): void => place(clampSplit(getDividerPosition()));
setOnSnapClose(keepSplit);
setOnSnapFull(keepSplit);

initializeDivider({ panelInShell: true });

/** Two panes side by side where they fit; below that the window stacks them, as on a phone. */
function layout(): void {
  const stacked = innerWidth < TWO_PANE_MIN_WIDTH;
  document.body.classList.toggle('docs-window-stacked', stacked);
  if (!stacked) openSplit(getDividerPosition());
}
addEventListener('resize', layout);
layout();

refusePresses([
  // The window shows the editor open, so the pencil would close it.
  ['#moss-edit-button', 'close_editor_panel'],
  ['.moss-device-toggle', 'in_app_page'],
  ['#btn-nav-back', 'in_app_page'],
  ['#btn-nav-forward', 'in_app_page'],
]);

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
