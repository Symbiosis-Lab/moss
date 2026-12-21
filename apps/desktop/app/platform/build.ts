/**
 * The platform seam for what Rust gives the shell window: the globals it
 * injects at creation (the folder, the app, a failed open), the build that
 * serves the folder, and the native swipe-phase stream.
 */
import { commands, type ProgressUpdate } from "../bindings";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { Channel } from "./invoke";
import { emit } from "./listen";
import { showToast, removeToastById } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { warn, error } from "@symbiosis-lab/moss-ui/ui/log";
import type { OpenedFolder, OpenFailure } from "@symbiosis-lab/moss-ui/ui/host";

declare global {
  interface Window {
    /** Set by Rust when an open fails after its window was shown (`show_open_failure`). */
    __MOSS_OPEN_FAILED__?: OpenFailure;
    /** Set by Rust at webview creation, folder or not (`generate_shell_init_script`). */
    __MOSS_APP__?: {
      /** Crash-reporter DSN; empty in dev builds. */
      sentry_dsn: string;
      /** App version, for the crash reporter's release tag. */
      version: string;
    };
    __MOSS_BUILD_CONFIG__?: OpenedFolder;
  }
}

let openGeneration = 0;

/** Builds the folder, serves it when `autoServe`, and keeps watching it; resolves with the build's message. */
export async function buildWithProgress(
  folderPath: string,
  autoServe: boolean,
  onProgress: (update: ProgressUpdate) => void,
  settleEngine?: (available: boolean) => void,
): Promise<string> {
  const generation = ++openGeneration;
  const engine = await commands.folderEngine(folderPath);
  if (generation !== openGeneration) return "superseded";
  if (engine.status === "error") throw new Error(engine.error);
  settleEngine?.(engine.data.mode === "local" || (engine.data.mode === "attached" && engine.data.preview_port !== null));
  if (engine.data.mode !== "local") {
    const { preview_port: port, mode } = engine.data;
    if (mode === "attached" && port !== null) {
      removeToastById("folder-engine");
      void emit("folder-engine-ready");
      onProgress({ step: "server_ready", message: "", percentage: 100, completed: true, port, is_empty: false });
    } else {
      showToast({ what: t("preview.server_unavailable"), severity: "NeedsAction" }, {
        id: "folder-engine", duration: 0,
        actions: [{ label: t("preview.retry"), onClick: () => { if (generation === openGeneration) void buildWithProgress(folderPath, autoServe, onProgress, settleEngine).catch(err => error(String(err))); } }],
      });
    }
    return mode;
  }
  removeToastById("folder-engine");
  const progress = new Channel<ProgressUpdate>();
  progress.onmessage = (update) => {
    if (generation !== openGeneration) return;
    if (update.port) void emit("folder-engine-ready");
    onProgress(update);
  };
  try {
    const result = await commands.buildFolder(folderPath, autoServe, true, progress);
    if (result.status === "ok") return result.data;
    throw new Error(result.error);
  } catch (err) {
    error(`❌ 📦 Build failed: ${err}`);
    throw err;
  }
}

/**
 * The native NSEvent scroll-wheel phases for preview swipe navigation.
 * Resolves false where there is no stream (off macOS); the shell then falls
 * back to the bridge's wheel heuristic.
 */
export async function subscribeSwipePhaseStream<E>(onEvent: (e: E) => void): Promise<boolean> {
  try {
    const channel = new Channel<E>();
    channel.onmessage = onEvent;
    const result = await commands.previewSwipePhaseStream(
      channel as Parameters<typeof commands.previewSwipePhaseStream>[0],
    );
    return result.status === "ok";
  } catch (err) {
    warn(`[platform/build] native swipe phase stream unavailable: ${err}`);
    return false;
  }
}

export function getBuildConfig(): OpenedFolder | null {
  return window.__MOSS_BUILD_CONFIG__ || null;
}

/** Calls `handler` with the open's failure now if Rust already left one, and when it does. */
export function onOpenFailure(handler: (failure: OpenFailure) => void): void {
  const fire = (): void => {
    const failed = window.__MOSS_OPEN_FAILED__;
    if (failed) handler(failed);
  };
  window.addEventListener('moss-open-failed', fire);
  fire();
}

import type { PreviewManager } from '@symbiosis-lab/moss-ui/ui/preview/preview-manager';

/** The desktop can edit local source while no engine can serve this folder.
 * Hold the preview surface until discovery succeeds; no synthetic build
 * completion or ready URL is sent to the shared preview state machine. */
export function connectEnginePreview(preview: PreviewManager, openEditor: () => void): {
  build: typeof buildWithProgress;
  reconnect(port: number): void;
} {
  let holding = false;
  const settle = (available: boolean): void => {
    if (available) {
      if (holding) preview.screenHold.active = false;
      holding = false;
      return;
    }
    holding = true;
    preview.screenHold.active = true;
    preview.clearThresholdScreen();
    const { container, slot } = preview.screenHold.overlay();
    slot.clear(container);
    preview.getState().setStage('initial');
    if (!preview.getState().isServerReady()) preview.getState().setError(t('preview.server_unavailable'));
    openEditor();
  };
  return {
    build: (folder, autoServe, progress) => buildWithProgress(folder, autoServe, progress, settle),
    reconnect: (port) => {
      // A first build still in flight paints from its own completion. Readying
      // the state here would make that completion look like a silent rebuild,
      // and the building screen would never drop.
      if (!holding && preview.getState().getServerUrl() === null) return;
      settle(true);
      reconnectEngine(preview, port);
    },
  };
}

/** A newly acquired engine can listen on another port for the same folder. */
export function reconnectEngine(preview: Pick<PreviewManager, 'getState' | 'getCurrentUrl' | 'loadPreview'>, port: number): void {
  const state = preview.getState();
  const origin = `http://localhost:${port}`;
  const previous = state.getServerUrl();
  if (previous === origin) return;
  const page = preview.getCurrentUrl();
  const path = previous && page ? new URL(page).pathname : '/';
  state.reset();
  state.handleProgressUpdate({ step: 'server_ready', message: '', percentage: 100, completed: true, port, is_empty: false });
  preview.loadPreview(origin + path);
}
