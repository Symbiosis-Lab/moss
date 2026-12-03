/**
 * DeploymentSection — Host row with deployed-state captions + Domain
 * pill-combo with state machine.
 *
 * Email identity (local-first — no standing verification row):
 *   The verified email renders as Host caption line 2
 *   ("{email}"; a signed-out folder adds its sign-in link); verification itself happens INLINE only where
 *   an action needs it — the domain purchase flow mounts ui/email-verify's
 *   widget in the purchase slot (first publish has its own inline step in
 *   FirstPublishModal). Once verified (.moss/identity/public.json), nobody
 *   is asked again.
 *   revoked → (sign-in click) → modal that sends the sign-in link
 *   reconcile_failed → caption retry link (cooldown-aware)
 *
 * Domain state machine:
 *   on mount: load getDomainStatus + getDeploymentStatus
 *   if domain set: load getDomainStatusForHost
 *   pill-combo click: ComboSearchController.open() → show dropdown
 *   domain item click: inline confirm row → assignDomain → refresh
 *                      on error: inline error row in dropdown
 *
 * Post-selection flow (domain-flow-state):
 *   startCheckout → selectForPurchase → email-gate or checkout
 *   handlePurchaseSuccess → paymentSucceeded → propagating
 *   onCancel → cancelCheckout → empty or active
 *   onError → paymentFailed → error
 */

