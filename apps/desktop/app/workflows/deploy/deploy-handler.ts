/**
 * Manages the deploy button functionality in the preview control panel,
 * including loading states, error handling, and success notifications.
 *
 * When clicked:
 * - If deploy is configured (get_deploy_config returns config) -> deploy via deploySite()
 * - If not configured -> show FirstPublishModal for first-time setup
 */

import {
  commands,
  type ChangeSet,
  type DeployProgress,
  type DeploySiteResult,
  type DomainDeploymentConfig,
  type PublishTarget,
  type PublishVerdict,
  type Sent,
} from "../../bindings";
import { info, error } from '@symbiosis-lab/moss-ui/ui/log';
import { listen, type UnlistenFn } from '../../platform/listen';
import { UIUtils, type ToastOptions } from "../../app";
import { eventBus, Events, type SyndicationStateChangedEvent, type EmailSendResultEvent, type PushNoticeEvent, type ClearNoticeEvent, type FirstPublishCompleteEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { reportPublishProgress, resetPublishProgress } from "../../shared/publish-progress";
import { FirstPublishModal, routeFirstPublishPush } from "./first-publish-modal";
import { canPublish } from "../../settings/sections/deployment/server-rows";
import { checkedScope, runPrePublishGates, removalGateDeps, unlinkedGateDeps, membersFilesGateDeps, runPublishPreflightGate } from "./pre-publish-gates";
import { failedTooltip, lampTooltip } from '../publication/channel-badge';
import type { Target } from '../publication/channel-mark';
import { primePublishPreflight, PublishPreflightStore, readResult } from '@symbiosis-lab/moss-ui/ui/shared/preflight-store';
import { addressToastActions, showPublishedAddresses } from "./deploy-addresses";
import { OnionPressPublishModal, ONIONPRESS_DEPLOY_TOAST_ID } from "./onionpress-publish-modal";
import { checkingReason, terminalReason, terminalTitle, liveTitle } from "../../shared/publish-verify-strings";
import { startRun, channelOnlyReceipt, registerReceiptEmailHooks, applyPublishVerdictToReceipt, showPublishReceipt, forgetRun, openRunSheet, noteEmail, partlySent, noteCopies, updateRunReceipt, returnRunSheet, PublishReceiptModal, type PublishReceiptNewsletter, type PublishReceipt, type PublishScope, type ReceiptRun, type RunForReceipt, type ShipCopies } from "./publish-receipt";
import { channelOutcome, copyFromSent, plannedCopies, postInFolder, withoutSkipped, type NoAnswer } from "./receipt-copies";
import { announcePictures, type ReceiptPictures } from "./receipt-pictures";
import type { OnionPressCommands, OnionDeployOutcome } from "./onionpress-commands";
import { unwrapDeploySiteResultForOnionPress } from "./deploy-site-result";
import { postAudience, pullSubscribers } from "../email/composer-context";
import { openEmailComposerPanel } from "../../editor/email-composer-panel-view";
import { getEmailIconState, hasEmailIconState } from "../email/channel-icon-state";
import { setPanelSkip } from "../../action-panel-titlebar";
import { ShipRing, announceStep, announceCopy, dropLeftNotice, noticeLeft, placeName, type SegmentOutcome } from "./ship-ring";
import { confirmCopy, sendCopies, sendLeft, skipCopy, type CopiesAnswer } from "../../platform/copies";
import { DEPLOY_TARGET_CHANGED } from "../../settings/sections/deployment/host-row";
import { startStackDownload } from "../../settings/sections/stack-download";
import { ReverifyConfirmModal, siteAddress } from "../../settings/sections/deployment/reverify-modal";
import { subscribeOnionStackProgress } from "./onion-stack-progress";
import { CompositionRing, type CompositionCounts } from "./composition-ring";
import { formatChangeSetTooltip, formatUploadingTooltip, isNothingToPublish, uncountedRemovals, EMPTY_COUNTS, type UploadCounts } from "./change-set-summary";
import { onMossEvent, subscribePublishVerdict } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";
import { runPanelSwap } from "../../divider";
import { t, andList, onLocaleChange } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { applyPublishWait, onTrustChange, publishWaitClick } from "../folder-trust/folder-trust";
import { isFeedbackToastSuppressed } from "../../feedback/app-feedback";
import { engine } from "@symbiosis-lab/moss-ui/ui/engine";
import { host as uiHost } from '@symbiosis-lab/moss-ui/ui/host';

/**
 * The publish guard's refusal, verbatim from `deploy::freeze`'s
 * `PUBLISH_IN_PROGRESS_MSG`.
 *
 * A refusal is not a failure: nothing started, and some other publish is
 * running right now. It reaches the frontend as an ordinary `Err`, which is
 * indistinguishable from a real deploy error without matching the text.
 * `deploy_site_message_matches_the_frontend` (Rust, source-scanned) fails if
 * the two ever drift apart.
 */
const PUBLISH_IN_PROGRESS_MSG =
  "A publish is already in progress. Wait for it to finish, then publish again.";
const publishPreflightStore = new PublishPreflightStore(readResult((folder) => engine.getPublishPreflight(folder)));

export function isPublishAlreadyRunning(error: string): boolean {
  return error.includes(PUBLISH_IN_PROGRESS_MSG);
}

const sheetOpen = (): boolean => PublishReceiptModal.getOpen() !== null;

/** How long Publish waits on the copy check; past it, or on a failure, the run goes on as the channels stand. */
export const COPY_CHECK_MS = 2500;

function checkCopiesBriefly(): Promise<unknown> {
  const check = window.mossPublicationManager?.checkCopies().catch(() => false);
  if (!check) return Promise.resolve();
  return Promise.race([check, new Promise((done) => setTimeout(done, COPY_CHECK_MS))]);
}

/** `deploy_method` to the `PublishTarget` `get_publish_verdict` routes on. */
function publishTargetForMethod(method: string | null | undefined): PublishTarget {
  switch (method) {
    case "moss":
    case "onionpress":
    case "github-pages":
      return method;
    default:
      return "other";
  }
}

/**
 * The ONE advisory key the verification narrative lives under. Keyed
 * PUSH_NOTICE re-emits update it in place; only CLEAR_NOTICE (or panel
 * destroy) removes it — it is sticky.
 */
export const PUBLISH_VERIFY_ADV_KEY = "publish-verify";

/**
 * The advisory posts at the 10s rung, not at verdict arrival: every advisory
 * lights the amber dot, and a healthy re-publish verifies in ~1s — posting at
 * commit would flash amber on every routine publish and train users to ignore
 * it. Below 10s the receipt + ring pulse carry it.
 */
const PUBLISH_VERIFY_GRACE_MS = 10_000;

/**
 * How long a ship may sit unsettled outside a publish call before it is
 * presumed hung and force-aborted, so the editor is never left read-only.
 * It stands down while `push_site` / `deploy_site` is awaited: the backend owns
 * liveness there (`STALL_TIMEOUT` in moss-build's `infra/liveness.rs`; the
 * plugin hook's inactivity watchdog) and its rejection reaches `abortShip` via
 * `failDeploy`. A second, shorter clock breaks that — the Rust side is the single
 * owner of publish deadlines.
 */
const SHIP_SEAL_WATCHDOG_MS = 90_000;

/**
 * Narrow the wire type to what the ring and the tooltip actually read.
 *
 * `pages` is deliberately dropped: it is the progress panel's second
 * disclosure level, not the button's.
 * `flat_remove` IS carried — omitting it let a degraded-mode publish that
 * removes pages report only its uploads. `removedAddresses` counts public removals no verb does.
 */
function toCompositionCounts(cs: ChangeSet): CompositionCounts {
  return {
    // A stale set (a newer seal not yet classified) claims nothing, like an unclassified one.
    classified: cs.classified && !cs.pending,
    added: cs.added,
    edited: cs.edited,
    deleted: cs.deleted,
    restyled: cs.restyled,
    flatUpload: cs.flat_upload,
    flatRemove: cs.flat_remove,
    assets: cs.assets, removedAssets: cs.removed_assets, removedAddresses: uncountedRemovals(cs),
  };
}

/**
 * Build the OnionPress publish modal's command surface from the bindings
 * `commands` seam. Kept HERE (an allowlisted bindings importer) rather than in
 * onionpress-commands.ts so that module stays types-only and off the
 * interim-bindings-tauri-importers allowlist. The modal's dep types mirror the
 * wire shapes field-for-field (onionpress-commands.ts), so most adapters are
 * pass-throughs; `onionpressNameRegister` adds the site_url persistence and
 * `deploy` normalizes the plugin deploy result.
 *
 * `folderPath` takes a plain string (existing test fixtures) or a getter. The
 * real call site passes `() => this.folderPath`, matching the deploy tab's
 * own live-reading subscription — a captured string would stop tracking a
 * folder switch after the wizard opened.
 */
export function buildOnionPressCommands(folderPath: string | (() => string) = ""): OnionPressCommands {
  const getFolder = typeof folderPath === "function" ? folderPath : () => folderPath;
  return {
    onionpressStatusProbe: () => commands.onionpressStackStatus(),
    onionpressEnsureReady: () => commands.ensureOnionpressReady(),
    subscribeStackProgress: subscribeOnionStackProgress,
    // The modal renders the same publish-verdict stream the handler's
    // durable surfaces consume — never its own probe loop. Folder + target
    // filtering lives in `subscribePublishVerdict` (utils/moss-events.ts),
    // the one place every PublishVerdict listener routes through.
    subscribePublishVerdict: (cb) => subscribePublishVerdict(getFolder, "onionpress", cb),
    onionpressOpenUrl: (url) => commands.openOnionUrl(url),
    onionpressNameSuggest: () => commands.onionpressNameSuggest(),
    onionpressDefaultName: () =>
      commands.getHostingEnvironment(getFolder()).then((env) => ({
        status: "ok" as const,
        data: { name: env.default_site_id },
      })),
    onionpressNameCheck: (name) => commands.onionpressNameCheck(name),
    onionpressNameRegister: (name) =>
      commands.onionpressNameRegister(name).then(async (r) => {
        if (r.status !== "ok") return r;
        // Persist the onion URL BEFORE the deploy step so the
        // pre-deploy rebuild bakes it into the first generation's canonical/OG.
        if (r.data.ok && r.data.url) {
          // Not fatal in EITHER failure shape — the deploy still publishes and
          // the plugin result re-persists as a backstop, so neither an
          // error-shaped Result nor a rejection may be attributed to the
          // register: the name IS claimed, and painting the claim as failed
          // invites a retry that re-registers a now-taken name. But a silently
          // discarded failure meant a site could ship with the OLD canonical
          // baked in and nothing anywhere saying so — log both shapes.
          const persisted = await commands.setDeploymentSiteUrl(r.data.url).catch(
            (e): { status: "error"; error: string } => ({
              status: "error",
              error: e instanceof Error ? e.message : String(e),
            }),
          );
          if (persisted.status === "error") {
            console.error(
              "[onionpress] failed to persist the onion site_url:",
              persisted.error,
            );
          }
          // Same not-fatal reasoning as site_url above: the name IS claimed
          // regardless of whether this write lands, so a failure here logs
          // rather than surfacing as a claim failure. Settings' address row
          // simply shows no name until the next successful claim retries it.
          const claimedName = r.data.name ?? name;
          const namePersisted = await commands.setDeploymentOnionName(claimedName).catch(
            (e): { status: "error"; error: string } => ({
              status: "error",
              error: e instanceof Error ? e.message : String(e),
            }),
          );
          if (namePersisted.status === "error") {
            console.error(
              "[onionpress] failed to persist the onion_name:",
              namePersisted.error,
            );
          }
        }
        return r;
      }),
    async deploy(): Promise<OnionDeployOutcome> {
      return unwrapDeploySiteResultForOnionPress(await commands.deploySite());
    },
  };
}

/** Handles deploy button interactions and site deployment. */
export class DeployHandler {
  private button: HTMLButtonElement;
  private folderPath: string;
  private isDeploying: boolean = false;
  private page: PublishScope = { platforms: [], onArticle: false, sourcePath: null, copiesDue: [] };
  private unsubscribe: (() => void) | null = null;
  private unsubscribeFirstPublish: (() => void) | null = null;
  private clickHandler!: () => void;
  /** Cached result of whether a prior deployment exists (for syndicate-only mode) */
  /** Null when the site's settings could not be read, which is not "never published". */
  private cachedHasDeployment: boolean | null = false;
  /**
   * Display name of the chosen deploy target, for the tooltip that names where
   * publishing would send the site. Cached because `updateDisabledState()` is
   * synchronous while the name comes from an async command; empty until that
   * first fetch lands, which the tooltip handles by dropping the clause rather
   * than guessing a host. Refreshed on the target-changed event so it cannot
   * name the host the author just switched away from.
   */
  private cachedTargetName: string = '';
  /** The chosen target's stable id, which is what identity is decided on. */
  private cachedTargetId: string = 'moss';
  /**
   * Has this site already landed on the target it is pointed at? The backend
   * answers it per target from `[deployment.targets.<slot>]` and this re-reads
   * on every switch rather than remembering: publishing to moss then picking
   * IPFS is still IPFS's first publish, and coming back to moss is not.
   */
  private currentTargetPublished = false;
  /** Torn down in destroy(); see cachedTargetName. */
  private targetChangedHandler: (() => void) | null = null;
  /**
   * The publish epoch. Bumped by every handleDeployClick AND by a folder
   * switch, so ONE comparison answers both "a newer publish owns this" and
   * "this reply is for a site no longer open". A second token keyed on the
   * folder works only while every path remembers to thread it; the path that
   * forgot is how a never-published site got told it had already published.
   */
  private deploySeq = 0;

  /**
   * True during the verification window: the OnionPress upload committed but
   * the live verdict is pending (publish = verified live).
   * Exempts the checking window from both re-entry gates so a re-publish
   * — fixing a typo during an outage — never waits out the outage.
   */
  private verificationPhase = false;
  /**
   * The conductor context deferred until the live verdict, set by
   * `parkForVerdict` and consumed by `walkOnVerdict`. Nulled on unreachable,
   * supersede, abort, and finish so a recovered-live hours later is
   * structurally toast-only. `generation` is null on moss hosting, whose push
   * result names none: there the button stays disabled until the check
   * settles, so no later publish's walk can take an earlier verdict.
   */
  private pendingWalk: {
    url: string;
    deploySeq: number;
    generation: string | null;
  } | null = null;
  /** 10s onset delay before the checking advisory first posts. */
  private verifyGraceTimer: ReturnType<typeof setTimeout> | null = null;
  /** 1 Hz elapsed ticker re-emitting the keyed checking advisory. */
  private verifyTickerTimer: ReturnType<typeof setInterval> | null = null;
  /**
   * Wall-clock anchor (ms) the elapsed display counts from: `Date.now()` at
   * the checking transition in a live session, `last_deployment_at` on a
   * resumed check — so a relaunched check shows honest total elapsed.
   */
  private verifyAnchorMs: number | null = null;
  /** Latest Tor bootstrap pct from the verdict stream (escalation line). */
  private verifyBootstrapPct: number | null = null;
  private unlistenPublishVerdict: UnlistenFn | null = null;

  /**
   * Article-send context for the post-deploy Send modal. Carries the fields we
   * need to fill `SendArticleArgs` after a successful deploy: article path,
   * scope, and the title/preview from the article's frontmatter defaults.
   * Populated by `resolveEmailSendIntent` when armed; cleared only where the
   * email leg is actually consumed (`sendArticleEmail`'s two branches,
   * `skipReceiptEmail`) or abandoned (unreachable verdict) — never by the
   * flat `setNormalState` timer, which would strand a still-parked receipt.
   * `articleScope` is an opaque scope string derived from the article's path
   * segment, not from frontmatter.
   */
  private pendingArticleSend: {
    articleId: string;
    articleScope: string;
    title: string;
    preview: string;
    subscriberCount: number;
  } | null = null;

  /**
   * The FIRST_PUBLISH_COMPLETE listener's `resolveEmailSendIntent` chain
   * (populates `pendingArticleSend` for a first publish), exposed to
   * `first-publish-modal.ts` via `awaitArmed` on the receipt hooks so it can
   * await arming before rendering — its own `pushSite()` await races this
   * chain otherwise. Starts resolved.
   * Its `.then()` callback catches its own errors — best-effort, same as `resolveEmailSendIntent`, so a bug in the
   * ship continuation can never reject this and block the receipt it gates.
   */
  private firstPublishArmingPromise: Promise<void> = Promise.resolve();

  /** Active two-phase progress handle (mounted at deploy start, destroyed after). */
  private shipRing: ShipRing | null = null;
  /**
   * The RESTING ring: what publishing right now would change. Shares the
   * ShipRing's circle time-multiplexed, so `shipStart` clears it before
   * ShipRing draws and it is restored by the next seal's change set.
   */
  private compositionRing: CompositionRing | null = null;
  /** Latest change set from the bus; null until the first seal arrives. */
  private changeSet: CompositionCounts | null = null;
  /** The pages edited since the last publish; null while that is unknown. */
  private changedPages: ReadonlySet<string> | null = null;
  private unsubscribeLocale: (() => void) | null = null;
  /**
   * Whether the ShipRing's SVG is still on the button.
   *
   * NOT the same as `shipInProgress`, which clears the moment the last channel
   * settles while the ring stays mounted for another 1200ms so the user can
   * see the final state. Drawing the resting ring during that drain would put
   * both rings on one circle — the smear that `shipStart` clears to avoid.
   */
  private shipRingMounted = false;
  /** Set by `destroy()`; guards listener registrations that resolve later. */
  private destroyed = false;
  /** Safety: force-unseal the editor if a ship hangs. */
  private shipSealTimer: ReturnType<typeof setTimeout> | null = null;
  /** The 2s success→normal cooldown after any deploy path's success; cleared in `destroy()`. */
  private normalStateTimer: ReturnType<typeof setTimeout> | null = null;
  /**
   * True between `shipStart()` and the matching `finishShipIfComplete()` /
   * `abortShip()`. Gates the ring-advance listeners so a stray/late
   * `email-send-result` (e.g. a manual send outside a publish) can't advance a
   * non-existent ring, and blocks a re-entrant ship while the ring is still live
   * (the publish button re-enables 2s after deploy, but the email leg may still
   * be open).
   */
  private shipInProgress = false;
  /** The composer took the panel this ship, so the run sheet comes back after it. */
  private emailTookPanel = false;
  private openPlace: string | undefined;
  /** The networks skipped from the panel bar in this run. */
  private readonly skipped = new Set<string>();
  private readonly listeners: UnlistenFn[] = [];
  /** `destroy()` may run while a subscription is still in flight: that one is dropped as it arrives. */
  private readonly keepListener = (un: UnlistenFn): void => { if (this.destroyed) un(); else this.listeners.push(un); };
  /**
   * What the running publish says it is moving, from the `deploy-progress`
   * stream. Null outside a publish.
   *
   * The button's in-flight tooltip reads these, not the change set: the change
   * set is a read model of "what is left to publish" and carries pre-publish
   * counts, so it is the wrong progress channel.
   */
  private uploadCounts: UploadCounts | null = null;
  /** An ended send whose sheet has not come back yet: it waits while a channel's page is open. */
  private sheetDue: { tookPanel: boolean } | null = null;

  /**
   * Conductor state for the syndicator leg of the ship. After the website
   * segment advances and the email room (if armed) releases, the conductor
   * sends the network copies after the email composer releases the panel
   * Populated by `startPostWebsiteWalk`
   * when the deploy succeeds; consumed by `beginSyndicatorLeg`.
   */
  private shipSyndicators: string[] = [];
  /** What this publish's copies are sent with, once the leg begins. */
  private shipCopies: ShipCopies | null = null;
  /** The generation the latest moss push landed; null until it lands, and for a plugin's publish. */
  private landedGeneration: string | null = null;
  /**
   * The page the latest publish is for, fixed at its click and replaced when
   * the next one starts: its ship, its receipt and its lamps read this, never
   * the page the person has browsed to since.
   */
  private runScope: PublishScope | null = null;
  /**
   * Each landed publish's run, by the generation its receipt names. A receipt
   * waits in the workspace queue and can arrive after the next publish has
   * started; only a receipt still queued needs its run, so a few are kept.
   */
  private landed = new Map<string, RunForReceipt>();
  /** Settles once the moss push under way has recorded its run: the only run an unrecorded generation can be. */
  private pushSettled: Promise<void> | null = null;
  /** The first-publish window's ship waits for that window's push and its verdict (`firstPublishPush`). */
  private firstPublishWalk = false;
  /** The sheet's Review email, clicked before the site answered: the composer opens once it is Live. */
  private emailAsked = false;

  private get websiteEnabled(): boolean {
    return this.page.platforms.includes("website");
  }

  /** Website unchecked, other channels chosen. */
  private syndicatorsOnly(scope = this.page): boolean {
    return scope.platforms.length > 0 && !scope.platforms.includes("website");
  }

  /** The chosen channels other than the site and email, which the ring counts apart. */
  private enabledSyndicators(scope = this.page): string[] {
    // Off a post the channel buttons show a folder's list, which publishes nothing.
    if (!scope.onArticle) return [];
    return scope.platforms.filter(p => p !== "website" && p !== "email");
  }

  constructor(buttonSelector: string, folderPath: string) {
    const button = document.querySelector<HTMLButtonElement>(buttonSelector);

    if (!button) {
      throw new Error(
        `Deploy button not found with selector: ${buttonSelector}`
      );
    }

    this.button = button;
    this.folderPath = folderPath;

    this.initialize();
    primePublishPreflight(publishPreflightStore, folderPath);
  }

  /** A publish runs, or its run sheet is open: the sheet holds the one place a new run's email question can show. */
  private publishBusy(): boolean {
    return this.isDeploying || (this.shipInProgress && !this.verificationPhase) || sheetOpen();
  }

  /**
   * Initialize event listeners
   */
  private initialize(): void {
    this.clickHandler = () => {
      if (publishWaitClick()) return;
      // A busy publish reopens its run sheet once there is one.
      if (!this.isDeploying && this.publishBusy()) {
        if (openRunSheet()) return;
        UIUtils.showToast(
          { what: t('deploy_toast.already_publishing'), severity: "ShippedDegraded" },
          { id: "deploy-already-publishing", duration: 3000 } satisfies ToastOptions,
        );
        return;
      }
      void this.handleDeployClick();
    };
    this.button.addEventListener("click", this.clickHandler);

    // Where would publishing send this site? Asked once now, and again whenever
    // the author picks a different host in Settings.
    void this.refreshTargetName();
    // Both: `get_deployment_status` answers for the ACTIVE target, so after a
    // switch the status still describes the old host while the id names the
    // new one — and the lamp and tooltip read the pair.
    this.targetChangedHandler = () => {
      void this.refreshTargetName();
      void this.refreshDeploymentCache();
    };
    document.addEventListener(DEPLOY_TARGET_CHANGED, this.targetChangedHandler);

    // Listen for first publish completion to refresh cache and arm the email leg
    // for moss-hosted sites. FIRST_PUBLISH_COMPLETE fires after the modal confirms
    // deployment. On a first publish the handler returned early (showing FirstPublishModal) so
    // resolveEmailSendIntent / shipStart never ran — this listener re-arms both for
    // the moss path once the modal confirms.
    this.unsubscribeFirstPublish = eventBus.on<FirstPublishCompleteEvent>(Events.FIRST_PUBLISH_COMPLETE, (data) => {
      // Setup outlives a folder switch, and everything below is per-site.
      if (data.folder && data.folder !== this.folderPath) return;
      this.recordPublished();
      this.updateDisabledState();
      if (data.method === "moss" && !this.shipInProgress) {
        const scope = this.page;
        // Captured — see `firstPublishArmingPromise`'s doc comment.
        this.firstPublishArmingPromise = this.resolveEmailSendIntent("moss", scope).then(() => {
          try {
            if (this.shipInProgress) return;
            // Setup is done but the site is not pushed yet: the window's push
            // ends the website step at its verdict, and the walk starts there.
            this.shipStart(scope);
            this.firstPublishWalk = this.shipInProgress;
          } catch (err) {
            error(`❌ 🚀 [DEPLOY] first-publish ship continuation failed: ${err instanceof Error ? err.message : String(err)}`);
          }
        });
      }
    });

    // The publish's own progress stream. A third listener on `deploy-progress`
    // (ProgressPanel and the seam hairline own the other two) — the event is
    // multicast and each consumer keeps its own derived state, which is the
    // established pattern on this channel.
    void listen<DeployProgress>('deploy-progress', (e) => {
      const p = e.payload;
      if (!p) return;
      // ONLY while uploading: outside it `current`/`total` are 0/0, and
      // "nothing uploading" would be false over the preparing/syncing stretch,
      // where the forecast answers. `total - current` is what is LEFT — the
      // number counts down, which is the question during a ship.
      const shipping = p.stage === 'uploading';
      const left = Math.max(0, p.total - p.current);
      this.uploadCounts = shipping ? { uploading: left, removing: p.removing ?? 0 } : null;
      if (this.isDeploying || this.shipRingMounted) this.updateDisabledState();
    }).then(this.keepListener);

    void listen<{ sent: number; failed: number; followed?: boolean }>('email-send-result', (e) => {
      const { followed, ...result } = e.payload;
      // Only while a ship is live: a send outside a publish has no ring to advance.
      if (this.shipInProgress && !followed) {
        this.shipRing?.settle('email', result.failed > 0 ? 'failed' : 'sent');
        announceStep(result.failed > 0 ? partlySent(result) ?? t('publish_run.email_failed') : result.sent === 1 ? t('publish_run.email_sent_one') : t('publish_run.email_sent', { n: result.sent }));
        noteEmail(result.failed > 0 ? { kind: 'failed', message: partlySent(result) ?? t('publish_receipt.newsletter_not_sent') } : { kind: 'sent', recipients: result.sent });
        this.afterEmailTerminal();
      }
      // Outside that guard on purpose: a send that bounced needs attention
      // whether or not a publish was walking it. Email was the one channel
      // with no route to the amber lamp, so a failed newsletter left the chip
      // looking healthy.
      this.settleChannelLamp('email', result.failed > 0 ? 'failed' : 'sent');
      // A letter followed for days ends on whatever article and publish are open by then.
      if (followed) return;
      // Always re-broadcast for the email lamp (PublicationManager) + analytics
      // consumers — they care about every send, ship or not.
      eventBus.emit<EmailSendResultEvent>(Events.EMAIL_SEND_RESULT, result);
    }).then(this.keepListener);

    // A sent composer says closed too. Shut unsent stops the run; Skip, or a composer that never came up, goes on.
    void listen('email-room-closed', () => { if (this.shipInProgress && this.openPlace === 'email') this.stopAfterEmail(); }).then(this.keepListener);
    void listen<{ article_id?: string }>('email-room-skipped', ({ payload }) => { if (this.shipInProgress) this.skipReceiptEmail(payload?.article_id); }).then(this.keepListener);

    void onMossEvent("BuildComplete", () => {
      primePublishPreflight(publishPreflightStore, this.folderPath);
    }).then(this.keepListener);
    void onMossEvent("ActionPanelClosed", () => { void this.returnDueSheet(); }).then(this.keepListener);

    // Publish = verified live: the supervisor's verdict stream (transitions
    // only). The live branch is THE success moment for a verifying publish —
    // walk, toast, and advisory clear all fire from here, never from upload
    // completion.
    // Folder filtering lives in `subscribePublishVerdict` (utils/moss-events.ts,
    // read fresh from `this.folderPath` on every event, so a folder switch
    // mid-subscription is honored without re-subscribing); `target` is `null`
    // because this listener dispatches on it itself.
    this.unlistenPublishVerdict = subscribePublishVerdict(() => this.folderPath, null, (v) => {
      this.handlePublishVerdict(v);
    });

    // The ship progress ring encircles the publish (Ship) button.
    this.shipRing = new ShipRing(this.button);

    // The resting composition ring shares that circle between publishes.
    this.compositionRing = new CompositionRing(this.button);

    // Two ways in, because one is not enough: the bus carries every seal, but
    // a webview that boots BETWEEN builds would show nothing until the next
    // rebuild happened to occur, so pull the stashed read model once at mount.
    void onMossEvent("PublishChangeSet", (msg) => {
      this.applyChangeSet(msg.payload);
    }).then(this.keepListener);

    void commands.getPublishChangeSet()
      .then((result) => {
        // A push that arrived first is fresher than this pull — never clobber it.
        if (result.status === "ok" && !this.changeSet) {
          this.applyChangeSet(result.data);
        }
      })
      .catch(() => { /* no seal yet this session; the bus will bring one */ });

    // The tooltip is composed at runtime, so `applyStaticStrings()` cannot
    // re-localize it; and a carried plugin switching on or off repaints it too.
    const offLocale = onLocaleChange(() => this.updateDisabledState());
    const offTrust = onTrustChange(() => this.updateDisabledState());
    this.unsubscribeLocale = () => { offLocale(); offTrust(); };

    // Subscribe to syndication state changes via EventBus
    this.unsubscribe = eventBus.on<SyndicationStateChangedEvent>(
      Events.SYNDICATION_STATE_CHANGED,
      (data) => {
        this.page = { platforms: data.enabledPlatforms, onArticle: data.isOnArticle, sourcePath: data.articleSourcePath ?? null, visit: data.visit, copiesDue: data.copiesDue ?? [], edited: data.edited, editors: data.editors ?? [], asking: data.asking ?? [], anyOn: data.anyOn, byName: data.byName };
        // Synchronous update first (handles no-channels cases immediately)
        this.updateDisabledState();
        // Then async refresh of deployment cache (for syndicate-only mode)
        this.refreshDeploymentCache();
      }
    );

    // Initial disabled state check (synchronous)
    this.updateDisabledState();

    // Also start async deployment cache refresh (for syndicate-only mode)
    this.refreshDeploymentCache();

    // app-feedback.ts and the first-publish window cannot import this class
    // (no cycles), so they reach its runs through these two seams.
    routeFirstPublishPush(() => this.firstPublishPush());
    registerReceiptEmailHooks({
      runFor: (receipt) => this.runFor(receipt),
      onSendEmail: () => this.sendReceiptEmail(),
      onSkipEmail: () => this.skipReceiptEmail(this.pendingArticleSend?.articleId),
      // See `firstPublishArmingPromise`'s doc comment.
      awaitArmed: () => this.firstPublishArmingPromise,
      folderPath: () => this.folderPath,
    });
  }

  /**
   * Refresh the cached deployment status (async).
   * Called when syndication state changes or on init/folder switch.
   * Updates cachedHasDeployment then calls updateDisabledState().
   */
  private async refreshDeploymentCache(): Promise<void> {
    // A switch does not cancel the reply already in flight, and the old site's
    // deployment written here becomes the new site's — see the seed.
    const folder = this.folderPath;
    let hasDeployment: boolean | null = null;
    try {
      const result = await commands.getDeploymentStatus(folder);
      if (result.status === "ok") hasDeployment = result.data.has_deployment && !!result.data.url;
    } catch { /* unread, as an error answer is */ }
    if (this.destroyed || folder !== this.folderPath) return;
    this.cachedHasDeployment = hasDeployment;
    this.updateDisabledState();
  }

  /**
   * Handle deploy button click
   *
   * Checks if deploy is configured via get_deploy_config.
   * If not configured, shows FirstPublishModal.
   * If configured, proceeds with deployment, then syndicates after the deploy
   * succeeds (never concurrently — see deploy-handler comments for the race
   * we avoid).
   */
  private openFirstPublishModal(options: { server?: boolean } = {}): void {
    new FirstPublishModal(this.folderPath, { publishViaHost: () => void this.handleDeployClick(), onServer: options.server }).open();
  }

  /**
   * A refused setup step (key, host key, folder) has its fix only in the
   * sheet, so the sheet opens on it. A failure the check cannot see stays in
   * the pill with the server's own words.
   */
  private async reopenServerSheetIfCheckFails(): Promise<void> {
    const checked = await commands.checkServer(null);
    if (checked.status === "ok" && canPublish(checked.data)) return;
    this.openFirstPublishModal({ server: true });
  }

  /** Publish now, as the button does. */
  public publish(): void {
    this.clickHandler();
  }

  /** Send the post on screen to these networks and nothing else; a `retry` target sends a refused or uncertain copy too. */
  public sendOnly(...targets: Array<{ channel: string } & Target>): void {
    if (this.publishBusy()) return this.clickHandler();
    const channels = targets.map((target) => target.channel);
    void this.handleDeployClick({
      ...this.page, platforms: channels, copiesDue: channels, editors: this.page.editors?.filter((c) => channels.includes(c)), byName: true,
      retry: targets.some((target) => target.kind === 'retry') ? targets.filter((target) => target.kind === 'retry').map((target) => target.channel) : undefined,
    });
  }

  /** `asTheyAre`: this click already chose to publish unlinked folders unanswered. */
  private async handleDeployClick(asked?: PublishScope, asTheyAre = false): Promise<void> {
    const pressed = asked ?? this.page;
    if (this.publishBusy()) return;
    // Nothing to check or send: the press is for the question alone.
    if (!pressed.platforms.length && pressed.asking?.length) return window.mossPublicationManager?.askFirst(pressed.asking.map((a) => a.channel));

    if (this.verificationPhase) {
      // Supersede: a click during checking nulls the pending walk,
      // tears down the old ring via abortShip (which paints no failure — the
      // old publish didn't fail, it's being replaced), clears the advisory +
      // ticker, and proceeds as a normal publish. The backend slot is replaced
      // newest-wins when the new deploy arms.
      this.pendingWalk = null;
      this.verificationPhase = false;
      this.clearVerifyAdvisory();
      this.abortShip();
    }

    // Paint before any async work, not after the gates: the last of them is a
    // cold engine spawn plus a live API round trip, and until this runs the
    // click is invisible — the lying-hairline bug inverted. It also takes over
    // the double-click guard, since it sets `isDeploying` itself, and every
    // gate that stops the publish calls `setNormalState()` before its modal.
    this.setLoadingState();
    this.openEditorOnPress(pressed);
    const deploySeq = ++this.deploySeq;
    dropLeftNotice();
    // The last run's sheet is not this one's, even when this run has no ship to forget it at.
    forgetRun();
    this.landedGeneration = null;

    // A copy deleted on its network switches its channel off; this run must see that.
    await checkCopiesBriefly();
    if (this.isSuperseded(deploySeq)) return;
    const scope = checkedScope(pressed, this.page);
    if (!scope.platforms.length) {
      this.setNormalState();
      return window.mossPublicationManager?.askFirst(pressed.platforms);
    }
    if (this.pressPanel && !scope.editors?.includes(this.pressPanel)) this.closePressPanel();

    // Before the site's gates: they read the folder's sealed build, and an open
    // that ended unchanged has not adopted one in this session. A send to
    // channels alone carries the live page, so it never builds the site.
    if (!this.syndicatorsOnly(scope)) {
      const ready = await commands.readyToPublishFolder(this.folderPath);
      if (this.isSuperseded(deploySeq)) return;
      if (ready.status === "error") {
        error(`❌ 🚀 [DEPLOY] not ready to publish: ${ready.error}`);
        this.failDeploy(ready.error);
        return;
      }
    }

    // Everything that must be true before a publish starts, asked in one
    // place (`pre-publish-gates.ts`). A gate that holds the publish has
    // already opened its own way out; the button goes back to normal under it,
    // and answering re-fires this click.
    const gates = await runPrePublishGates({
      retry: (leave = asTheyAre) => { if (deploySeq === this.deploySeq) void this.handleDeployClick(scope, leave); },
      publishPreflight: () => runPublishPreflightGate(
        publishPreflightStore,
        this.folderPath,
        (occurrence) => eventBus.emit(Events.OPEN_FILE_IN_EDITOR, occurrence),
      ),
      ...removalGateDeps(this.folderPath, commands),
      ...unlinkedGateDeps(this.folderPath, asTheyAre, publishPreflightStore, commands),
      ...membersFilesGateDeps(this.folderPath, publishPreflightStore),
      staleSources: async () => commands.listStaleSources().then((r) => r.status === "ok" ? r.data : null),
      deployConfig: async () => {
        const r = await commands.getDeployConfig();
        if (r.status === "ok") return r.data;
        // Settings that can't be read are not a site with nothing set up: the
        // throw holds the publish instead of asking for an address again.
        this.failDeploy(r.error);
        throw new Error(r.error);
      },
      setupNeeds: async () => {
        const r = await commands.checkPublishSetup(this.folderPath);
        return r.status === "ok" ? r.data : null;
      },
      storeSecret: (plugin, key, value) =>
        commands.setPluginSecret(plugin, key, value).then((r) => r.status === "ok"),
      // The one stack moss has is OnionPress's; a failed `stack` need submits
      // here and the probe re-runs when the bring-up settles.
      startStack: () => startStackDownload("onionpress"),
      runSetupCheck: async (action, values) => {
        const r = await commands.runPublishSetupCheck(this.folderPath, action, values);
        if (r.status === "error") throw new Error(r.error);
        return r.data;
      },
      openOnionPressWizard: () =>
        new OnionPressPublishModal(this.folderPath, {
          deps: buildOnionPressCommands(() => this.folderPath),
        }).open(),
      openFirstPublishModal: (options) => this.openFirstPublishModal(options),
      serverSet: async () => {
        const r = await commands.getServerRows();
        return r.status === "ok" && r.data.server != null;
      },
    }, this.syndicatorsOnly(scope));
    if (gates.stoppedBy) {
      // The gate's sheet decides what happens next.
      this.setNormalState();
      gates.stoppedBy.open();
      return;
    }
    const config = gates.config;

    // Resolve email-send intent (UI-less; the channel icon is the opt-in).
    // When armed, this populates `pendingArticleSend` so the Send modal opens
    // after a successful deploy. It never aborts the deploy.
    await this.resolveEmailSendIntent(config?.deploy_method ?? null, scope);

    this.shipStart(scope);

    try {
      if (this.syndicatorsOnly(scope)) {
        // Website unchecked -- skip deploy, syndicate only using prior URL
        await this.handleSyndicateOnly(deploySeq);
      } else if (config?.deploy_method === "moss") {
        // moss: direct push via seta API (not the plugin system).
        // Syndication runs strictly post-deploy in handleMossDeploy.
        await this.handleMossDeploy(deploySeq);
      } else {
        // Plugin-based deploy (GitHub Pages, etc.). Syndication runs strictly
        // post-deploy (see handleDeployResult) — racing it fetches a not-yet-live
        // URL, which 404s on assets and embeds stale content.
        info("✅ 🚀 [DEPLOY] Calling deploySite...");
        // The backend owns liveness until this returns (SHIP_SEAL_WATCHDOG_MS).
        this.clearShipSealTimer();
        const result = await commands.deploySite();
        // Ownership, asked once for every branch below — as handleMossDeploy does.
        if (this.isSuperseded(deploySeq)) return;
        this.armShipSealWatchdog();
        info(`✅ 🚀 [DEPLOY] Got result: ${JSON.stringify(result)}`);
        if (result.status === "error") {
          error(`Deploy command error: ${result.error}`);
          if (isPublishAlreadyRunning(result.error)) {
            // A second publish was refused because one is already in flight.
            // Nothing shipped, so this ship must be cleared — but NOT painted
            // failed: the publish that is running owns the progress surface,
            // and a red website segment would report ITS deploy as failed
            // while it is still uploading. `abortShip` without the preceding
            // `progressWebsite("failed")` is exactly that distinction — clean
            // up, don't accuse.
            this.abortShip();
            this.setNormalState();
            return;
          }
          this.failDeploy(result.error);
          if (config?.deploy_method === "server") await this.reopenServerSheetIfCheckFails();
          return;
        }
        this.handleDeployResult(result.data, deploySeq);
      }
    } catch (err) {
      // Unexpected error (network failure, etc.). Same ownership rule as every
      // reply path: a throw from a publish the user has left must not paint the
      // site now on screen as failed.
      if (this.isSuperseded(deploySeq)) return;
      const msg = err instanceof Error ? err.message : String(err);
      error(`❌ 🚀 [DEPLOY] Deploy failed unexpectedly: ${msg}`);
      this.failWebsite();
      this.setNormalState();
      // No Blocking toast — the deploy Job's failed state in the panel is the
      // persistent surface. The error detail is logged via error() above.
    }
  }

  /**
   * Handle moss deploy — direct push via seta API.
   * Bypasses the plugin system since moss is not a plugin.
   */
  private async handleMossDeploy(deploySeq: number): Promise<void> {
    info("✅ 🚀 [DEPLOY] Calling push_site (moss)...");
    // The backend owns liveness until this returns (SHIP_SEAL_WATCHDOG_MS).
    this.clearShipSealTimer();
    const result = await this.trackedPush();
    if (this.isSuperseded(deploySeq)) return;
    this.armShipSealWatchdog();

    if (result.status === "error") {
      error(`❌ 🚀 [DEPLOY] push_site failed: ${result.error}`);
      this.failDeploy(result.error);
      return;
    }

    const pushResult = result.data;

    if (pushResult.status === "needs_setup") {
      this.progressWebsite("failed");
      this.setNormalState();
      this.openFirstPublishModal();
      return;
    }
    if (pushResult.status === "sign_in_again") {
      // The run has ended Failed in plain words; signing in is the way on.
      this.progressWebsite("failed");
      this.setNormalState();
      await this.openSignIn(deploySeq);
      return;
    }

    info(`✅ 🚀 [DEPLOY] push_site success: ${pushResult.url}`);
    this.recordPublished();

    // The confirmation is announced by Rust, not built here — a webview
    // reload destroys this invoke's callback, and the deploy then finished
    // with nobody left to report it. Delivery is pull-only via the workspace
    // queue (ping + mount-time drain in app-feedback); nothing to do here.
    // The article-send veto is REGISTERED (resolveEmailSendIntent) and holds
    // at render time.

    // The walk waits for the Live verdict, as OnionPress's does. The
    // watchdog stays armed: this check takes seconds,
    // and a verdict that never comes ends the ship there. The burst runs
    // inside push_site, so its verdict may have landed before this returned:
    // read the stash push_site cleared at its start.
    this.parkForVerdict({ url: pushResult.url, deploySeq, generation: null });
    const stashed = await commands.getPublishVerdict("moss", this.folderPath).catch(() => null);
    if (stashed && !this.isSuperseded(deploySeq)) this.walkOnMossVerdict(stashed);
  }

  /**
   * Every moss push, the Publish button's and the first-publish window's:
   * records the run under the generation it lands, after any first-publish
   * arming has set that run.
   */
  private trackedPush(): ReturnType<typeof commands.pushSite> {
    const pushed = (async () => {
      const result = await commands.pushSite();
      if (result.status === "ok" && result.data.status === "success") {
        await this.firstPublishArmingPromise;
        // The one place a run is recorded; a few are kept, for receipts still queued.
        this.landedGeneration = result.data.generation_id;
        this.landed.set(result.data.generation_id, { scope: this.runScope, newsletter: this.getNewsletterReceiptState(), pictures: null });
        if (this.landed.size > 4) this.landed.delete(this.landed.keys().next().value!);
      }
      return result;
    })();
    const settled = pushed.then(() => {}, () => {});
    this.pushSettled = settled;
    void settled.then(() => { if (this.pushSettled === settled) this.pushSettled = null; });
    return pushed;
  }

  /**
   * The first-publish window's push. The ship its setup started takes the
   * website step from this push as a Publish click does: failed if the push
   * is, otherwise checking until the Live verdict. The email and the copies
   * wait for that verdict.
   */
  private async firstPublishPush(): ReturnType<typeof commands.pushSite> {
    let result: Awaited<ReturnType<typeof commands.pushSite>> | null = null;
    try {
      result = await this.trackedPush();
      return result;
    } finally {
      await this.firstPublishArmingPromise;
      if (this.firstPublishWalk) {
        this.firstPublishWalk = false;
        if (result?.status === "ok" && result.data.status === "success") {
          this.parkForVerdict({ url: result.data.url, deploySeq: this.deploySeq, generation: null });
          const stashed = await commands.getPublishVerdict("moss", this.folderPath).catch(() => null);
          if (stashed) this.walkOnMossVerdict(stashed);
        } else if (result?.status === "ok") {
          this.progressWebsite("failed");
        } else {
          this.failWebsite();
        }
      }
    }
  }

  /**
   * The run a receipt reports, by its generation. Rust queues a moss receipt
   * before its push answers, so an unrecorded generation while a push is out
   * is that push's, answered once it has recorded its run; any other unknown
   * or empty one is no run.
   */
  private runFor(receipt: PublishReceipt): ReceiptRun | null | Promise<ReceiptRun | null> {
    const g = receipt.generation_id;
    const run = this.landed.get(g);
    if (run) return this.receiptRun(run);
    if (!g || !this.pushSettled) return null;
    return this.pushSettled.then(() => {
      const settled = this.landed.get(g);
      return settled ? this.receiptRun(settled) : null;
    });
  }

  private receiptRun({ scope, newsletter, pictures }: RunForReceipt): ReceiptRun {
    const places = scope ? this.placeNames(this.enabledSyndicators(scope)) : [];
    const post = scope?.sourcePath ? postInFolder(this.folderPath, scope.sourcePath) : undefined;
    return { newsletter, copies: places.length ? plannedCopies(places, newsletter !== null, undefined, post) : null, pictures };
  }

  /** The folder's sign-in, sent to the address it was signed in with, or to one the person gives. */
  private async openSignIn(deploySeq: number): Promise<void> {
    const [identity, config, env] = await Promise.all([
      commands.getIdentity().catch(() => null),
      commands.getDeployConfig().catch(() => null),
      commands.getHostingEnvironment(this.folderPath).catch(() => null),
    ]);
    if (this.isSuperseded(deploySeq)) return;
    const email = identity?.status === "ok" ? identity.data?.email ?? null : null;
    const siteUrl = siteAddress(config?.status === "ok" ? config.data : null, env?.site_suffix ?? "") ?? env?.host ?? "";
    new ReverifyConfirmModal({ email, siteUrl }).open();
  }

  /**
   * Handle syndicate-only path (website unchecked, syndicators enabled).
   * Uses the last deployed URL -- does NOT call deploySite().
   */
  private async handleSyndicateOnly(deploySeq: number): Promise<void> {
    const statusResult = await commands.getDeploymentStatus(this.folderPath);
    if (this.isSuperseded(deploySeq)) return;
    if (statusResult.status !== "ok" || !statusResult.data.has_deployment || !statusResult.data.url) {
      // Give-up path: shipStart already armed the ring/seal/shipInProgress
      // before this branch — abort it (not just setNormalState) so the publish
      // button doesn't stay dead and the editor unseals immediately.
      // Correct cachedHasDeployment and surface a degraded
      // notice in the ProgressPanel advisory zone via PUSH_NOTICE (not a toast).
      // The button disables with the same words as its tooltip.
      // Call updateDisabledState() AFTER setNormalState because setNormalState()
      // unconditionally sets button.disabled=false; our call re-corrects it.
      this.abortShip();
      this.cachedHasDeployment = statusResult.status === "ok" ? false : null;
      eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
        task: "deploy:site-live-gate",
        item: null,
        reason: this.noDeploymentReason(),
        severity: "NeedsAction",
        scope: "Remote",
      });
      this.setNormalState();
      this.updateDisabledState();
      return;
    }

    const deployedUrl = statusResult.data.url;

    info(`✅ 🚀 [DEPLOY] Syndicate-only: using previous deployment ${deployedUrl}`);

    this.setSuccessState();

    // Conductor walk, email-then-syndicators. The article is already deployed,
    // so "syndicate + email, don't re-push the site" is a legitimate publish.
    // There is NO website segment on this path (shipStart counts 0 for the
    // website when syndicatorsOnly), so the walk begins at the email leg (if
    // armed); the email terminal then drives the syndicator room. Opening the
    // syndicator BEFORE the email composer (the prior order) clobbered the
    // composer — the bug this whole feature fixes.
    //
    // `viaSyndicateOnly: true` — this path never calls push_site/deploySite, so
    // it never produces a PublishReceipt to hand the email action off from
    // (5.0's exemption); it keeps auto-opening the composer directly.
    // No site push means no receipt from Rust: the run is made here, so the
    // copies' rows and the sheet have a run to land in.
    const run = this.receiptRun({ scope: this.runScope, newsletter: this.getNewsletterReceiptState(), pictures: null });
    startRun(channelOnlyReceipt(deployedUrl, run));
    this.startPostWebsiteWalk(deployedUrl, { viaSyndicateOnly: true });

    this.scheduleNormalState();
  }

  /**
   * Handle deployment result with exhaustive pattern matching
   *
   * Single author: moss owns every status surface; hooks
   * must survive without a UI. A hook describes its outcome as data
   * in `HookResult.toast`; this handler decides how (and whether) it renders.
   */
  private handleDeployResult(data: DeploySiteResult, deploySeq: number): void {
    const { result, receipt } = data;
    info(`✅ 🚀 [DEPLOY] handleDeployResult called with status: ${result.status}`);
    if (this.isSuperseded(deploySeq)) return;
    switch (result.status) {
      case "completed": {
        const { success, message, deployment, toast } = result.result;
        const addresses = deployment?.addresses ?? [];
        info(`✅ 🚀 [DEPLOY] Completed - success: ${success}, message: ${message}`);

        if (success) {
          // Publish = verified live: an OnionPress
          // publish's success moment waits for its verdict, and an indefinite
          // check must never hold the editor read-only, so the editor unseals
          // now and both re-entry gates exempt the checking window.
          const generation = deployment?.metadata?.generation;
          if (deployment?.method === "onionpress" && generation && deployment.url) {
            this.recordPublished();
            this.clearShipSealTimer();
            void info('[ship] emit editor:seal sealed=false reason=verify-defer');
            uiHost.bus.emit('editor:seal', { sealed: false });
            this.verificationPhase = true;
            this.parkForVerdict({ url: deployment.url, deploySeq, generation });
            break;
          }
          this.progressWebsite("success");
          this.setSuccessState();
          this.recordPublished();
          // The receipt owns first-publish address disclosure.
          // A plugin's receipt names no generation; it is this run's, shown now.
          if (receipt) {
            showPublishReceipt(receipt, undefined, this.receiptRun({ scope: this.runScope, newsletter: this.getNewsletterReceiptState(), pictures: null }));
          }
        } else {
          this.failWebsite();
          this.setNormalState();
          error(`❌ 🚀 [DEPLOY] Deploy failed: ${message}`);
        }

        // Single author: `HookResult.toast` is a hook's only outcome-UX
        // channel — data from the plugin (or Rust when no hook ran), rendered
        // here by moss. Absent = deliberate silence: onionpress success defers
        // to the publish-verdict pipeline (its verifying path broke out
        // above); github still SDK-toasts (last un-migrated author) and
        // leaves this null, so rendering on success cannot double-toast it.
        if (toast) {
          const severity = toast.outcome === "success" ? "ShippedDegraded"
            : toast.outcome === "error" ? "Blocking"
            : "NeedsAction";
          const actions = addressToastActions(success ? addresses : [], {
            viewUrl: toast.url,
            onShowAll: () => showPublishedAddresses(this.cachedTargetName, addresses),
          });
          UIUtils.showToast({ what: toast.title, severity }, {
            duration: 5000,
            ...(actions.length ? { actions } : {}),
          } satisfies ToastOptions);
        }

        // Conductor walk after a successful deploy: open the email room first
        // (if armed; plugin-based deploys like GitHub Pages currently fall back
        // to "no email" because emailSendArticle is moss-hosted only — see
        // resolveEmailSendIntent), then the syndicator room. The syndicator
        // room NEVER opens concurrently with the email composer (the clobber
        // this fixes), and syndication never races the deploy — github-pages
        // CDN can take a minute to propagate after `git push`, and racing the
        // upload makes matters fetch a not-yet-live URL (404 on image embeds,
        // missing GIFs in drafts).
        if (success && deployment?.url) {
          this.startPostWebsiteWalk(deployment.url);
        }

        if (success) {
          this.scheduleNormalState();
        }
        break;
      }

      case "no_plugin": {
        // No deploy plugin configured -- show first-publish modal. Give-up path:
        // abort the ship armed by shipStart so the button/seal don't stay stuck.
        this.abortShip();
        this.setNormalState();
        this.openFirstPublishModal();
        break;
      }

      default: {
        // Exhaustive check - TypeScript will error if a case is missing
        const _exhaustive: never = result;
        error(`❌ 🚀 [DEPLOY] Unhandled deploy result: ${JSON.stringify(_exhaustive)}`);
        this.abortShip();
        this.setNormalState();
      }
    }
  }

  /**
   * The `publish-verdict` listener body — the one place the success moment
   * fires for a verifying publish. Four branches:
   * live+walk (the success block), live without walk
   * (toast-only), unreachable (amber settle + terminal advisory), stale
   * (dropped). `checking` (re)starts the advisory narrative.
   *
   * `v.target` names which publish this verdict is about, so a
   * moss-hosted verdict routes to the receipt by target rather than by
   * `v.state` naming one of the four moss-only states (the guard,
   * which missed `live`/`checking` — those two state values are shared with
   * OnionPress, so a moss-hosted `live`/`checking` fell into the branches
   * below, meant for OnionPress alone, by default). Routed before any of
   * those branches, which are OnionPress's and would otherwise misfire for a
   * moss-hosted publish (the landmine step 3's corrected facts name: this
   * function is a 3-branch if-chain, not an exhaustive switch, so a new
   * variant falls through the last `else` by default).
   *
   * The folder filter (a stray verdict for a folder already left behind
   * must not drive this folder's ship-ring, toasts, or Send gate) lives in
   * `subscribePublishVerdict` — this method only ever sees a verdict for the
   * active folder.
   */
  /**
   * Upload landed; the website step pulses "checking" until its verdict
   * (`walkOnVerdict`) and the walk waits for it. The button returns to rest
   * without setNormalState(), which would drop pendingArticleSend.
   */
  private parkForVerdict(walk: NonNullable<DeployHandler["pendingWalk"]>): void {
    this.isDeploying = false;
    this.pendingWalk = walk;
    this.shipRing?.markChecking('site');
    this.button.classList.remove("loading");
    const sendIcon = this.button.querySelector('.moss-publish-icon-send') as HTMLElement;
    const loaderIcon = this.button.querySelector('.moss-publish-icon-loader') as HTMLElement;
    if (sendIcon) sendIcon.style.display = 'block';
    if (loaderIcon) loaderIcon.style.display = 'none';
    this.updateDisabledState();
    reportPublishProgress({ isDeploying: false });
  }

  /**
   * The parked walk's verdict. Live is the website step's end: it goes green
   * and the walk starts (the host checked the pages, so moss need not). Any
   * other verdict settles it amber and skips every step after it: nothing is
   * sent about a site nobody can reach.
   */
  private walkOnVerdict(walk: DeployHandler["pendingWalk"], live: boolean): void {
    this.verificationPhase = false;
    this.pendingWalk = null;
    if (!walk || !this.shipInProgress) return;
    // A first publish with the site unchecked still pushes it, but its ring has no site step to settle.
    const sited = !this.runScope || !this.syndicatorsOnly(this.runScope);
    if (live) {
      if (sited) this.progressWebsite("success");
      this.setSuccessState();
      this.startPostWebsiteWalk(walk.url, { checkPages: false });
      this.scheduleNormalState();
      return;
    }
    if (sited) this.shipRing?.settle("site", "unreachable");
    announceStep(t('publish_run.site_not_answering'));
    this.shipRing?.settleRest("skipped");
    this.pendingArticleSend = null;
    this.finishShipIfComplete();
  }

  /** A moss-hosted verdict: a `publish` one ends a parked walk this ship owns. */
  private walkOnMossVerdict(v: PublishVerdict): void {
    const walk = this.pendingWalk;
    if (v.origin !== "publish" || v.state === "checking" || !walk || walk.generation !== null || walk.deploySeq !== this.deploySeq) return;
    this.walkOnVerdict(walk, v.state === "live");
  }

  private handlePublishVerdict(v: PublishVerdict): void {
    if (v.target === "moss") {
      applyPublishVerdictToReceipt(v);
      this.walkOnMossVerdict(v);
      return;
    }

    if (v.state === "checking") {
      // Fresh grace: a standing terminal advisory from the PREVIOUS generation
      // is cleared here — its diagnosis is answered by the new publish
      // reaching its own check — and the 10s onset starts clean.
      this.verifyBootstrapPct = v.bootstrap_pct;
      this.startVerifyNarrative(Date.now());
      return;
    }

    const walk = this.pendingWalk;
    // Stale verdicts: a verdict for a generation this session no longer owns
    // (superseded republish) must drive nothing — not a walk, not a toast.
    if (walk && (walk.generation !== v.generation || walk.deploySeq !== this.deploySeq)) {
      return;
    }

    if (v.state === "live") {
      this.clearVerifyAdvisory();
      // No pendingWalk (wizard path, relaunch, post-terminal recovery):
      // toast + persistence only — never a room, never a ring call.
      this.walkOnVerdict(walk, true);
      this.toastVerifyLive(v.url);
      return;
    }

    // unreachable — a resting diagnosis, amber, service-not-content.
    this.postTerminalAdvisory(v.http_code);
    this.walkOnVerdict(walk, false);
    this.toastVerifyUnreachable();
  }

  /**
   * (Re)start the checking narrative: clear any standing verify advisory,
   * then post the keyed checking advisory at the 10s rung and re-emit it at
   * 1 Hz (keyed replacement is the panel's update mechanism). `anchorMs` is
   * `Date.now()` on a live transition; `last_deployment_at` on resume — on a
   * resumed check elapsed is already ≥10s, so the advisory posts immediately.
   */
  private startVerifyNarrative(anchorMs: number): void {
    this.stopVerifyTimers();
    eventBus.emit<ClearNoticeEvent>(Events.CLEAR_NOTICE, { task: PUBLISH_VERIFY_ADV_KEY });
    this.verifyAnchorMs = anchorMs;
    const tick = () => this.postCheckingAdvisory();
    const sinceMs = Date.now() - anchorMs;
    if (sinceMs >= PUBLISH_VERIFY_GRACE_MS) {
      tick();
      this.verifyTickerTimer = setInterval(tick, 1_000);
    } else {
      this.verifyGraceTimer = setTimeout(() => {
        this.verifyGraceTimer = null;
        tick();
        this.verifyTickerTimer = setInterval(tick, 1_000);
      }, PUBLISH_VERIFY_GRACE_MS - sinceMs);
    }
  }

  /** One keyed checking emit: rung by elapsed, elapsed as resting text. */
  private postCheckingAdvisory(): void {
    if (this.verifyAnchorMs == null) return;
    const elapsedSecs = Math.floor((Date.now() - this.verifyAnchorMs) / 1000);
    eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
      task: PUBLISH_VERIFY_ADV_KEY,
      item: null,
      reason: checkingReason(elapsedSecs, this.verifyBootstrapPct),
      severity: "ShippedDegraded",
      scope: "Remote",
      sticky: true,
    });
  }

  /**
   * Terminal re-post: the same key swaps to NeedsAction with the diagnosis in
   * the collapsible detail, and the website chip goes amber with it — one
   * writer, two surfaces that cannot disagree, and the chip is the one still on
   * screen once ring and toast are gone. It persists until a later live clears
   * it or a re-publish supersedes it.
   */
  private postTerminalAdvisory(httpCode: string | null): void {
    this.stopVerifyTimers();
    this.settleChannelLamp("website", "unreachable");
    this.verifyAnchorMs = null;
    eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
      task: PUBLISH_VERIFY_ADV_KEY,
      item: null,
      reason: terminalReason(httpCode),
      severity: "NeedsAction",
      scope: "Remote",
      sticky: true,
    });
  }

  /** Stop grace + ticker without touching the advisory itself. */
  private stopVerifyTimers(): void {
    if (this.verifyGraceTimer) {
      clearTimeout(this.verifyGraceTimer);
      this.verifyGraceTimer = null;
    }
    if (this.verifyTickerTimer) {
      clearInterval(this.verifyTickerTimer);
      this.verifyTickerTimer = null;
    }
  }

  /** Advisory gone, chip clear, ticker stopped — the live/supersede clear. */
  private clearVerifyAdvisory(): void {
    this.stopVerifyTimers();
    this.settleChannelLamp("website", "sent");
    this.verifyAnchorMs = null;
    eventBus.emit<ClearNoticeEvent>(Events.CLEAR_NOTICE, { task: PUBLISH_VERIFY_ADV_KEY });
  }

  /**
   * The one success toast — an Ack, not an advisory, with the host as
   * the inline destination link. `awaitAttention` because a checking window
   * routinely outlives the user's attention. Suppressed while the modal owns
   * the id (the wizard renders the same verdict inside itself).
   */
  private toastVerifyLive(url: string): void {
    if (isFeedbackToastSuppressed(ONIONPRESS_DEPLOY_TOAST_ID)) return;
    let host = url;
    try {
      host = new URL(url).host;
    } catch {
      // Keep the raw string — a malformed URL is still a destination label.
    }
    UIUtils.showAck(liveTitle(), {
      id: ONIONPRESS_DEPLOY_TOAST_ID,
      inlineLink: { label: host, url },
      awaitAttention: true,
    } satisfies ToastOptions);
  }

  /**
   * The brief terminal toast: title only, dismissible — the full diagnosis
   * lives in the advisory the amber dot points at. Fires only on the
   * transition (this method is called from the listener, never from drain).
   */
  private toastVerifyUnreachable(): void {
    if (isFeedbackToastSuppressed(ONIONPRESS_DEPLOY_TOAST_ID)) return;
    UIUtils.showToast(
      { what: terminalTitle(), severity: "NeedsAction" },
      { id: ONIONPRESS_DEPLOY_TOAST_ID, duration: 8000 } satisfies ToastOptions,
    );
  }

  /**
   * Resume-owner drain: re-arm the backend slot
   * (idempotent; no-op when nothing derives pending) and repaint resident
   * state — checking posts the advisory with elapsed anchored to
   * `last_deployment_at`; unreachable posts the terminal advisory; live/none
   * post nothing. NO toasts here: toasts announce transitions, a drain
   * repaints resident state.
   *
   * Called from app.ts AFTER initializePreviewSystem (the ProgressPanel's
   * PUSH_NOTICE subscription must exist first — notices are not replayed) and
   * again on folder switch.
   */
  public async drainPublishVerdict(): Promise<void> {
    // Two switches in quick succession leave the first drain still awaiting;
    // the reply belongs to the folder that asked for it.
    const folder = this.folderPath;
    try {
      await commands.resumePublishVerification(folder);
    } catch {
      // Transport failure — the pull below still answers for the current slot.
    }
    // Also feeds the checking narrative's anchor below; unreadable -> "other".
    const r = await commands.getDeployConfig().catch(() => null);
    const cfg: DomainDeploymentConfig | null = r?.status === "ok" ? r.data : null;
    const target = publishTargetForMethod(cfg?.deploy_method);
    let verdict: PublishVerdict | null = null;
    try {
      verdict = await commands.getPublishVerdict(target, folder);
    } catch {
      return;
    }
    if (!verdict || this.destroyed || folder !== this.folderPath) return;
    if (verdict.state === "checking") {
      this.verifyBootstrapPct = verdict.bootstrap_pct;
      let anchorMs = Date.now();
      const at = cfg?.last_deployment_at;
      if (at) {
        const parsed = Date.parse(at);
        if (Number.isFinite(parsed)) anchorMs = parsed;
      }
      if (this.destroyed || folder !== this.folderPath) return;
      this.startVerifyNarrative(anchorMs);
    } else if (verdict.state === "unreachable") {
      this.postTerminalAdvisory(verdict.http_code);
    }
  }

  /**
   * Set button to loading state
   */
  private setLoadingState(): void {
    this.isDeploying = true;
    this.button.classList.add("loading");
    this.button.disabled = true;
    // Move the hover hint into the present tense right away — updateDisabledState
    // reads `isDeploying`, which we just set.
    this.updateDisabledState();

    // Toggle icons: hide send, show loader
    const sendIcon = this.button.querySelector('.moss-publish-icon-send') as HTMLElement;
    const loaderIcon = this.button.querySelector('.moss-publish-icon-loader') as HTMLElement;
    if (sendIcon) sendIcon.style.display = 'none';
    if (loaderIcon) loaderIcon.style.display = 'block';

    reportPublishProgress({
      isDeploying: true,
      status: "in_progress",
    });
  }

  /**
   * Set button to success state
   */
  private setSuccessState(): void {
    this.isDeploying = false;
    this.button.classList.remove("loading");
    this.button.classList.add("success");
    this.button.disabled = false;

    const sendIcon = this.button.querySelector('.moss-publish-icon-send') as HTMLElement;
    const loaderIcon = this.button.querySelector('.moss-publish-icon-loader') as HTMLElement;
    if (sendIcon) sendIcon.style.display = 'block';
    if (loaderIcon) loaderIcon.style.display = 'none';

    reportPublishProgress({
      isDeploying: false,
      status: "success",
    });
  }

  /**
   * Arm the 2s success->normal cooldown timer. Shared by every deploy path's
   * success branch so the timer field is set/cleared in exactly one place.
   */
  private scheduleNormalState(delayMs = 2000): void {
    this.normalStateTimer = setTimeout(() => {
      this.normalStateTimer = null;
      this.setNormalState();
    }, delayMs);
  }

  /**
   * Set button to normal state
   */
  /** The channel whose editor panel this run opened on the press, until its page is up. */
  private pressPanel: string | null = null;

  /** A send that hands its copy to a network's editor opens that panel at once, loading, so the press answers before the build. */
  private openEditorOnPress(scope: PublishScope): void {
    const channel = scope.editors?.find((c) => scope.copiesDue.includes(c));
    if (!channel) return;
    this.pressPanel = channel;
    void commands.openActionPanel(null, placeName(channel), null).catch(() => { this.pressPanel = null; });
  }

  /** The run ended with no editor page in the panel it opened on the press. */
  private closePressPanel(): void {
    if (!this.pressPanel) return;
    this.pressPanel = null;
    void commands.closeActionPanel().catch(() => {});
  }

  private setNormalState(): void {
    if (!this.shipInProgress) this.closePressPanel();
    this.isDeploying = false;
    // NOT cleared here: see `pendingArticleSend`'s doc comment.
    this.button.classList.remove("loading", "success");
    this.button.disabled = false;

    const sendIcon = this.button.querySelector('.moss-publish-icon-send') as HTMLElement;
    const loaderIcon = this.button.querySelector('.moss-publish-icon-loader') as HTMLElement;
    if (sendIcon) sendIcon.style.display = 'block';
    if (loaderIcon) loaderIcon.style.display = 'none';

    // Re-derive disabled + tooltip rather than letting the flat `disabled=false`
    // above stand as the last word: a channel-blocked button must stay disabled
    // (callers had to remember a follow-up call — see the site-live gate), and the
    // hover hint must leave the present tense now that nothing is uploading.
    this.updateDisabledState();

    reportPublishProgress({
      isDeploying: false,
    });
  }

  /**
   * Update folder path (when preview switches content)
   */
  public updateFolderPath(folderPath: string): void {
    // `build-config-changed` also fires when the SAME folder is re-opened with
    // no target file (launcher, recent sites, dock, `moss open <folder>`), and
    // the reset below tears down a live publish. Re-opening the site you are
    // publishing must be a no-op.
    if (folderPath === this.folderPath) return;
    this.folderPath = folderPath;
    resetPublishProgress();
    primePublishPreflight(publishPreflightStore, folderPath);
    // A publish in flight belongs to the folder it started on. Bumping the
    // epoch here is what makes every async path drop its reply instead of
    // filing it against this one.
    this.deploySeq++;
    dropLeftNotice();
    this.cachedHasDeployment = false;
    this.currentTargetPublished = false;
    // The previous folder's verification narrative is not this folder's news:
    // clear the advisory + timers and drop the deferred walk. app.ts calls
    // drainPublishVerdict() after this, which repaints whatever the backend
    // slot still holds for the current publish.
    this.clearVerifyAdvisory();
    this.pendingWalk = null;
    this.verificationPhase = false;
    this.verifyBootstrapPct = null;
    // The previous folder's ring, left spinning over a different site and
    // holding its button disabled. `verificationPhase` is cleared first, as on
    // the supersede path.
    this.abortShip();
    // Its sheet too, open or still due. Forgotten before it closes: a close can skip the email, which may ask for the sheet again.
    forgetRun();
    PublishReceiptModal.getOpen()?.close();
    // The handler is NOT re-constructed on a folder switch, so the previous
    // folder's change set would otherwise stay on screen: its arcs still drawn,
    // its counts still in the tooltip, now describing a different site. If the
    // new folder's first build fails to materialize, no PublishChangeSet is
    // ever emitted and that lie persists for the whole session. Drop it and
    // re-pull; until the answer arrives, showing nothing is the honest state.
    this.changeSet = null;
    this.changedPages = null;
    this.compositionRing?.clear();
    this.updateDisabledState();
    this.refreshDeploymentCache();
    // Per-site: until this lands, `cachedTargetId` still names the previous
    // site's host — what a publish would record and the tooltip would name.
    void this.refreshTargetName();
    void commands.getPublishChangeSet()
      .then((result) => {
        if (result.status === "ok" && !this.changeSet) {
          this.applyChangeSet(result.data);
        }
      })
      .catch(() => { /* no seal for this folder yet; the bus will bring one */ });
  }

  /**
   * The walk after the website is up: website → email (if armed) → networks,
   * one at a time through the single-slot action panel. An armed email waits
   * for the sheet's Review or Skip, unless it was asked for already or there is
   * no sheet (`viaSyndicateOnly`: no push, so no receipt).
   */
  private startPostWebsiteWalk(deployedUrl: string, { viaSyndicateOnly = false, checkPages = true } = {}): void {
    this.shipCopies = { siteUrl: deployedUrl, checkPages };
    if (!viaSyndicateOnly) this.checkRemotePictures(deployedUrl);

    if ((viaSyndicateOnly || this.emailAsked) && this.pendingArticleSend) {
      this.emailAsked = false;
      void this.sendArticleEmail(deployedUrl);
      return;
    }

    if (this.pendingArticleSend) {
      // The author has the turn, so the watchdog waits with them.
      this.clearShipSealTimer();
      announceStep(this.pendingArticleSend.subscriberCount === 1 ? t('publish_run.newsletter_ready_one') : t('publish_run.newsletter_ready', { n: this.pendingArticleSend.subscriberCount }));
      return;
    }

    // swap() does not await the native panel's mount: a cold mount can flash.
    void runPanelSwap(() => this.beginSyndicatorLeg());
  }

  /**
   * Ask the hosts of the pictures the site shows from other sites, now that it
   * is up. It runs beside the walk and never holds it; a picture found gone
   * gets a row on the sheet, which comes back once the walk is over.
   */
  private checkRemotePictures(siteUrl: string): void {
    const seq = this.deploySeq;
    const generation = this.landedGeneration ?? undefined;
    const buildGeneration = publishPreflightStore.snapshot(this.folderPath)?.build_generation;
    if (buildGeneration === undefined) return;
    void commands.checkRemotePictures(this.folderPath, siteUrl).then((report) => {
      if (seq !== this.deploySeq || report.gone.length === 0) return;
      const pictures = { gone: report.gone, buildGeneration };
      // A receipt still queued reads them from its run; a shown one is patched.
      const run = generation === undefined ? undefined : this.landed.get(generation);
      if (run) run.pictures = pictures;
      const shown = updateRunReceipt({ pictures }, generation);
      // During the ship, its end brings the sheet back; after it, a toast offers
      // a shown run's sheet. A queued receipt opens with them itself.
      if (shown && !this.shipInProgress && !sheetOpen()) announcePictures(openRunSheet);
    }, () => { /* a probe that fails marks nothing */ });
  }

  /** The email leg has settled: the networks next, or the ship settles. */
  private afterEmailTerminal(): void {
    this.turnOf(undefined, null);
    // Without copies the site has not answered yet (Skip on a sheet still
    // checking): the walk sends the networks itself once it is Live.
    if (!this.shipInProgress || !this.shipCopies) return;
    if (this.shipSyndicators.length > 0) {
      // A faster cross-fade than the walk's own: this follows the author's Send.
      void runPanelSwap(() => this.beginSyndicatorLeg(), { fadeInMs: 120, fadeOutMs: 160 });
      return;
    }
    this.beginSyndicatorLeg();
  }

  /**
   * Send the post's copies now that the slot is free: one `send_copies` covers
   * every channel. Rows update as each copy goes, and the ring settles one
   * segment per channel from its copies' outcomes. Only this publish's post is
   * sent; other posts wait for their own publish. The send may outlive the
   * ship: a slow network never holds a publish.
   */
  private beginSyndicatorLeg(): void {
    const copies = this.shipCopies;
    const platforms = this.shipSyndicators;
    this.shipCopies = null;
    this.shipSyndicators = [];
    const tookPanel = this.emailTookPanel;
    const scope = this.runScope;
    const source = this.runSource();
    this.skipped.clear();
    const due = (c: string) => !this.skipped.has(c) && !!scope?.copiesDue.includes(c);
    // What a channel with no answer reads as once the send is over: a due copy with an edit that isn't live waits for the site, any other was not sent.
    const noRecord = (c: string): NoAnswer => !scope || !due(c) || !this.syndicatorsOnly(scope) ? 'skipped' : scope.edited ? 'needs-site' : 'held';
    if (!this.shipInProgress || platforms.length === 0 || !copies || !source) {
      // No post shipped: its channels' segments end with nothing sent.
      if (this.shipInProgress) for (const p of platforms) this.skipSegment(p);
      this.finishShipIfComplete();
      returnRunSheet(false);
      return;
    }
    this.armShipSealWatchdog();
    announceStep(t('publish_run.posting_to', { names: andList(this.placeNames(platforms).map(([, n]) => n)) }));
    const seq = this.deploySeq;
    // The sheet records what the send did even after the watchdog ended the ship.
    const note = (sent: CopiesAnswer, noAnswer = noRecord) => { 
      const answered = (p: string) => this.skipped.has(p) || !Array.isArray(sent) || sent.some((s) => s.channel === p);
      if (seq === this.deploySeq) this.noteNetworks(scope?.left ? platforms.filter(answered) : platforms, sent, source, noAnswer);
    };
    const told: Sent[] = [];
    const send = scope?.left || scope?.byName ? sendLeft(platforms, this.skipped, () => seq === this.deploySeq && this.shipInProgress) : sendCopies;
    void send(this.folderPath, copies.siteUrl, copies.checkPages, { only_source: source, only_channel: null, retry: [...(scope?.retry ?? [])] }, (s) => {
      told.push(s);
      note(withoutSkipped(told, this.skipped), (c) => (due(c) ? 'waiting' : 'skipped'));
      if (seq !== this.deploySeq) return;
      // Found published by the look after the run, so its chip is read again.
      if (!this.shipInProgress) return window.mossPublicationManager?.refreshChannels();
      // A page in the panel is the author's turn, so the watchdog waits with them.
      const latest = new Map(told.map((x) => [x.channel, x.outcome]));
      const open = platforms.find((p) => latest.get(p) === 'open');
      if (open) this.pressPanel = null;
      this.turnOf(open, source);
      if (open) this.clearShipSealTimer();
      else if (s.outcome !== 'sending') this.armShipSealWatchdog();
    }).then((answer) => withoutSkipped(answer, this.skipped)).then((sent) => {
      note(sent);
      this.closePressPanel();
      this.turnOf(undefined, source);
      if (typeof window !== 'undefined') window.mossPublicationManager?.refreshChannels();
      const left = Array.isArray(sent) ? platforms.filter((p) => sent.some((s) => s.channel === p && s.outcome === 'held' && s.why === 'stopped')) : [];
      if (seq === this.deploySeq) noticeLeft(this.placeNames(left), () => this.goOn(left, copies), sheetOpen);
      if (seq !== this.deploySeq || !this.shipInProgress) return;
      for (const platform of platforms) {
        const terminal = channelOutcome(copyFromSent(platform, platform, sent, noRecord(platform)));
        this.shipRing?.settle(platform, terminal);
        announceCopy(platform, terminal);
      }
      this.finishShipIfComplete();
      this.sheetDue = { tookPanel };
      void this.returnDueSheet();
    });
  }

  /** Bring the ended send's sheet back, never over a channel's open page: that page's close asks again. */
  private async returnDueSheet(): Promise<void> {
    if (!this.sheetDue) return;
    const panelOpen = await commands.browserPanelOpen().catch(() => null);
    if (panelOpen || this.destroyed || !this.sheetDue) return;
    const { tookPanel } = this.sheetDue;
    this.sheetDue = null;
    returnRunSheet(tookPanel, true);
  }

  /** Continue on the notice: the channels a stop left, or Publish again where the newsletter came first and none was begun. */
  private goOn(left?: string[], copies?: ShipCopies): void {
    PublishReceiptModal.getOpen()?.stepAside();
    if (!left || !copies || !this.runScope || this.publishBusy()) return this.clickHandler();
    // The rail may have changed since the stop; another page's rail says nothing about this post.
    const still = this.page.sourcePath === this.runScope.sourcePath ? left.filter((p) => this.page.platforms.includes(p)) : left;
    if (still.length === 0) return;
    this.pendingArticleSend = null;
    this.shipStart({ ...this.runScope, platforms: still, copiesDue: still, left: true });
    this.shipCopies = copies;
    this.beginSyndicatorLeg();
  }

  private runSource(): string | null {
    return this.runScope?.sourcePath ? postInFolder(this.folderPath, this.runScope.sourcePath) : null;
  }

  private noteNetworks(platforms: string[], sent: CopiesAnswer, source: string, noRecord: (c: string) => NoAnswer = () => 'skipped'): void {
    if (platforms.length > 0) noteCopies({ kind: 'new', post: source, copies: this.placeNames(platforms).map(([c, n]) => ({ ...copyFromSent(c, n, sent, noRecord(c), this.runScope?.retry?.includes(c)), ...(this.page.asking?.some((a) => a.channel === c && a.signedOut) ? { signedOut: true } : {}) })) });
  }

  private skipSegment(place: string): void {
    this.shipRing?.settle(place, 'skipped');
  }

  /** The place waiting for the author: the button opens the sheet, and a network's page (`source`, its post) has Skip in the panel bar. */
  private turnOf(place: string | undefined, source: string | null): void {
    const changed = this.openPlace !== place;
    this.openPlace = place;
    setPanelSkip(place && source ? { name: placeName(place), skip: () => this.skipPlace(source, place), published: () => this.publishedPlace(source, place) } : null);
    if (changed) this.updateDisabledState();
  }

  private skipPlace(source: string, place: string): void {
    this.skipped.add(place);
    const failed = () => {
      this.skipped.delete(place);
      if (this.openPlace === place) this.turnOf(place, source);
      UIUtils.showToast({ what: t('pubmgr.channel.save_failed'), severity: 'Blocking' });
    };
    skipCopy(this.folderPath, source, place).then((r) => { if (r.status === 'ok') window.mossPublicationManager?.refreshChannels(); else failed(); }, failed);
  }

  /** The author says the page open for `place` is published: its copy is recorded as posted and the send goes on. */
  private publishedPlace(source: string, place: string): void {
    const failed = () => { if (this.openPlace === place) this.turnOf(place, source); UIUtils.showToast({ what: t('pubmgr.channel.save_failed'), severity: 'Blocking' }); };
    confirmCopy(place).then((r) => { if (r.status !== 'ok') failed(); }, failed);
  }

  /** The newsletter's composer was shut unsent: the run ends before the networks. */
  private stopAfterEmail(): void {
    const networks = this.shipSyndicators;
    this.turnOf(undefined, null);
    const source = this.runSource();
    for (const p of networks) this.skipSegment(p);
    this.shipRing?.settle('email', 'skipped');
    noteEmail({ kind: 'stopped' });
    if (source) this.noteNetworks(networks, networks.map((channel) => ({ source_path: source, channel, outcome: 'held', why: 'stopped', reason: '' })), source);
    this.finishShipIfComplete();
    noticeLeft(this.placeNames(['email', ...networks]), () => this.goOn(), sheetOpen);
  }

  private placeNames(platforms: string[]): Array<[string, string]> {
    return platforms.map((p) => [p, placeName(p)]);
  }

  /**
   * The website's or newsletter's last send, which no record keeps: a failure
   * leaves the amber mark, and the next attempt takes it off. `unreachable`
   * counts as one.
   */
  private settleChannelLamp(platform: 'website' | 'email', outcome: SegmentOutcome): void {
    // No window in the DOM-free test lane, where a deploy timer can still fire.
    if (typeof window === 'undefined') return;
    const rail = window.mossPublicationManager;
    if (outcome === 'failed' || outcome === 'unreachable') rail?.setChannelError(platform, outcome);
    else rail?.clearChannelError(platform);
  }

  /**
   * Resolve whether email should be sent for this publish — UI-less.
   * The per-article channel icon is the sole opt-in; there is NO pre-deploy
   * dialog and this NEVER aborts the deploy. When armed, it populates
   * `pendingArticleSend` so the post-deploy Send modal opens.
   *
   * seta-hosted only: a non-"moss" deploy method never arms (the Send modal
   * dispatches via seta; Buttondown email-on-publish is unsupported).
   * Armed default:
   *   - already emailed -> false, whatever the icon says;
   *   - icon toggled    -> getEmailIconState;
   *   - icon untouched  -> isBuiltinChannelInstalled('email').
   *
   * An armed intent then pulls the server's subscriber list (bounded, best
   * effort) before counting. A post whose list has nobody on it still opens
   * the composer, which shows the zero and lets the author pick another list.
   */
  private async resolveEmailSendIntent(
    deployMethod: string | null,
    scope: PublishScope,
  ): Promise<{ armed: boolean }> {
    if (deployMethod !== "moss") {
      return { armed: false };
    }
    if (!scope.platforms.includes("email") || !scope.onArticle) {
      return { armed: false };
    }

    // Email is best-effort and must NEVER abort the deploy: any command failure
    // here resolves to "not armed" rather than throwing out of handleDeployClick
    // (which awaits this OUTSIDE its try/catch).
    try {
      let defaultSubject = "New post";
      let defaultPreview = "";
      let articleId: string | null = null;
      // The navigation resolved the source; re-deriving it from the preview URL
      // broke on the live preview origin and translated folder names.
      const sourcePath = scope.sourcePath;
      if (!sourcePath) {
        void info('[email-intent] not armed: no article source path');
        return { armed: false };
      }
      const result = await commands.getArticleEmailDefaults(this.folderPath, sourcePath);
      if (result.status === "ok") {
        if (result.data.draft) {
          void info('[email-intent] not armed: the page is a draft, which the site does not show');
          eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
            task: "deploy:email-draft",
            item: null,
            reason: t('deploy_toast.draft_not_emailed'),
            severity: "NeedsAction",
            scope: "Remote",
          });
          return { armed: false };
        }
        defaultSubject = result.data.title;
        defaultPreview = result.data.preview;
        articleId = result.data.article_path;
      }
      if (!articleId) {
        void info('[email-intent] not armed: no article email defaults');
        return { armed: false };
      }

      // Armed determination FIRST (faithful to the removed flyout — see method
      // doc), so the subscriber pull + zero-subscriber notice below run only
      // when the composer would actually open.
      let armed: boolean;
      const sentRes = await commands.emailGetSendRecord(this.folderPath, articleId);
      // Same rule as the send path: only an in-flight record may be resumed.
      if (sentRes.status === "ok" && sentRes.data != null && sentRes.data.status !== "in_flight") {
        armed = false;
        void info('[email-intent] not armed: already emailed');
      } else if (hasEmailIconState(articleId)) {
        armed = getEmailIconState(articleId);
        if (!armed) void info('[email-intent] not armed: icon explicitly off');
      } else {
        const installedRes = await commands.isBuiltinChannelInstalled("email");
        armed = installedRes.status === "ok" ? installedRes.data : false;
        if (!armed) void info('[email-intent] not armed: email channel not installed');
      }
      if (!armed) {
        return { armed: false };
      }

      // The local list lags form sign-ups on the server, so pull before counting.
      await pullSubscribers(this.folderPath);
      const audience = await postAudience(this.folderPath, articleId);
      if (!audience) {
        void info('[email-intent] not armed: the subscriber list could not be read');
        return { armed: false };
      }
      const { count: subscriberCount, scope: articleScope } = audience;
      this.pendingArticleSend = {
        articleId,
        articleScope,
        title: defaultSubject,
        preview: defaultPreview,
        subscriberCount,
      };
      return { armed: true };
    } catch (e) {
      error(`Deploy email-intent resolve failed: ${e instanceof Error ? e.message : String(e)}`);
      return { armed: false };
    }
  }

  /**
   * The receipt's `newsletter` sub-object, read by the render call site and
   * patched onto the Rust-built `PublishReceipt` — Rust never learns about
   * armed state, since `push_site()` takes no article-scoped params (design
   * decision, step 5 "Decisions before dispatch"). Null when this publish
   * never armed an email send.
   */
  public getNewsletterReceiptState(): PublishReceiptNewsletter | null {
    if (!this.pendingArticleSend) return null;
    return { armed: true, subscribers: this.pendingArticleSend.subscriberCount };
  }

  private shipStart(scope: PublishScope): void {
    // Begin the ship: one ring segment per armed channel (website +
    // email-if-armed + each syndicator) + seal the markdown editor ("the post
    // is shipping").
    this.shipSyndicators = this.enabledSyndicators(scope);
    this.runScope = scope;
    this.sheetDue = null;
    this.emailAsked = false;
    const steps = [
      ...(this.syndicatorsOnly(scope) ? [] : ["site"]),
      ...(this.pendingArticleSend ? ["email"] : []),
      ...this.shipSyndicators,
    ];
    // Nothing to ship-track (e.g. syndicators-only with no email) → don't seal
    // or show a ring that would never advance and never unseal.
    if (steps.length === 0) return;
    this.shipInProgress = true;
    this.emailTookPanel = false;
    if (!scope.left) forgetRun();
    // The two rings share one circle: clear the resting composition BEFORE
    // ShipRing draws, or both paint the same orbit and read as one smeared arc.
    this.compositionRing?.clear();
    this.shipRing?.setSegments(steps.length, steps);
    this.shipRingMounted = true;
    // Amber records "the LAST attempt failed", so it must not outlive the
    // attempt that supersedes it. It comes back if this ship fails too.
    for (const p of ['website', 'email'] as const) if (scope.platforms.includes(p)) this.settleChannelLamp(p, 'pending');
    // Seal the markdown editor for the whole ship. The editor webview is a
    // no-op if it is hidden or has been replaced by the email composer — the
    // seal event is safe to emit unconditionally. The composer seals its own
    // input during its in-flight send independently of this ship-level seal.
    // Log every seal/unseal emit with a reason so the
    // cross-webview pairing is auditable from moss.log (a seal with no matching
    // unseal is the prime cause of a stuck non-editable editor).
    void info('[ship] emit editor:seal sealed=true reason=ship-start');
    uiHost.bus.emit('editor:seal', { sealed: true });
    // Safety: force-unseal + clear the ring if the ship hangs (a send that
    // never completes, a closed editor, a dropped event) so the editor can
    // never get stuck read-only. Cleared on finish/abort (SHIP_SEAL_WATCHDOG_MS).
    this.armShipSealWatchdog();
  }

  /**
   * Settle a failed deploy. Only an expired trial gets a toast; every other
   * failure is already a persistent row in the panel's deploy Job, and its
   * detail is in the log.
   */
  private failDeploy(errorText: string): void {
    this.failWebsite();
    this.setNormalState();
    if (!errorText.includes("subscription_expired")) return;
    UIUtils.showToast({ what: t('deployment.trial.expired'), severity: "NeedsAction" }, {
      persistent: true,
    } satisfies ToastOptions);
  }

  /** The upload failed; Settings says so until the next publish. A redirect to setup or sign-in is not a failure. */
  private failWebsite(): void {
    this.progressWebsite("failed");
    reportPublishProgress({ isDeploying: false, status: "error" });
  }

  /** Mark the website phase done; idempotent if no progress card mounted. */
  private progressWebsite(status: "success" | "failed"): void {
    // Without this a failed deploy left the chip on the ring, indistinguishable
    // from a site with edits waiting.
    this.settleChannelLamp("website", status === "failed" ? "failed" : "sent");
    if (status === "success") {
      this.shipRing?.settle("site", "sent");
      announceStep(t('publish_run.site_live'));
      // A website-only ship has no later step to finish it.
      this.finishShipIfComplete();
    } else if (status === "failed") {
      // A syndicators-only ship has no site step, so this paints nothing.
      this.shipRing?.settle("site", "failed");
      announceStep(t('publish_run.site_failed'));
      this.abortShip(true); // nothing else is sent; the red notch drains first
    }
  }

  /** All ship segments accounted for → unseal the editor + settle the ring. */
  private finishShipIfComplete(): void {
    if (!this.shipRing?.isComplete()) return;
    // More than one step may find the ring complete; the unseal fires once.
    if (!this.shipInProgress) return;
    this.shipInProgress = false;
    this.closePressPanel();
    this.clearShipSealTimer();
    // A walk that never ran must not run later — live-after-finish is
    // structurally toast-only.
    this.pendingWalk = null;
    this.shipSyndicators = [];
    this.shipCopies = null;
    // Unseal immediately, before the ring finishes draining.
    void info('[ship] emit editor:seal sealed=false reason=ship-finish');
    uiHost.bus.emit('editor:seal', { sealed: false });
    this.shipRing?.afterDrain(() => {
      this.shipRing?.reset();
      this.shipRingMounted = false;
      // Hand the circle back, painting whatever the backend last said. Nothing
      // is decided here and nothing is invented: `record_landed` recomputes the
      // change set from the publish record and the live manifest the moment the
      // commit returns, so by now `this.changeSet` is the post-publish answer —
      // empty when the publish shipped everything, and the true remainder when
      // the author edited while it was uploading.
      if (this.changeSet) this.compositionRing?.set(this.changeSet);
      this.updateDisabledState();
    });
  }

  /** Abort the ship (deploy failed / safety timeout) — unseal + clear now; `drain` keeps a painted failure up for the drain. */
  private abortShip(drain = false): void {
    // Guard against a second call (e.g. if the watchdog fires after an explicit
    // abort). Idempotent: unseal fires exactly once per ship.
    if (!this.shipInProgress) return;
    this.shipInProgress = false;
    this.clearShipSealTimer();
    // An aborted ship's deferred walk dies with it (verificationPhase is
    // the caller's to clear — the supersede path clears it before this runs;
    // the watchdog can't reach here mid-verification because the defer
    // branch cleared it).
    this.pendingWalk = null;
    // Settle every syndicator lamp the ship lit — the success path does this in
    // beginSyndicatorLeg's send, the abort path bypasses it. 'skipped', not
    // 'failed': these channels never errored, they were never started or were
    // interrupted mid-wait, so no amber is earned and they fall back to the
    // resting ring. The website segment's own 'failed' (shipRing) is untouched.
    this.shipSyndicators = [];
    this.shipCopies = null;
    void info('[ship] emit editor:seal sealed=false reason=ship-abort');
    uiHost.bus.emit('editor:seal', { sealed: false });
    this.shipRingMounted = false;
    // The publish did NOT land, so `this.changeSet` is still the pre-publish
    // answer, which is right: the work is still pending.
    const toRest = () => {
      this.shipRing?.reset();
      if (this.changeSet) this.compositionRing?.set(this.changeSet);
    };
    if (drain && this.shipRing) this.shipRing.afterDrain(toRest);
    else toRest();
    // MANDATORY: the disabled state derives from `shipRingMounted`, and this is
    // the only place clearing it with no repaint after — the watchdog reaches
    // here without a setNormalState(), so the button would stay disabled with
    // its "…uploading" tooltip until some unrelated event relabelled it.
    this.updateDisabledState();
  }

  private clearShipSealTimer(): void {
    if (this.shipSealTimer) {
      clearTimeout(this.shipSealTimer);
      this.shipSealTimer = null;
    }
  }

  /** Arm the ship-seal watchdog: at `shipStart`, and when an awaited publish call returns. */
  private armShipSealWatchdog(): void {
    this.clearShipSealTimer();
    this.shipSealTimer = setTimeout(() => this.abortShip(), SHIP_SEAL_WATCHDOG_MS);
  }

  /**
   * Send the article-id-based email after a successful deploy.
   */
  private async sendArticleEmail(deployedUrl: string): Promise<void> {
    const ctx = this.pendingArticleSend;
    if (!ctx) return;
    // The swap covers the native panel mount, so the occupant changes behind the dip.
    await runPanelSwap(async () => {
      // Its 'email-send-result' event resolves this card.
      const opened = await openEmailComposerPanel(ctx.articleId, deployedUrl);
      if (!opened) {
        // The room never mounted: the author kept unsaved changes, or no panel
        // is registered. Without this the ship would wait out the watchdog.
        this.skipReceiptEmail();
      } else {
        // The author composes at their own pace, so the watchdog rests.
        this.pendingArticleSend = null;
        this.emailTookPanel = true;
        this.clearShipSealTimer();
        noteEmail({ kind: 'open' });
        this.turnOf('email', null);
      }
    });
  }

  /**
   * The sheet's Review email: opens the composer at the address the walk
   * captured, or, while the site is still checking, once it is Live.
   */
  public async sendReceiptEmail(): Promise<void> {
    const url = this.shipCopies?.siteUrl;
    if (!url) {
      if (this.pendingArticleSend) this.emailAsked = true;
      return;
    }
    await this.sendArticleEmail(url);
  }

  /** No email goes and the walk goes on. `skipped` is the post whose author chose that, which turns its chip off. */
  public skipReceiptEmail(skipped?: string): void {
    if (skipped) window.mossPublicationManager?.skipEmail(skipped);
    this.pendingArticleSend = null;
    noteEmail({ kind: 'skipped' });
    this.shipRing?.settle('email', 'skipped');
    this.afterEmailTerminal();
  }

  /**
   * Adopt a new change set: redraw the resting ring and relabel the button.
   *
   * Suppressed while a ship is in flight — ShipRing owns the circle then, and
   * a seal landing mid-publish would otherwise draw the resting ring over it.
   * The value is still stored, so the ring is correct as soon as the ship ends.
   */
  private applyChangeSet(cs: ChangeSet): void {
    const counts = toCompositionCounts(cs);
    this.changeSet = counts;
    this.changedPages = cs.classified && !cs.pending ? new Set(cs.pages.map((p) => p.source_path)) : null;
    // Gate on the RING, not on `shipInProgress`: the latter clears as soon as
    // the last channel settles, but the ship ring stays mounted for another
    // 1200ms. A seal landing in that window would paint the resting arcs over
    // the still-visible ship arcs on the same circle.
    // The suppression is a RENDER mutex and nothing more: the value is always
    // stored, and the ring repaints from it the moment the circle is free (see
    // `finishShipIfComplete` / `abortShip`). Deciding anything here about
    // whether a set is "fresh enough to survive the publish" is what four
    // previous fixes tried; the backend now recomputes at publish-landed, so
    // the newest set to arrive is simply the true one.
    if (!this.shipRingMounted) {
      this.compositionRing?.set(counts);
    }
    this.updateDisabledState();
  }

  /**
   * Has a newer publish — or a folder switch — taken ownership since this one
   * started? Then the button returns to normal (what is on screen is not what
   * was uploading) and nothing is recorded against it.
   */
  private isSuperseded(deploySeq: number): boolean {
    if (deploySeq === this.deploySeq) return false;
    info("✅ 🚀 [DEPLOY] reply superseded by a newer publish or a folder switch — dropping");
    this.setNormalState();
    return true;
  }

  /** This site has just landed on the current target: both facts, together. */
  private recordPublished(): void {
    this.cachedHasDeployment = true;
    this.currentTargetPublished = true;
  }

  /**
   * Re-read the chosen deploy target's display name. A failure leaves the
   * previous name in place rather than blanking it — this is a label, not a
   * decision anything is made on.
   */
  private async refreshTargetName(): Promise<void> {
    const folder = this.folderPath;
    try {
      const res = await commands.getDeployTargets();
      if (this.destroyed || folder !== this.folderPath || res.status !== 'ok') return;
      const current = res.data.current ?? 'moss';
      const match = res.data.targets.find((tgt) => tgt.id === current);
      // Same reply as the id, so the two can never describe different sites.
      this.currentTargetPublished = match?.published ?? false;
      if (match) {
        this.cachedTargetId = current;
        this.cachedTargetName = match.name;
      }
      this.updateDisabledState();
    } catch {
      // Offline or command unavailable — keep whatever we had.
    }
  }

  /**
   * Tell the rail what the last publish left, which only the change set says.
   * The site counts as current only on a confident yes, never mid-ship, without
   * a deployment or without a classified record. `isNothingToPublish` is shared
   * with the button's tooltip, so the mark and the sentence cannot disagree.
   */
  private syncSite(): void {
    if (typeof window === 'undefined') return;
    const current =
      !this.isDeploying && !this.shipRingMounted && this.cachedHasDeployment === true &&
      this.changeSet !== null && isNothingToPublish(this.changeSet);
    window.mossPublicationManager?.setSite(current, this.changedPages);
  }

  /** Why a publish to channels alone cannot start. */
  private noDeploymentReason(): string {
    return t(this.cachedHasDeployment === null ? 'deploy_toast.settings_unreadable' : 'deploy_toast.publish_site_first');
  }

  /** Update disabled state based on selected deploy channels */
  public updateDisabledState(): void {
    this.syncSite();
    const inFlight = this.isDeploying || (this.shipRingMounted && !this.verificationPhase);
    if (applyPublishWait(this.button, inFlight)) return;
    const { platforms, asking = [] } = this.page;

    if (!platforms.length && !asking.length) {
      this.button.disabled = true;
      this.button.setAttribute('data-tooltip', t(this.page.anyOn ? 'changeset.nothing' : 'deploy_toast.no_channel_selected'));
      return;
    }

    if (this.syndicatorsOnly() && !this.cachedHasDeployment) {
      this.button.disabled = true;
      this.button.setAttribute('data-tooltip', this.noDeploymentReason());
      return;
    }

    // A publish in flight outranks the change set: "what is happening now" beats
    // "what would publishing do". `inFlight` reads the ring, not `isDeploying`,
    // which clears while the ring drains; the verification window is exempt so
    // a re-publish stays clickable during an outage.
    if (inFlight && this.openPlace) {
      this.button.disabled = false;
      this.button.setAttribute('data-tooltip', t('publish_run.publishing_to', { name: placeName(this.openPlace) }));
      return;
    }

    if (inFlight) {
      this.button.disabled = true;
      // A live stream with no set is still worth a sentence — that is the
      // no-local-record case, where the forecast never existed.
      if (this.changeSet || this.uploadCounts) {
        this.button.setAttribute(
          'data-tooltip',
          formatUploadingTooltip(this.changeSet ?? EMPTY_COUNTS, this.uploadCounts),
        );
      }
      return;
    }

    this.button.disabled = false;
    // The enabled button's tooltip is the change set, which has an honest
    // sentence in every shape; with none yet the attribute is removed.
    if (!platforms.length) {
      const signedOut = asking.filter((a) => a.signedOut).map((a) => placeName(a.channel));
      this.button.setAttribute('data-tooltip', [
        ...(signedOut.length ? [t('copies.held.signed_out', { name: andList(signedOut) })] : []),
        ...asking.filter((a) => !a.signedOut).map((a) => a.failed ? failedTooltip(placeName(a.channel), a.failed) : lampTooltip(placeName(a.channel), 'attention')),
      ].join(' · '));
    } else if (this.changeSet) {
      // `cachedHasDeployment` is the only signal that separates "never
      // published" from "published, but not from THIS machine" — it derives
      // from `last_deployment_url` in config.toml, which travels with the site
      // folder. Without it the degraded line says "First publish" to someone
      // publishing their site for the twentieth time from a second laptop.
      // A site with nothing new can still have copies to send: say those, never "Nothing to publish".
      const copiesOnly = this.page.copiesDue.length > 0 && (!this.websiteEnabled || isNothingToPublish(this.changeSet));
      // With the site left out while the folder is ahead of it, a copy still says what the live page says.
      const behind = !this.websiteEnabled && this.changeSet.classified && !isNothingToPublish(this.changeSet);
      const places = copiesOnly ? this.page.copiesDue : this.enabledSyndicators();
      this.button.setAttribute(
        'data-tooltip',
        copiesOnly || behind && places.length > 0
          ? t(behind ? 'changeset.copies_published' : 'changeset.copies_due', { places: andList(places.map(placeName)) })
          : formatChangeSetTooltip(this.changeSet, this.cachedHasDeployment !== false, this.cachedTargetName),
      );
    } else {
      this.button.removeAttribute('data-tooltip');
    }
  }

  /**
   * Cleanup resources
   */
  public destroy(): void {
    this.destroyed = true;
    for (const un of this.listeners.splice(0)) un();
    if (this.targetChangedHandler) {
      document.removeEventListener(DEPLOY_TARGET_CHANGED, this.targetChangedHandler);
      this.targetChangedHandler = null;
    }
    this.unsubscribe?.();
    this.unsubscribe = null;
    this.unsubscribeFirstPublish?.();
    this.unsubscribeFirstPublish = null;
    this.unlistenPublishVerdict?.();
    this.unlistenPublishVerdict = null;
    // Timers only — no CLEAR_NOTICE: the panel's own destroy() drops the
    // advisory store wholesale, and a teardown is not a verdict.
    this.stopVerifyTimers();
    if (this.normalStateTimer) {
      clearTimeout(this.normalStateTimer);
      this.normalStateTimer = null;
    }
    // The locale closure captures `this`; leaving it subscribed would keep a
    // destroyed handler alive and relabel a detached button on every switch.
    this.unsubscribeLocale?.();
    this.unsubscribeLocale = null;
    this.compositionRing?.clear();
    this.compositionRing = null;
    // If torn down mid-ship, release the seal BEFORE cancelling its safety timer,
    // otherwise the editor would be left read-only with no remaining rescue.
    if (this.shipInProgress) {
      this.shipInProgress = false;
      void info('[ship] emit editor:seal sealed=false reason=teardown-mid-ship');
      uiHost.bus.emit('editor:seal', { sealed: false });
    }
    this.clearShipSealTimer();
    this.button.removeEventListener("click", this.clickHandler);
  }
}
