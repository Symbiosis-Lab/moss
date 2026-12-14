/**
 * FirstPublishModal — first-time publishing to moss hosting.
 *
 * NOT a wizard. One surface (`publish-form.ts`) that grows through four
 * phases; the modal owns the network, the polling and the phase decisions,
 * the form renders them:
 *
 *   email ──send link──▶ awaiting ──verified──▶ site ──publish──▶ publishing ──▶ receipt
 *
 * `bounced` and `expired` are NOT phases — they are `email` plus an error
 * notice, because that is exactly what they are for the user: back at the
 * address field, with a reason.
 *
 * Extends BaseModal for backdrop, escape-to-close, and focus trapping.
 */

import { BaseModal } from "@symbiosis-lab/moss-ui/ui/shared/ui/base-modal";
import { commands } from "../../bindings";
import { openServerSheet, serverRowsCommands, type ServerSheet } from "../../settings/sections/deployment/server-rows";
import { DEPLOY_TARGET_CHANGED } from "../../settings/sections/deployment/host-row";
import { UIUtils } from "../../app";
import {
  eventBus,
  Events,
  type FirstPublishCompleteEvent,
} from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import {
  slugify,
  domainToSiteId,
  RESERVED_SITE_IDS,
} from "./site-id-setup";
import {
  renderPublishForm,
  type Phase,
  type Notice,
  type PublishFormHandle,
} from "./publish-form";

/** The host's name, and production's address suffix until getHostingEnvironment() answers. */
const DEFAULT_HOST = "seta";
const DEFAULT_SUBDOMAIN_SUFFIX = ".mosspub.page";

/**
 * How long the opening surface may stay in `resolving` (no CTA, no focus) while
 * the identity reconcile runs. Long enough that the common local-cache answer
 * lands first and the user never sees a CTA appear; short enough that a slow or
 * offline `whoami` (5s timeout) can never leave the modal unusable and its
 * focus trap unarmed.
 */
const RESOLVE_GRACE_MS = 600;

import {
  requestVerification,
  pollVerification,
  type VerifyPoller,
} from "../../shared/ui/email-verify";

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

import { showPublishReceipt, awaitReceiptArming, type PublishReceipt } from "./publish-receipt";
import { folderName } from "../folder-trust/folder-trust";

/**
 * Turns a successful `push_site` into the receipt this surface hands off to.
 * To be replaced by a Rust-assembled `PublishReceipt` carrying real page counts, a
 * real Live verdict and a real `generation_id` — until then this is the only
 * receipt this surface can build, and it is always a first publish to moss
 * hosting.
 */
let firstPublishPush: () => ReturnType<typeof commands.pushSite> = () => commands.pushSite();

/** The deploy handler routes this window's push through its own, which records the run its receipt reports. */
export function routeFirstPublishPush(push: typeof firstPublishPush): void {
  firstPublishPush = push;
}

