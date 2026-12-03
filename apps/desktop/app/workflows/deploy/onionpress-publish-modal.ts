/**
 * OnionPressPublishModal — first-publish wizard for the OnionPress (Tor) host.
 *
 * A deliberate SIBLING of FirstPublishModal (not a generalization): the moss
 * seta path must stay untouched. Mirrors its BaseModal structure + `.moss-modal`
 * styling for visual parity, but the flow is onion-specific — pick a name, no
 * email verify (onion has no email gate), publish, land on the .onion address.
 *
 * State machine:
 *   probe → (empty | name) → deploying → success
 *
 *   probe     — up-front `/status` liveness gate. If OnionPress isn't running
 *               we show the empty state INSTEAD of failing mid-deploy,
 *               analogous to seta's email-verify gate.
 *   empty     — "Start OnionPress, then Publish" + Retry (re-probe).
 *   name      — onionname input with LIVE availability (onionpress_name_check)
 *               + suggest (onionpress_name_suggest); claim via
 *               onionpress_name_register. Register persists site_url server-side
 *               so the build bakes the onion canonical.
 *   deploying — the existing plugin publish (commands.deploySite via deps.deploy).
 *   success   — the .onion address + copy button + "View on Tor". Its
 *               live/checking/not-live copy renders the supervisor's
 *               `publish-verdict` stream (deps.subscribePublishVerdict)
 *               — the modal runs no probe loop of
 *               its own; the durable watch is moss's, not this modal's.
 *
 * On a successful deploy it emits FIRST_PUBLISH_COMPLETE{method:'onionpress'}
 * so the deploy handler's cachedHasDeployment + the deployment-tab dot stay
 * honest for OnionPress too — the consumer's moss-only email leg is
 * keyed on method==='moss', so onionpress correctly skips it.
 */

import { BaseModal } from '@symbiosis-lab/moss-ui/ui/shared/ui/base-modal';
import { createCodeWithCopy } from '@symbiosis-lab/moss-ui/ui/shared/ui/copy-button';
import { runGuarded } from '@symbiosis-lab/moss-ui/ui/shared/ui/guarded-async';
import { suppressFeedbackToast, releaseFeedbackToast } from '../../feedback/app-feedback';
import { eventBus, Events, type FirstPublishCompleteEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createStartingStepLine, syncStartingStepLine } from './onion-stack-progress';
import type {
  OnionPressCommands,
  PublishVerdict,
  StackStartProgress,
} from './onionpress-commands';
import { validateOnionName, describeOnionNameError } from './onionpress-name-validation';
import {
  liveTitle,
  checkingTitle,
  notLiveTitle,
  torConnectingSubline as verifyTorConnectingSubline,
  diagnosisFor,
  modalKeepWatching,
} from '../../shared/publish-verify-strings';

type Step = 'probe' | 'starting' | 'empty' | 'name' | 'deploying' | 'success';

/**
 * Host that resolves an onion name. A registered name is a single path
 * segment here (`onionpress.org/<name>`), served by `onionpress-directory.php`
 * on OnionHome — the same path on OnionHome's own .onion 302s straight to the
 * site. Mirrors `ONIONPRESS_CLEARNET_HOST` in that plugin.
 */
export const ONION_NAME_HOST = 'onionpress.org';

/**
 * The id the onionpress plugin stamps on every toast its deploy raises (keep in
 * sync with `DEPLOY_TOAST_ID` in the OnionPress plugin's `src/main.ts`). While this
 * modal is open it owns the outcome — it carries the address, a copy button and
 * "View on Tor" — so the toast would be a poorer copy of what is already on
 * screen. Same call the deploy handler makes when the panel owns a failure.
 *
 * Exported so deploy-handler's `publish-verdict` toasts can coalesce a
 * republish's later "live" confirmation onto the SAME toast id, rather than
 * popping a second one.
 */
export const ONIONPRESS_DEPLOY_TOAST_ID = 'onionpress-deploy';

