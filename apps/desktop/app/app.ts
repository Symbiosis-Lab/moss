// App & UI Module - Application initialization and UI utilities
// Combines application coordination with UI management

import { info, warn, error, debug } from '@symbiosis-lab/moss-ui/ui/log';
import { startDiagSummary } from '@symbiosis-lab/moss-ui/ui/lib/diag';
import { getBuildConfig, connectEnginePreview } from "./platform/build";
import { PreviewManager } from "@symbiosis-lab/moss-ui/ui/preview/preview-manager";
import { OverlaySlot } from "@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot";
import { wireStarterFrameBridge } from "./preview/starters/starter-frame-bridge";
import { PublicationManager } from "./workflows/publication/publication-manager";
import { SettingsModal } from "./settings/settings-modal";
import { syncControlPanelHighlight } from "./settings/control-panel-highlight";
import { DeploymentSection, _resetAssignableDomainsCache } from "./settings/sections/deployment";
import { DeploymentTabDot, logStartFailure as logDeploymentTabDotFailure } from "./settings/sections/deployment/deployment-tab-dot";
import { ChannelsSection, PluginSection } from "./settings/sections/plugin";
import { CHANNELS_PART, homeOf } from "./settings/sections/plugin-catalog/views";
import { PluginCatalogSection } from "./settings/sections/plugin-catalog";
import { initStackDownloads, type DetachedTaskWire } from "./settings/sections/stack-download";
import { SubscribersSection } from "./settings/sections/subscribers";
import { FormsSection } from "./settings/sections/forms";
import { watchNewsletterLamp } from "./settings/sections/subscribers/newsletter-tab-lamp";
import { normalizeEmailSendMode } from "./workflows/email/normalize-send-mode";
import { pullSubscribers } from "./workflows/email/composer-context";
import type { SettingsSection } from "./settings/sections/base-section";
import { ServicesSection } from "./settings/sections/services";
import { SearchAiSection } from "./settings/sections/search-ai";
import { commands } from "./bindings";
import type { PluginConfigInfo } from "./bindings";
import { bindCadenceListener } from "./cadence-listener";
import { runHooksOnce, resetHooksCache, currentHooksGeneration, applyHooksReport, registerAnalyticsOnFirstPublish } from "./app-hooks";
import { reconcileStore } from "./identity/reconcile-store";
import { themeOverride } from "@symbiosis-lab/moss-ui/ui/shared/theme";
import { initializeLinkHandler } from "@symbiosis-lab/moss-ui/ui/preview/link-handler";
import { toRelative } from "@symbiosis-lab/moss-ui/ui/editor/path-domain";
import { deliverEditorPosition, EditorHandshake, sourceTargetPosition, type EditorPosition } from "@symbiosis-lab/moss-ui/ui/editor/session/editor-position";
import { openPreviewCtxMenu, type PreviewCtxPayload } from "@symbiosis-lab/moss-ui/ui/preview/preview-context-menu";
import { PreviewFindController } from "@symbiosis-lab/moss-ui/ui/preview/preview-find";
import { pointAvailable, setPointAvailable } from "@symbiosis-lab/moss-ui/ui/preview/marks/preview-point";
import { IframeRPC } from "@symbiosis-lab/moss-ui/ui/preview/iframe-rpc";
import { initializeDivider, showDivider, hideDivider, updateDividerPosition, animateEditorOpen, isDividerOpen, setOnSnapClose, setOnSnapFull, isPageFullWidth, setOnEdgeRestore, resyncActionPanelEdge, applyPreviewTiling, runPanelSwap, TWO_PANE_MIN_WIDTH } from "./divider";
import { savedSplit, setPageFullWidth } from "./platform/action-panel";
import { showActionPanelTitlebar, hideActionPanelTitlebar, isLoginChromeActive, refreshActionPanelChrome, isBrowserChromeActive } from "./action-panel-titlebar";
import { invoke } from './platform/invoke';
import { focusThisWebview } from './platform/webview-focus';
import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { listen, emit } from './platform/listen';
import { onMossEvent } from '@symbiosis-lab/moss-ui/ui/utils/moss-events';
import { installFullscreenBodyClass, applyOwnTitlebarClass, wireMainShellCaptionButtons, applyCaptionOwnerClass } from '@symbiosis-lab/moss-ui/ui/utils/fullscreen-class';
import { eventBus, Events, type PluginInstalledEvent, type PluginUninstalledEvent, type ChannelInstallChangedEvent, type OpenSettingsModalEvent, type OpenFileInEditorEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { DeployHandler } from "./workflows/deploy/deploy-handler";
import { isOnionUrl } from "./workflows/deploy/onionpress-commands";
import { mountCredentialPromptListener } from "./workflows/deploy/credential-modal";
import { ActionPanelManager } from "@symbiosis-lab/moss-ui/ui/editor/action-panel-manager";
import { openFileInEditor } from "@symbiosis-lab/moss-ui/ui/editor/session/open-file-request";
import { EditorPanelView } from "@symbiosis-lab/moss-ui/ui/editor/editor-panel-view";
import { EditorLink } from "@symbiosis-lab/moss-ui/ui/shell/editor-link";
import { bootShellChrome, createPreview } from "@symbiosis-lab/moss-ui/ui/shell/boot";
import { isMacPlatform, matchesKeySpec } from '@symbiosis-lab/moss-ui/ui/utils/kbd-label';
import { APP_KEYS } from './shared/app-keys';
import { EmailComposerPanelView, registerEmailComposerPanel, shutEmailComposer } from "./editor/email-composer-panel-view";
import { initEnvChip, refreshEnvChip } from '@symbiosis-lab/moss-ui/ui/components/env-chip';
import { initFolderTrust } from './workflows/folder-trust/folder-trust';
import { mountTaskToastSubscriber } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/task-toast-subscriber';
import * as toastManager from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import type { ToastPayload, ToastAction } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { initSentry } from './sentry-init';
import {
  showLoginFailureOverlay,
  hideLoginFailureOverlay,
  armLoginNavWatchdog,
  cancelLoginNavWatchdog,
  markLoginBrowserLoaded,
} from './login-failure-overlay';
import { countDownSignIn } from './shared/signin-countdown';
import type { LoginFailureReason } from './bindings';
import { mountAppFeedback } from './feedback/app-feedback';
import { host as uiHost } from '@symbiosis-lab/moss-ui/ui/host';
import { isReloadKey } from './platform/reload-keys';

// Re-export toast types for consumers that import from app.ts
export type { ToastAction, ToastOptions, ToastPayload } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';

// Global type declarations
declare global {
  interface Window {
    mossPreviewManager: PreviewManager;
    mossPublicationManager: PublicationManager;
    mossSettingsModal: SettingsModal;
    mossActionPanelManager: ActionPanelManager;
  }
}

// The browser panel's loading view: the preview's blueprint-grid slot, a second
// instance over `#moss-panel-loading` (each slot owns its own grid handle).
const panelLoadingSlot = new OverlaySlot();

function panelLoadingEl(): HTMLElement | null {
  return document.getElementById('moss-panel-loading');
}

function raisePanelLoading(): void {
  const el = panelLoadingEl();
  if (el) panelLoadingSlot.raise(el);
}

function clearPanelLoading(): void {
  panelLoadingSlot.clear(panelLoadingEl());
}

/** Full-width editor mode hides the preview and its right-edge chrome; split shows them. */
function setPreviewChromeHidden(hidden: boolean): void {
  for (const sel of ['#moss-preview-iframe', '#moss-preview-overlay', '#moss-panel', '#moss-panel-shadow', '.moss-publish-button']) {
    const el = document.querySelector<HTMLElement>(sel);
    if (el) el.style.display = hidden ? 'none' : '';
  }
}

/**
 * Main application class that coordinates all subsystems
 */
export class MossApp {
  private previewManager: PreviewManager | null = null;
  private deployHandler: DeployHandler | null = null;
  private publicationManager: PublicationManager | null = null;
  private settingsModal: SettingsModal | null = null;
  private pluginCatalog: PluginCatalogSection | null = null;
  private isInitialized: boolean = false;
  private actionPanelManager: ActionPanelManager | null = null;
  private editorPanelView: EditorPanelView | null = null;
  private editButtonEl: HTMLElement | null = null;
  /**
   * Live tab-dot indicator for the Deployment settings tab.
   * Subscribes to the `deployment-setup-state` event so the dot stays
   * in sync with the panel's "is live" state. Re-created on folder switch.
   */
  private deploymentTabDot: DeploymentTabDot | null = null;
  private stopAnalyticsOnFirstPublish: (() => void) | null = null;
  private newsletterLamp: { folder: string; stop(): void } | null = null;

  /**
   * Folder path the once-per-open background subscriber refresh has already
   * run for (or attempted). Compared by value, so a folder switch naturally
   * re-arms it without a separate reset call.
   */
  private emailBackgroundSyncedFor: string | null = null;

  /** Whether the editor is in full-width mode (no preview visible). */
  private isFullWidthEditor: boolean = false;
  /**
   * Folder path for which the onboarding editor has already been
   * auto-opened. The empty-folder auto-open fires AT MOST ONCE per
   * opened folder: once set, repeated empty rebuilds won't reopen the
   * editor the user deliberately closed. Reset to `null` whenever the
   * active folder changes (config-ready / build-config-changed), so a
   * different empty folder still gets its initial auto-open.
   */
  private onboardingAutoOpenedFolder: string | null = null;
  /**
   * In-flight guard for the async onboarding mount. The latch above is armed
   * synchronously, but `editorPanelView.mount()` is async (`commands.openEditor`
   * → Rust webview creation) and not awaited. Empty-folder WATCH rebuilds fire
   * the `onEmptyFolder` callback on EVERY empty completion, so a second
   * completion can arrive on a later tick after a mount has been kicked off but
   * before it settles. The `getCurrentView()` guard normally blocks that, but a
   * mount FAILURE clears the current view (`onMountError` → `clearCurrentView`),
   * reopening the window the next rebuild slips through. This flag is set true
   * while a mount is outstanding and only cleared on a genuine folder change,
   * so a transient failure can't be hammered into the 18x-reopen storm.
   */
  private onboardingMounting: boolean = false;
  /**
   * The currently-open folder path, learned from the `config-ready`
   * (first run) and `build-config-changed` (folder switch) events. Used
   * as the latch key for {@link onboardingAutoOpenedFolder}.
   */
  private activeFolderPath: string | null = null;

  /**
   * The currently active folder, preferring the injected build config
   * (`window.__MOSS_BUILD_CONFIG__` via `getBuildConfig()`) over the
   * event-tracked {@link activeFolderPath}.
   *
   * The build config is authoritative and present even when
   * `config-ready`/`build-config-changed` hasn't (re)populated
   * `activeFolderPath` in this webview generation — notably, the Rust-side
   * `MountPlan::NavigateInPlace` fast path (same folder, different target
   * file — the common "re-preview an already-open folder" case, e.g. the
   * CLI dev loop) deliberately emits NEITHER event, since the folder
   * itself hasn't changed. A frontend session that reloaded independently
   * of that transition (HMR, webview recreation, …) would otherwise see a
   * stale `null` here despite a folder being genuinely open and rendering.
   * Falls back to `activeFolderPath` when no build config is injected
   * (e.g. test harnesses).
   */
  private currentFolderPath(): string | null {
    return getBuildConfig()?.folder_path ?? this.activeFolderPath;
  }

  /** Cross-fade resolver, released once the browser panel opens. */
  private pendingBrowserPanelFadeResolve: (() => void) | null = null;
  /** A provenance reveal waits for the canonical editor load acknowledgment. */
  private readonly editorHandshake = new EditorHandshake(
    (path) => toRelative(path, this.currentFolderPath() ?? ''),
  );
  private previewFindController: PreviewFindController = new PreviewFindController();
  /** A panel occupant other than the editor (a plugin browser panel, the composer) hides the pencil. */
  private otherOccupantHidesEdit = false;

  private readonly link = new EditorLink({
    preview: () => this.previewManager,
    editorIsOpen: () => this.editorIsOpen(),
    editorIsFullWidth: () => this.isFullWidthEditor,
    folderPath: () => this.currentFolderPath(),
    openTarget: (target) => this.openEditorAt(target?.path ?? null, target ? sourceTargetPosition(target) : null, target?.from),
    openContextMenu: (ctx) => void this.openPreviewContextMenu(ctx),
  });

  /**
   * Initialize the complete moss application
   */
  async initialize(): Promise<void> {
    if (this.isInitialized) {
      return;
    }

    try {
      // Register the shell's debug hooks before anything else boots, so the
      // agent-driven e2e harness can probe lifecycle state the instant the
      // shell webview exists. `windowState()` mirrors the Rust
      // `MainWindowState` for headless lifecycle assertions, but only the two
      // states observable from JS:
      //   'Interactive' = the preview iframe (#moss-preview-iframe) is present
      //                   and has a contentWindow (a page is/was mounted).
      //   'Dormant'     = the shell is up but no preview iframe is live yet.
      // The Rust `Absent` state (no shell at all) is unobservable from JS — if
      // there is no shell there is no JS host to answer, so it cannot be
      // returned here by construction. Pure DOM reader, no side effects.
      const dbg = window as unknown as {
        __moss_debug?: {
          windowState?: () => 'Interactive' | 'Dormant';
          setMorphEnabled?: (on: boolean) => boolean;
          isMorphEnabled?: () => boolean;
          toast?: typeof UIUtils.showToast;
          ack?: typeof UIUtils.showAck;
          toastDismiss?: typeof UIUtils.removeToastById;
        };
      };
      dbg.__moss_debug = dbg.__moss_debug ?? {};
      dbg.__moss_debug.windowState = () => {
        const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement | null;
        if (!iframe) return 'Dormant';
        return iframe.contentWindow ? 'Interactive' : 'Dormant';
      };
      // Morph kill-switch. The morph is default-ON; localStorage
      // 'moss.preview.morph' = '0' falls back to reload. PreviewManager reads it
      // fresh on every refresh, so this takes effect with no reload. The default
      // semantics here MUST mirror PreviewManager.isMorphEnabled() ('!== "0"',
      // default ON) so the debug reader doesn't lie when the key is unset.
      dbg.__moss_debug.setMorphEnabled = (on: boolean) => {
        try { localStorage.setItem('moss.preview.morph', on ? '1' : '0'); } catch { /* ignore */ }
        return on;
      };
      dbg.__moss_debug.isMorphEnabled = () => {
        try { return localStorage.getItem('moss.preview.morph') !== '0'; } catch { return true; }
      };
      // Visual-verification hooks (dev): drive the bottom shelf directly so
      // toasts can be triggered without a real publish.
      // Pure pass-throughs to the toast-manager (no secrets), mirroring the other
      // __moss_debug readers.
      dbg.__moss_debug.toast = UIUtils.showToast;
      dbg.__moss_debug.ack = UIUtils.showAck;
      dbg.__moss_debug.toastDismiss = UIUtils.removeToastById;

      bootShellChrome({
        // Rust starts the next window in this theme's colour before any page
        // draws, or in the OS's when there is none (app_config::shell_background).
        themeChanged: () => void commands.setShellTheme(themeOverride()),
        preview: () => this.previewManager,
      });
      applyOwnTitlebarClass(); // body.own-titlebar + body.controls-trailing — see utils/fullscreen-class.ts
      void wireMainShellCaptionButtons(); // Windows own-caption minimize/maximize/close — see utils/fullscreen-class.ts
      // Preview owns the caption row at boot (split and preview-only both
      // start here, isFullWidthEditor's own default); the two enter/exit-
      // full-width sites below hand it off to the editor and take it back.
      this.syncCaptionOwner();

      // The host capabilities (log, opener) come from mountAppFeedback; this adds the .onion route.
      toastManager.configureToastRuntime({
        urlRoutes: [{ name: "onion", matches: isOnionUrl, open: (url) => commands.openOnionUrl(url) }],
      });

      // Initialize non-production environment chip in the titlebar.
      initEnvChip(() => this.currentFolderPath());
      initFolderTrust(() => this.currentFolderPath());

      // The breadcrumb Ambient hairline (action-panel tasks) is mounted in the
      // EDITOR webview (editor-main.ts), anchored under its breadcrumb, so
      // sync progress shows in the editor — not here in the shell titlebar.
      // Preview-task progress, a site import's included, lives in the progress panel.
      // Mount the global toast subscriber and per-tone renderers.
      // Webview placement matters: a renderer must mount in the webview that
      // owns its anchor DOM, or it cannot find its anchor and falls back to
      // a body-overlay in the wrong webview.
      //   - Narrated/Awaiting: folded into the pill popover (progress-panel)
      //     via handleJobUpdate; no separate mount.
      //   - Toast subscriber: state.failed + !recoverable → #moss-toast-container (main, here)
      //   - Inline:   tone === "inline"   → mounted in editor-main.ts where
      //     the action-panel webview owns the chip-bar anchor for Save.
      void mountTaskToastSubscriber((h) => onMossEvent('PanelTaskUpdate', (m) => h(m.payload)));

      // [diag] Energy diagnostics for the shell webview (blueprint-grid preview
      // overlay, preview morph). Dev-default-on; localStorage['moss.diag']='0'
      // to silence. See @symbiosis-lab/moss-ui/ui/lib/diag.ts.
      startDiagSummary('shell');

      // Started with or without a yes, since the launcher may ask after this
      // runs; each event asks Rust. __MOSS_APP__ is absent in test harnesses.
      {
        const buildConfig = window.__MOSS_APP__;
        if (buildConfig?.sentry_dsn) {
          initSentry(buildConfig.sentry_dsn, commands.maySendReports, buildConfig.version ? `moss@${buildConfig.version}` : undefined);
        }
      }

      // Initialize external link handler (workaround for tauri-apps/tauri#9912)
      // https://github.com/tauri-apps/tauri/issues/9912
      initializeLinkHandler();

      initializeDivider();

      // Preview placement authority (Rust `preview_tiling.rs`):
      // a visible panel always tiles NATIVELY (`tiled:true`), so the
      // CSS `--action-panel-width` inset stays 0 — the native origin provides the
      // offset, and a non-zero inset would double-shift the preview iframe (a
      // non-zero inset leaves a blank gap). `tiled:false` is emitted ONLY when no panel
      // is visible (close), with inset 0. This sink applies those open/close REST
      // transitions from Rust; showDivider/hideDivider also set `tiledMode`
      // synchronously on the same events, so the two always agree.
      await onMossEvent('PreviewTiling', (msg) => {
        applyPreviewTiling(msg.payload.tiled, msg.payload.inset);
      });

      // Listen for action panel (webview) open/close events
      await onMossEvent('ActionPanelOpened', (msg) => {
        const container = document.querySelector('.moss-preview-container');
        if (container) {
          container.classList.add('action-panel-open');
        }
        // Show the draggable divider when action panel opens.
        // Use the window width from backend to ensure sync.
        const browserWidth = msg.payload.width;
        const pluginTitle = msg.payload.title;

        // Re-sync the current-view mirror to the live webview. When the
        // editor is opened OUTSIDE `switchTo` — e.g. the matters plugin (or any
        // moss-api caller) drives the Rust `open_editor` path directly — the
        // editor webview exists but `currentView` is still null (cleared by the
        // preceding `ActionPanelClosed`), so the `editor:load-source` gate below
        // silently fails and the editor never receives its source. `open_editor`
        // always stamps the panel title "Editor", so that title reliably marks
        // an editor open independent of the (possibly stale) `currentView`.
        // Restoring it here keeps the invariant `currentView ⟺ open panel`.
        if (pluginTitle === 'Editor' && this.editorPanelView
            && this.actionPanelManager?.getCurrentView() !== this.editorPanelView) {
          this.actionPanelManager?.setCurrentView(this.editorPanelView);
        }

        // Symmetrically, a NON-editor panel (a plugin opened via the moss-api
        // `open_action_panel`, which now re-emits ActionPanelOpened on the
        // navigate-only path too) arriving over a STALE currentView===editor must
        // CLEAR the mirror. Otherwise the geometry branch below takes the EDITOR
        // path (re-asserts the editor split + hides the plugin's titlebar) for
        // plugin content. Plugins don't use PanelView, so nothing else corrects it.
        else if (pluginTitle !== 'Editor' && this.editorPanelView
            && this.actionPanelManager?.getCurrentView() === this.editorPanelView) {
          this.actionPanelManager?.clearCurrentView();
        }

        showDivider();
        // A panel as wide as the window leaves no room for the preview's
        // address controls, whose inset would push them off the window's edge.
        document.body.classList.toggle('moss-panel-fills', browserWidth >= window.innerWidth - 1);

        // GEOMETRY branch: editor morphs open; plugin/browser-panel snaps instantly.
        if (this.actionPanelManager?.getCurrentView() === this.editorPanelView) {
          // Editor: the backend created the panel collapsed — grow it into
          // place with the morph (reverse of the close). animateEditorOpen
          // sweeps the divider 0 → browserWidth and sets the cached position.
          //
          // `ActionPanelOpened` can re-fire while the editor
          // is ALREADY open at split width (open_editor navigated the existing
          // editor webview in place and re-emitted so the shell re-asserts the
          // split). Re-running the grow morph would visibly collapse-then-grow
          // the live panel. So only morph when the panel isn't already open;
          // otherwise just re-assert the divider position (push it to the live
          // native split seam) and keep the existing geometry.
          //
          // An editor as wide as the window was opened filling a window too
          // narrow for two panes (panel_fills_window, geometry.rs; a split is
          // clamped to at most window - 390, so it never reaches this width):
          // the shell takes the full-width mode instead of growing a split.
          // A document's editor never reaches here: it has no shell.
          if (browserWidth >= window.innerWidth - 1) {
            if (!this.isFullWidthEditor) void this.enterFullWidthEditor();
          } else if (isDividerOpen()) {
            if (browserWidth > 0) updateDividerPosition(browserWidth);
          } else {
            animateEditorOpen(browserWidth);
          }
          // FADE hardening: a rapid editor-close → editor-reopen (the next
          // ActionPanelOpened is an editor, not a browser-panel) leaves
          // pendingBrowserPanelFadeResolve armed from the preceding
          // ActionPanelClosed. Resolve it immediately so the overlay doesn't
          // linger until the 500ms safety timeout.
          if (this.pendingBrowserPanelFadeResolve) {
            const resolve = this.pendingBrowserPanelFadeResolve;
            this.pendingBrowserPanelFadeResolve = null;
            resolve();
          }
        } else if (msg.payload.is_below_titlebar) {
          // Below-titlebar occupant (browser-panel): the preview stays FULL-
          // WINDOW (origin 0); the content is inset from the left by
          // --action-panel-width=browserWidth. showDivider() above set
          // tiledMode=true — correct that immediately to the InsetLeft model:
          // tiledMode=false + --action-panel-width=browserWidth. The Rust
          // PreviewTiling{tiled:false, inset:browserWidth} event that follows
          // (from apply_preview_placement's InsetLeft arm) is a belt-and-
          // braces re-assertion of the same state.
          if (browserWidth > 0) {
            applyPreviewTiling(false, browserWidth);
            updateDividerPosition(browserWidth);
          }
          // FADE: resolve the pending cross-fade overlay (started in the
          // preceding ActionPanelClosed handler when the editor was the
          // outgoing occupant). The overlay fades out, revealing the browser
          // panel that just appeared behind it.
          if (this.pendingBrowserPanelFadeResolve) {
            const resolve = this.pendingBrowserPanelFadeResolve;
            this.pendingBrowserPanelFadeResolve = null;
            resolve();
          }
        } else {
          // Composer or other full-height occupant: open at split width instantly
          // (no morph). The shell titlebar (if any) is provided by
          // shows_plugin_titlebar on the event, asserted in the chrome block below.
          if (browserWidth > 0) {
            updateDividerPosition(browserWidth);
          }
        }

        // Chrome is a TOTAL function of the occupant intrinsics carried on the
        // event (PanelOccupant is the single source) — no per-branch
        // editor/plugin check, so a future occupant cannot desync the
        // pencil/titlebar/loading view. The else-branch is load-bearing: a warm-open
        // that swaps occupants WITHOUT an intervening ActionPanelClosed (e.g.
        // Composer→Editor via the pencil — both are editor.html, so it is the
        // warm path) must actively HIDE the prior occupant's titlebar/loading view,
        // or the stale "Email" strip lingers for the whole editor session.
        this.otherOccupantHidesEdit = msg.payload.hides_edit
          && this.actionPanelManager?.getCurrentView() !== this.editorPanelView;
        this.syncPencilVisibility();
        if (msg.payload.shows_plugin_titlebar) {
          showActionPanelTitlebar(pluginTitle, msg.payload.login);
          if (msg.payload.login != null) {
            // Arm the no-load watchdog: catches the GFW transport-RST case where
            // the page never loads (so the blank-DOM init-script never runs).
            // Cancelled by the NATIVE `ActionPanelLoaded` (page-load Finished) via
            // markLoginBrowserLoaded — see the ActionPanelLoaded handler. (The JS
            // `login-browser-loaded` event is now only a same-origin fallback; it
            // cannot fire from the remote matters.town origin.)
            armLoginNavWatchdog();
          }
        } else {
          hideActionPanelTitlebar();
        }
        // The browser panel opens hidden behind the loading view until Loaded,
        // Closed or LoginBrowserFailed clears it. Any other occupant clears a
        // stale one left by a warm swap.
        if (msg.payload.is_below_titlebar) raisePanelLoading();
        else clearPanelLoading();
        // A new panel webview is added only once this frame is on screen: the
        // second callback runs after the first frame has been painted.
        const cover = msg.payload.cover;
        if (cover != null) {
          requestAnimationFrame(() => requestAnimationFrame(() => void commands.actionPanelLoadingPainted(cover)));
        }
      });

      await onMossEvent('ActionPanelClosed', () => {
        const container = document.querySelector('.moss-preview-container');
        if (container) {
          container.classList.remove('action-panel-open');
        }
        // Hide the draggable divider when action panel closes
        hideDivider();
        document.body.classList.remove('moss-panel-fills');

        setPreviewChromeHidden(false); // full-width editor mode hides these

        // Hide the action panel title from the titlebar (also tears down login chrome).
        hideActionPanelTitlebar();
        // Dismiss any login failure overlay (the panel closed; overlay is no longer relevant).
        hideLoginFailureOverlay();
        // Cancel the no-load watchdog (the panel is gone; nothing to detect).
        cancelLoginNavWatchdog();

        clearPanelLoading();

        // Sync state when panel closes externally
        this.isFullWidthEditor = false;
        uiHost.bus.emit('editor:full-width-changed', { fullWidth: false });
        this.syncCaptionOwner(); // panel's gone — preview owns the caption row again

        // FADE: if the editor was the outgoing occupant, start a cross-fade
        // overlay now (before clearCurrentView so we can read the departing
        // view). The overlay covers the panel band; it fades out when the
        // incoming browser panel resolves `pendingBrowserPanelFadeResolve`.
        // If no browser panel follows (user closed the editor manually), a
        // 500ms safety timeout auto-resolves the swap so the overlay is
        // never left stuck. `runPanelSwap` is pointer-events:none so no
        // user interaction is blocked.
        //
        // Morph-race path: the Rust `open_browser_panel` cancel-and-finalize
        // path dispatches ActionPanelClosed via run_on_main_thread, then
        // ActionPanelOpened in the same pass. Both arrive on the JS event
        // queue in order, so runPanelSwap IS still started here — but the
        // resolve fires from ActionPanelOpened on the very next task, making
        // the overlay invisible (fade-in hasn't completed before fade-out).
        const wasEditor =
          this.actionPanelManager?.getCurrentView() === this.editorPanelView;
        if (wasEditor) {
          let fadeResolve: (() => void) | null = null;
          const swapPromise = new Promise<void>((resolve) => {
            fadeResolve = resolve;
          });
          this.pendingBrowserPanelFadeResolve = fadeResolve;
          // Safety timeout: if ActionPanelOpened(browser) never arrives
          // (e.g. the user just closed the editor), resolve automatically
          // so the overlay doesn't stay visible.
          const safetyTimeout = setTimeout(() => {
            if (this.pendingBrowserPanelFadeResolve === fadeResolve) {
              this.pendingBrowserPanelFadeResolve = null;
              fadeResolve?.();
            }
          }, 500);
          void runPanelSwap(() => swapPromise, { fadeInMs: 120, fadeOutMs: 200 })
            .finally(() => clearTimeout(safetyTimeout));
        }

        this.actionPanelManager?.clearCurrentView();
        this.otherOccupantHidesEdit = false;
        this.syncPencilVisibility();
      });

      // The browser page has finished loading: the loading view gives way to it.
      await onMossEvent('ActionPanelLoaded', () => {
        clearPanelLoading();
        // Panel's init script has registered window.__moss_edge by now;
        // re-fire the current hover/drag state so the edge line isn't stuck off.
        resyncActionPanelEdge();
        // (2A) For the login browser-panel this is the RELIABLE, proxy-respecting
        // "the page loaded" signal (native on_page_load Finished). Cancel the
        // no-load watchdog here — the JS `login-browser-loaded` event that used
        // to be the only canceller cannot fire from the remote matters.town
        // origin, so without this the 12s watchdog fires a raw-TCP probe that
        // misreads a proxied/GFW network as Offline and covers a successful login
        // with a false "No internet" overlay. Also records the load so a probe
        // that still races through cannot raise that overlay (2B).
        if (isLoginChromeActive()) markLoginBrowserLoaded();
      });

      // Events carry no identity: the shell reads the authoritative native record.
      await listen('panel-chrome-changed', () => refreshActionPanelChrome());

      // ── Login failure detection ─────────────────────────────────────────────
      //
      // `login-browser-dom-empty` is fired by the BLANK_DOM_CHECK_SCRIPT init-
      // script injected into the login browser-panel webview.  The script waits
      // 3 s after DOMContentLoaded, then checks body.children.length.  An empty
      // body ⇒ fires the event ⇒ we invoke the Rust probe (TCP reachability) ⇒
      // the probe emits `LoginBrowserFailed` back to us with the classification.
      //
      // Conservative: only triggers when the login chrome is active (we're on
      // the login panel) and the overlay is not already visible (no double-fire).
      // `login-browser-loaded` is fired by the init-script on DOMContentLoaded —
      // a document loaded (transport OK), so cancel the no-load watchdog. The
      // dom-empty path below still runs separately for the loaded-but-blank case.
      // NOTE: this is now only a SAME-ORIGIN fallback. It is emitted via
      // window.__TAURI__ from inside the login page's origin, which for the real
      // remote matters.town login DOES NOT bridge IPC — so it silently no-ops
      // there. The authoritative canceller is the native ActionPanelLoaded →
      // markLoginBrowserLoaded (2A). Kept as a cheap safety net.
      await listen('login-browser-loaded', () => {
        cancelLoginNavWatchdog();
      });

      await listen<{ count: number }>('login-browser-dom-empty', (_event) => {
        if (!isLoginChromeActive()) return; // guard: not on a login panel
        // Invoke the Rust probe.  It will emit LoginBrowserFailed which the
        // onMossEvent('LoginBrowserFailed') handler below will receive.
        invoke('probe_login_reachability').catch((e: unknown) => {
          console.warn('[login-failure] probe_login_reachability error:', e);
        });
      });

      // `LoginBrowserFailed` carries the probe-based classification.
      // Show the failure overlay and hide the login webview.
      await onMossEvent('LoginBrowserFailed', (msg) => {
        const reason = (msg.payload as { reason: LoginFailureReason }).reason;
        clearPanelLoading();
        void showLoginFailureOverlay(reason);
      });

      await onMossEvent('SignInClosing', (msg) => {
        clearPanelLoading();
        const { panel } = msg.payload;
        void countDownSignIn({
          drop: async (look) => {
            const r = await commands.dropOverPanel(panel, look);
            if (r.status === 'error') console.warn('[signin-countdown] drop:', r.error);
            return r.status === 'ok' && r.data;
          },
          close: async () => {
            const r = await commands.closeSignedInPanel(panel);
            if (r.status === 'error') console.warn('[signin-countdown] close:', r.error);
          },
        });
      });

      // Listen for divider position updates from backend (e.g., window resize)
      await onMossEvent('DividerPositionChanged', (msg) => {
        updateDividerPosition(msg.payload.position);
      });

      // Toggle `body.fullscreen-mode` on native fullscreen transitions so the
      // corner Edit button slides into the vacated traffic-light corner. Shared
      // with the editor webview (editor-main.ts) so both move in lockstep.
      // Awaited (like the onMossEvent calls it replaces) so the listeners are
      // registered before initialize() resolves. Titlebar height is unchanged.
      await installFullscreenBodyClass();

      // Receive the toasts Rust routes to this window. The unlisten handles
      // are intentionally not stored — the shell webview lives for the process
      // lifetime, so there is no point at which they need to be torn down
      // (mirrors the other onMossEvent calls in this method).
      await mountAppFeedback('preview');

      // Session-long, and deliberately not beside the settings chrome: that
      // initializer swallows its own failures, and a shell with no listener
      // parks every rejected credential with the watchdog held off.
      await mountCredentialPromptListener(commands);

      // Initialize UI interactions early — before preview build blocks.
      // These only need DOM elements (already in index.html), not preview state.
      // (Titlebar dragging needs no JS init: #moss-titlebar carries the static
      // data-tauri-drag-region attribute, so the window is draggable from first
      // paint — even while the preview compiles. See window-drag.ts.)
      this.initializeKeyboardShortcuts();

      // Initialize panel system FIRST so DeployHandler's plugin-init-ready
      // listener is active before build starts plugin initialization.
      // Without this, the event fires during build and is missed because
      // DeployHandler hasn't been created yet.
      this.initializeDeployHandler();

      this.initializeSettingsModal();

      this.initializeEditButton();

      // Initialize publication system BEFORE preview build so plugin
      // buttons and settings handlers are wired immediately. On first run,
      // loadPluginButtons() returns empty (project path not set yet); the
      // config-ready listener below reloads them once the project is ready.
      await this.initializePublicationSystem();

      // Wire "+" button and plugin install/uninstall event handlers immediately
      this.initializePluginInstaller();

      // Initialize preview system (starts build which triggers plugin init)
      await this.initializePreviewSystem();

      // Publish = verified live: resume + repaint a verification the app was
      // closed (or relaunched) in the middle of. MUST run after
      // initializePreviewSystem — the ProgressPanel's PUSH_NOTICE subscription
      // is created there, and notices are not replayed to late subscribers.
      void this.deployHandler?.drainPublishVerdict();

      // Listen for config changes (when switching to different website)
      // This is emitted by backend when build_with_preview_window is called
      // while a window already exists with a different folder
      await listen<{
        folder_path: string;
        target_file: string | null;
        folder_name?: string;
        parent_display?: string;
        cloud_provider_label?: string | null;
      }>(
        'build-config-changed',
        async (event) => {
          const { folder_path, target_file, folder_name, parent_display, cloud_provider_label } = event.payload;
          info(`✅ [App] Website switched to: ${folder_path}`);

          // Folder changed: reset the onboarding auto-open latch so the
          // NEW folder gets its own at-most-once initial auto-open. Also
          // release the in-flight mount guard — any mount still outstanding
          // belonged to the OLD folder and must not block the new one.
          this.activeFolderPath = folder_path;
          this.onboardingAutoOpenedFolder = null;
          this.onboardingMounting = false;
          // The editor panel survives a switch, so only this ends a pending
          // pane's arm; the old folder's absolute path has no containment check
          // to refuse it, and a save would write into a closed vault.
          this.link.folderChanged();

          // 1. Update DeployHandler folder path (constructing it if boot raced
          //    config injection), then repaint any resident publish-verification
          //    state for the new folder (updateFolderPath cleared the advisory).
          this.initializeDeployHandler(folder_path);
          void this.deployHandler?.drainPublishVerdict();

          // 2. Reinitialize settings modal sections for new folder
          await this.reinitializeSettingsForFolder(folder_path);

          // 3. Reload publication manager plugins for new folder.
          //    Set folder path first so the email tooltip refresh that
          //    runs at the end of reloadPlugins targets the new folder.
          this.publicationManager?.setFolderPath(folder_path);
          await this.publicationManager?.reloadPlugins();

          // 4. Reset iframe to preview server root. Without this, the iframe
          //    keeps its old path (e.g. /path/to/site/input/)
          //    which 404s once the backend swaps SiteDirectoryState to the
          //    new folder. NavigationManager picks up the new effective URL
          //    from the iframe-bridge postMessage once content loads.
          //    Derive the server origin dynamically from the iframe's current
          //    src (the port may not always be 8080 if that port was in use).
          const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement | null;
          if (iframe?.src) {
            const serverRoot = new URL(iframe.src).origin + '/';
            this.previewManager?.loadPreview(serverRoot);
          }

          // 5. Restart build with new folder
          await this.previewManager?.startBuild(
            folder_path,
            true,
            target_file ?? undefined,
            folder_name,
            parent_display,
            cloud_provider_label,
          );

          // 6. Refresh environment chip for new folder (activeFolderPath already updated above)
          void refreshEnvChip();
        }
      );

      // The folder can reach a page that has not booted as far as this
      // listener: the preview above builds it from the global, and the event
      // has come and gone.
      await listen<{ folder_path: string }>('config-ready', (event) => this.folderReady(event.payload.folder_path));
      const bootedWith = getBuildConfig()?.folder_path;
      if (bootedWith && this.settingsFolder !== bootedWith) await this.folderReady(bootedWith);

      if (this.previewManager) {
        window.mossPreviewManager = this.previewManager;
        // Wire the machine-scoped stack-download feed once the preview manager
        // (owner of the ambient hairline the feed borrows) exists, so an install
        // started from anywhere paints ambient progress even before the catalog
        // is opened. The feed module is Tauri-pure; inject the seam here.
        initStackDownloads({
          listen: (cb) => void listen<DetachedTaskWire[]>('detached-tasks', (e) => cb(e.payload)),
          installChannelStack: (id) => commands.installChannelStack(id),
          onionpressStackStatus: () => commands.onionpressStackStatus(),
        });
      }
      if (this.publicationManager) {
        window.mossPublicationManager = this.publicationManager;
      }
      if (this.settingsModal) {
        window.mossSettingsModal = this.settingsModal;
      }
      if (this.actionPanelManager) {
        window.mossActionPanelManager = this.actionPanelManager;
      }

      this.isInitialized = true;
    } catch (err) {
      error(`❌ [App] Initialization failed: ${err instanceof Error ? err.message : String(err)}`);
      throw err;
    }
  }

  /**
   * Editing instruments and pointing work on the preview only while preview
   * features are on: off until the setting is read, then the setting, then each
   * save of it. A save heard before the read wins over it; a config that cannot
   * be read counts as off.
   */
  private previewFeaturesOn = false;

  private followPreviewFeatures(): void {
    let heard = false;
    const set = (on: boolean) => {
      this.previewFeaturesOn = on;
      this.previewManager?.setEditsOnPreview(on);
      this.syncPoint();
    };
    void onMossEvent('PreviewFeatures', ({ payload }) => { heard = true; set(payload.on); });
    set(false);
    void Promise.resolve().then(() => commands.getAppConfig())
      .then((cfg) => { if (!heard) set(cfg.status === 'ok' && cfg.data.experimental?.preview_features === true); })
      .catch(() => {});
  }

  /**
   * Initialize preview system
   */
  private async initializePreviewSystem(): Promise<void> {
    try {
      // Idempotent: a shown action panel is never torn down, so repeated empty rebuilds do nothing.
      this.previewManager = createPreview({ onEmptyFolder: () => void this.openEditorForOnboarding() });
      const enginePreview = connectEnginePreview(this.previewManager, () => this.openEditorAt(null, null));
      uiHost.build = enginePreview.build;
      this.followPreviewFeatures();
      uiHost.bus.on<void>('folder-engine-ready', () => {
        const folder = this.currentFolderPath();
        if (!folder) return;
        void commands.folderEngine(folder).then(result => {
          if (this.previewManager && this.currentFolderPath() === folder && result.status === 'ok' && result.data.mode !== 'unresponsive' && result.data.preview_port !== null) {
            enginePreview.reconnect(result.data.preview_port);
          }
        }).catch(err => warn(`Could not reconnect preview: ${err}`));
      });
      await this.previewManager.initialize();

      // Only macOS has the native snapshot behind the watercolour wash; elsewhere
      // the picker crossfades and never asks for one.
      wireStarterFrameBridge(
        this.previewManager,
        commands.starterList,
        {
          starterStates: commands.starterStates,
          onState: (handler) => onMossEvent('StarterState', (msg) => handler(msg.payload)),
          previewUrl: (id) => commands.starterPreview(id).then((r) => (r.status === 'ok' ? r.data : null), () => null),
          previewFailed: (id) => void commands.starterPreviewFailed(id),
        },
        isMacPlatform() ? (rect) => invoke<ArrayBuffer>('starter_snapshot_rect', { rect }) : undefined,
      );
    } catch (err) {
      error(`❌ [App] Preview system initialization failed: ${err instanceof Error ? err.message : String(err)}`);
      throw err;
    }
  }

  /**
   * The ONE owner of DeployHandler existence. Boot may beat the build-config
   * init script; the config listeners route here instead of
   * `?.updateFolderPath` (a no-op when null) so the statically-disabled
   * publish button cannot stay greyed all session.
   */
  private initializeDeployHandler(folderPath?: string): void {
    const path = folderPath ?? getBuildConfig()?.folder_path;
    if (!path) return;
    if (this.deployHandler) {
      this.deployHandler.updateFolderPath(path);
      return;
    }
    try {
      this.deployHandler = new DeployHandler(".moss-publish-button", path);
    } catch (err) {
      error(`❌ [App] Failed to initialize deploy handler: ${err instanceof Error ? err.message : String(err)}`);
    }
  }

  /**
   * Open the settings modal — the ONE entry every trigger routes through
   * (pill gear, ⌘, in either webview, app menu, editor ⋯ row, channel
   * right-click, "+").
   *
   * ⌘, is bound twice — keydown never crosses webviews, so the editor binds
   * its own and relays `editor:open-settings` here (editor-main.ts). In
   * full-width only that one can fire; the shell gets no keys.
   *
   * Full-width fallback: while the editor is full-width the SHELL webview is
   * natively hidden (preview_tiling.rs PreviewPlacement::Hidden) and sits
   * BELOW the action-panel webview in native z-order, so a shell modal can
   * never paint over it — no CSS can change that. Restore the split first;
   * the modal then opens over the preview band as usual. The editor is not
   * evicted, only re-narrowed to its last split width.
   *
   * Whether the split came back is a STATE question, not a promise one:
   * exitFullWidthEditor resolves either way — a failed layout call reverts to
   * full-width and returns normally — so opening on that resolve would paint
   * the modal into the still-hidden webview, the very bug this path prevents,
   * and an unseen modal then swallows Escape. Re-check the flag instead.
   */
  private openSettings(section?: string): void {
    if (this.isFullWidthEditor) {
      void this.exitFullWidthEditor().then(() => {
        if (this.isFullWidthEditor) return; // restore failed — a dead ⌘, beats an invisible modal
        this.showSettings(section);
      });
      return;
    }
    this.showSettings(section);
  }

  /**
   * Paint the modal, then claim the keyboard for this webview: a ⌘, pressed in
   * the EDITOR webview relays here, and that webview keeps the native first
   * responder — so Escape and Tab would reach CodeMirror, not the dialog just
   * opened. Fire-and-forget (see focusThisWebview).
   */
  private showSettings(section?: string): void {
    void this.settingsModal?.open(section);
    focusThisWebview();
  }

  /**
   * Initialize settings modal (Cmd+, shortcut + app menu event)
   */
  private initializeSettingsModal(): void {
    try {
      this.settingsModal = new SettingsModal({
        onSectionActivated: (sectionId) => {
          syncControlPanelHighlight(sectionId);
        },
        // Bridge row: fronts the launcher settings form (app.ts owns bindings).
        onOpenAppSettings: () => void commands.openAppSettings(),
      });

      // Register built-in sections. A window shown before its folder was
      // ready has none yet; `config-ready` registers them again with it.
      this.registerFolderSections(getBuildConfig()?.folder_path ?? '');

      // App scope (the editor's aA stepper) lives in the launcher settings
      // form, not here — the modal is purely This Site.

      // Register under canonical id 'channels' (aliases 'plugin-catalog'/'add-plugin' → 'channels')
      this.pluginCatalog = new PluginCatalogSection();
      this.pluginCatalog.pages = {
        open: (pluginId) => void this.settingsModal?.activateSection(pluginId),
        label: (pluginId) => this.settingsModal?.homeLabel(pluginId) ?? null,
      };
      this.settingsModal.registerSection(this.pluginCatalog, 'channels');

      // Subscribers tab (id 'email') is registered only once the email
      // channel is installed — see syncEmailSectionAvailability, applied
      // once loadPluginSections() resolves below.

      // Load and register plugin sections (async, non-blocking)
      this.loadPluginSections().catch((err) => {
        warn(`[Settings] Failed to load plugin sections: ${err instanceof Error ? err.message : String(err)}`);
      });

      // Run boot-path project-open hooks (async, non-blocking)
      this.runBootHooks().catch(() => {});

      // Subscribe the deployment-tab dot to live setup snapshots so it
      // stays in sync with the deployment panel's "is live" state.
      this.startDeploymentTabDot().catch(logDeploymentTabDotFailure);

      // Listen for app menu "Settings" (Cmd+,) → opens modal
      onMossEvent('OpenSettingsModal', (m) => {
        this.openSettings(m.payload.section ?? undefined);
      });

      // Onboarding: the editor webview's "Plugin" card asks the app
      // shell to open the plugin catalog. The IPC roundtrip is mandatory —
      // Tauri webviews are isolated `Window`s, so a `window.dispatchEvent`
      // in the editor never reaches us. See `events.rs::OpenPluginsView`
      // and `onboarding::open_plugins_view`.
      onMossEvent('OpenPluginsView', (msg) => {
        this.pluginCatalog?.show('channels');
        this.openSettings('channels');
      });

      // Return-to-editor: the matters plugin (or any future plugin) emits this
      // after a login flow cancel/failure. Clear the onboarding latch so the
      // editor auto-open can fire again for the current folder, then re-mount
      // the editor (empty-folder onboarding cards). If the action panel is
      // already showing something (e.g. the browser panel hasn't closed yet),
      // `openEditorForOnboarding` will no-op on the non-null currentView guard
      // — use setTimeout(0) so ActionPanelClosed (from the closing browser
      // panel) is processed first and currentView is cleared.
      onMossEvent('ReturnToEditor', () => {
        this.onboardingAutoOpenedFolder = null;
        this.onboardingMounting = false;
        setTimeout(() => { this.openEditorForOnboarding(); }, 0);
      });

      this.stopAnalyticsOnFirstPublish = registerAnalyticsOnFirstPublish(this.settingsModal);

      // Listen for programmatic open requests (e.g. from deploy-handler)
      eventBus.on<OpenSettingsModalEvent>(Events.OPEN_SETTINGS_MODAL, (data) => {
        this.openSettings(data.section);
      });

      // A filename clicked in the notices rail opens that file for editing.
      eventBus.on<OpenFileInEditorEvent>(Events.OPEN_FILE_IN_EDITOR, (data) => {
        const hasEvidence = data.sourceRevision && data.sourceSpan && data.buildGeneration !== undefined;
        this.openEditorAt(data.path, hasEvidence ? { kind: 'preflight', open: data } : null);
      });
      uiHost.bus.on<{ path: string }>('editor:file-ready', (payload) => {
        this.editorHandshake.ready(payload.path);
      });
    } catch (err) {
      error(`Failed to initialize settings modal: ${err instanceof Error ? err.message : String(err)}`);
      // Non-fatal - app can still work without settings modal
    }
  }

  /**
   * Draw every installed plugin where its part is (`plugin-parts.ts`):
   * channels on Channels, hosts under Deployment, a plugin that adds a part on
   * its own page, the rest on its catalog line. Pages of plugins that are gone
   * are taken away.
   *
   * One source of truth: `get_installed_plugin_configs` reads each manifest
   * once, backend-side, for every kind of plugin.
   *
   * Idempotent, so install/uninstall re-runs it rather than diffing.
   */
  private async loadPluginSections(): Promise<void> {
    if (!this.settingsModal) return;
    // Captured BEFORE the awaits below: if a folder switch lands while this
    // resolves, syncEmailSectionAvailability compares this snapshot against
    // the live current folder and bails rather than tagging a stale folder's
    // install-state onto the (by then wrong) current section.
    const targetFolderPath = this.currentFolderPath() ?? '';

    const [configsResult, syndicatorResult] = await Promise.all([
      commands.getInstalledPluginConfigs(),
      commands.getSyndicatorPlugins(),
    ]);

    const configs: PluginConfigInfo[] =
      configsResult.status === "ok" ? configsResult.data : [];
    const syndicatorPlugins =
      syndicatorResult.status === "ok" ? syndicatorResult.data : [];

    // Only pages this method registered are dropped, so a built-in page never
    // needs listing here.
    const modal = this.settingsModal;
    const homes = new Map(configs.map((c) => [c.plugin_id, homeOf(c)]));
    const drawnBy = (home: string) => configs.filter((c) => homes.get(c.plugin_id) === home);
    await modal.reregister(() => {
      for (const id of this.pluginSectionIds) modal.unregisterSection(id);
      this.pluginSectionIds.clear();

      for (const config of configs.filter((c) => homes.get(c.plugin_id) === c.plugin_id)) {
        modal.registerSection(new PluginSection(config));
        this.pluginSectionIds.add(config.plugin_id);
      }
      const channels = drawnBy(CHANNELS_PART);
      // get_syndicator_plugins lists only installed channels.
      const email = syndicatorPlugins.some((p) => p.name === "email");
      if (channels.length > 0 || email) {
        modal.registerSection(new ChannelsSection(channels, { email }));
        this.pluginSectionIds.add(CHANNELS_PART);
      }
      modal.setHomes(homes);
      this.hostPlugins = drawnBy("deployment");
      this.deploymentSection?.setHostPlugins(this.hostPlugins);
      this.pluginCatalog?.lines.setPluginConfigs(configs);

      this.syncEmailSectionAvailability(email, targetFolderPath);
    });
  }

  /**
   * Show or hide the Subscribers tab (id 'email') with the email channel's
   * install state.
   *
   * `targetFolderPath` is the folder this call's data was fetched FOR,
   * captured by the caller before its awaits. build-config-changed sets
   * `activeFolderPath` synchronously before any async work runs, so a call
   * that started for an older folder sees a mismatch here at resolve time —
   * exactly the case that must bail rather than register/unregister a
   * section for the wrong (now-superseded) folder.
   */
  private syncEmailSectionAvailability(installed: boolean, targetFolderPath: string): void {
    if (!this.settingsModal) return;
    if (this.currentFolderPath() !== targetFolderPath) return;
    const registered = this.settingsModal.hasSection("email");
    if (installed && !registered) {
      const tabs = this.settingsModal.getTabs();
      this.settingsModal.registerSection(new SubscribersSection({ projectPath: targetFolderPath, newsletter: {
        onAttention: (lit) => tabs.updateDot('email', lit ? 'attention' : 'none'),
        moreServices: () => { this.pluginCatalog?.show('services'); void this.settingsModal?.activateSection('channels'); },
      } }));
      this.registerFormsSection(targetFolderPath);
    } else if (!installed && registered) {
      this.settingsModal.unregisterSection("email");
      this.settingsModal.unregisterSection("forms");
    }
    this.syncNewsletterLamp(installed ? targetFolderPath : null);
    if (installed) {
      void this.refreshSubscribersOnceForOpen(targetFolderPath);
    }
  }

  /** Forms read seta's responses, so the tab comes and goes with Subscribers. */
  private registerFormsSection(folderPath: string): void {
    const modal = this.settingsModal;
    if (!modal) return;
    const forms = new FormsSection({
      projectPath: folderPath,
      openPage: (urlPath) => {
        modal.close();
        this.previewManager?.navigateToPage(urlPath);
      },
      editPage: (urlPath) => {
        this.previewManager?.navigateToPage(urlPath);
        this.openEditorAt(null, null);
      },
      onAttention: (notSent) => modal.getTabs().updateDot('forms', notSent ? 'attention' : 'none'),
    });
    modal.registerSection(forms);
    void forms.checkAttention();
  }

  /**
   * Keep subscribers.csv fresh even while the Subscribers panel is closed —
   * once per folder open, cheaply. The panel's own attention scheduler
   * (settings/sections/subscribers.ts) only runs while it's mounted; a site
   * whose owner never opens Settings would otherwise only ever see whatever
   * was cached the last time they did.
   *
   * Same quiet-failure rule as the panel's background refreshes: no toast, no
   * retry loop — this is a single best-effort attempt per open. Compared by
   * folder path rather than a boolean so a folder switch re-arms it, and a
   * repeat call for the SAME folder (loadPluginSections can run more than
   * once per open, e.g. after a plugin install) is a no-op.
   *
   * The slot is claimed SYNCHRONOUSLY, before the first await — `getDeploymentStatus`
   * is async, and loadPluginSections can fire two triggers for the same
   * folder without awaiting between them (an install event and a boot-time
   * check racing each other), so checking-then-setting the guard only after
   * that await would let both readers see it unclaimed and both go on to
   * fire a real sync. If the check comes back "not deployed", the claim is
   * released (only if it still names this folder — a claim a newer call
   * already made for a folder switch is never clobbered): a site that isn't
   * deployed yet when the channel is first seen installed may still get
   * deployed later in the same open, and that later check must still get to
   * fire the one real network attempt, not find the slot spent on a check
   * that did nothing.
   */
  /** Keeps the Subscribers tab's lamp current while its panel is closed, for the folder that has the email plugin. */
  private syncNewsletterLamp(folderPath: string | null): void {
    if (this.newsletterLamp?.folder === folderPath) return;
    this.newsletterLamp?.stop();
    this.newsletterLamp = null;
    if (!folderPath || !this.settingsModal) return;
    const tabs = this.settingsModal.getTabs();
    const lamp = watchNewsletterLamp(() => commands.newsletterStatus(folderPath),
      (lit) => tabs.updateDot('email', lit ? 'attention' : 'none'));
    this.newsletterLamp = { folder: folderPath, stop: () => { lamp.stop(); tabs.updateDot('email', 'none'); } };
  }

  private async refreshSubscribersOnceForOpen(folderPath: string): Promise<void> {
    if (this.emailBackgroundSyncedFor === folderPath) return;
    this.emailBackgroundSyncedFor = folderPath;
    const status = await commands.getDeploymentStatus(folderPath).catch(() => null);
    if (status?.status !== "ok" || !status.data.has_deployment) {
      if (this.emailBackgroundSyncedFor === folderPath) this.emailBackgroundSyncedFor = null;
      return;
    }
    await pullSubscribers(folderPath);
  }

  /**
   * Start (or re-start) the live deployment tab-dot subscription.
   *
   * Tears down any previous subscription so a folder switch doesn't leak
   * a listener pointed at the old project's snapshots. The dot color is
   * derived from the live `deployment-setup-state` event when a setup
   * session is active, falling back to the persisted deploy/domain config
   * when no session exists (dismissed or never started).
   */
  private async startDeploymentTabDot(): Promise<void> {
    if (!this.settingsModal) return;
    const config = getBuildConfig();
    const projectPath = config?.folder_path ?? '';

    // Replace any previous subscription. Calling stop() on a not-yet-started
    // controller is a no-op, so this is safe at first init too.
    this.deploymentTabDot?.stop();
    const tabs = this.settingsModal.getTabs();
    this.deploymentTabDot = new DeploymentTabDot(projectPath, (color) => {
      tabs.updateDot('deployment', color);
    });
    await this.deploymentTabDot.start();
  }

  /**
   * Run all project-open side effects via the coordinator and register
   * UI sections based on hook outcomes.
   *
   * Replaces the previous ad-hoc pattern where each hook had its own
   * invoke() call in app.ts. The coordinator sequences:
   *   1. migrate_legacy_config
   *   2. pull_site_data (moss-hosted analytics/comments)
   *   3. reconcile_identity
   *
   * Boot and folder-switch (reinitializeSettingsForFolder, below) both call
   * applyHooksReport, passing `trigger` so it can tell a background
   * discovery from a user action (same rule as the Matters plugin's
   * isUserPresent(trigger)): the reconcile network_error toast
   * only shows for `"user_action"` (the Deployment row is its home
   * otherwise); the folder-trust dialog has no other home and always
   * shows, gated only by overlay-toast-gate.ts (queued while the post-open
   * waiting screen is up, flushed once it drops).
   */
  private async runBootHooks(): Promise<void> {
    if (!this.settingsModal) return;
    const myGen = currentHooksGeneration();
    try {
      const report = await runHooksOnce();
      if (currentHooksGeneration() !== myGen) {
        // A folder switch happened while we were waiting; the new path
        // will handle registration. Drop this stale report.
        return;
      }
      applyHooksReport(report, {
        trigger: "background",
        modal: this.settingsModal,
        store: reconcileStore,
        toast: UIUtils,
      });
    } catch (err) {
      warn(`[project-open] hook coordinator threw: ${err instanceof Error ? err.message : String(err)}`);
    }
  }

  /** The folder the settings' folder sections were registered for. */
  private settingsFolder: string | null = null;

  /** The settings pages `loadPluginSections` registered, one per plugin. */
  private pluginSectionIds = new Set<string>();
  private deploymentSection: DeploymentSection | null = null;
  /** The hosts Deployment draws beneath its Host row, kept for a section made again for a new folder. */
  private hostPlugins: PluginConfigInfo[] = [];

  /** The settings sections that belong to one folder: Deployment, Site and Search & AI. */
  private registerFolderSections(folderPath: string): void {
    if (!this.settingsModal) return;
    this.settingsFolder = folderPath;
    // "Add a host…" jumps to the deploy-filtered catalog — via
    // activateSection, since the modal is already open at that point.
    this.deploymentSection = new DeploymentSection(folderPath, {
      onAddHost: () => {
        this.pluginCatalog?.show('hosts', { adoptHosts: true });
        void this.settingsModal?.activateSection('channels');
      },
    });
    this.deploymentSection.setHostPlugins(this.hostPlugins);
    this.settingsModal.registerSection(this.deploymentSection, 'deployment');
    this.settingsModal.registerSection(
      new ServicesSection({
        projectPath: folderPath,
        // Lets the asset-path setting name the page in front of the user.
        // This is the PREVIEWED page's source (the editor's open document is
        // webview-private) — the same page in practice, since opening a file
        // navigates the preview. A getter: the section outlives any page.
        openPagePath: () => this.link.node?.sourcePath ?? null,
        pickFolder: uiHost.pickFolder,
      }),
    );
    this.settingsModal.registerSection(new SearchAiSection(folderPath));
    // Send-mode is gone — reset any lingering test/scope mode to "all".
    void normalizeEmailSendMode(folderPath);
  }

  /**
   * Tear down folder-dependent settings sections and re-register them
   * with the new folder path. Called on folder switch, and on the first
   * `config-ready` of a window that was shown before its folder was ready.
   */
  private async reinitializeSettingsForFolder(folderPath: string): Promise<void> {
    if (!this.settingsModal) return;

    // Close modal if open (unmounts active section cleanly)
    this.settingsModal.close();

    // Unregister folder-dependent sections
    for (const id of ['deployment', 'services', 'ai', 'email', 'forms']) {
      this.settingsModal.unregisterSection(id);
    }

    // Reset session-scoped identity reconcile store BEFORE the coordinator
    // runs. moss's single-instance CLI routes `preview <other-folder>` to
    // the already-running process, so a project switch is NOT a restart —
    // without this reset the new folder would see the previous folder's
    // reconcile outcome until the coordinator finishes.
    reconcileStore.reset();
    resetHooksCache();

    // Re-register built-in folder-dependent sections with new path.
    // Reset the module-level owned-domains cache so the new folder
    // doesn't see stale data from the previous folder.
    _resetAssignableDomainsCache();
    this.registerFolderSections(folderPath);
    // Subscribers tab (id 'email') is re-registered below, by
    // refreshPluginSections(), only if the new folder has the email channel
    // installed — it was unregistered above along with 'deployment'/'services'.

    // Run project-open hooks coordinator ONCE for this folder.
    // Seeds reconcileStore, surfaces toasts on network_error/revoked, and
    // (un)registers AnalyticsSection based on pull_site_data outcome.
    const myGen = currentHooksGeneration();
    runHooksOnce()
      .then((report) => {
        if (currentHooksGeneration() !== myGen) return; // stale; another switch happened
        applyHooksReport(report, {
          trigger: "user_action",
          modal: this.settingsModal!,
          store: reconcileStore,
          toast: UIUtils,
        });
      })
      .catch((err: unknown) => {
        warn(`[project-open] coordinator error: ${err instanceof Error ? err.message : String(err)}`);
      });

    // Re-subscribe the deployment-tab dot for the new folder.
    this.startDeploymentTabDot().catch(logDeploymentTabDotFailure);

    // Reload plugin sections for new folder
    await this.loadPluginSections().catch((err) => {
      warn(`[Settings] Failed to reload plugin sections on folder switch: ${err instanceof Error ? err.message : String(err)}`);
    });
  }

  /**
   * Initialize the edit button (pencil icon in titlebar) and the action panel manager.
   * Wires click handler and syncs active state with action panel events.
   */
  private initializeEditButton(): void {
    this.editButtonEl = document.getElementById('moss-edit-button');
    this.actionPanelManager = new ActionPanelManager();
    this.editorPanelView = new EditorPanelView({
      onMountError: () => {
        // Revert UI state if the editor webview failed to open.
        this.editButtonEl?.classList.remove('active');
        this.editButtonEl?.setAttribute('aria-pressed', 'false');
        this.actionPanelManager?.clearCurrentView();
        this.syncPencilVisibility();
        // Deliberately do NOT clear `onboardingAutoOpenedFolder` or
        // `onboardingMounting` here. A watch-mode empty rebuild re-fires
        // `onEmptyFolder` on EVERY completion; clearing either guard on a
        // mount failure re-arms the next rebuild, which is exactly the
        // 18x-reopen + duplicate-action-panel storm we are fixing. Both
        // guards are released only on a genuine folder change.
      },
    });

    // The email composer is a second PanelView in the same action
    // panel; deploy-handler opens it via openEmailComposerPanel() post-deploy.
    registerEmailComposerPanel(new EmailComposerPanelView(), this.actionPanelManager);

    this.link.connect();

    // Main-window focus/blur — logged here because
    // the action-panel
    // webview has its own blur/visibilitychange listeners for save-flush,
    // but this main window had none, so a "did the user ever look at this"
    // question in a sent log had no evidence at all.
    window.addEventListener('focus', () => {
      void info('[window] focus');
    });
    window.addEventListener('blur', () => {
      void info('[window] blur');
    });

    // Report this window's visibility so the backend can slow its
    // background loops while nobody is looking (see cadence-listener.ts).
    bindCadenceListener((cadence) => commands.setWatchCadence(cadence));

    // Editor layout toggle: request full-width or split from editor webview button.
    uiHost.bus.on('editor:request-full-width', () => {
      if (this.actionPanelManager?.getCurrentView() === this.editorPanelView) {
        this.enterFullWidthEditor();
      }
    });

    // In a window too narrow for two panes, the editor and the preview take
    // turns: "split" goes back to the preview, and a split squeezed below two
    // panes becomes the full-width editor.
    uiHost.bus.on('editor:request-split', () => {
      if (this.actionPanelManager?.getCurrentView() === this.editorPanelView) this.requestSplit();
    });
    window.addEventListener('resize', () => {
      if (window.innerWidth < TWO_PANE_MIN_WIDTH && !this.isFullWidthEditor
          && this.actionPanelManager?.getCurrentView() === this.editorPanelView) {
        void this.enterFullWidthEditor();
      }
    });

    // Editor ⋯ catalog "Settings…" row. The editor webview is an isolated
    // Window, so it cannot reach the shell's SettingsModal directly — it
    // emits, the shell opens (same relay shape as editor:reveal-field-in-
    // preview). openSettings handles the full-width case.
    uiHost.bus.on('editor:open-settings', () => {
      this.openSettings();
    });

    // Wire divider edge-snap callbacks
    setOnSnapClose(() => {
      if (this.actionPanelManager?.getCurrentView() instanceof EmailComposerPanelView) shutEmailComposer();
      else void this.closeEditor('divider left-snap');
    });

    setOnSnapFull(() => {
      // Right snap: expand editor to full width (hide preview)
      if (this.actionPanelManager?.getCurrentView() === this.editorPanelView) {
        this.enterFullWidthEditor();
        debug('[App] Editor full-width via divider right-snap');
      } else if (isBrowserChromeActive()) {
        setPageFullWidth(true);
      }
    });

    // Collapsed-pane edge, left:
    // clicking the
    // strip at the preview's left edge reopens the editor through the SAME path
    // the pencil uses — the backend restores the last split width. The edge is
    // an accelerator; the pencil below is the entry point it accelerates.
    setOnEdgeRestore(() => {
      this.openEditorPanel();
      debug('[App] Editor opened via the left edge');
    });

    if (!this.editButtonEl) {
      return;
    }

    this.editButtonEl.addEventListener('click', () => {
      this.toggleEditor();
    });
  }

  /**
   * Toggle the editor via the ActionPanelManager.
   * If the editor is the current view, close the panel.
   * Otherwise, switch to the editor view (always split, never full-width on open).
   */
  private async toggleEditor(): Promise<void> {
    if (!this.actionPanelManager || !this.editorPanelView) {
      return;
    }

    const isEditorActive = this.actionPanelManager.getCurrentView() === this.editorPanelView;

    if (isEditorActive) {
      await this.closeEditor('pencil');
    } else {
      this.openEditorPanel();
    }
  }

  /**
   * The preview's right-click menu. The published site URL is re-read per
   * click (the local state a build reads), so the menu is current after a
   * deploy with no cache to invalidate.
   */
  private async openPreviewContextMenu(ctx: PreviewCtxPayload): Promise<void> {
    let siteUrl: string | null = null;
    try {
      const res = await commands.getPublishedSiteUrl();
      if (res.status === 'ok') siteUrl = res.data;
    } catch {
      // No project / unreadable state — fall back to site-relative paths.
    }
    openPreviewCtxMenu(ctx, this.link, {
      siteUrl,
      // Every entry copies something the user cannot see land, so the write is acknowledged.
      copy: (text) => {
        navigator.clipboard
          ?.writeText(text)
          .then(() => toastManager.showAck(t('publish.copied')))
          .catch((err) => console.error('[preview-ctx] clipboard write failed:', err));
      },
      openExternal: (url) => void openExternal(url),
    });
  }

  /**
   * Open the editor on `path` (null: the previewed page) and put the caret at
   * `at`. The position is delivered when the editor says that file is loaded
   * (`editor:file-ready`), never on a timer: a cold editor webview registers
   * its listeners late. An already-open editor switches files in place so its
   * undo histories survive; only a closed one is opened. `from: 'point'` is a
   * pick, which must not move the preview to the file it opens.
   */
  private openEditorAt(path: string | null, at: EditorPosition | null, from?: 'point'): void {
    if (!this.actionPanelManager || !this.editorPanelView) return;
    const isOpen = this.actionPanelManager.getCurrentView() === this.editorPanelView;
    this.editorHandshake.expect(isOpen && path === null ? null : path, isOpen && path === null ? null : at);
    if (isOpen && path === null) {
      if (at) deliverEditorPosition(at);
      return;
    }
    this.isFullWidthEditor = false;
    this.settingsModal?.close();
    if (path === null) {
      void this.openEditorPanel();
      return;
    }
    if (isOpen) {
      uiHost.bus.emit('editor:load-file', from ? { filePath: path, from } : { filePath: path });
      return;
    }
    openFileInEditor(
      this.actionPanelManager, this.editorPanelView,
      path, this.currentFolderPath());
    this.syncPencilVisibility();
  }

  /** Open synchronously from the shared page result; the handshake delivers later resolution. */
  private async openEditorPanel(): Promise<void> {
    if (!this.actionPanelManager || !this.editorPanelView) {
      return;
    }

    // If re-opening, always start in split mode (not full-width)
    this.isFullWidthEditor = false;

    // Close settings modal if open — it overlays the preview and creates
    // a confusing gap between editor and preview content
    this.settingsModal?.close();

    this.editorPanelView.setNode(this.link.openNode());
    const switched = await this.actionPanelManager.switchTo(this.editorPanelView);
    this.syncPencilVisibility();
    if (switched) debug('[App] Editor toggled on');
  }

  /**
   * Auto-open the editor in folder-mode for the empty-folder onboarding
   * surface. Driven by PreviewManager's `onEmptyFolder` callback (fired on
   * an empty build completion).
   *
   * Idempotent and non-destructive:
   *  - If the action panel is already showing ANY view (editor in file
   *    mode, plugin view, or a folder-mode editor we opened earlier), this
   *    no-ops. We never tear down a populated/active editor, and rapid
   *    empty rebuilds don't re-trigger the open.
   *  - We mount the editor with a `null` source path. `open_editor(null)`
   *    → editor-main.ts init() takes the no-source branch and, when the
   *    folder is empty, calls `showFolderMode(true)` → the four onboarding
   *    cards. The editor's own init() guards against the load-source race
   *    (editor-main.ts:985-998), so we don't reintroduce the CM6 flicker.
   */
  private async openEditorForOnboarding(): Promise<void> {
    if (!this.actionPanelManager || !this.editorPanelView) {
      return;
    }
    // Resolve the latch key for the folder this empty build belongs to.
    // See currentFolderPath() — avoids a startup null===null race that
    // would suppress the very first auto-open.
    const currentFolder = this.currentFolderPath();

    // At-most-once per folder: if we've already auto-opened for the
    // current folder, don't reopen. This honors a deliberate close —
    // the user closing the editor on a still-empty folder won't be
    // fought by the next empty rebuild. The latch is reset on folder
    // change (config-ready / build-config-changed), so a DIFFERENT
    // empty folder still gets its initial auto-open.
    if (this.onboardingAutoOpenedFolder === currentFolder) {
      return;
    }
    // A mount we kicked off is still outstanding. `mount()` is async and not
    // awaited; if it FAILS, onMountError clears the current view, so the
    // getCurrentView() guard below would let the next watch-mode empty rebuild
    // reopen — racing the Rust action-panel webview creation and duplicating
    // the webview. The in-flight flag holds
    // across that failure and is only released on a genuine folder change, so
    // a transient mount failure can't be hammered into a reopen storm.
    if (this.onboardingMounting) {
      return;
    }
    // Already showing something? Leave it alone — don't tear down a
    // populated editor or a plugin view, and don't preempt a plugin
    // view. Defer guard, not a latch: we do NOT arm the latch here, so
    // once the panel frees up a later empty rebuild can still perform
    // the (still-pending) initial auto-open for this folder.
    //
    // `isDividerOpen()` also covers the ephemeral browser-panel (Matters
    // login / external pages), which does NOT register a PanelView, so
    // `getCurrentView()` is null while it owns the slot. Without this, an
    // empty-folder Matters install opens the login browser-panel and THEN
    // the empty build completes → this onboarding editor would mount at y:0
    // on top of the login, occluding the shell login chrome bar + failure
    // overlay (both rendered in the preview webview). Defer until the login
    // resolves; the matters `ReturnToEditor` event (and the next empty
    // rebuild) reopens the onboarding editor once the panel frees up.
    if (this.actionPanelManager.getCurrentView() !== null || isDividerOpen()) {
      return;
    }
    // Arm the in-flight guard before anything async. Held until a genuine
    // folder change (build-config-changed / config-ready) clears it; see the
    // field doc for why it is NOT cleared on mount success or failure.
    this.onboardingMounting = true;
    // The divider counts as open only once a panel has grown, and a shell that
    // started after the browser panel opened (an import door's new folder,
    // whose empty build lands while Ghost's sign-in is still loading) never saw
    // it open. Opening the editor then would close the sign-in and cancel the
    // import, so ask Rust, which holds the slot. A defer, not a latch.
    if ((await commands.browserPanelOpen()) || this.actionPanelManager.getCurrentView() !== null) {
      this.onboardingMounting = false;
      return;
    }

    // Arm the latch for this folder: the initial auto-open is happening
    // now, so subsequent empty rebuilds won't reopen after a user close.
    this.onboardingAutoOpenedFolder = currentFolder;

    // Folder mode: no specific file → null source, root home. editor-main.ts
    // mounts folder mode (empty-state cards) when the folder has no content.
    this.isFullWidthEditor = false;
    this.editorPanelView.setNode({ sourcePath: null, isRoot: true, takeover: null });
    const switched = await this.actionPanelManager.switchTo(this.editorPanelView);
    this.syncPencilVisibility();
    if (switched) {
      debug('[App] Editor auto-opened in folder mode (empty folder onboarding)');
    }
  }

  /**
   * Applies `applyCaptionOwnerClass` from `isFullWidthEditor` rather than a
   * literal at each call site — every site was either just setting the flag or
   * mirroring it, so a hand-picked boolean was one more thing to keep in
   * sync by hand. Preview owns the row exactly when the editor is NOT
   * full-width.
   */
  private syncCaptionOwner(): void {
    applyCaptionOwnerClass(!this.isFullWidthEditor);
  }

  /** Leave full width: the split, or the preview alone in a window too narrow for two panes. */
  private requestSplit(): void {
    if (window.innerWidth < TWO_PANE_MIN_WIDTH) void this.closeEditor('split request in a narrow window');
    else void this.exitFullWidthEditor();
  }

  /** Close the editor back to the preview, as clicking the pencil does. */
  private async closeEditor(via: string): Promise<void> {
    if (this.actionPanelManager?.getCurrentView() !== this.editorPanelView) return;
    if (await this.actionPanelManager.close()) {
      this.syncPencilVisibility();
      this.isFullWidthEditor = false;
      debug(`[App] Editor closed via ${via}`);
    }
  }

  /**
   * Enter full-width editor mode: hide preview, expand editor to fill window.
   * Triggered by divider right-snap or Cmd+Shift+E.
   */
  private async enterFullWidthEditor(): Promise<void> {
    this.isFullWidthEditor = true;
    const dividerEl = document.getElementById('moss-webview-divider');

    // Expand action panel to full width, hide preview
    document.documentElement.style.setProperty('--action-panel-width', '100%');
    if (dividerEl) dividerEl.style.display = 'none';
    // Keep the act-zone body class in lockstep with divider visibility:
    // full-width mode has no visible seam, so view-zone overlays cover the full
    // window. Don't call hideDivider() here — it would reset --action-panel-width
    // back to 0px, undoing the 100% set just above.
    document.body.classList.remove('moss-action-panel-open');
    setPreviewChromeHidden(true);

    // Editor webview covers entire window from y=0 — its nav-surface
    // (38px, 76px left padding) IS the titlebar. The layout-btn is the
    // exit mechanism. DO NOT use a titlebar-strip layout — that pushes
    // the breadcrumb to a second row below an empty strip.
    //
    // No need to pre-save the split position to DividerState — the exit
    // path reads it from localStorage (the single source of truth).
    try {
      await invoke('set_panel_full_width', { full: true });
    } catch (err) {
      // Revert: restore split layout DOM state
      this.isFullWidthEditor = false;
      if (dividerEl) dividerEl.style.display = '';
      // Back to split: divider visible again ⇒ restore the act-zone class.
      document.body.classList.add('moss-action-panel-open');
      setPreviewChromeHidden(false);
      document.documentElement.style.setProperty('--action-panel-width', '0px');
      console.error('Failed to enter full-width:', err);
      return;
    }

    // Notify editor AFTER Rust confirms the layout change
    uiHost.bus.emit('editor:full-width-changed', { fullWidth: true });
    this.syncCaptionOwner(); // preview is hidden now — editor owns the caption row
  }

  /**
   * Exit full-width editor mode: restore split view with divider.
   * Triggered by Cmd+Shift+E when in full-width mode.
   */
  private async exitFullWidthEditor(): Promise<void> {
    this.isFullWidthEditor = false;
    // The preview stays invisible until Rust repositions it.
    setPreviewChromeHidden(false);
    showDivider();

    // Pass the split position from localStorage (single source of truth).
    // DividerState may hold a stale value from the merge animation sweep.
    const restorePosition = savedSplit();
    try {
      await invoke('set_panel_full_width', { full: false, restorePosition });
    } catch (err) {
      // Revert: restore full-width DOM state so user can retry
      this.isFullWidthEditor = true;
      setPreviewChromeHidden(true);
      hideDivider();
      document.documentElement.style.setProperty('--action-panel-width', '100%');
      console.error('Failed to exit full-width:', err);
      return;
    }

    this.syncPencilVisibility();

    // Notify editor AFTER Rust confirms the layout change
    uiHost.bus.emit('editor:full-width-changed', { fullWidth: false });
    this.syncCaptionOwner(); // back to split — preview owns the caption row again
  }

  /**
   * The corner pencil hides while any panel occupant is open. It never reads
   * the page's source, so it stays put across navigations and is the mouse way
   * into the editor on a generated page. The open editor is read from the
   * panel slot at every call.
   */
  private syncPencilVisibility(): void {
    if (!this.editButtonEl) return;
    this.editButtonEl.classList.remove('active');
    this.editButtonEl.setAttribute('aria-pressed', 'false');
    const hidden = this.editorIsOpen() || this.otherOccupantHidesEdit;
    this.editButtonEl.style.display = hidden ? 'none' : '';
    this.syncPoint();
  }

  /** Pointing is on while the editor is open and Preview features are on. */
  private syncPoint(): void {
    setPointAvailable(pointAvailable(this.editorIsOpen(), this.previewFeaturesOn));
  }

  private editorIsOpen(): boolean {
    return this.editorPanelView !== null && this.actionPanelManager?.getCurrentView() === this.editorPanelView;
  }

  private async folderReady(folderPath: string): Promise<void> {
    // Reset the onboarding latch only between two known folders: the first
    // folder can be announced after the first empty build already armed it,
    // and clearing it would let the next empty rebuild reopen the editor the
    // user just closed.
    const prev = this.activeFolderPath;
    this.activeFolderPath = folderPath;
    if (prev !== null && prev !== folderPath) {
      this.onboardingAutoOpenedFolder = null;
      this.onboardingMounting = false;
    }

    // Constructs the deploy handler if boot raced the folder.
    this.initializeDeployHandler(folderPath);
    if (this.settingsFolder !== folderPath) {
      await this.reinitializeSettingsForFolder(folderPath);
    }

    // The folder first: the email button's tooltip asks about it.
    this.publicationManager?.setFolderPath(folderPath);
    await this.publicationManager?.reloadPlugins();

    void refreshEnvChip();
  }

  /**
   * Initialize publication system
   */
  private async initializePublicationSystem(): Promise<void> {
    try {
      this.publicationManager = new PublicationManager("moss-syndication-buttons");
      // A window opened with its folder can hear config-ready before this
      // exists; the channel buttons read and write through this folder.
      const bootFolder = getBuildConfig()?.folder_path;
      if (bootFolder) this.publicationManager.setFolderPath(bootFolder);

      // Right-click on a channel button deep-links to its settings section
      this.publicationManager.setSettingsClickHandler((platform) => {
        // Map 'website' to 'deployment' section (domain is now in deployment)
        const section = platform === 'website' ? 'deployment' : platform;
        this.openSettings(section);
      });

      this.publicationManager.setPublishNow({
        publish: () => this.deployHandler?.publish(),
        sendOnly: (...channels) => this.deployHandler?.sendOnly(...channels),
      });

      await this.publicationManager.initialize();
    } catch (err) {
      error(`❌ [App] Publication system initialization failed: ${err instanceof Error ? err.message : String(err)}`);
      throw err;
    }
  }

  /**
   * Initialize plugin-related wiring (add-plugin button + install/uninstall events)
   */
  private initializePluginInstaller(): void {
    try {
      // The channel rail's "+" opens the plugin catalog on its channels; the
      // settings rail's own entry opens it on every plugin.
      const addPluginBtn = document.getElementById('moss-add-plugin-button');
      if (addPluginBtn) {
        addPluginBtn.addEventListener('click', () => {
          this.pluginCatalog?.show('channels');
          this.openSettings('channels');
        });
      }

      // Wire the pill's persistent gear — the SITE modal, as ⌘, does here. The
      // app-menu Settings item opens the LAUNCHER: entry scope = surface scope.
      const settingsBtn = document.getElementById('moss-settings-button');
      if (settingsBtn) {
        settingsBtn.addEventListener('click', () => {
          this.openSettings();
        });
      }

      // Plugin file-copy install/uninstall — reloads the plugin list; the install command itself requests the rebuild.
      eventBus.on<PluginInstalledEvent>(Events.PLUGIN_INSTALLED, async () => {
        await this.publicationManager?.reloadPlugins();
        await this.loadPluginSections();
      });

      eventBus.on<PluginUninstalledEvent>(Events.PLUGIN_UNINSTALLED, async () => {
        await this.publicationManager?.reloadPlugins();
        // loadPluginSections() is idempotent: it also drops the stale section.
        await this.loadPluginSections();
      });

      // Built-in channel install/uninstall — backend already ran enhance hooks and refreshed
      // the preview. Reload pill buttons (get_syndicator_plugins returns both
      // built-in and plugin channels) and refresh settings modal sections.
      eventBus.on<ChannelInstallChangedEvent>(
        Events.CHANNEL_INSTALL_CHANGED,
        async () => {
          await this.publicationManager?.reloadPlugins();
          await this.loadPluginSections();
        },
      );
    } catch (err) {
      error(`❌ [App] Plugin installer initialization failed: ${err instanceof Error ? err.message : String(err)}`);
      // Non-fatal - app can still work without plugin installer
    }
  }

  /**
   * Initialize keyboard shortcuts for the application
   * - Cmd/Ctrl+R or F5: Refresh preview
   *
   * Handles keyboard events from two sources:
   * 1. Document keydown - when parent window has focus
   * 2. postMessage from iframe - when preview iframe has focus
   *    (via iframe-bridge.js which is injected into preview content)
   */
  private initializeKeyboardShortcuts(): void {
    // Handle keyboard events when parent window has focus
    document.addEventListener('keydown', (e) => {
      // Cmd/Ctrl+R or F5 - Refresh preview. The other webviews forward these
      // over refresh-preview (platform/reload-keys.ts); the shell owns the preview.
      if (isReloadKey(e)) {
        e.preventDefault(); // Prevent browser refresh
        this.previewManager?.refresh();
      }

      if (matchesKeySpec(APP_KEYS.fullWidth, e)) {
        e.preventDefault();
        const isEditorActive = this.actionPanelManager?.getCurrentView() === this.editorPanelView;
        if (isEditorActive) {
          if (this.isFullWidthEditor) this.requestSplit();
          else void this.enterFullWidthEditor();
        } else if (isBrowserChromeActive()) {
          setPageFullWidth(!isPageFullWidth());
        }
      }
      // Cmd+N / Cmd+Shift+N — Untitled-first create (new page / new folder).
      // keydown never crosses webviews, so the editor webview binds the same
      // shortcuts itself (create-flow.ts); this shell binding covers focus on
      // the titlebar/preview and forwards over the event bus.
      const newFolder = matchesKeySpec(APP_KEYS.newFolder, e);
      if (newFolder || matchesKeySpec(APP_KEYS.newPage, e)) {
        const isEditorActive = this.actionPanelManager?.getCurrentView() === this.editorPanelView;
        if (isEditorActive) {
          e.preventDefault();
          void emit(newFolder ? 'editor:request-new-folder' : 'editor:request-new-page');
        }
      }

      if (matchesKeySpec(APP_KEYS.editor, e)) {
        e.preventDefault();
        this.toggleEditor();
      }

      // Through openSettings, never settingsModal.open(): this webview is
      // hidden in full-width, so the modal would paint where nobody can see it.
      if (matchesKeySpec(APP_KEYS.settings, e)) {
        e.preventDefault();
        this.openSettings();
      }

      if (matchesKeySpec(APP_KEYS.find, e)) {
        const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement | null;
        const mountPoint = document.getElementById('moss-preview-find');
        if (iframe && mountPoint) {
          e.preventDefault();
          if (this.previewFindController.isOpen()) {
            this.previewFindController.focusInput();
          } else {
            this.previewFindController.open(new IframeRPC(iframe), mountPoint);
          }
        }
      }

      // Cmd+= / Cmd++ / Cmd+- / Cmd+0 — Preview zoom (shell window focus path).
      // These keys fire here when the shell webview has focus (e.g. user clicked
      // the titlebar or the overlay). When the preview iframe has focus the bridge
      // captures the same shortcuts and forwards them via postMessage
      // (moss-zoom-request) — handled in the window message listener below.
      // The editor webview handles the same shortcuts INDEPENDENTLY for editor
      // font scaling — there is no conflict because the editor webview is a
      // separate WKWebView that only fires keydown to its own document.
      if ((e.metaKey || e.ctrlKey) && (e.key === '=' || e.key === '+')) {
        e.preventDefault();
        this.previewManager?.adjustZoom(1);
      }
      if ((e.metaKey || e.ctrlKey) && e.key === '-') {
        e.preventDefault();
        this.previewManager?.adjustZoom(-1);
      }
      if ((e.metaKey || e.ctrlKey) && e.key === '0') {
        e.preventDefault();
        this.previewManager?.adjustZoom(0);
      }
    });

    // Handle keyboard events forwarded from iframe
    // (iframe-bridge.js captures Cmd+R/Ctrl+R and posts this message)
    window.addEventListener('message', (event) => {
      if (event.data?.type === 'moss-refresh-request') {
        this.previewManager?.refresh();
      }
      // Preview zoom forwarded from the iframe bridge (iframe focus path).
      // The bridge captures Cmd+=/−/0 when the preview has focus and posts
      // moss-zoom-request with a delta (+1/-1/0).
      if (event.data?.type === 'moss-zoom-request') {
        const delta = typeof event.data.delta === 'number' ? event.data.delta : 0;
        this.previewManager?.adjustZoom(delta);
      }
    });

    // Open Settings to a specific section — emitted from the composer webview
    // (action panel) via `emit("open-settings-section", { section: "email" })`
    // so the "Subscribers ↗" button can deep-link into Settings without a
    // direct IPC path from the action-panel webview to the shell's settingsModal.
    // Through openSettings for the same reason the editor's relay is: the
    // composer lives in the action panel, which may be full-width — and then
    // the shell is hidden, so opening the modal directly paints it nowhere.
    listen<{ section?: string }>('open-settings-section', (e) => {
      this.openSettings((e.payload as { section?: string })?.section);
    });

    // Refresh requests from outside this webview: View ▸ Reload Preview, plugin install, settings field saves.
    listen('refresh-preview', () => {
      this.previewManager?.refresh();
    });
  }

  /**
   * Get preview manager instance
   */
  getPreviewManager(): PreviewManager | null {
    return this.previewManager;
  }

  /**
   * Get action panel manager instance
   */
  getActionPanelManager(): ActionPanelManager | null {
    return this.actionPanelManager;
  }

  /**
   * Expose the onboarding latch state for testing. Returns a snapshot of the
   * two guards that gate `openEditorForOnboarding`.
   *
   * `autoOpenedFolder` is the folder path the latch is armed for (null = unarmed).
   * `mounting` is the in-flight guard that prevents concurrent mount storms.
   */
  getOnboardingLatch(): { autoOpenedFolder: string | null; mounting: boolean } {
    return {
      autoOpenedFolder: this.onboardingAutoOpenedFolder,
      mounting: this.onboardingMounting,
    };
  }

  /**
   * Check if app is initialized
   */
  isReady(): boolean {
    return this.isInitialized;
  }

  /**
   * Cleanup resources
   */
  destroy(): void {

    // Tear down the live deployment tab-dot subscription before the modal
    // goes away — the listener outlives the modal otherwise.
    this.deploymentTabDot?.stop();
    this.deploymentTabDot = null;
    this.stopAnalyticsOnFirstPublish?.();
    this.stopAnalyticsOnFirstPublish = null;
    this.syncNewsletterLamp(null);

    // Cleanup settings modal
    this.settingsModal?.destroy();
    this.settingsModal = null;

    // Cleanup action panel manager
    this.actionPanelManager?.close();
    this.actionPanelManager = null;
    this.editorPanelView = null;

    this.isInitialized = false;
  }
}

/**
 * UI Utilities - Helper functions for common UI operations
 *
 * Toast methods delegate to shared/ui/toast/toast-manager.ts.
 * The static methods here preserve backward compatibility for consumers
 * that call UIUtils.showToast(), UIUtils.updateToast(), etc.
 */
export class UIUtils {
  /** @internal Clear all tracked toasts (used for testing) */
  static _clearTrackedToasts(): void {
    toastManager._clearTrackedToasts();
  }

  /** Show toast notification at top of window (delegates to toast-manager) */
  static showToast = toastManager.showToast;

  /** Show a success-styled confirmation ("Copied", "Site published") — delegates to toast-manager */
  static showAck = toastManager.showAck;

  /** Show a toast, or update an existing one if ID matches (delegates to toast-manager) */
  static showOrUpdateToast = toastManager.showOrUpdateToast;

  /** Update an existing toast by ID (delegates to toast-manager) */
  static updateToast = toastManager.updateToast;

  /** Remove a toast by its ID (delegates to toast-manager) */
  static removeToastById = toastManager.removeToastById;

  /**
   * Create a loading spinner element
   */
  static createSpinner(size: number = 20): HTMLElement {
    const spinner = document.createElement("div");
    spinner.className = "moss-spinner";

    Object.assign(spinner.style, {
      width: `${size}px`,
      height: `${size}px`,
      borderRadius: "50%",
      animation: "moss-spin 1s linear infinite",
      display: "inline-block"
    });

    // moss-spin is defined in styles/shared/progress.css (bundled via
    // style.css) — no injected keyframes copy any more.
    return spinner;
  }

  /**
   * Safe DOM element selection with error handling
   */
  static getElement<T extends Element>(selector: string, required: boolean = true): T | null {
    const element = document.querySelector<T>(selector);

    if (required && !element) {
      error(`❌ [App] Required element not found: ${selector}`);
      throw new Error(`Element not found: ${selector}`);
    }

    return element;
  }

  /**
   * Safe DOM element by ID with error handling
   */
  static getElementById<T extends HTMLElement>(id: string, required: boolean = true): T | null {
    const element = document.getElementById(id) as T;

    if (required && !element) {
      error(`❌ [App] Required element not found with ID: ${id}`);
      throw new Error(`Element not found with ID: ${id}`);
    }

    return element;
  }

  /**
   * Debounce function for event handling
   */
  static debounce<T extends (...args: any[]) => any>(
    func: T,
    wait: number
  ): (...args: Parameters<T>) => void {
    let timeout: ReturnType<typeof setTimeout>;
    return (...args: Parameters<T>) => {
      clearTimeout(timeout);
      timeout = setTimeout(() => func.apply(null, args), wait);
    };
  }

  /**
   * Throttle function for event handling
   */
  static throttle<T extends (...args: any[]) => any>(
    func: T,
    limit: number
  ): (...args: Parameters<T>) => void {
    let inThrottle: boolean;
    return (...args: Parameters<T>) => {
      if (!inThrottle) {
        func.apply(null, args);
        inThrottle = true;
        setTimeout(() => (inThrottle = false), limit);
      }
    };
  }
}

/**
 * Export singleton app instance for easy access
 */
export const mossApp = new MossApp();