function buildFirstPublishReceipt(data: {
  url: string;
  files_uploaded: number;
  files_removed: number;
  generation_id: string;
}): PublishReceipt {
  // Same trim chain as `PublishReceipt::from_moss_push`
  // (`feedback_router.rs`'s `deploy_success_toast`, the source it mirrors):
  // strip a scheme, then cut at the first `/` or `?`.
  const host = data.url
    .replace(/^https?:\/\//, "")
    .split(/[/?]/, 1)[0];
  return {
    target: "moss",
    url: data.url,
    host,
    first_publish: true,
    generation_id: data.generation_id,
    uploaded: {
      files_uploaded: data.files_uploaded,
      files_removed: data.files_removed,
      pages_added: 0,
      pages_updated: 0,
      pages_moved: 0,
      pages_removed: 0,
    },
    pages: [],
    removed_public_addresses: [],
    hidden_rows: 0,
    // This surface always calls `pushSite()` (moss hosting), so `target` is
    // hardcoded `"moss"` above — the verification burst always runs
    // after a successful commit, so the receipt opens `checking`, same as
    // `PublishReceipt::from_moss_push`.
    live: "checking",
    newsletter: null,
    domain: null,
    addresses: [],
  };
}

export class FirstPublishModal extends BaseModal {
  private phase: Phase = "email";
  private siteName = "";
  private siteUrl = "";

  /** Subdomain value (slug, without the suffix) */
  private subdomain = "";

  /** Email address for verification */
  private emailAddress = "";

  /** Session ID returned from auth request */
  private verifySessionId: string | null = null;
  /** Polling interval handle */
  private verifyPoller: VerifyPoller | null = null;

  /** Resolved subdomain suffix (e.g., ".mosspub.com" or ".staging.mosspub.com") */
  private subdomainSuffix = DEFAULT_SUBDOMAIN_SUFFIX;
  /** The host the suffix is under, as the window names it. */
  private host = DEFAULT_HOST;
  /** Resolved site name from backend (frontmatter title > H1 > folder name) */
  private resolvedSiteName = "";
  /**
   * The site ID `moss deploy` would mint for this folder, EMITTED by
   * `getHostingEnvironment` (`derive_site_id_from_root` over the resolved root name).
   * The last-resort subdomain default. Read straight through — never re-derived from
   * `folderPath` by a client-side basename split, because a site ID is irreversible
   * external state at seta and the GUI must not disagree with the CLI. Empty until the
   * async env load returns (then the folder-name suggestion appears).
   */
  private defaultSiteId = "";
  /** Whether the user has manually edited the subdomain */
  private subdomainManuallyEdited = false;

  /** The one persistent surface. */
  private form: PublishFormHandle | null = null;
  /** "Publish to your own server instead", under the form before it publishes. */
  private serverSwitch: HTMLElement | null = null;
  /** Open straight on "Your own server": the folder chose it and has no server yet. */
  private readonly opensOnServer: boolean;
  /** The "Your own server" phase, standing in for the form while it is open. */
  private serverSheet: ServerSheet | null = null;
  /** Publishes through the folder's host, as the Publish button does. */
  private readonly publishViaHost: (() => void) | null;

  /** Folder path of the project being published */
  private folderPath: string;

  /** Bounds the `resolving` sub-phase (see renderContent). */
  private resolveGraceTimer: number | null = null;

  /**
   * Custom domain from state.toml [deployment] domain, if any.
   * When present: domain-aware framing + domain line on the receipt.
   */
  private domain: string | null = null;

  /**
   * Email already linked to server (from reconcileIdentityEmailIfNeeded()).
   * When present: the flow settles straight at the `site` phase.
   */
  private linkedEmail: string | null = null;

  constructor(folderPath?: string, options: { publishViaHost?: () => void; onServer?: boolean } = {}) {
    super();
    this.folderPath = folderPath || "";
    this.publishViaHost = options.publishViaHost ?? null;
    this.opensOnServer = !!options.onServer && !!this.publishViaHost;
    // `--publish` carries the shared 520px/padding chrome (OnionPress uses it
    // too, so it must stay untouched); `--publish-form` carries the
    // top-anchored, height-morphing geometry only this flow wants.
    this.container.classList.add("moss-modal--publish", "moss-modal--publish-form");
  }

  renderContent(): HTMLElement {
    const root = document.createElement("div");
    root.className = "first-publish-modal";
    this.initSubdomainFromSources();
    this.form = this.buildForm();
    root.appendChild(this.form.el);
    if (this.publishViaHost) root.appendChild(this.buildServerSwitch(root));
    if (this.opensOnServer) this.serverSwitch?.querySelector("button")?.click();
    // The form paints in the transient `resolving` sub-phase: the opening
    // state minus the CTA, with no focus taken. Stealing the caret and then
    // morphing it away when reconcile lands is worse than a brief wait.
    //
    // BUT the wait is BOUNDED. `reconcileIdentityEmailIfNeeded` reaches
    // `whoami`, which has a 5s timeout of its own (domain/seta/client.rs), so
    // offline or on a slow link the reconcile can take seconds — and until it
    // settles there is no CTA and activeElement is still whatever was focused
    // BEHIND the modal, outside its focus trap. A usable form now beats a
    // perfect one later: at the grace deadline the surface settles itself, and
    // a late reconcile still morphs it (the fast path is guarded on the phase
    // and on the form being clean).
    this.resolveGraceTimer = window.setTimeout(
      () => this.form?.settle(),
      RESOLVE_GRACE_MS,
    );
    void this.loadEnvironmentInfo();
    return root;
  }

  private buildServerSwitch(root: HTMLElement): HTMLElement {
    const row = document.createElement("div");
    row.className = "fp-switch";
    const button = document.createElement("button");
    button.type = "button";
    button.className = "moss-link--subtle";
    button.setAttribute("data-action", "publish-server-instead");
    button.textContent = t('publish.server_instead');
    button.addEventListener("click", async () => {
      button.disabled = true;
      const sheet = await openServerSheet({
        folderName: folderName(this.folderPath),
        mossHost: this.host,
        rows: (onState) => serverRowsCommands(commands, onState),
        setTarget: (id) => commands.setDeployTarget(id),
        publish: () => {
          this.close();
          this.publishViaHost?.();
        },
        back: () => {
          this.serverSheet?.destroy();
          this.serverSheet?.el.remove();
          this.serverSheet = null;
          if (this.form) this.form.el.hidden = false;
          row.hidden = false;
          document.dispatchEvent(new CustomEvent(DEPLOY_TARGET_CHANGED));
        },
      });
      button.disabled = false;
      if (this.destroyed || !this.isOpen()) {
        if (typeof sheet !== "string") sheet.destroy();
        return;
      }
      if (typeof sheet === "string") {
        this.setNotice({ tone: "error", text: sheet });
        return;
      }
      document.dispatchEvent(new CustomEvent(DEPLOY_TARGET_CHANGED));
      this.serverSheet = sheet;
      if (this.form) this.form.el.hidden = true;
      row.hidden = true;
      root.appendChild(sheet.el);
    });
    row.appendChild(button);
    this.serverSwitch = row;
    return row;
  }

  private buildForm(): PublishFormHandle {
    return renderPublishForm({
      commands,
      subdomainSuffix: this.subdomainSuffix,
      host: this.host,
      domain: this.domain ?? undefined,
      folderName: folderName(this.folderPath),
      initialEmail: this.emailAddress,
      initialSubdomain: this.subdomain || "my-blog",
      morphTarget: this.container,
      onSendLink: (email) => this.handleSendLink(email),
      onResend: () => this.handleResend(),
      onPublish: (subdomain) => this.handlePublish(subdomain),
      onEditEmail: () => this.returnToEmail(null),
      onBackground: () => this.close(),
    });
  }

  /**
   * Load the resolved hosting environment info AND domain AND linked email.
   * Called once on mount; updates the live form in place — there is no
   * re-render, because every node is shared across every phase.
   */
  private async loadEnvironmentInfo(): Promise<void> {
    // Load env + domain + linked email in parallel.
    // Promise.allSettled never rejects — no .catch() wrappers needed inside.
    const [envResult, deployConfigResult, reconcileResult] = await Promise.allSettled([
      this.folderPath
        ? commands.getHostingEnvironment(this.folderPath)
        : Promise.resolve(null),
      commands.getDeployConfig(),
      commands.reconcileIdentityEmailIfNeeded(),
    ]);

    // Process environment info
    if (envResult.status === "fulfilled" && envResult.value) {
      const info = envResult.value;
      this.subdomainSuffix = info.site_suffix;
      this.host = info.host;
      if (info.site_name) {
        this.resolvedSiteName = info.site_name;
      }
      this.defaultSiteId = info.default_site_id;
    }

    // Process domain from deploy config
    if (deployConfigResult.status === "fulfilled" && deployConfigResult.value?.status === "ok") {
      const config = deployConfigResult.value.data;
      if (config.domain) {
        this.domain = config.domain;
      }
    }

    // Process linked email from server-authoritative reconcile result.
    // Only ServerLinked state carries a verified email; every other state
    // (server_unknown, revoked, network_error, not_attempted) → no fast path.
    if (reconcileResult.status === "fulfilled" && reconcileResult.value?.status === "ok") {
      const { identity, state } = reconcileResult.value.data;
      if (state.kind === "server_linked" && identity?.email) {
        this.linkedEmail = identity.email;
        if (!this.emailAddress) {
          this.emailAddress = identity.email;
        }
      }
    }

    const form = this.form;
    if (!form || !this.isOpen()) return;

    // Re-seed the subdomain from the updated sources (the domain is known now)
    // unless the user has already started filling the form in.
    if (!this.subdomainManuallyEdited && !form.isDirty()) {
      this.subdomain = "";
      this.initSubdomainFromSources();
      form.setSubdomain(this.subdomain);
    }
    form.setHost(this.host, this.subdomainSuffix);
    form.setDomain(this.domain);
    form.setTitle(
      this.domain
        ? t('publish.setup_title_domain', { domain: this.domain })
        : t('publish.setup_title', { folder: folderName(this.folderPath), host: this.host }),
    );

    // THE FAST PATH. Both guards are load-bearing. Without them a reconcile
    // resolving LATE — after the user typed an address and sent a link —
    // would jump a live `awaiting` surface to `site`: the poller orphaned, the
    // in-flight verification discarded, and the user looking at a subdomain
    // field for an email they never confirmed. `resolving` satisfies
    // `phase === 'email'`, and that window is exactly where the jump is right.
    const canFastPath =
      this.linkedEmail !== null && this.phase === "email" && !form.isDirty();

    form.settle();
    if (canFastPath) {
      this.emailAddress = this.linkedEmail!;
      form.setEmailValue(this.linkedEmail!);
      await this.setPhase("site");
    }
  }

  /**
   * Liveness guard, and it is load-bearing rather than defensive.
   *
   * `pollVerification` calls `stop()` BEFORE awaiting `linkEmailToIdentity`,
   * so `onVerified` can fire after the modal has closed. Writing `phase =
   * 'site'` there survives `close()`'s reset and poisons the NEXT open: the
   * form is rebuilt at its own internal `email`, but this.phase still says
   * `site`, so the linked-email fast path (which requires `phase === 'email'`)
   * never runs and a returning user is asked to verify an address the server
   * already knows — permanently, until the next close().
   */
  private async setPhase(phase: Phase): Promise<void> {
    if (this.destroyed || !this.isOpen()) return;
    this.phase = phase;
    if (this.serverSwitch) this.serverSwitch.hidden = phase === "awaiting" || phase === "publishing";
    await this.form?.setPhase(phase);
  }

  /**
   * Every phase is dismissable, INCLUDING `publishing`.
   *
   * Vetoing light-dismiss in `publishing` would not protect anything:
   * `runRegistrationAndPush` is not tied to this surface's lifetime, and the
   * veto would cost the user the whole shell for the duration: BaseModal's scrim is
   * `inset: 0` at `--z-modal`, so a locked modal also locks the divider
   * (`--z-panel`), the Edit button, and every other control behind it. A first
   * upload of a media-heavy site runs for MINUTES, and the deploy already has
   * an ambient encoding that outlives the modal (nav-pill hairline + progress
   * panel). Closing mid-publish is a supported outcome, not a lost one:
   * `runRegistrationAndPush` checks `isOpen()` at each terminal and routes the
   * result to a toast when the surface is gone.
   */
  protected dismissable(): boolean {
    return true;
  }

  protected focusFirstElement(): void {
    // Deliberately NOT BaseModal's "focus the first focusable element": the
    // form withholds focus until the reconcile settles.
    this.form?.focusPrimary();
  }

  /**
   * Override close to reset state and stop polling.
   */
  close(): void {
    if (this.resolveGraceTimer !== null) {
      clearTimeout(this.resolveGraceTimer);
      this.resolveGraceTimer = null;
    }
    this.stopVerifyPolling();
    this.form?.destroy();
    this.form = null;
    this.serverSheet?.destroy();
    this.serverSheet = null;
    this.serverSwitch = null;
    super.close();
    this.phase = "email";
    this.siteName = "";
    this.siteUrl = "";
    this.subdomain = "";
    this.emailAddress = "";
    this.verifySessionId = null;
    this.resolvedSiteName = "";
    this.subdomainManuallyEdited = false;
    this.domain = null;
    this.linkedEmail = null;
  }

  // ---- Handlers ----

  /**
   * Initialize subdomain from all available sources.
   *
   * Priority (highest to lowest):
   * 1. domain (strip final label/TLD, slugify) — e.g. "mira-vale.example" → "mira-vale"
   * 2. resolvedSiteName (frontmatter title > H1)
   * 3. folder name
   * 4. "my-blog" fallback
   *
   * Guards: ≥3 chars, not reserved. Reserved sources are skipped to the next.
   */
  private initSubdomainFromSources(): void {
    if (this.subdomainManuallyEdited && this.subdomain) return;

    // Priority 1: domain
    if (this.domain) {
      const fromDomain = domainToSiteId(this.domain);
      if (fromDomain && fromDomain.length >= 3 && !this.isReserved(fromDomain)) {
        this.subdomain = fromDomain;
        this.siteName = fromDomain;
        return;
      }
    }

    // Priority 2: resolvedSiteName
    if (this.resolvedSiteName) {
      const slugged = slugify(this.resolvedSiteName);
      if (slugged && slugged.length >= 3 && !this.isReserved(slugged)) {
        this.subdomain = slugged;
        this.siteName = slugged;
        return;
      }
    }

    // Priority 3: folder name — the backend-emitted site ID (`derive_site_id_from_root`),
    // NOT a client-side basename split. This is the same answer `moss deploy` mints, so
    // the two entry points can never claim different subdomains for the same folder. It
    // is already a valid ID (slugified, >= 3 chars via the `site-` guard); only the
    // reserved check can still send us to the fallback. Available after the async env
    // load (empty before it, so the initial paint shows priority 4 for a beat).
    if (this.defaultSiteId && !this.isReserved(this.defaultSiteId)) {
      this.subdomain = this.defaultSiteId;
      this.siteName = this.defaultSiteId;
      return;
    }

    // Priority 4: fallback
    this.subdomain = "my-blog";
    this.siteName = "my-blog";
  }

  private isReserved(slug: string): boolean {
    return RESERVED_SITE_IDS.has(slug);
  }

  /**
   * "Send link": validate the address, send the magic link, arm the resend
   * cooldown (the first send already consumed the address's budget), then
   * move to `awaiting` and start polling.
   *
   * There is deliberately no subdomain guard here — there is no subdomain yet.
   * seta's `POST /auth/request` ignores `site_id` for verify-mode sessions, so
   * asking for the address before the site name is backend-safe.
   */
  private async handleSendLink(email: string): Promise<void> {
    this.emailAddress = email;
    this.setNotice(null);

    const res = await requestVerification(commands, this.emailAddress);
    if (!res.ok) {
      this.setNotice({ tone: "error", text: res.error });
      return;
    }
    this.verifySessionId = res.sessionId;

    this.form?.armResend();
    await this.setPhase("awaiting");
    if (res.newAccountsLimited) {
      this.setNotice({ tone: "calm", text: t('deployment.email.new_accounts_limited') });
    }
    this.startVerifyPolling();
  }

  /**
   * Resend. Returns the structured outcome to the resend control, which is
   * what makes the result visible.
   *
   * Two rules:
   *  1. Never stop the poller before the request. seta's 25s per-address
   *     cooldown makes a 429 the common answer to an early click, and the
   *     magic link already in the user's inbox is still valid.
   *  2. A successful resend mints a NEW session id — re-target, or the poll
   *     watches a dead session forever.
   */
  private async handleResend(): Promise<{ ok: true } | { ok: false; error: string }> {
    const res = await requestVerification(commands, this.emailAddress);
    if (!res.ok) {
      // The existing poller is untouched; the original link still works.
      return { ok: false, error: res.error };
    }
    this.verifySessionId = res.sessionId;
    this.stopVerifyPolling();
    this.startVerifyPolling();
    // A new link means the surface is waiting again. Without this, a resend
    // after an expiry leaves "That link expired. Send a new one." — in a live
    // region — above a link that is now perfectly good, and the obvious next
    // click 429s against seta's per-address cooldown.
    this.form?.refreshAwaiting();
    return { ok: true };
  }

  /**
   * Publish. The subdomain is sync-validated and availability-checked by the
   * form before this runs, so all that is left is to freeze the surface and go.
   */
  private async handlePublish(subdomain: string): Promise<void> {
    if (!subdomain) {
      this.setNotice({ tone: "error", text: t('publish.subdomain_empty') });
      return;
    }
    this.subdomain = subdomain;
    this.siteName = subdomain;
    this.subdomainManuallyEdited = true;
    await this.setPhase("publishing");
    await this.runRegistrationAndPush();
  }

  /**
   * The link expired (seta's 5-minute session budget ran out).
   *
   * Deliberately NOT a phase reset. The likeliest cause is that the user walked
   * away to fetch their phone; resetting to `email` would greet them with a
   * blank form AND a dead link, explaining neither. Stay on the awaiting
   * surface: the screen still says what they were doing, the address stays put,
   * and the one useful button is under the cursor. The morph is a text swap and
   * a seal change.
   *
   * An `expired` arriving in any OTHER phase (a stale poller) still routes back
   * to the address field — the special case is expiry while the user is
   * watching this surface, which is the only case that matters.
   *
   * The reason is written to the caption ONLY: writing it to the notice too would
   * print it twice on one screen and announce it in two live regions. On this surface the caption IS the status; the
   * notice channel stays free for what happens NEXT (a resend's outcome).
   */
  private handleExpired(): void {
    this.stopVerifyPolling();
    const expired = { tone: "error" as const, text: t('publish.link_expired') };
    if (this.phase !== "awaiting" || !this.form) {
      this.returnToEmail(expired);
      return;
    }
    this.setNotice(null);
    this.form.setCaption(t('publish.link_expired'), "error");
    // Nothing is on its way any more — a loader still running here would
    // promise a link that is never coming.
    this.form.setWaiting(null);
    this.form.setSeal("none");
    this.form.showDisclosure();
    this.form.expandDisclosure();
    // The 30s cooldown is long since past at ~300s; the resend must be usable
    // the instant the user reads why it is needed.
    this.form.enableResend();
  }

  /**
   * The address hard-bounced — nothing will ever arrive there. Ready receiver:
   * seta does not send `bounced` yet, but
   * when it does this needs no further change.
   */
  private handleBounced(): void {
    this.stopVerifyPolling();
    void this.setPhase("email").then(() => {
      this.form?.setSeal("bounced");
      this.form?.setCaption(t('publish.bounced_help'));
      this.form?.focusEmail(true);
    });
    this.setNotice({ tone: "error", text: t('publish.bounced_title') });
  }

  /**
   * Back to the address field, with a reason when there is one. Used by
   * "Use a different address" and by an expired link.
   */
  private returnToEmail(notice: Notice | null): void {
    this.stopVerifyPolling();
    this.linkedEmail = null;
    this.setNotice(notice);
    void this.setPhase("email").then(() => {
      this.form?.focusEmail(true);
    });
  }

  private setNotice(notice: Notice | null): void {
    this.form?.setNotice(notice);
  }

  /**
   * Start polling for email verification status via the shared poller.
   */
  private startVerifyPolling(): void {
    this.stopVerifyPolling();
    if (!this.verifySessionId) return;

    this.verifyPoller = pollVerification(commands, {
      email: this.emailAddress,
      sessionId: this.verifySessionId,
      onVerified: () => {
        void this.setPhase("site");
      },
      onExpired: () => this.handleExpired(),
      onBounced: () => this.handleBounced(),
    });
  }

  /**
   * Stop the verification polling.
   */
  private stopVerifyPolling(): void {
    this.verifyPoller?.stop();
    this.verifyPoller = null;
  }

  /**
   * Registration failed. On the open surface that means back to the editable
   * `site` phase with the reason above the field. With the surface dismissed
   * (`publishing` is light-dismissable — see `dismissable()`) `setPhase` and
   * `setNotice` are both no-ops, so the failure would be swallowed entirely;
   * a toast is the only thing left that can carry it.
   */
  private reportSetupFailure(reason: string): void {
    if (!this.isOpen()) {
      UIUtils.showToast(
        {
          what: t('publish.setup_failed').replace('{error}', reason),
          severity: "NeedsAction",
        },
        { duration: 8000 },
      );
      return;
    }
    void this.setPhase("site").then(() => {
      this.setNotice({ tone: "error", text: reason });
    });
  }

  /**
   * After the site name is committed:
   * 1. Register the site (setup_moss_host)
   * 2. Push the site (push_site)
   * 3. Show the publish receipt
   */
  private async runRegistrationAndPush(): Promise<void> {
    // Step 1: Register the site
    let confirmedSiteId: string;
    try {
      const setupResult = await commands.setupMossHost(this.siteName);
      if (setupResult.status === "error") {
        // Back to the editable site phase with the reason on screen; nothing
        // was destroyed, so there is nothing to restore.
        this.reportSetupFailure(setupResult.error);
        return;
      }
      if (setupResult.data.kind === "sign_in_again") {
        // The server no longer knows this folder's sign-in: sign it in here
        // (a dismissed window says so in a toast).
        if (this.isOpen()) this.returnToEmail({ tone: "calm", text: t('publish.sign_in_again') });
        else this.reportSetupFailure(t('publish.sign_in_again'));
        return;
      }
      confirmedSiteId = setupResult.data.site_id;
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      this.reportSetupFailure(msg);
      return;
    }

    // Setup succeeded — emit completion regardless of push outcome.
    // The deploy button will handle retries via push_site.
    this.siteUrl = `https://${confirmedSiteId}${this.subdomainSuffix}`;

    eventBus.emit<FirstPublishCompleteEvent>(Events.FIRST_PUBLISH_COMPLETE, {
      url: this.siteUrl,
      method: "moss",
      folder: this.folderPath,
    });

    // Step 2: Push the site (best-effort — failure is not fatal)
    try {
      const pushResult = await firstPublishPush();
      if (
        pushResult.status === "ok" &&
        pushResult.data.status === "success" &&
        pushResult.data.url
      ) {
        this.siteUrl = pushResult.data.url;
        // Unconditional on isOpen(): the receipt is the whole result surface
        // now, whether the user is still watching or already walked away.
        // close() is a no-op if the modal is already closed — this replaces
        // the walked-away ack toast.
        this.close();
        // The FIRST_PUBLISH_COMPLETE
        // listener's own `resolveEmailSendIntent` chain (which arms the
        // newsletter state this receipt reads) runs independently of this
        // function's `pushSite()` await, with no ordering guarantee between
        // the two. Await it explicitly so a fast `pushSite()` can never race
        // ahead of the arming and render with a silently-dropped newsletter.
        await awaitReceiptArming();
        showPublishReceipt(buildFirstPublishReceipt(pushResult.data));
      } else {
        // Push returned error or needs_setup — close modal, user can retry.
        // Log why so "site registered but not pushed" is diagnosable.
        const detail = pushResult.status === "error" ? pushResult.error : `status=${pushResult.data.status}`;
        console.error(`[publish] pushSite did not succeed after registration: ${detail}`);
        this.close();
        UIUtils.showToast(
          { what: t('publish.registered_retry'), severity: "NeedsAction" },
          { duration: 8000 },
        );
      }
    } catch (e) {
      // Unexpected error — close modal, user can retry
      console.error(`[publish] pushSite threw after registration: ${e}`);
      this.close();
      UIUtils.showToast(
        { what: t('publish.registered_retry'), severity: "NeedsAction" },
        { duration: 8000 },
      );
    }
  }
}