/** Extract the host from an http(s) URL without throwing on malformed input. */
function hostFromUrl(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

export interface OnionPressPublishModalOptions {
  /** Injected command surface — built by deploy-handler from the bindings
   * `commands.onionpress*` seam (this modal imports no bindings/tauri itself). */
  deps: OnionPressCommands;
  /** Availability-check debounce (ms). Tests pass 0 to flush on a macrotask. */
  checkDebounceMs?: number;
  /**
   * 'publish' (default) — the first-publish wizard: Claim persists the name
   * AND deploys; Skip proceeds straight to deploy with no name.
   * 'claim' — reopened from the Settings address row on an ALREADY-published
   * site to add a name after the fact. Claim persists the name only (the site
   * is already live — a name is a display-only addition, not a new deploy),
   * and there is no Skip, since there is nothing to skip.
   */
  mode?: 'publish' | 'claim';
  /** Fired after a successful claim in 'claim' mode, so the Settings tab can
   * refresh its address row without the user closing and reopening. */
  onClaimed?: () => void;
}

export class OnionPressPublishModal extends BaseModal {
  private step: Step = 'probe';
  /** True when moss TRIED to start the stack and it stayed down — the empty
   *  state then reports a fault instead of prompting an install. */
  private recoveryFailed = false;
  private contentEl: HTMLElement | null = null;

  private readonly deps: OnionPressCommands;
  private readonly checkDebounceMs: number;
  private readonly folderPath: string;
  private readonly mode: 'publish' | 'claim';
  private readonly onClaimed?: () => void;

  private nameValue = '';
  /**
   * Step-level latch while a register is in flight (same shape as
   * onionpress-rows' `phase`). Claiming burns a name in the global OnionHeaven
   * registry, so NOTHING may hand the Claim button back mid-register: without
   * this, a Suggest/chip/typed check completing during a slow register
   * re-enabled Claim and a second click burned a second name and fired a
   * second deploy.
   */
  private claiming = false;
  /** Monotonic guard so a stale availability response can't paint over a newer one. */
  private checkSeq = 0;
  /** Whether the last availability check confirmed the current name is free. */
  private available = false;
  private checkTimer: ReturnType<typeof setTimeout> | null = null;

  private onionUrl = '';
  private onionAddress = '';
  private deployError: string | null = null;
  /** Latest reading of the stack task while `onionpressEnsureReady` runs, so
   * the 'starting' spinner can say WHAT the wait is (pulling images, waiting
   * for Tor) instead of turning silently for a minute. `null` when no task is
   * reporting (or the deps omit the optional feed). */
  private startingProgress: StackStartProgress | null = null;
  /**
   * The supervisor's verdict, folded to the screen's binary: `true` on a
   * `live` verdict, `false` on `unreachable`, `null` while `checking` (or
   * before any verdict lands).
   *
   * `null` is its OWN answer — "we don't know yet" — and the success screen
   * says so, never the good news: descriptor publication routinely outlasts
   * the plugin's poll window, so claiming live would be on no evidence.
   */
  private reachable: boolean | null = null;
  /** Tor's own bootstrap percentage from `checking` verdicts, when the
   * receiver reports one. While it is below 100 the "checking" copy can say
   * WHY — Tor is still connecting — instead of a bare "checking". */
  private bootstrapPct: number | null = null;
  /** The `unreachable` verdict's diagnosis code, for the terminal subline. */
  private verdictHttpCode: string | null = null;
  private unsubscribeVerdict: (() => void) | null = null;

  constructor(folderPath: string, options: OnionPressPublishModalOptions) {
    super();
    this.folderPath = folderPath || '';
    this.deps = options.deps;
    this.checkDebounceMs = options.checkDebounceMs ?? 250;
    this.mode = options.mode ?? 'publish';
    this.onClaimed = options.onClaimed;
    this.container.classList.add('moss-modal--publish');
  }

  open(): void {
    // Claim the deploy's outcome for this modal before anything can publish;
    // released in close() so the steady-state publish still toasts.
    suppressFeedbackToast(ONIONPRESS_DEPLOY_TOAST_ID);
    // Verdicts render in the modal AND drive the advisory behind it —
    // both read the same stream, so the two surfaces cannot diverge.
    this.unsubscribeVerdict =
      this.deps.subscribePublishVerdict?.((v) => this.onPublishVerdict(v)) ?? null;
    super.open();
  }

  renderContent(): HTMLElement {
    const root = document.createElement('div');
    root.className = 'onionpress-publish-modal';
    this.contentEl = root;
    this.step = 'probe';
    this.renderStep(root);
    // Up-front liveness gate — decides empty vs name.
    void this.runProbe();
    // Runs alongside the probe rather than after it: the field should already
    // hold a name by the time the name step paints.
    void this.loadDefaultName();
    return root;
  }

  /**
   * Open the name field with a name derived from the folder, rather than an
   * empty box behind a Suggest button. Source and rationale: see
   * `onionpressDefaultName`.
   *
   * A prefill is a DRAFT — validated locally first (a folder like `ab` yields
   * a legal site id but an illegal onion name), and `runCheck` must still come
   * back free before Claim enables. The user confirms by clicking Claim,
   * exactly as if they had typed it.
   */
  private async loadDefaultName(): Promise<void> {
    const res = await runGuarded({
      action: () => this.deps.onionpressDefaultName(),
      onError: () => {}, // no prefill is a perfectly good outcome — leave it empty
      stale: () => this.gone(),
    });
    if (!res || res.status !== 'ok') return;

    const candidate = (res.data.name ?? '').trim();
    if (!candidate || !validateOnionName(candidate).ok) return;
    // Never clobber what the user is already doing: they may have typed while
    // this was in flight, or be mid-claim on a name they chose.
    if (this.nameValue || this.claiming || this.gone()) return;

    this.nameValue = candidate;
    const input = this.contentEl?.querySelector<HTMLInputElement>('.onionpress-name-input');
    if (input) {
      input.value = candidate;
      this.runCheck();
    }
    // If the name step hasn't painted yet — the usual case, since this is a
    // local call and the probe is an HTTP round trip — renderStep picks
    // `nameValue` up and kicks the check as the step paints.
  }

  /**
   * Escape/backdrop are inert mid-claim and mid-deploy: a dismiss there
   * discards onDeploySucceeded (FIRST_PUBLISH_COMPLETE never emitted) and the
   * success screen is the ONLY place the claimed name is ever shown — nothing
   * persists it yet (see onionpress-rows' TODO(onion-name)). Explicit
   * affordances (Later, retry paths) still call close() directly. A FAILED
   * deploy (error + Retry on screen, nothing in flight) stays dismissible —
   * Escape is the only exit from that screen.
   */
  protected override dismissable(): boolean {
    return !this.claiming && (this.step !== 'deploying' || this.deployError !== null);
  }

  close(): void {
    this.clearCheckTimer();
    this.unsubscribeVerdict?.();
    this.unsubscribeVerdict = null;
    // Releasing the toast id is the WHOLE close handoff: the advisory behind
    // the modal is already current (same stream) and the watch is the
    // supervisor's — there is nothing to hand off or keep alive here.
    releaseFeedbackToast(ONIONPRESS_DEPLOY_TOAST_ID);
    super.close();
    this.step = 'probe';
    this.contentEl = null;
    this.nameValue = '';
    this.claiming = false;
    this.available = false;
    this.onionUrl = '';
    this.onionAddress = '';
    this.deployError = null;
    this.reachable = null;
    this.bootstrapPct = null;
    this.verdictHttpCode = null;
    this.startingProgress = null;
  }

  // ---- Rendering ----

  private renderStep(root: HTMLElement): void {
    root.innerHTML = '';
    switch (this.step) {
      case 'probe':
        root.appendChild(this.renderProbe());
        break;
      case 'empty':
        root.appendChild(this.renderEmpty());
        break;
      case 'starting':
        root.appendChild(this.renderStarting());
        break;
      case 'name':
        root.appendChild(this.renderName());
        // Kicked HERE, after the append — never from inside renderName().
        // Everything runCheck() paints (the checking caption, the dots, the
        // reason Claim is off) is written through `this.contentEl`, which
        // renderStep has just emptied; from inside renderName() the subtree is
        // still detached, so every one of those lookups misses and setStatus's
        // `if (!row || !el) return` swallows the write. The step then sat on
        // its construction-time rules hint with Claim dead and nothing saying
        // why, for the whole availability round trip — the one path a user
        // always takes, because the folder prefill lands long before the
        // /status probe does. runCheck writes `checking` synchronously before
        // its first await, so the row paints checking in this same task.
        if (this.nameValue) this.runCheck();
        break;
      case 'deploying':
        root.appendChild(this.renderDeploying());
        break;
      case 'success':
        root.appendChild(this.renderSuccess());
        break;
    }
  }

  private transitionTo(step: Step): void {
    this.step = step;
    if (this.contentEl) {
      this.renderStep(this.contentEl);
      // Each step builds its own title element, so the container's
      // accessible name has to follow it here — `open()`'s one-time
      // wireAriaLabel() call already ran against the FIRST step's title.
      this.wireAriaLabel();
    }
  }

  // ---- probe ----

  /** Spinner + one line — the shape every waiting step shares. */
  private loadingStep(text: string): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'onionpress-loading';
    const spinner = document.createElement('div');
    spinner.className = 'first-publish-spinner';
    wrap.appendChild(spinner);
    const p = document.createElement('p');
    p.textContent = text;
    wrap.appendChild(p);
    return wrap;
  }

  private renderProbe(): HTMLElement {
    return this.loadingStep(t('onionpress.probe.checking'));
  }

  /** True once the modal's DOM is gone or superseded — nothing left to update. */
  private gone(): boolean {
    return this.destroyed || !this._isOpen;
  }

  private async runProbe(): Promise<void> {
    const res = await runGuarded({
      action: () => this.deps.onionpressStatusProbe(),
      // A rejected probe is indistinguishable from "not answering" — fall
      // through to recovery rather than leaving the spinner turning forever.
      onError: (message) => console.error('[onionpress] status probe failed:', message),
      stale: () => this.gone(),
    });
    if (this.gone()) return;
    // A running receiver that is BEHIND the release this build pins must not
    // short-circuit into publishing: route it through ensure-ready,
    // which replaces the staged app and brings the new one up. If the update
    // can't be delivered, ensure-ready falls back to the old install and the
    // confirming probe below still lands on the name step. 'claim' mode is
    // exempt: registering a name for an already-published site neither needs
    // nor expects a stack replacement, and quitting a live site from a naming
    // dialog would be a surprise — the next publish applies the update.
    const staleForPublish = this.mode === 'publish' && res?.status === 'ok' && !!res.data.update_available;
    if (res && res.status === 'ok' && res.data.running && !staleForPublish) {
      this.onReceiverReady(res.data.onion_address);
      return;
    }
    // Not answering does NOT mean "ask the user to go start it": moss installed
    // the stack, so moss starts and provisions it. Only a stack that isn't
    // installed at all is the user's decision (the empty state offers that).
    await this.recoverStack();
  }

  /** Start + provision the installed stack, then re-probe. */
  private async recoverStack(): Promise<void> {
    this.transitionTo('starting');
    // Narrate the wait: while ensure-ready runs, the machine-scoped stack task
    // reports what it is actually doing (pulling images, waiting for Tor) —
    // mirror that under the spinner instead of a static line. Optional feed:
    // fakes and older callers omit it and the step keeps its static label.
    const unsubscribe = this.deps.subscribeStackProgress?.((p) => {
      this.startingProgress = p;
      syncStartingStepLine(this.contentEl, p);
    });
    let ready;
    try {
      ready = await runGuarded({
        action: () => this.deps.onionpressEnsureReady(),
        onError: (message) => console.error('[onionpress] ensure-ready failed:', message),
        stale: () => this.gone(),
      });
    } finally {
      unsubscribe?.();
      this.startingProgress = null;
    }
    if (this.gone()) return;

    // Distinguish "nothing installed" (the user's call) from "moss tried to
    // start it and it stayed down" (a fault to report, not an install prompt).
    if (ready && ready.status === 'ok' && !ready.data.installed) {
      this.recoveryFailed = false;
      this.transitionTo('empty');
      return;
    }
    if (!ready || ready.status !== 'ok' || !ready.data.running) {
      this.recoveryFailed = true;
      this.transitionTo('empty');
      return;
    }

    const res = await runGuarded({
      action: () => this.deps.onionpressStatusProbe(),
      onError: (message) => console.error('[onionpress] confirming probe failed:', message),
      stale: () => this.gone(),
    });
    if (this.gone()) return;
    if (res && res.status === 'ok' && res.data.running) {
      this.onReceiverReady(res.data.onion_address);
      return;
    }
    // We got here with an INSTALLED stack that moss just started, so the empty
    // state must report a fault. Falling through without setting the flag told
    // the user to "install OnionPress" on a machine where it is installed and
    // running — reachable by nothing worse than the receiver not having bound
    // its port before this confirming probe ran.
    this.recoveryFailed = true;
    this.transitionTo('empty');
  }

  /**
   * Report why the onion URL could not be opened, in place on the success
   * screen. The site IS published — only the viewing step failed — so this
   * must not look like a publish failure or replace the address the user
   * still needs to copy.
   */
  private showViewError(message: string): void {
    if (!this.contentEl) return;
    let el = this.contentEl.querySelector<HTMLElement>('[data-slot="view-error"]');
    if (!el) {
      el = document.createElement('p');
      el.className = 'onionpress-success-caption onionpress-view-error';
      el.setAttribute('data-slot', 'view-error');
      el.setAttribute('role', 'status');
      this.contentEl.querySelector('.onionpress-success')?.appendChild(el);
    }
    el.textContent = message;
  }

  private onReceiverReady(onionAddress: string | null): void {
    if (onionAddress) this.onionAddress = onionAddress;
    this.transitionTo('name');
    void this.prefillSuggestion();
  }

  // ---- starting (moss brings the stack up itself) ----

  private renderStarting(): HTMLElement {
    const wrap = this.loadingStep(t('onionpress.starting'));
    wrap.appendChild(createStartingStepLine(this.startingProgress));
    return wrap;
  }

  // ---- empty ----

  private renderEmpty(): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'onionpress-empty moss-stack';

    const title = document.createElement('h2');
    title.className = 'moss-modal-title';
    title.textContent = this.recoveryFailed
      ? t('onionpress.start_failed.title')
      : t('onionpress.empty.title');
    wrap.appendChild(title);

    const body = document.createElement('p');
    body.className = 'onionpress-empty-body';
    body.textContent = this.recoveryFailed
      ? t('onionpress.start_failed.body')
      : t('onionpress.empty.body');
    wrap.appendChild(body);

    const retry = document.createElement('button');
    retry.className = 'moss-btn moss-btn-primary';
    retry.setAttribute('data-action', 'retry-probe');
    retry.textContent = t('onionpress.empty.retry');
    retry.addEventListener('click', () => {
      this.transitionTo('probe');
      void this.runProbe();
    });
    wrap.appendChild(retry);

    return wrap;
  }

  // ---- name ----

  private renderName(): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'onionpress-name moss-stack';

    const title = document.createElement('h2');
    title.className = 'moss-modal-title';
    title.textContent = t('onionpress.name.title');
    wrap.appendChild(title);

    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'moss-input onionpress-name-input';
    input.setAttribute('data-slot', 'onion-name');
    // The step's title names the field; the old visible label above the input
    // restated it. The accessible name stays on the input itself.
    input.setAttribute('aria-label', t('onionpress.name.label'));
    // An identifier, not prose: macOS autocorrect/autocapitalise silently
    // rewrites what the user typed (and an onion name is case- and
    // punctuation-significant). Mirrors the same guards InlineEdit sets.
    input.setAttribute('autocorrect', 'off');
    input.setAttribute('autocapitalize', 'off');
    input.setAttribute('autocomplete', 'off');
    input.spellcheck = false;
    input.placeholder = t('onionpress.name.label');
    input.value = this.nameValue;
    input.addEventListener('input', () => {
      this.nameValue = input.value;
      // While a claim registers, the latch owns the step; the (disabled)
      // field firing anyway must not repaint the claiming narration.
      if (this.claiming) return;
      // Synchronous demotion, BEFORE the debounce: whatever verdict is on
      // screen is about a name no longer in the box, so it must not survive
      // the 250ms window — "Available" + an enabled Claim over a changed
      // name invited claiming a name that was never checked.
      this.available = false;
      this.setClaimEnabled(false);
      this.clearSuggestions();
      if (this.nameValue.trim()) {
        this.setStatus('checking', t('onionpress.name.checking'));
      } else {
        this.setStatus('hint', t('onionpress.name.rules'));
      }
      this.scheduleCheck();
    });
    wrap.appendChild(input);

    // Status row: caption (live region) + trailing checking dots. The dots
    // are a SIBLING, never a child — setStatus writes textContent (which
    // would delete them), and a decorative node changing inside role=status
    // re-announces the sentence. Same grammar as InlineEdit's status row.
    const statusRow = document.createElement('div');
    statusRow.className = 'onionpress-name-status-row';
    statusRow.setAttribute('data-slot', 'availability-row');
    statusRow.dataset.state = 'hint';
    const status = document.createElement('p');
    status.className = 'onionpress-name-status';
    status.id = 'onionpress-availability-status';
    status.setAttribute('data-slot', 'availability');
    status.setAttribute('role', 'status');
    status.setAttribute('aria-live', 'polite');
    status.setAttribute('aria-atomic', 'true');
    // Set before insertion, so opening the step announces nothing.
    status.textContent = t('onionpress.name.rules');
    statusRow.appendChild(status);
    const dots = document.createElement('span');
    dots.className = 'moss-checking-dots';
    dots.setAttribute('aria-hidden', 'true');
    dots.append(
      document.createElement('span'),
      document.createElement('span'),
      document.createElement('span'),
    );
    statusRow.appendChild(dots);
    wrap.appendChild(statusRow);

    const suggestions = document.createElement('div');
    suggestions.className = 'onionpress-suggestions';
    suggestions.setAttribute('data-slot', 'suggestions');
    wrap.appendChild(suggestions);

    // The commit and its escape hatch belong in one cluster, not as bare
    // siblings in the form stack. `first-publish-cta-cluster` is the pairing
    // the success step and seta's first-publish already use: side by side at
    // the stack's own gap, a filled button and a bare text link crowd each
    // other and flatten the hierarchy between the two choices.
    const actions = document.createElement('div');
    actions.className = 'first-publish-cta-cluster';

    const claim = document.createElement('button');
    claim.className = 'moss-btn moss-btn-primary';
    claim.setAttribute('data-action', 'claim-publish');
    // The status line directly above is the single narrator of WHY the button
    // is disabled (checking / taken / rules); point AT reading the disabled
    // button at it. Native `disabled` stays correct here (unlike runAction's
    // aria-disabled pattern): enable/disable fires while focus is in the
    // input, not on the button, so the unfocus hazard does not arise.
    claim.setAttribute('aria-describedby', 'onionpress-availability-status');
    claim.textContent =
      this.mode === 'claim' ? t('onionpress.name.claim_only') : t('onionpress.name.claim');
    claim.disabled = true;
    claim.addEventListener('click', () => void this.handleClaim());
    actions.appendChild(claim);

    // Skip only makes sense mid-first-publish: a 'claim' reopen means the site
    // is already live, so there is nothing left to skip past.
    if (this.mode === 'publish') {
      const skip = document.createElement('button');
      skip.type = 'button';
      skip.className = 'moss-btn moss-btn-secondary';
      skip.setAttribute('data-action', 'skip-name');
      skip.textContent = t('onionpress.name.skip');
      skip.addEventListener('click', () => void this.handleSkip());
      actions.appendChild(skip);
    }
    wrap.appendChild(actions);

    // The prefilled value's check is kicked by renderStep AFTER this subtree
    // is appended — see the comment there. Nothing that writes through
    // `contentEl` may run from in here.
    return wrap;
  }

  /**
   * Publish with no onion name — the raw `.onion` address still works in any
   * Tor browser. Same tail as a successful claim (deploy, then success), just
   * without registering anything first: `nameValue` stays empty, and
   * `renderSuccess()` already gates the name block on it being set.
   */
  private async handleSkip(): Promise<void> {
    if (this.claiming) return;
    this.clearCheckTimer();
    this.nameValue = '';
    this.transitionTo('deploying');
    await this.runDeploy();
  }

  private scheduleCheck(): void {
    this.clearCheckTimer();
    this.checkTimer = setTimeout(() => this.runCheck(), this.checkDebounceMs);
  }

  private clearCheckTimer(): void {
    if (this.checkTimer !== null) {
      clearTimeout(this.checkTimer);
      this.checkTimer = null;
    }
  }

  /** Run a live availability check for the current name; guarded against races. */
  private runCheck(): void {
    if (this.claiming) return; // a queued debounce firing mid-register is stale
    const name = this.nameValue.trim();
    this.available = false;
    this.setClaimEnabled(false);
    this.clearSuggestions();

    if (!name) {
      this.setStatus('hint', t('onionpress.name.rules'));
      return;
    }
    const v = validateOnionName(name);
    if (!v.ok) {
      this.setStatus('bad', describeOnionNameError(v));
      return;
    }

    const seq = ++this.checkSeq;
    this.setStatus('checking', t('onionpress.name.checking'));
    void runGuarded({
      action: () => this.deps.onionpressNameCheck(name),
      onOk: (res) => {
        if (res.status === 'error') {
          // Could not ask — same as an unreachable registry: advisory only.
          void this.resolveUnreachable(seq);
          return;
        }
        if (res.data.available) {
          this.available = true;
          this.setStatus('ok', t('publish.available'));
          this.setClaimEnabled(true);
          return;
        }
        // Explicit false only: a missing flag must stay authoritative rather
        // than silently unblocking a genuinely taken name.
        if (res.data.reachable === false) {
          void this.resolveUnreachable(seq);
          return;
        }
        this.setStatus('bad', res.data.reason || t('publish.unavailable'));
        this.renderSuggestions(res.data.suggestions);
      },
      // A rejected invoke must never leave the step on "Checking…" forever.
      onError: () => void this.resolveUnreachable(seq),
      // Superseded by a newer keystroke, a claim in flight, or navigation —
      // `claiming` matters most: a check completing mid-register would
      // otherwise re-enable Claim and invite a second (double) claim.
      stale: () =>
        seq !== this.checkSeq || this.step !== 'name' || this.claiming || this.gone(),
    });
  }

  /**
   * Availability is unknown (registry unreachable, or the check itself
   * failed). Before falling back to the advisory "you can still claim it"
   * path, find out WHY: if Tor itself hasn't bootstrapped yet, claiming will
   * fail identically (`check` and `register` are the same binary over the
   * same transport), so inviting a click there is a dead end.
   * Only when Tor is up but the registry specifically is unreachable does
   * the advisory, unblocked path apply — claiming is the authoritative act
   * and will reject a taken name with a real reason; blocking THAT case
   * would make the step unpassable on exactly the networks OnionPress
   * exists to serve.
   */
  private async resolveUnreachable(seq: number): Promise<void> {
    this.available = false;
    this.clearSuggestions();
    this.setClaimEnabled(false);
    const stale = () =>
      seq !== this.checkSeq || this.step !== 'name' || this.claiming || this.gone();
    const probe = await runGuarded({
      action: () => this.deps.onionpressStatusProbe(),
      onError: () => {}, // fall through to the advisory path below
      stale,
    });
    if (stale()) return;
    const pct = probe?.status === 'ok' ? probe.data.bootstrap_pct : undefined;
    if (pct !== undefined && pct !== null && pct < 100) {
      // Genuinely unpassable right now — the reason stays visible and Claim
      // stays off, unlike defect 1's silent grey-out: the difference is that
      // this line says why and what to wait for.
      this.setStatus('bad', t('onionpress.name.tor_bootstrapping', { pct }));
      return;
    }
    this.setStatus('hint', t('onionpress.name.check_unavailable'));
    this.setClaimEnabled(true);
  }

  /**
   * Open-time prefill fallback: fetch a random suggestion into an EMPTY
   * field, then re-check. A suggestion is a convenience: failures log and
   * leave the field alone rather than rejecting out of the `void`-ed caller.
   * It must never clobber something the user already typed (re-checked after
   * the await too, since they may have typed during it). Inert while a claim
   * is in flight: a suggestion landing mid-register would re-route into
   * runCheck and hand the Claim button back.
   */
  private async prefillSuggestion(): Promise<void> {
    if (this.nameValue) return;
    const res = await runGuarded({
      action: () => this.deps.onionpressNameSuggest(),
      onError: (message) => console.error('[onionpress] name suggest failed:', message),
      stale: () => this.step !== 'name' || this.claiming || this.gone(),
    });
    if (!res || res.status !== 'ok' || !res.data.name || this.step !== 'name' || this.claiming) {
      return;
    }
    if (this.nameValue) return;
    this.nameValue = res.data.name;
    const input = this.contentEl?.querySelector<HTMLInputElement>('.onionpress-name-input');
    if (input) input.value = this.nameValue;
    this.runCheck();
  }

  private setStatus(kind: 'hint' | 'checking' | 'ok' | 'bad', text: string): void {
    const row = this.contentEl?.querySelector<HTMLElement>('[data-slot="availability-row"]');
    const el = row?.querySelector<HTMLElement>('[data-slot="availability"]');
    if (!row || !el) return;
    row.dataset.state = kind;
    // aria-busy for the duration of `checking` holds announcements until the
    // verdict; cleared BEFORE the terminal write so the verdict is what
    // announces. Same busy grammar runAction uses on triggers.
    if (kind === 'checking') el.setAttribute('aria-busy', 'true');
    else el.removeAttribute('aria-busy');
    // Guarded write: rapid retyping re-enters `checking` on every keystroke,
    // and rewriting identical text would re-announce it and repaint the row.
    if (el.textContent !== text) el.textContent = text;
  }

  private setClaimEnabled(enabled: boolean): void {
    const btn = this.contentEl?.querySelector<HTMLButtonElement>('[data-action="claim-publish"]');
    if (btn) btn.disabled = !enabled;
  }

  // Releases a `checking` aria-busy left by setStatus without writing a new
  // terminal status — for the one success path that transitions away
  // instead of calling setStatus itself (see its call site).
  private clearBusy(): void {
    const el = this.contentEl?.querySelector<HTMLElement>(
      '[data-slot="availability-row"] [data-slot="availability"]',
    );
    el?.removeAttribute('aria-busy');
  }

  /**
   * Latch (or release) the whole name step around a register. Every entry
   * point back into the step — typing, Suggest, suggestion chips, Claim — goes
   * inert together, because each of them routes into runCheck, whose success
   * path re-enables Claim.
   */
  private setClaiming(on: boolean): void {
    this.claiming = on;
    const controls = this.contentEl?.querySelectorAll<HTMLInputElement | HTMLButtonElement>(
      '.onionpress-name-input, .onionpress-suggestion, [data-action="claim-publish"], [data-action="skip-name"]',
    );
    for (const el of controls ?? []) el.disabled = on;
  }

  private clearSuggestions(): void {
    const box = this.contentEl?.querySelector<HTMLElement>('[data-slot="suggestions"]');
    if (box) box.innerHTML = '';
  }

  private renderSuggestions(names: string[] | null | undefined): void {
    const box = this.contentEl?.querySelector<HTMLElement>('[data-slot="suggestions"]');
    if (!box) return;
    box.innerHTML = '';
    for (const name of names ?? []) {
      const chip = document.createElement('button');
      chip.type = 'button';
      chip.className = 'moss-link--subtle onionpress-suggestion';
      chip.textContent = name;
      chip.addEventListener('click', () => {
        this.nameValue = name;
        const input = this.contentEl?.querySelector<HTMLInputElement>('.onionpress-name-input');
        if (input) input.value = name;
        this.runCheck();
      });
      box.appendChild(chip);
    }
  }

  private async handleClaim(): Promise<void> {
    if (this.claiming) return;
    const name = this.nameValue.trim();
    const v = validateOnionName(name);
    if (!v.ok) {
      this.setStatus('bad', describeOnionNameError(v));
      return;
    }
    this.clearCheckTimer(); // a pending debounce must not fire mid-register
    this.setClaiming(true);
    // A register is not a check — narrate it as the claim it is, so the
    // success screen's "claimed" vocabulary traces back to this line.
    this.setStatus('checking', t('onionpress.name.claiming'));

    // Every failure path must release the latch: claiming disables the whole
    // step, so an early return without releasing strands the user on a dead
    // step with no way to retry the name or a suggestion. `restore` is that
    // guarantee — it covers the register invoke AND the setDeploymentSiteUrl
    // invoke the adapter chains behind it, either of which can reject.
    const res = await runGuarded({
      action: () => this.deps.onionpressNameRegister(name),
      onError: (message) => this.setStatus('bad', message),
      restore: () => this.setClaiming(false),
      stale: () => this.gone(),
    });
    if (!res) return; // rejected or closed — restore() already released the step
    if (res.status === 'error') {
      this.setStatus('bad', res.error);
      return;
    }
    if (!res.data.ok) {
      this.setStatus('bad', res.data.error || t('publish.unavailable'));
      this.renderSuggestions(res.data.suggestions);
      // The latch release re-enabled the whole step, but THIS name is now
      // known-taken — Claim stays off until a new check clears it, matching
      // runCheck's own bad path. (Re-claiming a taken name only fails again
      // server-side; this is consistency, not a safety latch.)
      this.setClaimEnabled(false);
      return;
    }

    // Register persists site_url server-side. Capture the canonical.
    this.onionUrl = res.data.url ?? '';
    this.onionAddress = res.data.address || hostFromUrl(this.onionUrl);

    // Every OTHER exit from `checking` writes a terminal setStatus, which is
    // what clears aria-busy (see setStatus's own comment). This is the one
    // success exit that instead jumps straight to transitionTo(), which
    // wipes the row via renderStep()'s innerHTML reset — so without this,
    // the region is torn down still marked busy and the held "Claiming your
    // name" announcement never resolves into anything a screen reader reads.
    this.clearBusy();

    if (this.mode === 'claim') {
      // The site is already live — a name is a display-only addition here,
      // not a new deploy. Re-running the deploy would republish unrelated
      // pending changes the user never asked this modal to touch.
      this.onClaimed?.();
      this.transitionTo('success');
      return;
    }

    this.transitionTo('deploying');
    await this.runDeploy();
  }

  // ---- deploying ----

  private renderDeploying(): HTMLElement {
    if (this.deployError) {
      const wrap = document.createElement('div');
      wrap.className = 'onionpress-loading moss-stack';
      const title = document.createElement('h2');
      title.className = 'moss-modal-title';
      title.textContent = t('onionpress.deploy_failed');
      wrap.appendChild(title);

      const msg = document.createElement('p');
      msg.className = 'onionpress-deploy-error';
      msg.setAttribute('data-slot', 'deploy-error');
      msg.textContent = this.deployError;
      wrap.appendChild(msg);

      const retry = document.createElement('button');
      retry.className = 'moss-btn moss-btn-primary';
      retry.setAttribute('data-action', 'retry-deploy');
      retry.textContent = t('onionpress.empty.retry');
      retry.addEventListener('click', () => void this.runDeploy());
      wrap.appendChild(retry);
      return wrap;
    }

    const loading = this.loadingStep(t('onionpress.deploying'));
    loading.classList.add('moss-stack');
    return loading;
  }

  private async runDeploy(): Promise<void> {
    this.deployError = null;
    if (this.step !== 'deploying') this.transitionTo('deploying');
    else if (this.contentEl) this.renderStep(this.contentEl);

    await runGuarded({
      action: () => this.deps.deploy(),
      onOk: (out) => {
        if (!out.ok) {
          this.deployError = out.message ?? t('onionpress.deploy_failed');
          return;
        }
        this.onDeploySucceeded(out.url);
      },
      // A rejected deploy left the spinner turning with no error and no Retry.
      onError: (message) => {
        this.deployError = message;
      },
      // Redraw the deploying step so a recorded error replaces the spinner with
      // the message + Retry. Skipped once the success transition has happened,
      // which has already redrawn.
      restore: () => {
        if (this.step === 'deploying' && this.contentEl) this.renderStep(this.contentEl);
      },
      stale: () => this.gone(),
    });
  }

  private onDeploySucceeded(url: string | null): void {
    // Prefer the registered address; fall back to the deploy result's URL.
    if (url && !this.onionUrl) {
      this.onionUrl = url;
      this.onionAddress = hostFromUrl(url);
    }

    // Keep the deploy handler + deployment-tab honest for OnionPress.
    eventBus.emit<FirstPublishCompleteEvent>(Events.FIRST_PUBLISH_COMPLETE, {
      url: this.onionUrl,
      method: 'onionpress',
      folder: this.folderPath,
    });

    // Fresh check: the generation just committed has no verdict yet. The
    // supervisor's `checking` transition lands moments later and repaints via
    // onPublishVerdict — the screen never has to ask.
    this.reachable = null;
    this.bootstrapPct = null;
    this.verdictHttpCode = null;
    this.transitionTo('success');
  }

  /**
   * Render the supervisor's verdict. State only + a subline patch:
   * `syncSubline` no-ops until the success screen is on, and `renderSuccess`
   * reads the same fields at paint. `onDeploySucceeded` resets them — a
   * verdict predating the commit belongs to the previous generation and must
   * not color the fresh check. Claim mode keeps its own static copy — the
   * site's liveness is not what that screen is about.
   */
  private onPublishVerdict(v: PublishVerdict): void {
    if (v.state === 'checking') {
      this.reachable = null;
      this.bootstrapPct = v.bootstrap_pct;
      this.verdictHttpCode = null;
    } else if (v.state === 'live') {
      this.reachable = true;
      this.verdictHttpCode = null;
    } else {
      this.reachable = false;
      this.verdictHttpCode = v.http_code;
      this.bootstrapPct = v.bootstrap_pct;
    }
    if (this.mode !== 'claim') this.syncSubline();
  }

  /**
   * Bring the subline into line with `this.reachable`, creating or removing
   * the element as needed. A subline patch rather than a full renderStep():
   * that would wipe the copy-button's transient "copied" state, re-enable an
   * in-flight "View on Tor" button, and drop any [data-slot="view-error"]
   * message the click handler appended.
   *
   * It is not always present any more: the success screen carries a subline
   * only while there is something to say. So a probe that flips null → false
   * has to ADD the warning line, and one that clears it has to remove it —
   * back when the line was unconditional this was a text swap.
   */
  private syncSubline(): void {
    const wrap = this.contentEl?.querySelector<HTMLElement>('.onionpress-success');
    if (!wrap) return;
    const existing = wrap.querySelector<HTMLElement>('[data-slot="success-subline"]');
    const text = this.successSubline();

    const title = wrap.querySelector('h2');
    if (title && this.mode !== 'claim') title.textContent = this.successTitle();

    if (!text) {
      existing?.remove();
      return;
    }
    if (existing) {
      existing.textContent = text;
      return;
    }
    const subline = document.createElement('p');
    subline.className = 'first-publish-success-subline';
    subline.setAttribute('data-slot', 'success-subline');
    subline.textContent = text;
    // Directly under the title, where it read before it became conditional.
    wrap.firstChild?.after(subline);
  }

  /**
   * Is the site live, or is it not? The third value is honest
   * ignorance, and it is allowed to look like neither answer — never like the
   * good one. Mirrors `classifyLiveness` in the OnionPress plugin; the two
   * surfaces must agree because the user sees them minutes apart.
   */
  private liveness(): 'live' | 'not-live' | 'checking' {
    if (this.reachable === true) return 'live';
    if (this.reachable === false) return 'not-live';
    return 'checking';
  }

  private successTitle(): string {
    switch (this.liveness()) {
      case 'live':
        return liveTitle();
      case 'not-live':
        return notLiveTitle();
      case 'checking':
        return checkingTitle();
    }
  }

  private successSubline(): string {
    switch (this.liveness()) {
      case 'live':
        return ''; // the title already said it; a second line would restate it
      case 'not-live':
        // Terminal verdict: the same per-code diagnosis the advisory
        // carries, plus the one promise that makes closing safe.
        return `${diagnosisFor(this.verdictHttpCode)} ${modalKeepWatching()}`;
      case 'checking':
        return this.torConnectingSubline() ?? t('onionpress.success.subline_checking');
    }
  }

  /** When a checking verdict reports Tor mid-bootstrap, the copy can name the
   * actual cause (and its progress) instead of a vague wait. */
  private torConnectingSubline(): string | null {
    return this.bootstrapPct != null && this.bootstrapPct < 100
      ? verifyTorConnectingSubline(this.bootstrapPct)
      : null;
  }

  // ---- success ----

  private renderSuccess(): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'onionpress-success moss-stack';

    const title = document.createElement('h2');
    title.className = 'moss-modal-title';
    title.textContent =
      this.mode === 'claim' ? t('onionpress.claim.title') : this.successTitle();
    wrap.appendChild(title);

    // The title carries the verdict; the subline says what moss is doing about
    // it. When the site IS live the title has said everything, so there is no
    // subline at all — "Reachable on the Tor network" only restated it.
    const sublineText =
      this.mode === 'claim' ? t('onionpress.claim.subline') : this.successSubline();
    if (sublineText) {
      const subline = document.createElement('p');
      subline.className = 'first-publish-success-subline';
      subline.setAttribute('data-slot', 'success-subline');
      subline.textContent = sublineText;
      wrap.appendChild(subline);
    }

    // Name and address are INDEPENDENT identifiers — not long and short forms
    // of one thing:
    //
    //   name    → a referral. `onionpress.org/<name>` is clearnet and answers
    //             in any browser, but only with a bare 302 to the .onion — no
    //             landing page, nothing proxied. An ordinary browser follows
    //             it and fails; only Tor Browser arrives.
    //   address → the onion service itself. Needs Tor Browser.
    //
    // So the captions read as a pair. Resolution is `onionpress-directory.php`
    // on OnionHome — no browser extension, and OnionHeaven (which the old copy
    // credited) is the offline-failover system, with no part in naming.
    //
    // The name is DISPLAYED BARE and COPIED as the full URL — the same
    // text/copyValue split the address row already uses. Rendered
    // host-slash-slug it is URL-shaped, and a messaging app's linkifier turns
    // a pasted copy into a live link that dead-ends for every recipient
    // without Tor. moss emits no <a href> here, so the paste is the leak and
    // the fix belongs in the displayed text, not the affordance.
    if (this.nameValue) {
      wrap.appendChild(
        createCodeWithCopy({
          text: this.nameValue,
          slot: 'onion-name-claimed',
          copyAriaLabel: t('onionpress.success.name_copy'),
          copyValue: `https://${ONION_NAME_HOST}/${this.nameValue}`,
        }),
      );

      const nameCaption = document.createElement('p');
      nameCaption.className = 'onionpress-success-caption';
      nameCaption.textContent = t('onionpress.success.name_caption');
      wrap.appendChild(nameCaption);
    }

    // The .onion address, monospace, with an inline copy button (copies the URL).
    wrap.appendChild(
      createCodeWithCopy({
        text: this.onionAddress || hostFromUrl(this.onionUrl),
        slot: 'onion-address',
        copyAriaLabel: t('publish.copy'),
        copyValue: this.onionUrl,
      }),
    );

    const addrCaption = document.createElement('p');
    addrCaption.className = 'onionpress-success-caption';
    addrCaption.textContent = t('onionpress.success.address_caption');
    wrap.appendChild(addrCaption);

    // The CTA and its dismiss read as one unit, stacked — the same cluster
    // seta's first-publish success uses. Side by side at an xs gap, a filled
    // button and a bare text link crowd each other and flatten the hierarchy.
    const buttons = document.createElement('div');
    buttons.className = 'first-publish-cta-cluster';

    const viewBtn = document.createElement('button');
    viewBtn.className = 'moss-btn moss-btn-primary';
    viewBtn.setAttribute('data-action', 'view-on-tor');
    viewBtn.textContent = t('onionpress.view_on_tor');
    // A .onion needs Tor. Route through the backend, which prefers Tor Browser
    // when it's installed and otherwise falls through to the OS's own opener
    // (see `open_onion_url` in stack_install.rs); surface its message if even
    // that fails rather than leaving the user guessing.
    viewBtn.addEventListener('click', () => {
      viewBtn.disabled = true;
      void runGuarded({
        action: () => this.deps.onionpressOpenUrl(this.onionUrl),
        onOk: (res) => {
          if (res.status === 'error') this.showViewError(res.error);
        },
        onError: (message) => this.showViewError(message),
        restore: () => {
          viewBtn.disabled = false;
        },
        stale: () => this.gone(),
      });
    });
    buttons.appendChild(viewBtn);

    const laterBtn = document.createElement('button');
    laterBtn.className = 'moss-btn moss-btn-secondary';
    laterBtn.setAttribute('data-action', 'later');
    laterBtn.textContent = t('publish.later');
    laterBtn.addEventListener('click', () => this.close());
    buttons.appendChild(laterBtn);

    wrap.appendChild(buttons);
    return wrap;
  }
}