import { commands } from '../../bindings';
import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { isHttpUrl } from '@symbiosis-lab/moss-ui/ui/shared/url-scheme';
import { createAddressRows, createLinkField } from '../../workflows/deploy/deploy-addresses';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { errorMessage } from '@symbiosis-lab/moss-ui/ui/shared/ui/guarded-async';
import { createHostField, mapDeployTargets, type HostRow } from './deployment/host-row';
import { IN_VIEW } from './plugin-catalog/views';
import { onMossEvent } from '@symbiosis-lab/moss-ui/ui/utils/moss-events';
import { createOnionPressRows, type OnionPressRows } from './deployment/onionpress-rows';
import { createServerRows, serverRowsCommands, type ServerRows } from './deployment/server-rows';
import { subscribeOnionStackProgress } from '../../workflows/deploy/onion-stack-progress';
import { OnionPressPublishModal } from '../../workflows/deploy/onionpress-publish-modal';
import type { OnionPressCommands } from '../../workflows/deploy/onionpress-commands';
import { unwrapDeploySiteResultForOnionPress } from '../../workflows/deploy/deploy-site-result';
import { eventBus, Events, type FirstPublishCompleteEvent, type DeployProgressEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import type { SettingsSection } from './base-section';
import { BackgroundPoller, classifyPollFailure } from './background-poller';
import type { DomainStatus, DeploymentStatus, DomainDeploymentConfig, AssignableDomain, SubscriptionStatus, ReconcileOutcome, PluginConfigInfo } from '../../bindings';

/**
 * Defense-in-depth mirror of the Rust `SubscriptionStatus::is_active`
 * fallback. Prefers the server-reported `active`; falls back to comparing
 * `expiresAt` with local time when the server omits the field. `null`
 * expiresAt means lifetime/unlimited.
 */
function isSubscriptionActive(sub: SubscriptionStatus): boolean {
  if (sub.active !== null && sub.active !== undefined) return sub.active;
  if (sub.expiresAt === null || sub.expiresAt === undefined) return true;
  return sub.expiresAt > Math.floor(Date.now() / 1000);
}
import { reconcileStore } from '../../identity/reconcile-store';
import { ReverifyConfirmModal, siteAddress } from './deployment/reverify-modal';
import type { DomainPaymentWidget as DomainPaymentWidgetType } from '../../workflows/domain/domain-payment-widget';
import { domainRowText, isWaitingForDns, publishedStatus, hostIdentityLineHtml, renderCaptionHtml, type EmailState } from './deployment/caption';
import { publishState } from '../../shared/publish-progress';
import type { CaptionResult } from './deployment/caption';
import { SetupPanel } from './deployment/setup-panel';
import { DomainPanelController, DomainProbeSession, cdnReader, providerReader, seedFromConfig, setupLinkReader } from './deployment/domain-panel';
import { domainMenuEntries, confirmEntries, type DomainConfirm, type DomainMenuModel } from './deployment/domain-menu';
import { openCtxMenu, type CtxMenuHandle } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';
import { readingFromProbe, recordsFromTarget } from '../../workflows/domain/state-machine';
import { ComboSearchController } from './deployment/combo-search-controller';
import { createEmailVerifyInline, type EmailVerifyInline } from '../../shared/ui/email-verify';
import { armOutsideDismiss } from '@symbiosis-lab/moss-ui/ui/shared/ui/dismiss-outside';
import {
  initialState as flowInitialState,
  selectForPurchase,
  emailVerified,
  paymentSucceeded,
  cancelCheckout,
  paymentFailed,
  isInCheckout,
} from './domain-flow-state';
import type { DomainFlowState } from './domain-flow-state';
import { mountFieldsAfter, type PluginFields } from './plugin';

// Re-export pure helpers so external tests + app.ts paths continue to resolve
// against this barrel even though the implementation moved.
export type { CaptionResult };

// ── Types ─────────────────────────────────────────────────────────────────────

// ── Domain polling constants ──────────────────────────────────────────────────

/** Base poll interval while waiting for DNS/cert propagation. */
const DOMAIN_STATUS_POLL_INTERVAL_MS = 30_000;
/** Exponential backoff cap after sustained seta failures. */
const MAX_STATUS_POLL_BACKOFF_MS = 5 * 60_000;
/** Retry delay for an initial-load domain status failure. */
const MOUNT_RETRY_DELAY_MS = 10_000;
/** Give up after this many mount retries (2 minutes total). */
const MOUNT_RETRY_MAX_ATTEMPTS = 12;

/** Id of the open picker menu, which the search box names in `aria-controls`. */
const DOMAIN_MENU_ID = 'moss-domain-menu';

// ── AssignableDomains cache ───────────────────────────────────────────────────

const ASSIGNABLE_DOMAINS_CACHE_TTL_MS = 60_000;
let assignableDomainsCache: { data: AssignableDomain[]; fetchedAt: number } | null = null;

/** @internal Reset cache for testing */
export function _resetAssignableDomainsCache(): void {
  assignableDomainsCache = null;
}

async function fetchAssignableDomains(): Promise<AssignableDomain[]> {
  const now = Date.now();
  if (assignableDomainsCache && now - assignableDomainsCache.fetchedAt < ASSIGNABLE_DOMAINS_CACHE_TTL_MS) {
    return assignableDomainsCache.data;
  }
  const result = await commands.getAssignableDomains();
  if (result.status === 'ok') {
    assignableDomainsCache = { data: result.data, fetchedAt: now };
    return result.data;
  }
  return [];
}

// ── OnionPress command wiring (claim-only entry point) ────────────────────────

/**
 * A second, deliberately DUPLICATED copy of `deploy-handler.ts`'s
 * `buildOnionPressCommands()`, for the claim-only re-entry point below —
 * except `deploy()`'s DeploySiteResult unwrap, which both share via
 * `deploy-site-result.ts` (see that file's own doc comment).
 *
 * This file cannot import `buildOnionPressCommands` itself: `deploy-handler.ts`
 * imports `UIUtils` from `app.ts`, and `app.ts` already reaches this file
 * (Settings wiring), so importing the whole builder here would close a NEW
 * cycle (`app.ts → deployment.ts → deploy-handler.ts → app.ts`) that
 * `interim-no-circular` (`.dependency-cruiser.cjs`) rejects outright — the
 * existing `app.ts ⇄ deploy-handler.ts` cycle is accepted debt, but growing it
 * to cover a new file is not. This module already imports `bindings`
 * directly (baselined), so building the rest of the adapter here — rather
 * than sharing it — is the fix that adds no new violation.
 */
function buildOnionPressCommandsForClaim(folderPath = ''): OnionPressCommands {
  return {
    onionpressStatusProbe: () => commands.onionpressStackStatus(),
    onionpressEnsureReady: () => commands.ensureOnionpressReady(),
    subscribeStackProgress: subscribeOnionStackProgress,
    onionpressOpenUrl: (url) => commands.openOnionUrl(url),
    onionpressNameSuggest: () => commands.onionpressNameSuggest(),
    onionpressDefaultName: () =>
      commands.getHostingEnvironment(folderPath).then((env) => ({
        status: 'ok' as const,
        data: { name: env.default_site_id },
      })),
    onionpressNameCheck: (name) => commands.onionpressNameCheck(name),
    onionpressNameRegister: (name) =>
      commands.onionpressNameRegister(name).then(async (r) => {
        if (r.status !== 'ok') return r;
        // Same site_url and onion_name persistence as the publish-time
        // register adapter: the name IS claimed regardless of whether either
        // write lands, so a failure here logs rather than surfacing as a
        // claim failure.
        if (r.data.ok && r.data.url) {
          const sitePersisted = await commands.setDeploymentSiteUrl(r.data.url).catch(
            (e): { status: 'error'; error: string } => ({
              status: 'error',
              error: e instanceof Error ? e.message : String(e),
            }),
          );
          if (sitePersisted.status === 'error') {
            console.error('[onionpress] failed to persist the onion site_url:', sitePersisted.error);
          }
          const claimedName = r.data.name ?? name;
          const namePersisted = await commands.setDeploymentOnionName(claimedName).catch(
            (e): { status: 'error'; error: string } => ({
              status: 'error',
              error: e instanceof Error ? e.message : String(e),
            }),
          );
          if (namePersisted.status === 'error') {
            console.error('[onionpress] failed to persist the onion_name:', namePersisted.error);
          }
        }
        return r;
      }),
    // Never invoked in 'claim' mode (the modal skips `deploy()` on success —
    // see `OnionPressPublishModalOptions.mode`), but the interface requires
    // it: shares deploy-handler.ts's unwrap via deploy-site-result.ts (a
    // type-only-import leaf module, so pulling it in here doesn't reopen the
    // circular-import gap the comment above names).
    async deploy() {
      return unwrapDeploySiteResultForOnionPress(await commands.deploySite());
    },
  };
}

// ── DeploymentSection ─────────────────────────────────────────────────────────

export class DeploymentSection implements SettingsSection {
  readonly id = 'deployment';

  private container: HTMLElement | null = null;
  // Host caption slot (from createHostField) — lines re-render in place when
  // reconcile state flips between verified and revoked without remounting.
  private hostCaptionSlot: HTMLElement | null = null;
  /** Auto-unlock repaint for the reconcile-retry cooldown; tracked so
   * repaints during a cooldown replace it instead of stacking, and so
   * unmount()/refresh() don't leave a timer firing into a dead section. */
  private captionCooldownTimer: number | null = null;
  private domainBodySlot: HTMLElement | null = null;
  private grid: HTMLElement | null = null;
  /** Host plugins by id: the chosen one's settings are drawn beneath the Host row. */
  private hostPlugins = new Map<string, PluginConfigInfo>();
  private hostBody: PluginFields | null = null;
  private emailState: EmailState = { kind: 'unverified', prefilledEmail: null };
  // Inline verification widget mounted in the purchase-flow slot (domain
  // purchase gate / owned-domains discovery). Survives renderDomain()
  // re-renders via reattach; destroyed by closePurchaseFlow().
  private emailVerify: EmailVerifyInline | null = null;
  // The purchase the inline verification is gating — carried across the
  // verify wait so re-entry keeps the real currency (it travels as a loose
  // arg, not in flow state).
  private pendingPurchase: { host: string; price: number; currency: string } | null = null;
  private statusPollTimer: ReturnType<typeof setInterval> | null = null;
  private statusPollHost: string | null = null;
  private statusTickSeq = 0;
  // Mount-time retry when initial fetch fails. Separate from the 30s
  // propagation poll so we don't wait 30s to recover from a cold 502.
  private mountRetryTimer: ReturnType<typeof setTimeout> | null = null;
  private mountRetryAttempt = 0;
  // Exponential backoff after seta polling errors.
  private statusPollBackoffTimer: ReturnType<typeof setTimeout> | null = null;
  private statusPollBackoffAttempt = 0;
  // Pause polling when the tab is hidden. We remember whether polling
  // was active so we can resume the same cadence on visibilitychange.
  private visibilityHandler: (() => void) | null = null;
  // Unsubscribe from reconcileStore updates (set after mount).
  private unsubscribeReconcile?: () => void;
  // Background poller — shows offline hint on network failure; retries on reconnect.
  private bgPoller: BackgroundPoller | null = null;
  // Re-entrancy guard for runInitialPoll(): a window 'online' / visibility retry
  // must not start a second poll while one is already in flight.
  private _pollInFlight = false;

  // Deployment-setup status panel (renders below the Domain caption when an
  // active setup exists; hides itself otherwise).
  private setupPanel: SetupPanel | null = null;

  /** The Domain row's body — pill row, ledger, records, caption, quiet link. */
  private domainPanel: DomainPanelController | null = null;
  /** The local DNS/HTTPS probe watching the configured domain, if there is one. */
  private probeSession: DomainProbeSession | null = null;

  // Domain state
  private folderPath: string;
  private domainConfig: DomainDeploymentConfig | null = null;
  private deploymentStatus: DeploymentStatus | null = null;
  private domainStatus: DomainStatus | null = null;
  private subscription: SubscriptionStatus | null = null;
  private dropdownOpen: boolean = false;
  private domainMenu: CtxMenuHandle | null = null;
  /** The confirmation menu after a pick, while it is on screen. */
  private confirmMenu: CtxMenuHandle | null = null;
  /** An assign/connect is awaiting the backend; a second one must not start. */
  private domainActionInFlight = false;
  private paymentWidget: DomainPaymentWidgetType | null = null;

  /** ComboSearchController instance — created lazily on first dropdown open. */
  private comboSearch: ComboSearchController | null = null;

  /** True once a speculative preconnect has been fired; avoids firing again on re-focus. */
  private _preconnected: boolean = false;

  /** Domain purchase/post-selection flow state (domain-flow-state.ts). */
  private flowState: DomainFlowState = { phase: 'empty' };

  /**
   * Subdomain suffix for moss-hosted sites. Loaded at mount from
   * `getHostingEnvironment`; production's until resolved.
   */
  private siteSuffix: string = '.mosspub.page';

  private hostRow: HostRow | null = null;

  /**
   * Which deploy target this project publishes with, resolved at mount from
   * `get_deploy_targets` (the same source the Host row and the Publish button
   * read). It decides WHICH rows this tab shows: seta's subscription / email /
   * custom-domain rows describe a service a self-hosted onion site does not
   * use, so `onionpress` swaps in the OnionPress rows instead.
   */
  private deployTargetId: string = 'moss';
  /** The same fetch, kept whole so the Host row's first paint names the real
   * target instead of the literal 'moss' its blank state falls back to. */
  private hostTargets: ReturnType<typeof mapDeployTargets> | null = null;
  private onionRows: OnionPressRows | null = null;
  private serverRows: ServerRows | null = null;

  private readonly onAddHost: (() => void) | null;
  /** Whether the catalog lists a host; null until it answers, or when it cannot. */
  private catalogHasHost: boolean | null = null;
  private catalogReadSeq = 0;
  /** Torn down in unmount(). Re-fetches the Host row's current target after a
   * first publish (moss OR onionpress) so the trigger stays honest. */
  private unsubscribeFirstPublish: (() => void) | null = null;
  private unsubscribePublishProgress: (() => void) | null = null;
  private unsubscribePreviewFeatures: (() => void) | null = null;

  constructor(folderPath?: string, opts?: { onAddHost?: () => void }) {
    // Accept optional folderPath; fall back to empty string.
    // In app.ts the section is constructed before the build config is ready,
    // so we read it here from __MOSS_BUILD_CONFIG__ if available.
    this.folderPath = folderPath ?? (window as any).__MOSS_BUILD_CONFIG__?.folder_path ?? '';
    this.onAddHost = opts?.onAddHost ?? null;
  }

  // ── SettingsSection lifecycle ─────────────────────────────────────────────

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;

    // Load identity (local disk read, no network) to determine initial email state.
    //
    // Reconciliation (signed /auth/whoami) is NOT called here — it runs earlier
    // via the project-open-hooks coordinator (`runProjectOpenHooks` in app.ts)
    // and seeds `reconcileStore`. We read from that store. Three real cases:
    //
    //   (a) identity.email present → show "verified" (locally persisted email;
    //       server-confirmed at some prior point).
    //   (b) identity.email missing AND store has NetworkError → show retry button.
    //   (c) identity.email missing AND any other store state → show magic-link flow.
    // Resolved alongside identity because it decides which rows the FIRST
    // paint draws — discovering the target after painting would flash seta's
    // rows at an onion site.
    // The domain/deployment/environment reads join the batch because they are
    // local disk reads too — parking them in the network poll made the first
    // paint claim "no domain / never deployed" for a whole round-trip.
    const [identityResult, targetsResult, deployResult, domainResult, envInfo] = await Promise.all([
      commands.getIdentity().catch(() => null),
      commands.getDeployTargets().catch(() => null),
      this.folderPath ? commands.getDeploymentStatus(this.folderPath).catch(() => null) : null,
      commands.getDomainStatus().catch(() => null),
      this.folderPath ? commands.getHostingEnvironment(this.folderPath).catch(() => null) : null,
    ]);
    const identity = identityResult?.status === 'ok' ? identityResult.data : null;
    // Off the first paint: the catalog is a full plugin scan. The Preview
    // features switch changes which hosts it lists.
    this.readCatalogHosts();
    this.unsubscribePreviewFeatures?.();
    const previewFeatures = onMossEvent('PreviewFeatures', () => this.readCatalogHosts());
    this.unsubscribePreviewFeatures = () => void previewFeatures.then((unlisten) => unlisten());
    this.hostTargets = mapDeployTargets(targetsResult);
    this.deployTargetId = this.hostTargets.currentId;
    if (deployResult?.status === 'ok') this.deploymentStatus = deployResult.data;
    if (domainResult?.status === 'ok') this.domainConfig = domainResult.data;
    if (envInfo?.site_suffix) this.siteSuffix = envInfo.site_suffix;

    // Compute initial email state from local identity + reconcileStore (sync, no network).
    let initialEmailState: EmailState = { kind: 'unverified', prefilledEmail: null };
    if (identity) {
      const outcome = reconcileStore.get();
      if (identity.email) {
        // We have a persisted email; treat as verified.
        initialEmailState = { kind: 'verified', email: identity.email };
      } else if (outcome?.state.kind === 'network_error') {
        // Reconcile failed this session, show retry button.
        initialEmailState = {
          kind: 'reconcile_failed',
          reason: outcome.state.reason,
          email: null,
        };
      } else {
        // No email yet, offer magic-link flow.
        initialEmailState = { kind: 'unverified', prefilledEmail: null };
      }
    }

    this.emailState = initialEmailState;

    // Subscribe to reconcile store so retry success / manual link-email flows
    // update the tab without remounting. The subscription is torn down in unmount().
    this.unsubscribeReconcile = reconcileStore.subscribe((outcome) => {
      this.onReconcileStoreChanged(outcome);
    });

    // Keep the Host row's current target honest after a first publish. The
    // deploy handler already fires FIRST_PUBLISH_COMPLETE for moss AND (via
    // OnionPressPublishModal) onionpress; re-fetch so the trigger reflects the
    // now-published target without a full remount. Guarded so refresh()→mount()
    // never double-subscribes.
    this.unsubscribeFirstPublish?.();
    this.unsubscribeFirstPublish = eventBus.on<FirstPublishCompleteEvent>(
      Events.FIRST_PUBLISH_COMPLETE,
      () => {
        void this.hostRow?.refresh();
        // The Domain row's address and time read deploymentStatus.
        void this.refreshDeploymentStatus();
      },
    );

    // The Domain row's "Publishing…", then the new time once the record is written.
    this.unsubscribePublishProgress?.();
    this.unsubscribePublishProgress = eventBus.on<DeployProgressEvent>(Events.DEPLOY_PROGRESS, (e) => {
      this.renderDomain();
      if (!e.isDeploying) void this.refreshDeploymentStatus();
    });

    // Initialize flow state based on the mounted domain config.
    this.flowState = flowInitialState(
      this.domainConfig
        ? {
            domain: this.domainConfig.domain ?? null,
            dnsConfigured: !!(this.domainConfig as any).dns_configured,
            dnsConfiguredAt: (this.domainConfig as any).dns_configured_at ?? null,
            dnsTarget: (this.domainConfig as any).dns_target ?? null,
          }
        : null,
    );

    // FIRST PAINT — immediate, complete except for the two facts that live
    // behind the network (subscription, per-host DNS status), which the
    // background poll fills in.
    this.renderSection(container);
    this.attachHostPlugin();

    // The poll describes moss hosting; a plugin target (onionpress, ipfs, …)
    // has nothing for seta to say, and returning here also means it never
    // shows the offline hint for a service it does not use.
    if (this.deployTargetId !== 'moss') return;

    // Bind visibility listener once per mount so polling pauses on
    // hidden tabs. Removed on unmount/refresh.
    this.bindVisibilityListener();

    // Set up background poller (shows offline hint on poll failure; retries on reconnect)
    this.bgPoller = new BackgroundPoller({
      hintContainer: () => this.grid,
      onRetry: () => this.runInitialPoll(),
    });
    this.bgPoller.start();

    // Kick off the background network poll (non-blocking).
    this.runInitialPoll();
  }

  /**
   * Background network poll — fetches deployment/domain/subscription status
   * after the first synchronous paint. Runs async but mount() does not await it.
   * Shows an offline hint on total failure; re-renders the section on success.
   */
  private runInitialPoll(): void {
    // Re-entrancy guard: a window 'online' / visibility retry can fire while a
    // poll is already running. Skip it rather than racing two re-renders.
    if (this._pollInFlight) return;
    this._pollInFlight = true;

    const doRun = async () => {
      // Only the two facts that genuinely live behind the network — domain
      // config, deployment status and environment are local disk reads and
      // resolved in mount() before the first paint.
      const [subResult, statusResult] = await Promise.all([
        commands.checkSubscriptionStatus().catch(() => null),
        this.domainConfig?.domain
          ? commands.getDomainStatusForHost(this.domainConfig.domain).catch(() => null)
          : null,
      ]);

      // Guard: unmounted during poll
      if (!this.container) return;

      // anyData is the single failure guard: it flips true ONLY when a call
      // returned usable data. A `{status:'error'}` return is non-null but
      // yields no data, so it does NOT set anyData — the offline hint still
      // shows on a total error. If the per-host fetch alone fails despite a
      // configured host, the retry kicks in below via scheduleMountRetry.
      // `changed` gates the repaint separately: an answer matching what is on
      // screen must not rebuild the DOM under the user (or an open dropdown).
      let anyData = false;
      let changed = false;
      if (subResult?.status === 'ok') {
        anyData = true;
        if (JSON.stringify(subResult.data) !== JSON.stringify(this.subscription)) {
          this.subscription = subResult.data;
          changed = true;
        }
      }
      if (statusResult?.status === 'ok') {
        anyData = true;
        if (JSON.stringify(statusResult.data) !== JSON.stringify(this.domainStatus)) {
          this.domainStatus = statusResult.data;
          changed = true;
        }
      }

      if (!anyData) {
        // No usable data from any call (all null or all errored): surface the
        // offline hint and leave the first paint intact.
        this.bgPoller?.showOfflineHint(classifyPollFailure([subResult, statusResult]));
        return;
      }
      this.bgPoller?.clearOfflineHint();

      // An 'online'/visibility retry can run while a DNS status poll or mount
      // retry from a previous run is still active. Stop them before the
      // re-render so we never spawn a second statusPollTimer below.
      this.stopStatusPolling();
      this.cancelMountRetry();

      if (changed && this.container) {
        this.renderDomain();
        this.renderSubscription();
      }

      // Start DNS propagation poll if applicable.
      const host = this.domainConfig?.domain ?? null;
      if (host) {
        if (this.domainStatus && this.shouldPollDomainStatus(this.domainStatus)) {
          this.startStatusPolling(host);
        } else if (!this.domainStatus) {
          // A host is configured but the initial fetch returned null.
          // Kick off a short retry cadence; once we learn the real status we
          // decide whether to start the 30s poll.
          this.scheduleMountRetry(host);
        }
      }
    };

    void doRun().finally(() => {
      this._pollInFlight = false;
    });
  }

  private bindVisibilityListener(): void {
    if (this.visibilityHandler) return;
    const handler = () => this.handleVisibilityChange();
    this.visibilityHandler = handler;
    document.addEventListener('visibilitychange', handler);
  }

  private unbindVisibilityListener(): void {
    if (!this.visibilityHandler) return;
    document.removeEventListener('visibilitychange', this.visibilityHandler);
    this.visibilityHandler = null;
  }

  /** The installed hosts whose settings this page draws. */
  setHostPlugins(configs: PluginConfigInfo[]): void {
    this.hostPlugins = new Map(configs.map((c) => [c.plugin_id, c]));
    if (this.container) this.attachHostPlugin();
  }

  /** The chosen host's own settings, beneath the rows that describe it. */
  private attachHostPlugin(): void {
    this.hostBody?.remove();
    const config = this.deployTargetId ? this.hostPlugins.get(this.deployTargetId) : undefined;
    this.hostBody = config && this.grid?.isConnected ? mountFieldsAfter(this.grid, config) : null;
  }

  reveal(pluginId: string): void {
    if (this.hostBody?.slot.dataset.pluginId === pluginId) this.hostBody.slot.scrollIntoView({ block: 'nearest' });
  }

  unmount(): void {
    this.hostBody?.remove();
    this.hostBody = null;
    this.hostRow?.destroy();
    this.hostRow = null;
    this.onionRows?.destroy();
    this.onionRows = null;
    this.serverRows?.destroy();
    this.serverRows = null;
    this.unsubscribeReconcile?.();
    this.unsubscribeReconcile = undefined;
    this.unsubscribeFirstPublish?.();
    this.unsubscribeFirstPublish = null;
    this.unsubscribePublishProgress?.();
    this.unsubscribePublishProgress = null;
    this.unsubscribePreviewFeatures?.();
    this.unsubscribePreviewFeatures = null;
    this.bgPoller?.destroy();
    this.bgPoller = null;
    this._pollInFlight = false;
    this.stopStatusPolling();
    this.cancelMountRetry();
    this.unbindVisibilityListener();
    this.closeDropdown();
    this.confirmMenu?.close();
    this.closePurchaseFlow();
    this.pendingPurchase = null;
    this.clearCaptionCooldownTimer();
    this.setupPanel?.unmount();
    this.setupPanel = null;
    this.domainPanel?.destroy();
    this.domainPanel = null;
    this.probeSession?.stop();
    this.probeSession = null;
    if (this.container) {
      this.container.innerHTML = '';
      this.container = null;
    }
    this.hostCaptionSlot = null;
    this.domainBodySlot = null;
  }

  async refresh(): Promise<void> {
    if (!this.container) return;
    this.stopStatusPolling();
    this.cancelMountRetry();
    this.unbindVisibilityListener();
    this.bgPoller?.destroy();
    this.bgPoller = null;
    this.closeDropdown();
    this.confirmMenu?.close();
    this.onionRows?.destroy();
    this.onionRows = null;
    this.serverRows?.destroy();
    this.serverRows = null;
    this.clearCaptionCooldownTimer();
    this.setupPanel?.unmount();
    this.setupPanel = null;
    this.domainPanel?.destroy();
    this.domainPanel = null;
    this.container.innerHTML = '';
    this.hostCaptionSlot = null;
    this.domainBodySlot = null;
    // The fetched caches and the probe session stay: mount() re-reads the
    // caches and syncProbeSession() replaces the session iff the host
    // changed, so the retained state paints first instead of blanking to
    // placeholders — same stale-while-revalidate rule as the domain pill.
    await this.mount(this.container);
  }

  // ── Section skeleton ──────────────────────────────────────────────────────

  private renderSection(container: HTMLElement): void {
    const grid = document.createElement('div');
    grid.className = 'moss-info-grid';
    this.grid = grid;

    // Which host publishes this site decides which rows describe it. seta's
    // rows (email newsletter, custom domain, subscription) all name a service
    // a self-hosted OnionPress site does not use, so they are not drawn at all
    // — the OnionPress rows take their place below the Host row.
    const isOnion = this.deployTargetId === 'onionpress';
    this.onionRows?.destroy();
    this.onionRows = null;
    this.serverRows?.destroy();
    this.serverRows = null;

    // Host row: which deploy target publishes this site. Always a
    // dropdown (never static text), so it never changes shape.
    // No standing Email row — the verified email lives in this row's
    // caption lines; verification is inline-on-demand (see file header).
    this.hostRow?.destroy();
    const hostField = createHostField({
      getTargets: async () => mapDeployTargets(await commands.getDeployTargets()),
      initial: this.hostTargets ?? undefined,
      onSelect: async (id) => {
        // Persist the selection ([hooks] deploy in config.toml), then re-mount
        // so the tab reflects the server-resolved current target — trigger
        // label AND which rows are drawn; the Publish button routes off the
        // same [`current_deploy_target`]. Either failure shape (error Result
        // or rejection) toasts here, reverts the trigger in host-row via the
        // returned/normalized Result, and skips the remount — the tab must
        // not redraw rows for a target that never persisted.
        const res = await commands
          .setDeployTarget(id)
          .catch((e) => ({ status: 'error' as const, error: errorMessage(e) }));
        if (res.status === 'ok') void this.refresh();
        else {
          console.error('[deployment] set_deploy_target failed:', res.error);
          showToast({ what: t('appsettings.save_failed'), severity: 'Blocking' });
        }
        return res;
      },
      onAddHost: () => this.onAddHost?.(),
      canAddHost: () => this.catalogHasHost !== false,
    });
    this.hostRow = hostField.row;
    this.hostCaptionSlot = hostField.captionSlot;
    grid.appendChild(hostField.el);

    if (isOnion) {
      container.appendChild(grid);
      this.attachOnionRows(grid);
      return;
    }
    if (this.deployTargetId === 'server') {
      container.appendChild(grid);
      this.attachServerRows(grid);
      return;
    }

    // Domain field row
    const domainField = document.createElement('div');
    domainField.className = 'moss-field moss-field--inline';
    domainField.setAttribute('data-field', 'domain');

    const domainLabel = document.createElement('span');
    domainLabel.className = 'moss-label';
    domainLabel.textContent = t('deployment.label.domain');

    const domainBody = document.createElement('div');
    domainBody.className = 'moss-field-body';
    domainBody.setAttribute('data-slot', 'domain-body');

    domainField.appendChild(domainLabel);
    domainField.appendChild(domainBody);
    grid.appendChild(domainField);
    // A repaint of the whole section builds a NEW body element, so the
    // controller bound to the old one is dead — drop it (and its listeners)
    // here rather than leaving renderDomain() writing into a detached node.
    this.domainPanel?.destroy();
    this.domainPanel = null;
    this.setupPanel?.unmount();
    this.setupPanel = null;
    this.domainBodySlot = domainBody;

    const open = (href: string) => {
      void openExternal(href).catch(() => {});
    };

    // Repository row: plugin-authored metadata that becomes a link into the OS.
    const repoUrl = this.deploymentStatus?.metadata?.repo_url;
    if (repoUrl && isHttpUrl(repoUrl)) {
      grid.appendChild(
        createLinkField({
          label: t('deployment.label.repository'),
          url: repoUrl,
          field: 'repository',
          slot: 'repository-link',
          openUrl: open,
        }),
      );
    }

    // Every way to reach the site, from the active target's last publish.
    // Below Repository (which is about the deploy's plumbing) and above
    // Subscription (which is about moss hosting, not the site).
    for (const row of createAddressRows(this.deploymentStatus?.addresses ?? [], {
      openUrl: open,
    })) {
      grid.appendChild(row);
    }

    this.renderSubscription();

    container.appendChild(grid);

    // Render host captions and domain
    this.renderHostCaptions();
    this.renderDomain();
  }

  /** Only the latest read applies: an older one may land last with the old Preview state. */
  private readCatalogHosts(): void {
    const seq = ++this.catalogReadSeq;
    const apply = (v: boolean | null) => { if (seq === this.catalogReadSeq) this.catalogHasHost = v; };
    void commands.getAvailableChannels()
      .then((r) => apply(r.status === 'ok' ? r.data.some(IN_VIEW.hosts) : null))
      .catch(() => apply(null));
  }

  /**
   * Refetch deployment status and repaint the captions that read it, after
   * a publish ends, without a full remount.
   */
  private async refreshDeploymentStatus(): Promise<void> {
    if (!this.folderPath || !this.container) return;
    const res = await commands.getDeploymentStatus(this.folderPath).catch(() => null);
    if (!this.container) return;
    if (res?.status === 'ok') {
      this.deploymentStatus = res.data;
      this.renderHostCaptions();
      this.renderDomain();
    }
  }

  /**
   * Wire the OnionPress address row to the real status command and append it
   * to the info grid.
   *
   * ONE command, because moss owns exactly two things about OnionPress now:
   * installing the stack and the publish flow. Start / Stop / logs / settings
   * / credentials live in OnionPress's own menu bar app, and Remove lives in
   * the Plugins catalog's standard Uninstall — see the header of
   * `deployment/onionpress-rows.ts` for why moss stopped duplicating any of
   * them.
   *
   * The rows module takes its commands by injection so it imports neither
   * `bindings` nor `platform/*`; this section imports both, so the seam is here.
   */
  private attachOnionRows(grid: HTMLElement): void {
    this.onionRows?.destroy();
    this.onionRows = createOnionPressRows({
      status: () => commands.onionpressStackStatus(),
      onClaimName: () => this.openOnionClaimModal(),
    });
    this.onionRows.mount(grid);
  }

  /** The rows module takes its commands by injection, like the OnionPress rows. */
  private attachServerRows(grid: HTMLElement): void {
    this.serverRows = createServerRows(serverRowsCommands(commands));
    this.serverRows.mount(grid);
  }

  /**
   * Reopen the OnionPress wizard in 'claim' mode — the site is already
   * published, so this only registers a name and persists it; see
   * `OnionPressPublishModalOptions.mode` for why that skips a redeploy.
   */
  private openOnionClaimModal(): void {
    const modal = new OnionPressPublishModal(this.folderPath, {
      deps: buildOnionPressCommandsForClaim(this.folderPath),
      mode: 'claim',
      onClaimed: () => {
        void this.onionRows?.refresh();
      },
    });
    modal.open();
  }

  private renderSubscription(): void {
    if (!this.grid || !this.deploymentStatus?.has_deployment || !this.subscription) return;
    let field = this.grid.querySelector<HTMLElement>('[data-field="subscription"]');
    if (!field) {
      field = document.createElement('div');
      field.className = 'moss-field moss-field--inline';
      field.dataset.field = 'subscription';
      field.innerHTML = `<span class="moss-label">${t('deployment.label.subscription')}</span><div class="moss-field-body"></div>`;
      this.grid.appendChild(field);
    }
    const body = field.querySelector<HTMLElement>('.moss-field-body')!;
    const next = document.createElement('div');
    this.renderSubscriptionContent(next, this.subscription);
    if (body.innerHTML !== next.innerHTML) body.replaceChildren(...Array.from(next.childNodes));
  }

  private renderSubscriptionContent(slot: HTMLElement, sub: SubscriptionStatus): void {
    const subSpan = document.createElement('span');
    const active = isSubscriptionActive(sub);

    if (sub.plan === 'trial' && active) {
      const days = sub.daysRemaining ?? 0;
      subSpan.textContent = t(
        days === 1 ? 'deployment.trial.remaining_one' : 'deployment.trial.remaining_other',
        { days },
      );
      if (days <= 3) {
        subSpan.className = 'moss-deploy-trial-expiring';
      }
    } else if (sub.plan === 'trial' && !active) {
      subSpan.textContent = t('deployment.trial.expired');
      const subscribeLink = document.createElement('span');
      subscribeLink.textContent = ' ' + t('deployment.subscribe');
      subscribeLink.className = 'moss-link';
      subscribeLink.addEventListener('click', () => {
        void openExternal('https://mosspub.com/pricing').catch(() => {});
      });
      subSpan.appendChild(subscribeLink);
    } else if (active) {
      subSpan.textContent = t('deployment.subscribed');
      subSpan.className = 'moss-deploy-sub-active';
    } else {
      subSpan.textContent = t('deployment.no_subscription');
      subSpan.className = 'moss-deploy-sub-inactive';
    }

    slot.appendChild(subSpan);
  }

  // ── Domain rendering ──────────────────────────────────────────────────────

  private renderDomain(): void {
    if (!this.domainBodySlot) return;

    const currentHost = this.domainConfig?.domain ?? null;

    // Input value: custom domain if configured, otherwise empty (placeholder shows prompt).
    // The deployed subdomain (when no custom domain) lives in the caption below, not the pill.
    if (!this.domainPanel) {
      const panelSlot = document.createElement('div');
      panelSlot.dataset.slot = 'domain-panel';
      panelSlot.style.display = 'contents';
      this.domainBodySlot.appendChild(panelSlot);
      this.domainPanel = new DomainPanelController(panelSlot, {
        ariaLabel: t('deployment.label.domain'),
        placeholder: t('deployment.domain.search_placeholder'),
        holdArea: () => this.grid,
        onOpen: () => {
          void this.handleComboFocus();
        },
        onInput: (value) => this.handleComboInput(value),
        onEscape: () => this.closeDropdown(),
        openUrl: (href) => {
          void openExternal(href).catch(() => {});
        },
        copy: (text) => navigator.clipboard?.writeText(text),
        // The freshness stamp IS the recheck control — no second affordance.
        onRecheck: () => this.probeSession?.recheck(),
        onQuietLink: () => void this.finishAcceleration(),
      });
    }

    this.syncProbeSession(currentHost);

    const row = domainRowText(
      { host: currentHost }, this.deploymentStatus, this.domainStatus,
      publishedStatus(this.deploymentStatus, publishState()),
    );
    this.domainPanel.render({
      panel: this.probeSession?.panel({
        subdomain: this.deployedSubdomain(),
        deployMethod: this.domainConfig?.deploy_method ?? null,
        records: recordsFromTarget(this.domainConfig?.dns_target ?? null),
        linkedAt: this.domainConfig?.dns_configured_at ?? null,
      }) ?? null,
      pillValue: currentHost ?? '',
      caption: row.caption,
      status: row.status,
    });

    if (!this.setupPanel) {
      const setupHost = document.createElement('div');
      setupHost.className = 'moss-setup-panel-host';
      setupHost.dataset.slot = 'setup-panel';
      const purchaseSlot = document.createElement('div');
      purchaseSlot.className = 'moss-deployment-purchase-flow';
      purchaseSlot.dataset.slot = 'purchase-flow';
      purchaseSlot.hidden = !this.emailVerify;
      if (this.emailVerify) purchaseSlot.appendChild(this.emailVerify.el);
      this.domainBodySlot.append(setupHost, purchaseSlot);
      this.setupPanel = new SetupPanel(setupHost);
      void this.setupPanel.mount();
    }
  }

  /**
   * One probe session per domain, replaced rather than re-pointed: a different
   * host invalidates everything the old session observed, including whether
   * the user watched that one settle.
   */
  private syncProbeSession(host: string | null): void {
    if ((this.probeSession?.host ?? null) === host) return;
    this.probeSession?.stop();
    this.probeSession = null;
    if (!host) return;
    this.probeSession = new DomainProbeSession({
      host,
      // A settled domain opens at rest; the first probe revalidates.
      seed: seedFromConfig(this.domainConfig),
      probe: async (h) => {
        const r = await commands.probeDomain(h).catch(() => null);
        return r?.status === 'ok' ? readingFromProbe(r.data) : null;
      },
      cdn: cdnReader(commands.getDomainCdn),
      provider: providerReader(commands.discoverDnsProvider),
      setupLink: setupLinkReader(commands.getDomainSetupLink),
      onUpdate: () => this.renderDomain(),
    });
    this.probeSession.start();
  }

  /** The connect step again: it starts what is missing and leaves the rest. */
  private async finishAcceleration(): Promise<void> {
    const session = this.probeSession;
    await session?.finishSetup(async () => {
      const r = await commands.linkCustomDomain(session.host)
        .catch((e: unknown) => ({ status: 'error' as const, error: String(e) }));
      return r.status === 'ok' && !r.data.acceleration_failed;
    });
  }

  /** The always-available fallback address — the floor caption's subject. */
  private deployedSubdomain(): string | null {
    const siteId = this.domainConfig?.site_id ?? null;
    return siteId ? `${siteId}${this.siteSuffix}` : null;
  }

  // ── Dropdown ──────────────────────────────────────────────────────────────

  private async handleComboFocus(): Promise<void> {
    // Closing the confirm menu hands focus back to the input; that is not a
    // request for the list.
    if (this.dropdownOpen || this.confirmMenu) return;

    // Kick off a speculative preconnect so the first search's TLS handshake
    // is already warm by the time the user finishes typing. Emit a
    // <link rel="preconnect"> tag — this is a pure client hint: the browser
    // performs DNS + TLS but makes no HTTP request. Using fetch() HEAD
    // instead would trigger real server-side work (logs, rate limit, etc.)
    // for a warmup that never needed the round-trip.
    if (!this._preconnected) {
      this._preconnected = true;
      void commands.getMossSetaUrl().then(url => {
        try {
          const origin = new URL(url).origin;
          if (!document.head.querySelector(`link[rel="preconnect"][href="${origin}"]`)) {
            const link = document.createElement('link');
            link.rel = 'preconnect';
            link.href = origin;
            link.crossOrigin = 'anonymous';
            document.head.appendChild(link);
          }
        } catch {
          // Malformed URL — silently skip; search will still work, just cold.
        }
      }).catch(() => {});
    }

    // Lazily create the controller on first open
    if (!this.comboSearch) {
      this.comboSearch = new ComboSearchController({
        fetchOwned: () => fetchAssignableDomains(),
        // Decision: the dropdown uses NAME_SUGGEST (suggest_domains_fast/extended),
        // not the LOOKUP-only search_domains command. NAME_SUGGEST returns creative
        // available alternatives so the dropdown always has something for the user
        // to pick even when popular TLDs are all taken.
        searchRemote: async (query, phase) => {
          const cmd = phase === 'extended'
            ? commands.suggestDomainsExtended
            : commands.suggestDomainsFast;
          const result = await cmd(query);
          if (result.status !== 'ok') {
            return { error: (result as any).error || t('deployment.domain.search_failed') };
          }
          // Decision: keep ALL lookup items (available + taken exact TLDs —
          // the user implicitly asked about these by typing their base name),
          // but keep only AVAILABLE creative suggestions. Taken creative variants
          // (e.g. "globaltest123.org" when the user typed "test123") are noise the
          // user didn't ask for and clutter the TAKEN section.
          const lookup = result.data.lookup ?? [];
          const suggestions = result.data.suggestions ?? [];
          const toResult = (d: { domain: string; status: string; price?: number | null; currency?: string | null }, isLookup: boolean) => ({
            domain: d.domain,
            available: d.status === 'available',
            price: d.price ?? null,
            currency: d.currency ?? null,
            isLookup,
          });
          const merged = [
            ...lookup.map(d => toResult(d, true)),
            ...suggestions.filter(d => d.status === 'available').map(d => toResult(d, false)),
          ];
          const availableCount = merged.filter(r => r.available).length;
          const exactMatch = result.data.exact_match
            ? toResult(result.data.exact_match, true)
            : null;
          return {
            results: merged,
            hasMore: phase === 'popular', // extended is the last stage
            availableCount,
            exactMatch,
          };
        },
        debounceMs: 250, // was 500; server-side rate-limit + cache absorb the extra fire rate
        onChange: () => {
          if (this.dropdownOpen) this.domainMenu?.refresh();
        },
      });
    }

    await this.comboSearch.open();

    const input = this.domainBodySlot?.querySelector<HTMLInputElement>('[data-action="domain-combo"]');
    const currentValue = input?.value?.trim() ?? '';
    const hasOwned = (this.comboSearch.ownedCache?.length ?? 0) > 0;

    if (currentValue) {
      // Re-trigger search for the input's current value so clicking back into
      // a filled field shows its results instead of just the owned list.
      this.comboSearch.setQuery(currentValue);
    }

    if (!hasOwned && !currentValue) {
      // Nothing to show — defer until first keystroke. handleComboInput will
      // flip the flag.
      return;
    }

    this.dropdownOpen = true;
    if (!this.container) return;
    this.openDomainMenu();
  }

  private handleComboInput(value: string): void {
    if (!this.comboSearch) return;
    if (!this.dropdownOpen && value.trim().length > 0) {
      this.dropdownOpen = true;
      this.openDomainMenu();
    }
    // setQuery triggers onChange → the open menu refreshes
    this.comboSearch.setQuery(value.trim().replace(/^www\./i, ''));
  }

  /** What the picker shows, from the controller's current state. */
  private domainMenuModel(): DomainMenuModel {
    return {
      owned: this.comboSearch?.getFilteredOwned() ?? [],
      ownedTotal: this.comboSearch?.ownedCache?.length ?? 0,
      ctx: {
        currentHost: this.domainConfig?.domain ?? null,
        currentSiteId: this.domainConfig?.site_id ?? null,
      },
      search: this.comboSearch?.state ?? { kind: 'idle' },
      emailVerified: this.emailState.kind === 'verified',
      onUseOwned: (host) => {
        if (this.domainActionInFlight) return;
        const match = this.comboSearch?.ownedCache?.find((d) => d.host === host);
        if (match) this.showDropdownConfirm(match);
      },
      onPurchase: (r) => !this.domainActionInFlight && this.startPurchase(r.domain, r.price, r.currency),
      onConnect: (host) => { if (!this.domainActionInFlight) this.showConnectConfirm(host); },
      onRetry: () => this.comboSearch?.retry(),
      // "Verify to see owned domains" is NOT purchase-scoped (it shows
      // whenever the picker is open unverified), so mount the inline widget
      // with the owned-domains prompt and no pending purchase. On verified,
      // onInlineVerified drops the owned cache and closes the slot.
      onVerifyEmail: () => {
        const slot = this.container?.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
        if (!slot) return;
        this.pendingPurchase = null;
        this.mountInlineVerify(slot, t('deployment.domain.verify_to_see_owned'));
        slot.scrollIntoView({ behavior: 'smooth', block: 'center' });
        this.emailVerify?.focusInput();
      },
    };
  }

  /** Drop the picker under the search box. The input keeps focus while the
   *  user types; ArrowDown hands the keyboard to the rows. */
  private openDomainMenu(): void {
    if (this.domainMenu) return; // focus and typing both ask; one list serves both
    const input = this.domainBodySlot?.querySelector<HTMLElement>('[data-action="domain-combo"]');
    const wrap = this.domainBodySlot?.querySelector<HTMLElement>('[data-slot="domain-combo-wrap"]');
    if (!input || !wrap) return;
    input.setAttribute('aria-expanded', 'true');
    input.setAttribute('aria-controls', DOMAIN_MENU_ID);
    this.domainMenu = openCtxMenu({
      entries: () => domainMenuEntries(this.domainMenuModel()),
      className: 'ctx-menu--list ctx-menu--wrap',
      position: { kind: 'below', anchor: input },
      outsideAnchor: wrap,
      ariaLabel: t('deployment.label.domain'),
      logSurface: 'domain-picker',
      onClose: () => this.closeDropdown(),
    });
    this.domainMenu.el.id = DOMAIN_MENU_ID;
  }

  private startPurchase(host: string, price: number | null, currency: string | null): void {
    // Transition flow state FIRST so closeDropdown / closePurchaseFlow see
    // `checkout` (or `email-gate`) and skip their revert-to-committed step.
    this.flowState = selectForPurchase(
      this.flowState,
      host,
      price ?? 0,
      this.emailState.kind === 'verified',
    );

    // Pin the selected host in the pill input and mark it as a purchase in
    // progress. The dropdown-close revert guard (keyed on flowState) keeps
    // the host visible while the payment widget mounts.
    const input = this.domainBodySlot?.querySelector<HTMLInputElement>('[data-action="domain-combo"]');
    if (input) {
      input.value = host;
      input.classList.add('moss-pill-input--pending-purchase');
    }

    this.closeDropdown();
    this.startCheckout(host, price ?? 0, currency ?? 'USD');
  }

  private closeDropdown(): void {
    this.dropdownOpen = false;
    this.comboSearch?.close();

    const menu = this.domainMenu;
    this.domainMenu = null;
    menu?.close(); // reaches back here through onClose, with domainMenu already null

    // Revert any unsaved typing in the combo input back to the committed host.
    // Skip during an active purchase flow (checkout / email-gate) so the
    // just-selected host stays visible in the pill while the widget mounts.
    const input = this.domainBodySlot?.querySelector<HTMLInputElement>('[data-action="domain-combo"]');
    const inPurchaseFlow = isInCheckout(this.flowState);
    if (input && !inPurchaseFlow) {
      const committed = this.domainConfig?.domain ?? '';
      if (input.value !== committed) input.value = committed;
    }

    input?.setAttribute('aria-expanded', 'false');
    input?.removeAttribute('aria-controls');
  }

  // ── Purchase flow ─────────────────────────────────────────────────────────

  private startCheckout(host: string, price: number, currency: string): void {
    const slot = this.container?.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    if (!slot) return;

    // Clean up any prior mount
    this.closePurchaseFlow();

    // Transition flow state
    this.flowState = selectForPurchase(
      this.flowState,
      host,
      price,
      this.emailState.kind === 'verified',
    );

    // Require a verified email before launching Stripe checkout. Instead of
    // a dead-end hint, mount the inline verification widget right here; on
    // success onInlineVerified re-enters this method with the stashed triple.
    if (this.emailState.kind !== 'verified') {
      this.pendingPurchase = { host, price, currency };
      this.mountInlineVerify(slot, t('deployment.email.verify_to_purchase'));
      return;
    }
    const verifiedEmail = this.emailState.email;

    slot.hidden = false;
    slot.innerHTML = '';

    // Fetch last-registrant cache in parallel with the Stripe bundle import.
    // Best-effort: if the cache is missing/malformed, we fall back to empty
    // inputs (widget handles `undefined` prefill fine).
    const lastRegistrantPromise = commands.getLastRegistrant().catch(() => ({ status: 'error' as const, error: '' }));

    // Dynamically import so the large Stripe bundle only loads on demand.
    void Promise.all([
      import('../../workflows/domain/domain-payment-widget'),
      lastRegistrantPromise,
    ]).then(([{ DomainPaymentWidget }, lastRegistrantResult]) => {
      if (!this.container || slot.hidden) return; // unmounted while loading

      const lastRegistrant = lastRegistrantResult.status === 'ok' ? lastRegistrantResult.data : null;

      this.paymentWidget = new DomainPaymentWidget(slot, {
        domain: host,
        price,
        currency,
        verifiedEmail,
        folderPath: this.folderPath,
        prefillName: lastRegistrant?.full_name,
        prefillPhone: lastRegistrant?.phone,
        // country_hint flows through the widget's own /create-payment response
        // (CF-IPCountry via the seta server). No caller-side value to pass today.
        countryHint: null,
        onSuccess: (purchasedDomain: string) => {
          // Transition flow state: checkout → propagating
          this.flowState = paymentSucceeded(this.flowState);
          void this.handlePurchaseSuccess(purchasedDomain);
        },
        onCancel: () => {
          // Transition flow state: checkout/email-gate → empty or active
          this.flowState = cancelCheckout(this.flowState, this.domainConfig?.domain ?? null);
          this.closePurchaseFlow();
          // Revert pill: drop the pending-purchase class and restore the
          // committed host (or empty placeholder).
          this.revertPendingPurchasePill();
        },
        onError: (message: string, refunded?: boolean) => {
          // Transition flow state: checkout → error (UI deferred to later batch)
          this.flowState = paymentFailed(this.flowState, message, refunded);
          // Clear the pending-purchase pill so the input isn't stuck in the
          // purchasing state when the widget shows its own error UI.
          this.revertPendingPurchasePill();
        },
      });
    });
  }

  private async handlePurchaseSuccess(domain: string): Promise<void> {
    try {
      if (this.folderPath) {
        await commands.saveDomainSelection(this.folderPath, domain);
      }
    } catch {
      // Continue to refresh even if save fails; the backend should be authoritative.
    }
    this.closePurchaseFlow();
    this.domainConfig = null; // just changed — must not seed the old domain's pill
    await this.refresh();
  }

  private closePurchaseFlow(): void {
    this.emailVerify?.destroy();
    this.emailVerify = null;
    const slot = this.container?.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    if (slot) {
      slot.hidden = true;
      slot.innerHTML = '';
    }
    if (this.paymentWidget?.destroy) {
      try { this.paymentWidget.destroy(); } catch { /* ignore */ }
    }
    this.paymentWidget = null;
  }

  // ── Inline email verification (purchase gate / owned-domains discovery) ──

  /**
   * Mount the shared inline verification widget in the purchase-flow slot.
   * `prompt` says WHY the email is being asked for (purchase vs. seeing
   * owned domains). Commands are passed through here because this section
   * is a baselined bindings importer and the ui module is not.
   */
  private mountInlineVerify(slot: HTMLElement, prompt: string): void {
    this.emailVerify?.destroy();
    slot.hidden = false;
    slot.innerHTML = '';
    this.emailVerify = createEmailVerifyInline({
      commands: {
        requestEmailVerification: (email, sessionId) =>
          commands.requestEmailVerification(email, sessionId),
        checkEmailVerification: (sessionId) => commands.checkEmailVerification(sessionId),
        linkEmailToIdentity: (email) => commands.linkEmailToIdentity(email),
      },
      prompt,
      // A revoked identity still knows its last email — make re-entry
      // one click, not a retype.
      prefilledEmail:
        this.emailState.kind === 'unverified'
          ? this.emailState.prefilledEmail
          : this.emailState.kind === 'revoked'
            ? this.emailState.lastEmail
            : null,
      onVerified: (email) => this.onInlineVerified(email),
      onCancel: () => this.cancelInlineVerify(),
    });
    slot.appendChild(this.emailVerify.el);
  }

  private onInlineVerified(email: string): void {
    this.emailState = { kind: 'verified', email };
    // email-gate → checkout; without this, success/failure transitions
    // no-op and flow state wedges (domain-flow-state.ts).
    this.flowState = emailVerified(this.flowState);
    this.emailVerify?.destroy();
    this.emailVerify = null;
    // Owned domains never loaded for the unverified user — drop the cache
    // so the next dropdown open shows them.
    assignableDomainsCache = null;
    this.renderHostCaptions();

    const pending = this.pendingPurchase;
    this.pendingPurchase = null;
    if (pending) {
      this.startCheckout(pending.host, pending.price, pending.currency);
    } else {
      this.closePurchaseFlow();
    }
  }

  private cancelInlineVerify(): void {
    // Same teardown triple as the payment widget's onCancel — the gate must
    // not be a one-way door.
    this.flowState = cancelCheckout(this.flowState, this.domainConfig?.domain ?? null);
    this.pendingPurchase = null;
    this.closePurchaseFlow();
    this.revertPendingPurchasePill();
  }

  /**
   * Revert the pill input to the committed host and drop the
   * `moss-pill-input--pending-purchase` hook class.
   *
   * Called from the cancel and error paths. On a successful purchase the row
   * re-renders from the refresh() call, so this step is unnecessary there.
   */
  private revertPendingPurchasePill(): void {
    const input = this.domainBodySlot?.querySelector<HTMLInputElement>('[data-action="domain-combo"]');
    if (!input) return;
    input.classList.remove('moss-pill-input--pending-purchase');
    const committed = this.domainConfig?.domain ?? '';
    if (input.value !== committed) input.value = committed;
  }

  /**
   * Confirm taking over a domain seta already registered for this identity.
   *
   * Three cases, of which this handles two — the caller short-circuits a domain
   * already in use here. Unassigned gets a soft "Use"; assigned to another
   * folder gets a stronger "Switch" that names the folder it is leaving.
   */
  private showDropdownConfirm(selection: AssignableDomain): void {
    const host = selection.host;
    const siteId = this.domainConfig?.site_id ?? null;
    const elsewhere = selection.assigned_to && selection.assigned_to.id !== siteId
      ? selection.assigned_to
      : null;

    this.askDomainConfirm('assign', host, {
      message: elsewhere
        ? t('deployment.domain.confirm_switch', { host, other: elsewhere.id, address: `${elsewhere.id}${this.siteSuffix}` })
        : t('deployment.domain.confirm_use', { host }),
      primaryLabel: t(elsewhere
        ? 'deployment.domain.confirm_switch_primary'
        : 'deployment.domain.confirm_use_primary'),
      cancelLabel: t('deployment.cancel'),
      destructive: !!elsewhere,
    });
  }

  /**
   * The way in for a domain the user already owns.
   *
   * Same confirmation as an owned-domain switch, because it is the same kind
   * of decision — this folder, that hostname — and a second idiom would make
   * the offer look like a different feature than the one beside it.
   */
  private showConnectConfirm(host: string): void {
    this.askDomainConfirm('connect', host, {
      message: t('deployment.domain.confirm_connect', { host }),
      primaryLabel: t('deployment.domain.confirm_connect_primary'),
      cancelLabel: t('deployment.cancel'),
      destructive: false,
    });
  }

  /**
   * Ask before committing, in a small menu of its own under the search box.
   * The pick that led here has already closed the list; a failed attempt comes
   * back through this same menu with the error on top, so "Use" doubles as retry.
   */
  private askDomainConfirm(kind: 'assign' | 'connect', host: string, ask: Omit<DomainConfirm, 'onConfirm'>, error?: string): void {
    // Anchored to the input so closing returns focus there; handleComboFocus
    // ignores that focus while confirmMenu is set, so the list does not reopen.
    const input = this.domainBodySlot?.querySelector<HTMLElement>('[data-action="domain-combo"]');
    if (!input) return;
    this.confirmMenu = openCtxMenu({
      entries: confirmEntries({ ...ask, onConfirm: () => void this.executeDomainAction(kind, host, ask) }, error),
      className: 'ctx-menu--list ctx-menu--wrap',
      position: { kind: 'below', anchor: input },
      ariaLabel: ask.message,
      focusFirst: true,
      logSurface: 'domain-confirm',
      onClose: () => { this.confirmMenu = null; },
    });
  }

  /**
   * Commit the choice. Two verbs, one shape: `assign` moves a domain seta
   * already registered onto this folder; `connect` claims one the user owns at
   * their own registrar. Ownership needs no separate challenge — pointing DNS
   * at the deploy target IS the proof, and seta's 409 covers a hostname another
   * site has already claimed.
   */
  private async executeDomainAction(
    kind: 'assign' | 'connect',
    host: string,
    ask: Omit<DomainConfirm, 'onConfirm'>,
  ): Promise<void> {
    if (this.domainActionInFlight) return;
    // On another host Connect only writes the domain into the folder.
    const needsSite = kind === 'assign' || this.deployTargetId === 'moss';
    if (needsSite && !this.domainConfig?.site_id) {
      this.askDomainConfirm(kind, host, ask, t('deployment.domain.deploy_first'));
      return;
    }

    const failed = (error: string): void => {
      this.askDomainConfirm(kind, host, ask, t(
        kind === 'connect' ? 'deployment.domain.link_failed' : 'deployment.domain.assign_failed',
        { error },
      ));
    };

    this.domainActionInFlight = true;
    const input = this.domainBodySlot?.querySelector('[data-action="domain-combo"]');
    input?.setAttribute('aria-busy', 'true');
    let error: string | null = null;
    let accelerationFailed = false;
    try {
      const result = kind === 'connect'
        ? await commands.linkCustomDomain(host)
        : await commands.assignDomain(host);
      if (result.status !== 'ok') error = result.error ?? t('deployment.unknown_error');
      else accelerationFailed = result.data?.acceleration_failed ?? false;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      this.domainActionInFlight = false;
      input?.removeAttribute('aria-busy');
    }
    if (error !== null) {
      failed(error);
      return;
    }

    // Invalidate assignable domains cache so next open re-fetches
    assignableDomainsCache = null;

    // Refresh the section to reflect the new assignment
    this.domainConfig = null; // just changed — must not seed the old domain's pill
    await this.refresh();
    if (accelerationFailed) this.probeSession?.accelerationFailed();
  }

  // ── Host caption rendering ────────────────────────────────────────────────

  /**
   * Paint the account line under the Host pill: {email} (a signed-out folder
   * adds its sign-in link; or the reconcile-retry variant). The address and
   * the publish time are the Domain row's.
   */
  private renderHostCaptions(): void {
    const slot = this.hostCaptionSlot;
    if (!slot) return;
    this.clearCaptionCooldownTimer();

    if (this.deployTargetId === 'server') {
      // The account line belongs to seta; until the first publish this host
      // says what it does instead, and after it the Domain row has the address.
      const html = this.deploymentStatus?.has_deployment ? '' : renderCaptionHtml({ text: t('deployment.server.caption') });
      if (slot.innerHTML !== html) slot.innerHTML = html;
      return;
    }

    // The retry link is time-gated, so a locked line has to repaint itself
    // when the cooldown ends. clearCaptionCooldownTimer above is what makes a
    // repaint DURING a cooldown (e.g. the 30s DNS poll) replace this timer
    // instead of stacking another one.
    const cooldownMs =
      this.emailState.kind === 'reconcile_failed' ? reconcileStore.cooldownRemainingMs() : 0;
    if (cooldownMs > 0) {
      this.captionCooldownTimer = window.setTimeout(() => {
        this.captionCooldownTimer = null;
        this.renderHostCaptions();
      }, cooldownMs + 50);
    }

    const html = hostIdentityLineHtml({
      state: this.emailState,
      hasDeployment: this.deploymentStatus?.has_deployment ?? false,
      siteId: this.domainConfig?.site_id ?? null,
      siteUrl: siteAddress(this.domainConfig, this.siteSuffix),
      cooldownMs,
    }) ?? '';
    if (slot.innerHTML !== html) {
      slot.innerHTML = html;
      this.wireHostCaptionHandlers(slot);
    }
  }

  private clearCaptionCooldownTimer(): void {
    if (this.captionCooldownTimer !== null) {
      window.clearTimeout(this.captionCooldownTimer);
      this.captionCooldownTimer = null;
    }
  }

  private wireHostCaptionHandlers(slot: HTMLElement): void {
    const hostAnchor = slot.querySelector<HTMLElement>('[data-action="open-deployed-host"]');
    hostAnchor?.addEventListener('click', (e) => {
      e.preventDefault();
      void openExternal(hostAnchor.getAttribute('href') ?? '').catch(() => {});
    });

    slot.querySelector<HTMLButtonElement>('[data-action="reverify"]')?.addEventListener('click', () => {
      const siteUrl = siteAddress(this.domainConfig, this.siteSuffix);
      if (!this.domainConfig?.site_id || siteUrl === null) return;
      // Offered only to a folder its site signed out.
      if (this.emailState.kind !== 'revoked') return;
      new ReverifyConfirmModal({ email: this.emailState.lastEmail, siteUrl }).open();
    });

    slot.querySelector<HTMLButtonElement>('[data-action="retry-reconcile"]:not([disabled])')
      ?.addEventListener('click', () => {
        void this.handleRetryReconcile();
      });
  }

  private onReconcileStoreChanged(outcome: ReconcileOutcome | null): void {
    if (!outcome) {
      // reset() case — typically on project switch. The section is
      // about to be unregistered; no-op.
      return;
    }
    if (outcome.state.kind === 'server_linked' && outcome.identity?.email) {
      this.emailState = { kind: 'verified', email: outcome.identity.email };
      this.renderHostCaptions();
    } else if (outcome.state.kind === 'revoked') {
      // Server revoked authorization. Capture the last email we knew
      // about so the caption can keep offering re-verify without
      // forcing the user to re-enter it. Check current state first (we
      // may still be holding a verified email that reconcile has since
      // cleared from disk); fall back to the fresh outcome.identity for
      // belt-and-suspenders.
      let lastEmail: string | null = null;
      if (this.emailState.kind === 'verified') {
        lastEmail = this.emailState.email;
      } else if (this.emailState.kind === 'reconcile_failed') {
        lastEmail = this.emailState.email;
      } else if (this.emailState.kind === 'revoked') {
        lastEmail = this.emailState.lastEmail;
      }
      if (!lastEmail) lastEmail = outcome.identity?.email ?? null;
      this.emailState = { kind: 'revoked', lastEmail };
      this.renderHostCaptions();
    } else if (outcome.state.kind === 'network_error') {
      this.emailState = {
        kind: 'reconcile_failed',
        reason: outcome.state.reason,
        email: outcome.identity?.email ?? null,
      };
      this.renderHostCaptions();
    }
    // ServerUnknown / NotAttempted don't change emailState from a
    // running-tab perspective; they'd only matter at mount time.
  }

  private async handleRetryReconcile(): Promise<void> {
    // Double-check the cooldown: the button state can lag in edge cases
    // (e.g. an unusually long sync render). Belt-and-suspenders for an
    // already-persisted cooldown.
    if (reconcileStore.cooldownRemainingMs() > 0) return;

    const result = await commands.reconcileIdentityEmailIfNeeded();
    if (result.status === 'ok') {
      reconcileStore.set(result.data);
      // onReconcileStoreChanged handles the rerender.
    } else {
      // Command-level failure (very rare — the command returns an outcome
      // even on network errors). Synthesize a NetworkError so cooldown kicks in.
      reconcileStore.set({
        identity: null,
        state: { kind: 'network_error', reason: result.error ?? t('deployment.unknown_error') },
      });
    }
  }

  // ── Domain status polling ─────────────────────────────────────

  private shouldPollDomainStatus(status: DomainStatus | null): boolean {
    return isWaitingForDns(status);
  }

  private startStatusPolling(host: string): void {
    this.stopStatusPolling();
    this.statusPollHost = host;
    this.statusPollBackoffAttempt = 0;
    this.installRegularInterval(host);
  }

  private stopStatusPolling(): void {
    if (this.statusPollTimer !== null) {
      clearInterval(this.statusPollTimer);
      this.statusPollTimer = null;
    }
    if (this.statusPollBackoffTimer !== null) {
      clearTimeout(this.statusPollBackoffTimer);
      this.statusPollBackoffTimer = null;
    }
    this.statusPollBackoffAttempt = 0;
    this.statusTickSeq = 0;
    this.statusPollHost = null;
  }

  private installRegularInterval(host: string): void {
    if (this.statusPollTimer !== null) return;
    if (!this.container || this.statusPollHost !== host) return;
    if (document.hidden) return;
    this.statusPollTimer = setInterval(() => {
      void this.tickDomainStatus(host);
    }, DOMAIN_STATUS_POLL_INTERVAL_MS);
  }

  private scheduleStatusPollBackoff(host: string): void {
    if (this.statusPollTimer !== null) {
      clearInterval(this.statusPollTimer);
      this.statusPollTimer = null;
    }
    if (this.statusPollBackoffTimer !== null) {
      clearTimeout(this.statusPollBackoffTimer);
    }
    this.statusPollBackoffAttempt += 1;
    const delayMs = Math.min(
      DOMAIN_STATUS_POLL_INTERVAL_MS * 2 ** (this.statusPollBackoffAttempt - 1),
      MAX_STATUS_POLL_BACKOFF_MS,
    );
    this.statusPollBackoffTimer = setTimeout(() => {
      this.statusPollBackoffTimer = null;
      if (!this.container || this.statusPollHost !== host) return;
      if (document.hidden) {
        this.statusPollBackoffAttempt = 0;
        return;
      }
      void this.tickDomainStatus(host).then(() => {
        if (this.statusPollBackoffAttempt === 0) {
          this.installRegularInterval(host);
        }
      });
    }, delayMs);
  }

  private handleVisibilityChange(): void {
    if (document.hidden) {
      if (this.statusPollTimer !== null) {
        clearInterval(this.statusPollTimer);
        this.statusPollTimer = null;
      }
      return;
    }
    if (!this.statusPollHost) return;
    if (this.statusPollBackoffTimer !== null) return;
    this.installRegularInterval(this.statusPollHost);
  }

  private scheduleMountRetry(host: string): void {
    if (this.mountRetryTimer !== null) return;
    if (this.mountRetryAttempt >= MOUNT_RETRY_MAX_ATTEMPTS) return;
    this.mountRetryAttempt += 1;
    const delayMs = MOUNT_RETRY_DELAY_MS;
    this.mountRetryTimer = setTimeout(() => {
      this.mountRetryTimer = null;
      void this.tryInitialDomainStatus(host);
    }, delayMs);
  }

  private async tryInitialDomainStatus(host: string): Promise<void> {
    if (!this.container) return;
    if (this.domainConfig?.domain !== host) return;

    let next: DomainStatus | null = null;
    try {
      const r = await commands.getDomainStatusForHost(host);
      if (r.status === 'ok') next = r.data;
    } catch {
      // fall through
    }

    if (!this.container) return;
    if (this.domainConfig?.domain !== host) return;

    if (next) {
      this.mountRetryAttempt = 0;
      this.domainStatus = next;
      this.renderDomain();
      if (this.shouldPollDomainStatus(next) && this.statusPollHost !== host) {
        this.startStatusPolling(host);
      }
      return;
    }

    this.scheduleMountRetry(host);
  }

  private cancelMountRetry(): void {
    if (this.mountRetryTimer !== null) {
      clearTimeout(this.mountRetryTimer);
      this.mountRetryTimer = null;
    }
    this.mountRetryAttempt = 0;
  }

  private async tickDomainStatus(host: string): Promise<void> {
    if (this.statusPollHost !== host || !this.container) {
      this.stopStatusPolling();
      return;
    }

    const seq = ++this.statusTickSeq;

    let next: DomainStatus | null = null;
    let caughtError = false;
    try {
      const r = await commands.getDomainStatusForHost(host);
      if (r.status === 'ok') next = r.data;
      else caughtError = true;
    } catch {
      caughtError = true;
    }

    if (seq !== this.statusTickSeq) return;

    if (!this.container) return;
    if (this.statusPollHost !== host) return;

    if (caughtError) {
      this.scheduleStatusPollBackoff(host);
      return;
    }

    this.statusPollBackoffAttempt = 0;

    if (next) {
      this.domainStatus = next;
      this.renderDomain();
    }

    if (!this.shouldPollDomainStatus(next)) {
      this.stopStatusPolling();
    }
  }
}
