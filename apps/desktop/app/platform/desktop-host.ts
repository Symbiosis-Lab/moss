/**
 * The desktop's half of the host record (`@symbiosis-lab/moss-ui/ui/host`). Both webviews load it
 * first: main.ts imports it, editor.html loads it before editor-main.ts. The
 * editor-only features load on first use, so the shell's bundle carries none.
 */
import { fillHost, type FileDragEvent, type UiHost, type Unlisten } from '@symbiosis-lab/moss-ui/ui/host';
import { uiPlatform } from '@symbiosis-lab/moss-ui/ui/utils/platform';
import { answerSaveRequests } from './editor-flush';
import { commands } from '../bindings';
import { emit, listen } from './listen';
import { inTauri } from './in-tauri';
import { invoke } from './invoke';
import { startImport } from './site-creation';
import { assetRefForPath, openAssetDialog, pickFolder } from './asset-dialog';
import { openUrl } from './opener';
import * as currentWindow from './window';
import { buildWithProgress, getBuildConfig, onOpenFailure, subscribeSwipePhaseStream } from './build';
import { onWebviewDragDrop } from './webview';
import { focusThisWebview } from './webview-focus';
import { askTrustFromPreview } from '../workflows/folder-trust/folder-trust';
import { startDrag } from '@crabnebula/tauri-plugin-drag';
import * as pluginLog from '@tauri-apps/plugin-log';
import { stat } from '@tauri-apps/plugin-fs';

/**
 * Tauri types the drag position as physical pixels, which it is only on
 * Windows: macOS and Linux deliver logical points, so dividing by
 * devicePixelRatio there would hit-test up and left of the cursor. It also
 * fires one drop twice now and then: the same paths at the same point within
 * one tick are one drop.
 */
function onFileDrop(handler: (event: FileDragEvent) => void | Promise<void>): Promise<Unlisten> {
  const physical = uiPlatform() === 'win';
  let lastDrop: string | null = null;
  return onWebviewDragDrop(async ({ payload }) => {
    if (payload.type === 'enter' || payload.type === 'leave') return handler({ type: payload.type });
    const dpr = physical ? window.devicePixelRatio || 1 : 1;
    const x = payload.position.x / dpr;
    const y = payload.position.y / dpr;
    if (payload.type === 'over') return handler({ type: 'over', x, y });
    const key = `${payload.paths.join(' ')}@${Math.round(x)},${Math.round(y)}`;
    if (key === lastDrop) return;
    lastDrop = key;
    queueMicrotask(() => { lastDrop = null; });
    return handler({ type: 'drop', paths: payload.paths, x, y });
  });
}


/**
 * The desktop has every member, so tsc proves each one is filled. Optional:
 * what it fills only in the Tauri runtime (a harness or dev page served to a
 * plain browser loads this file too), the drag-out Linux lacks, the
 * documents its own session owns, and the folder menu rows it has none to add to.
 */
type DesktopHost = UiHost & Required<Omit<UiHost, 'reveal' | 'window' | 'pickFolder' | 'log' | 'reportPaint' | 'toasts' | 'dragOut' | 'documents' | 'previewUrl' | 'folderMenuRows' | 'windowControls'>>;

const desktop: DesktopHost = {
  // In the app the engine runs in-process behind one command; the browser carrier that
  // loads this file sends each command to the preview server's route for its tier.
  engine: {
    call: (cmd, args) => (inTauri() ? invoke('engine_invoke', { cmd, args }) : invoke(cmd, args)),
    on: (name, handler) => listen<Parameters<typeof handler>[0]>(name, (e) => handler(e.payload)),
  },
  // The shell, the preview and the editor are separate webviews: Tauri's bus crosses them.
  bus: {
    // Forwarded as given: a message with no payload carries none.
    emit: (...message: [string, unknown?]) => void emit(...message),
    on: (name, handler) => {
      const off = listen<Parameters<typeof handler>[0]>(name, (e) => handler(e.payload));
      return () => void off.then((un) => un());
    },
  },
  // The app's scheme handler serves the folder's sources; a plain-browser page has the carrier's mount.
  sourceAssetBase: inTauri() ? 'moss-source://localhost' : '/__moss/source',
  openExternal: openUrl,
  window: inTauri() ? currentWindow : undefined,
  // A browser carrier that loads this file has no file manager to open.
  reveal: inTauri() ? (path) => commands.revealEntry(path) : undefined,
  editorPanel: {
    open: (sourcePath, isRoot, takeover) => commands.openEditor(sourcePath, isRoot, takeover),
    close: () => commands.closeEditorPanel(),
  },
  onSaveRequest: answerSaveRequests,
  // Lines land in moss's log file; the plugin needs the Tauri runtime.
  log: inTauri() ? (level, message) => pluginLog[level](message) : undefined,
  reportPaint: inTauri() ? async (paint) => { await commands.reportPaint(paint); } : undefined,
  copyIn: (paths, targetDir) => commands.copyFilesToProject(paths, targetDir),
  onFileDrop,
  focusView: focusThisWebview,
  pickFiles: openAssetDialog,
  isDirectory: async (path) => (await stat(path)).isDirectory,
  // A browser has no picker that answers a path on disk.
  pickFolder: inTauri() ? pickFolder : undefined,
  assetRefForPath,
  nestedSiteGuard: {
    decide: (decision, token) => commands.submitThresholdDecision(decision, token),
    acknowledge: (token) => commands.acknowledgeThresholdPrompt(token),
  },
  hostingEnvironment: (folder) => commands.getHostingEnvironment(folder),
  startWriting: (folder) => commands.onboardingStartWriting(folder),
  importSite: (source, path, startsSite) => startImport({ source, typed: true, target: { kind: 'folder', path }, startsSite }),
  openPluginsView: (folder) => commands.openPluginsView(folder),
  comments: {
    hide: (...args) => commands.hideComment(...args),
    unhide: (...args) => commands.unhideComment(...args),
    spam: (...args) => commands.spamComment(...args),
    undoSpam: (...args) => commands.undoSpamComment(...args),
  },
  // The queue is per Tauri webview; the browser carrier that loads this file has none to drain.
  toasts: inTauri() ? { take: (mounted) => commands.takePendingToasts(mounted), onAction: (key) => void commands.toastAction(key) } : undefined,
  launcher: { show: () => commands.showLauncher(), openRecent: (folder) => commands.launcherOpenRecentFolder(folder) },
  sendLogs: () => commands.sendLogs(),
  resolveTerm: (field, name) => commands.resolveTerm(field, name),
  build: buildWithProgress,
  swipePhases: subscribeSwipePhaseStream,
  openedFolder: getBuildConfig,
  onOpenFailure,
  trustRequest: askTrustFromPreview,
  previewRequirement: (folder, urlPath) => commands.setPreviewRequirement(folder, urlPath),
  downloadTool: (tool) => commands.downloadTool(tool),
  cancelTask: (taskId) => commands.cancelTask(taskId),
  // The drag plugin has no GTK backend, so Linux ('other') gets no drag-out. `icon: ''` lets the OS draw its own file glyph.
  dragOut: uiPlatform() === 'other' ? undefined : (paths) => startDrag({ item: paths, icon: '' }),
  starterPicker: {
    open: async (open) => (await import('../editor/folder-mode/starter-picker-controller')).openStarterPicker(open),
    takeRequest: (folder) => commands.takePendingStarterPicker(folder),
  },
  composer: async (container, open) => (await import('../editor/email-composer-surface')).mountComposer(container, open),
};

fillHost(desktop);
