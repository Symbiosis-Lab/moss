/**
 * Email composer surface — the action-panel "room" for composing + sending an
 * article email. Rendered into the editor webview's `#moss-editor-cm` slot by
 * `editor-main.ts` when the URL carries `?compose=<article-id>`.
 *
 * It reuses the editor's CM6 (`mountBodyEditor`) for the body and the
 * draft auto-save (`emailDraftSave`, 2s debounce + dirty-flag flush-on-close).
 * Send dispatches the DRAFT via `emailSendDraft` (never rewrites the post) and,
 * on success, emits a cross-webview `email-send-result` event so the deploy
 * progress card (preview webview) resolves.
 */

import { emit, listen } from "../platform/listen";
import { commands, type SendArticleArgs, type PublishVerdict } from "../bindings";
import { showToast, showAck } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { bindAction } from "@symbiosis-lab/moss-ui/ui/shared/ui/run-action";
import { daysText, followSend } from "./email-send-follow";
import { mountBodyEditor, type BodyEditorHandle } from "../workflows/email/composer-body-editor";
import { gatherComposerContext, type ComposerContext } from "../workflows/email/composer-context";
import { subscribePublishVerdict } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";
import type { Composer, ComposerOpen } from "@symbiosis-lab/moss-ui/ui/host";
import {
  scopeToHumanName, netAudience, formatSendSummary, mountAudiencePill,
  type AudienceChoice, type AudiencePill,
} from "../workflows/email/audience-display";
import { langName } from "@symbiosis-lab/moss-ui/ui/i18n/lang-names";
import { InlineEdit } from "@symbiosis-lab/moss-ui/ui/components/inline-edit";
import { markDragRegion, createDragSpacer } from "@symbiosis-lab/moss-ui/ui/window-drag";
import { t, formatNumber } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { receiptLiveTitle } from "../shared/publish-verify-strings";

/** Cross-webview event: composer (action-panel) → deploy-handler (preview). */
export const EMAIL_SEND_RESULT_EVENT = "email-send-result";

/**
 * Normalise a lowercase IANA language tag to BCP-47 for use in HTML `lang`
 * attributes.
 *
 * Rules:
 *   - 2-letter primary subtag + 2-letter region: uppercase the region.
 *     `pt-br` → `pt-BR`
 *   - 2-letter primary subtag + 4-letter script: title-case the script.
 *     `zh-hans` → `zh-Hans`, `zh-hant` → `zh-Hant`
 *   - Bare 2/3-letter primary subtag: return as-is (already valid).
 *     `en` → `en`, `und` → `und`
 * Exported for unit-testing.
 */
export function bcp47(scope: string): string {
  if (!scope) return scope;
  const parts = scope.split("-");
  if (parts.length === 1) return parts[0]; // bare tag
  const primary = parts[0];
  const sub = parts[1];
  if (sub.length === 2) {
    // Region subtag — uppercase
    return `${primary}-${sub.toUpperCase()}`;
  }
  if (sub.length === 4) {
    // Script subtag — Title Case
    return `${primary}-${sub[0].toUpperCase()}${sub.slice(1).toLowerCase()}`;
  }
  // Fallback: return as-is
  return scope;
}

/**
 * Render a grayed loading skeleton into `container` while `gatherComposerContext`
 * is in-flight. `renderComposer` replaces this via `container.innerHTML = ""`.
 *
 * Mirrors the real layout: title-bar strip → 3 header rows → body placeholder.
 */
export function renderComposerSkeleton(container: HTMLElement): void {
  const skel = document.createElement("div");
  skel.className = "moss-composer__skeleton";

  const titlebar = document.createElement("div");
  titlebar.className = "moss-composer__skeleton-titlebar";
  skel.appendChild(titlebar);

  const header = document.createElement("div");
  header.className = "moss-composer__skeleton-header";
  for (let i = 0; i < 4; i++) {
    const row = document.createElement("div");
    row.className = "moss-composer__skeleton-row";
    header.appendChild(row);
  }
  skel.appendChild(header);

  const body = document.createElement("div");
  body.className = "moss-composer__skeleton-body";
  skel.appendChild(body);

  container.appendChild(skel);
}

export interface ComposerHandle {
  /** Flush any pending auto-save + destroy CM6. Call on unmount/teardown. */
  destroy(): void;
  /** Feed a fresh (or cleared) moss-hosting verdict into the Send gate. The
   *  one subscription is `mountComposer`'s, which forwards every event here. */
  setVerdict(verdict: PublishVerdict | null): void;
  /** Shut it unsent, as Esc does; nothing while a send is in flight. */
  shut(): void;
  /** Persist an unsaved edit now and resolve once the draft write has landed
   * (the panel switch and app shutdown await this before the webview dies).
   * No-op while a send is in flight. */
  flush(): Promise<void>;
}

export interface ComposerDeps {
  /** Close the action panel (the composer self-closes on Send/Cancel). */
  onClose: () => void;
}

/** Best-effort pull of the moss-hosting verdict for the Send gate: a failure,
 *  thrown or rejected, gates like "no verdict". */
async function pullMossVerdict(folder: string): Promise<PublishVerdict | null> {
  try {
    return await commands.getPublishVerdict("moss", folder);
  } catch {
    return null;
  }
}

/**
 * The desktop's fill of the UI's `composer` slot: the skeleton at once, then
 * the composer once its context and the moss-hosting verdict are in. One
 * verdict subscription, started before either await and alive for the
 * composer's whole life, keeps a verdict that lands during startup: kept until
 * mount, forwarded after.
 */
export async function mountComposer(container: HTMLElement, open: ComposerOpen): Promise<Composer> {
  renderComposerSkeleton(container);
  let latestVerdict: PublishVerdict | null = null;
  let forwardVerdict: ((v: PublishVerdict) => void) | null = null;
  const unsubVerdict = subscribePublishVerdict(() => open.projectRoot, "moss", (v) => {
    latestVerdict = v;
    forwardVerdict?.(v);
  });
  let shut = (): void => { void emit("email-room-closed", {}); void commands.closeActionPanel(); };
  const unlistenShut = listen("email-room-shut", () => shut());
  const [ctx, pulledVerdict] = await Promise.all([
    gatherComposerContext(open.projectRoot, open.articleId, open.deployedUrl),
    pullMossVerdict(open.projectRoot),
  ]);
  const handle = renderComposer(container, ctx, { onClose: () => void commands.closeActionPanel() }, latestVerdict ?? pulledVerdict);
  forwardVerdict = (v) => handle.setVerdict(v);
  shut = () => handle.shut();
  return {
    destroy: () => { unsubVerdict(); void unlistenShut.then((un) => un()); handle.destroy(); },
    flush: () => handle.flush(),
  };
}

const DRAFT_SAVE_DEBOUNCE_MS = 2000;

interface ComposerState {
  ctx: ComposerContext;
  subject: string;
  preview: string;
  /**
   * Editable from-name: seeded from `ctx.fromName` on open; updated by the
   * IdentityBlock name input. Used as `site_name` in `buildSendArgs` so the
   * display name the user typed takes effect on send.
   */
  fromName: string;
  /**
   * Per-draft in-memory audience scope override. Seeded from `ctx.audienceScope` on
   * open; updated when the user changes the multi-group `<select>`. Does NOT write
   * to config.toml — resets to path-derived scope on next open.
   * The send path reads `state.audienceScope` (not `ctx.audienceScope`) so a
   * within-session scope change takes effect immediately.
   */
  audienceScope: string;
  /** The most recent moss-hosting verdict, `null` before the
   * first pull/event — seeded from `renderComposer`'s `initialVerdict`,
   * updated by `setVerdict()`. Read by `updateSendState` via `mossVerdictGate`. */
  mossVerdict: PublishVerdict | null;
  bodyEditor: BodyEditorHandle | null;
  /**
   * Handle for the FROM-row InlineEdit (sender name). Kept in state so
   * destroy() can call nameEdit.destroy() to remove the 3 input listeners.
   */
  nameEdit: InlineEdit | null;
  saveTimer: ReturnType<typeof setTimeout> | null;
  dirty: boolean;
  /**
   * The publish has heard how this ended: sent, skipped or shut. `destroy()`
   * says shut for any end that has not been told.
   */
  resolved: boolean;
  /** Who got this article in an earlier send, once a send is answered with that. */
  sentEarlier?: number;
  /** `confirmSend` is in flight: the body is sealed and Escape is inert. */
  sending: boolean;
  sendBtn: HTMLButtonElement;
  banner: HTMLElement | null;
  root: HTMLElement;
  /**
   * Overlay-open flag consumed by `escHierarchy()`. Defaults false.
   * The recap sheet sets `recapOpen = true` when the recap is visible.
   * Adding a new overlay: add a flag here and prepend a check in `escHierarchy()`.
   */
  recapOpen: boolean;
  /** Lower-cased emails left out of THIS send (per-send, never persisted per subscriber). */
  excluded: Set<string>;
  audiencePill?: AudiencePill;
  /** The addresses left out, frozen at recap-open time with the locked audience. */
  lockedLeftOut: string[];
  /** Everyone the author left out, whatever the list here says of them: the service applies those it finds. */
  lockedExcluded: string[];
  /**
   * The audience locked at recap-open time. Computed from
   * `state.audienceScope` when the user clicks Send → prevents the server from
   * re-resolving the audience between the open and click events.
   * `null` until the first openRecap call; always concrete (type:'all' or
   * type:'scope') thereafter.
   */
  lockedAudience: SendArticleArgs["audience"];
  /** Reference to the recap overlay element for close/remove. */
  recapEl: HTMLElement | null;
}

/** The body as it will be persisted/sent: the CM6 buffer. An email body never
 * carries frontmatter — Rust splits it off the article once, when it seeds. */
function currentBody(state: ComposerState): string {
  return state.bodyEditor?.getContent() ?? state.ctx.body;
}

/** The one net count: deliverable in `scope`, minus the left-out list. Callers that only
 * know a count (no subscriber list) fall back to ctx.audienceCount. */
function netFor(state: ComposerState, scope: string) {
  const { ctx } = state;
  if (ctx.subscribers.length === 0) {
    return { gross: ctx.audienceCount, total: ctx.audienceCount, leftOut: [] as string[] };
  }
  return netAudience(ctx.subscribers, scope, state.excluded);
}

/** `leftOut` is the list that applies to this send: `[]` for a test send, everyone the author left out for a real one. */
function buildSendArgs(state: ComposerState, audience: SendArticleArgs["audience"], leftOut: string[]): SendArticleArgs {
  const { ctx } = state;
  return {
    project_path: ctx.projectPath,
    article_id: ctx.articleId,
    title: state.subject || ctx.subject,
    description: state.preview || null,
    body_markdown: currentBody(state),
    article_scope: ctx.articleScope,
    site_base_url: ctx.siteBaseUrl,
    // Use the editable fromName (IdentityBlock name input) so a renamed display
    // name takes effect on send. Seeded from ctx.fromName, which itself falls
    // back to the site name when no identity is configured (see gatherComposerContext).
    site_name: state.fromName,
    subject: state.subject || ctx.subject,
    preview: state.preview,
    audience,
    left_out: leftOut,
  };
}

function flushDraftSave(state: ComposerState): Promise<unknown> {
  const { ctx } = state;
  state.dirty = false;
  return commands.emailDraftSave(
    ctx.projectPath,
    ctx.articleId,
    state.subject,
    state.preview,
    currentBody(state),
    [...state.excluded],
  );
}

function scheduleDraftSave(state: ComposerState): void {
  state.dirty = true;
  if (state.saveTimer) clearTimeout(state.saveTimer);
  state.saveTimer = setTimeout(() => {
    state.saveTimer = null;
    flushDraftSave(state);
  }, DRAFT_SAVE_DEBOUNCE_MS);
}

function formatCount(n: number): string {
  return formatNumber(n);
}

/**
 * "{name} · {count} subscriber(s)" with the English singular/plural branch made
 * at the call site (per i18n convention — no plural engine). Chinese maps both
 * forms to one key. `count` must be > 0 (the zero case uses `audienceNoneNamed`).
 */
function audienceCountLabel(name: string, count: number): string {
  const key = count === 1 ? "composer.subscriberCountOne" : "composer.subscriberCountOther";
  return t(key, { name, count: formatCount(count) });
}

/**
 * Whether the moss-hosting verdict should block Send, and its reason text
 * (the publish receipt's wording ladder — `receiptLiveTitle`, never a
 * second ladder here). `live`/`unreachable_here` send anyway (the server
 * confirmed the page; `unreachable_here` is only this computer's own
 * connection, `outdated` a page whose new version moss cannot see yet). `checking`/`offline`/`incomplete` block. `null` (no
 * verdict) sends anyway — today's behaviour. `unreachable` is OnionPress's
 * own state and never rides a `moss`-target verdict; treated like `live`.
 */
function mossVerdictGate(
  verdict: PublishVerdict | null,
  host: string,
): { blocked: boolean; reason: string | null } {
  if (!verdict) return { blocked: false, reason: null };
  switch (verdict.state) {
    case "checking":
    case "offline":
    case "incomplete":
      return { blocked: true, reason: receiptLiveTitle(verdict.state, host) };
    case "live":
    case "unreachable_here":
    case "outdated":
    case "unreachable":
      return { blocked: false, reason: null };
  }
}

/** Render the composer into `container`. `initialVerdict` is the verdict
 *  `mountComposer` pulled; `null` gates like "no verdict". */
export function renderComposer(
  container: HTMLElement,
  ctx: ComposerContext,
  deps: ComposerDeps,
  initialVerdict: PublishVerdict | null = null,
): ComposerHandle {
  container.innerHTML = "";

  const root = document.createElement("div");
  root.className = "moss-composer";
  root.setAttribute("data-role", "email-composer");

  // --- Title bar (self-owned: back + drag region + send cluster) ----------
  const titlebar = document.createElement("header");
  titlebar.setAttribute("role", "banner");
  titlebar.setAttribute("aria-label", t("composer.titlebarAria"));
  titlebar.className = "moss-composer__titlebar";
  markDragRegion(titlebar);

  const srHeading = document.createElement("h1");
  srHeading.className = "sr-only";
  srHeading.textContent = t("composer.titlebarAria");
  titlebar.appendChild(srHeading);

  const dragSpacer = createDragSpacer("moss-composer__titlebar-spacer");
  titlebar.appendChild(dragSpacer);

  // State must be created before wiring event listeners on titlebar buttons.
  const state: ComposerState = {
    ctx,
    subject: ctx.subject,
    preview: ctx.preview,
    fromName: ctx.fromName,
    audienceScope: ctx.audienceScope,
    mossVerdict: initialVerdict,
    bodyEditor: null,
    nameEdit: null,
    saveTimer: null,
    dirty: false,
    resolved: false,
    sending: false,
    sendBtn: document.createElement("button"),
    banner: null,
    root,
    recapOpen: false,
    excluded: new Set(ctx.leftOut.map((a) => a.toLowerCase())),
    lockedLeftOut: [],
    lockedExcluded: [],
    lockedAudience: null,
    recapEl: null,
  };

  // Title bar action cluster: send-test | send. There is no back button: the
  // bar replaces the editor's breadcrumb row, and Escape (escHierarchy) or the
  // shell's panel switch leave the composer.
  const sendCluster = document.createElement("div");
  sendCluster.className = "moss-composer__titlebar-actions";

  const sendTestBtn = document.createElement("button");
  sendTestBtn.className = "moss-composer__btn moss-composer__btn--secondary";
  sendTestBtn.setAttribute("data-action", "send-test");
  sendTestBtn.textContent = t("composer.sendTest");
  // Explicit aria-label kept in sync with account email.
  sendTestBtn.setAttribute(
    "aria-label",
    ctx.accountEmail
      ? t("composer.sendTestAriaAt", { email: ctx.accountEmail })
      : t("composer.sendTestAria"),
  );
  // A test send is a network round trip with nothing else on screen to show for
  // it, so the click has to change the button itself: `runAction` paints the busy
  // state before the request leaves, holds the guard so a second click can't fire
  // a second test, and always ends in words — an ack naming the address the test
  // went to, or a toast saying it didn't. Silence would make a failed test indistinguishable
  // from a delivered one. Unlike the real send this reports through a toast, not
  // the banner: the banner belongs to the send that is about to go to everybody.
  bindAction(sendTestBtn, {
    name: "email.send-test",
    busyLabel: t("composer.sendTestSending"),
    run: () => commands.emailSendTest(buildSendArgs(state, { type: "test", value: ctx.accountEmail }, [])),
    okMessage: t("composer.sendTestSent", { email: ctx.accountEmail }),
    failMessage: (error) => t("composer.sendTestFailed", { error }),
    // The composer's host clears the container on teardown; once that has
    // happened there is no button left to un-busy. A failure still toasts.
    stale: () => !state.root.isConnected,
  });
  // Guard: disable send-test when no account email is configured.
  if (!ctx.accountEmail) {
    sendTestBtn.disabled = true;
    Object.assign(sendTestBtn.dataset, { tooltip: t("composer.sendTestNeedsEmail"), tooltipPosition: "bottom" });
  }

  state.sendBtn.className = "moss-composer__btn moss-composer__btn--primary";
  state.sendBtn.setAttribute("data-action", "send-now");
  state.sendBtn.addEventListener("click", () => openRecap(state, deps));

  const skipBtn = document.createElement("button");
  skipBtn.className = "moss-composer__btn moss-composer__btn--secondary";
  skipBtn.setAttribute("data-action", "skip-email");
  skipBtn.textContent = t("copies.action.skip");
  skipBtn.setAttribute("aria-label", t("publish_receipt.action_skip_email"));
  skipBtn.addEventListener("click", () => leave("email-room-skipped"));

  sendCluster.append(skipBtn, sendTestBtn);
  sendCluster.appendChild(state.sendBtn);
  titlebar.appendChild(sendCluster);
  root.appendChild(titlebar);

  // --- Shared send-state helper -----------------------------------
  // Single source of truth for the send button label/disabled state AND the
  // disabled-reason strip. `disabledReasonEl` is set below once the strip is
  // constructed so the helper can toggle it when the multi-group select changes.
  let disabledReasonEl: HTMLElement | null = null;
  // initialCount: set by the TO row builder; ctx.audienceCount for the normal
  // case, or recomputed via netFor when a scope desync is corrected.
  let initialCount: number = netFor(state, state.audienceScope).total;
  // Remembered so setVerdict() can re-run the gate after a live
  // PublishVerdict without also being handed the count.
  let lastCount: number = initialCount;

  /**
   * Update the send button label/aria-label/disabled state and the disabled-reason
   * strip atomically from a concrete count. Callers supply the count so they can
   * choose the right source: ctx.audienceCount (initial render) or
   * netFor(state, scope).total (audience pill change).
   *
   * A blocked moss verdict disables Send too. Zero-audience wins
   * when both are true (its wording is test-pinned), so the verdict reason
   * only shows once there is somebody to send to.
   */
  function updateSendState(count: number): void {
    lastCount = count;
    const audienceEmpty = count === 0;
    const { blocked, reason } = mossVerdictGate(state.mossVerdict, ctx.siteName);
    state.sendBtn.textContent = t("composer.sendArrow", { count: formatCount(count) });
    state.sendBtn.setAttribute("aria-label", t("composer.sendNewsletterAria", { count: formatCount(count) }));
    state.sendBtn.disabled = audienceEmpty || blocked;
    if (disabledReasonEl) {
      const everyoneLeftOut = audienceEmpty && netFor(state, state.audienceScope).leftOut.length > 0;
      disabledReasonEl.textContent = audienceEmpty
        ? t(everyoneLeftOut ? "composer.everyoneLeftOut" : "composer.noConfirmedInScope")
        : (reason ?? (ctx.mayHoldMembersText ? t("composer.mayHoldMembersText") : ""));
      disabledReasonEl.hidden = !(audienceEmpty || blocked || ctx.mayHoldMembersText);
    }
  }

  // --- Header (FROM / TO / SUBJECT / PREVIEW) ------------------------------
  const header = document.createElement("div");
  header.className = "moss-composer__header";

  // `field` is the STABLE lowercase key for the `data-field` attribute (used by
  // tests + CSS selectors); `label` is the translated visible row label.
  const addRow = (field: string, label: string, build: (valueCell: HTMLElement) => void) => {
    const l = document.createElement("div");
    l.className = "moss-composer__label";
    // data-field on the label mirrors the value cell's key, enabling CSS to target
    // label alignment per field (e.g. .moss-composer__label[data-field="preview"]).
    l.setAttribute("data-field", field);
    l.textContent = label;
    const v = document.createElement("div");
    v.className = "moss-composer__value";
    v.setAttribute("data-field", field);
    build(v);
    header.appendChild(l);
    header.appendChild(v);
  };

  addRow("from", t("composer.rowFrom"), (v) => {
    // ── IdentityBlock ────────────────────────────
    // Sender name → InlineEdit (blur-autosave). Address shown inline as muted
    // mono text. Disclosure panel and ? info button removed
    // The real sending address is always noreply@mosspub.com (built server-side
    // from from_name / site_name). The per-site siteEmailLocalPart is NOT the
    // actual From: header address; displaying it was misleading.
    // Row layout: flex via .moss-composer__value[data-field="from"] CSS rule.

    // Name InlineEdit (store in state so destroy() can clean up listeners)
    const nameEdit = new InlineEdit({
      initialValue: ctx.fromName,
      ariaLabel: t("composer.senderName"),
      validationMode: "blur-autosave",
      placeholder: t("composer.senderNamePlaceholder"),
      onCommit: (name) => {
        state.fromName = name;
        scheduleDraftSave(state);
      },
    });
    state.nameEdit = nameEdit;
    v.appendChild(nameEdit.el);

    // Inline sending address — constant shared noreply address, muted monospace.
    // The real From: header is always noreply@mosspub.com (built server-side);
    // the per-site siteEmailLocalPart is NOT the actual sender.
    const senderAddr = "noreply@mosspub.com";
    const addrInline = document.createElement("span");
    addrInline.className = "moss-composer__from-addr-inline";
    addrInline.setAttribute("aria-label", t("composer.fromAddrAria", { address: senderAddr }));
    addrInline.textContent = `‹${senderAddr}›`;
    v.appendChild(addrInline);
  });

  addRow("to", t("composer.rowTo"), (v) => {
    // The TO row flex container holds either a read-only summary (single group)
    // or an underline select (multiple groups), plus a trailing Subscribers ↗ button.
    // Row layout: flex via .moss-composer__value[data-field="to"] CSS rule.

    const isMultiGroup = ctx.siteLangs.length > 1;

    // One choice per audience: All plus each language on a multi-language site,
    // otherwise just the article's own.
    const nameOf = (scope: string): string =>
      scope === ""
        ? t("composer.audienceAll")
        : (isMultiGroup ? langName(scope) : "") || scopeToHumanName(scope, ctx.emailAudiences) || scope;
    const choices: AudienceChoice[] = isMultiGroup
      ? [
          { scope: "", name: nameOf("") },
          ...ctx.siteLangs.filter((a) => a.scope !== "").map((a) => ({ scope: a.scope, name: nameOf(a.scope) })),
        ]
      : [{ scope: state.audienceScope, name: nameOf(state.audienceScope) }];

    // A scope that is not among the choices would make the pill show
    // one audience and the send path use another — resync to what the pill shows.
    if (!choices.some((c) => c.scope === state.audienceScope)) {
      state.audienceScope = choices[0].scope;
      initialCount = netFor(state, state.audienceScope).total;
    }

    // "{name} · {N} subscriber(s)". CJK names wrapped in <span lang="{bcp47(scope)}">.
    const paintLabel = (host: HTMLElement, choice: AudienceChoice, N: number): void => {
      host.textContent = "";
      host.classList.remove("moss-composer__to-summary--empty");
      if (N === 0 && netFor(state, choice.scope).gross === 0) {
        host.textContent = isMultiGroup
          ? t("composer.audienceNoneNamed", { name: choice.name })
          : t("composer.noSubscribersYet");
        // A CSS class, not inline style, so dark-mode tokens apply.
        if (!isMultiGroup) host.classList.add("moss-composer__to-summary--empty");
      } else if (/[^ -ÿ]/.test(choice.name)) {
        const nameSpan = document.createElement("span");
        nameSpan.setAttribute("lang", bcp47(choice.scope || "und"));
        nameSpan.textContent = choice.name;
        host.appendChild(nameSpan);
        // Trailing " · {count} subscriber(s)" fragment (the name lives in the lang span).
        const suffixKey = N === 1 ? "composer.subscriberCountSuffixOne" : "composer.subscriberCountSuffixOther";
        host.appendChild(document.createTextNode(t(suffixKey, { count: formatCount(N) })));
      } else {
        host.textContent = audienceCountLabel(choice.name, N);
      }
    };

    if (ctx.subscribers.length > 0 || isMultiGroup) {
      state.audiencePill = mountAudiencePill(v, {
        subscribers: ctx.subscribers,
        choices,
        excluded: state.excluded,
        getScope: () => state.audienceScope,
        setScope: (scope) => { state.audienceScope = scope; },
        paintLabel,
        // Keeps the Send label, its aria-label, the disabled state AND the
        // disabled-reason strip in sync with the scope, net of the left-out list.
        onChange: () => {
          updateSendState(netFor(state, state.audienceScope).total);
          scheduleDraftSave(state);
        },
      });
    } else {
      // Count-only callers (no subscriber list): a read-only summary, nothing to pick from.
      const summary = document.createElement("span");
      summary.className = "moss-composer__to-summary";
      paintLabel(summary, choices[0], ctx.audienceCount);
      v.appendChild(summary);
    }

    // Trailing icon-only settings button — pushed right via margin-inline-start:auto.
    const manageBtn = document.createElement("button");
    manageBtn.type = "button";
    manageBtn.className = "moss-composer__to-settings";
    manageBtn.setAttribute("data-action", "open-subscribers");
    manageBtn.setAttribute("aria-label", t("composer.openSubscribersAria"));
    Object.assign(manageBtn.dataset, { tooltip: t("composer.subscribersLink"), tooltipPosition: "bottom" });
    manageBtn.textContent = "↗";
    manageBtn.addEventListener("click", () => {
      void emit("open-settings-section", { section: "email" });
    });
    v.appendChild(manageBtn);
  });

  addRow("subject", t("composer.rowSubject"), (v) => {
    const input = document.createElement("input");
    input.type = "text";
    input.id = "composer-subject";
    input.className = "moss-composer__field";
    input.setAttribute("aria-label", t("composer.subjectAria"));
    input.value = ctx.subject;
    input.placeholder = t("composer.subjectPlaceholder");

    const warning = document.createElement("p");
    warning.setAttribute("data-role", "subject-warning");
    warning.className = "moss-composer__subject-warning";
    warning.textContent = t("composer.subjectWarning");
    warning.hidden = ctx.subject.trim().length > 0;

    input.addEventListener("input", () => {
      state.subject = input.value;
      warning.hidden = input.value.trim().length > 0;
      scheduleDraftSave(state);
    });
    v.appendChild(input);
    v.appendChild(warning);
  });

  addRow("preview", t("composer.rowPreview"), (v) => {
    const textarea = document.createElement("textarea");
    textarea.id = "composer-preview";
    textarea.className = "moss-composer__field moss-composer__field--preview";
    textarea.setAttribute("aria-label", t("composer.previewAria"));
    textarea.value = ctx.preview;
    textarea.placeholder = t("composer.previewPlaceholder");
    textarea.rows = 1;

    const PREVIEW_DISPLAY_MAX = 150;

    const counter = document.createElement("span");
    counter.setAttribute("data-role", "preview-count");
    counter.setAttribute("aria-live", "polite");
    counter.setAttribute("aria-atomic", "true");
    counter.className = "moss-composer__preview-count";

    function updateCounter(len: number): void {
      counter.hidden = len < 100;
      if (counter.hidden) return;
      const display = len > PREVIEW_DISPLAY_MAX ? `150+ / ${PREVIEW_DISPLAY_MAX}` : `${len} / ${PREVIEW_DISPLAY_MAX}`;
      counter.textContent = display;
      counter.classList.toggle("is-amber", len >= 100 && len < PREVIEW_DISPLAY_MAX);
      counter.classList.toggle("is-danger", len >= PREVIEW_DISPLAY_MAX);
    }
    updateCounter(ctx.preview.length);

    // JS height fallback for environments without `field-sizing: content` support.
    // Guard with typeof so the check doesn't throw in jsdom (which lacks CSS.supports).
    const supportsFieldSizing =
      typeof CSS !== "undefined" && typeof CSS.supports === "function"
        ? CSS.supports("field-sizing", "content")
        : false;
    function resizeTextarea(): void {
      if (!supportsFieldSizing) {
        textarea.style.height = "auto";
        textarea.style.height = `${textarea.scrollHeight}px`;
      }
    }
    resizeTextarea();

    textarea.addEventListener("input", () => {
      state.preview = textarea.value;
      updateCounter(textarea.value.length);
      resizeTextarea();
      scheduleDraftSave(state);
    });
    v.appendChild(textarea);
    v.appendChild(counter);
  });

  root.appendChild(header);

  // --- Write / Preview mode switch -------------------------------------------
  // No in-place "source view": the switch replaces the body editor with a
  // sandboxed render of the actual send/preview HTML (emailPreviewRender),
  // never an editable surface.
  const modeSwitch = document.createElement("div");
  modeSwitch.className = "moss-composer__mode-switch";
  modeSwitch.setAttribute("role", "tablist");
  const writeBtn = document.createElement("button");
  writeBtn.type = "button";
  writeBtn.className = "moss-composer__mode-seg is-active";
  writeBtn.setAttribute("role", "tab");
  writeBtn.setAttribute("aria-selected", "true");
  writeBtn.setAttribute("data-action", "mode-write");
  writeBtn.textContent = t("composer.write");
  const previewBtn = document.createElement("button");
  previewBtn.type = "button";
  previewBtn.className = "moss-composer__mode-seg";
  previewBtn.setAttribute("role", "tab");
  previewBtn.setAttribute("aria-selected", "false");
  previewBtn.setAttribute("data-action", "mode-preview");
  previewBtn.textContent = t("composer.preview");
  modeSwitch.append(writeBtn, previewBtn);
  root.appendChild(modeSwitch);

  // --- Body (CM6 on the draft) ---------------------------------------------
  const bodySlot = document.createElement("div");
  bodySlot.className = "moss-composer__body";
  bodySlot.setAttribute("data-field", "body");
  root.appendChild(bodySlot);

  const previewFrame = document.createElement("iframe");
  previewFrame.className = "moss-composer__preview-frame";
  previewFrame.setAttribute("sandbox", "");
  previewFrame.setAttribute("title", t("composer.previewFrameAria"));
  previewFrame.hidden = true;
  root.appendChild(previewFrame);

  function setComposerMode(mode: "write" | "preview"): void {
    const isPreview = mode === "preview";
    writeBtn.classList.toggle("is-active", !isPreview);
    writeBtn.setAttribute("aria-selected", String(!isPreview));
    previewBtn.classList.toggle("is-active", isPreview);
    previewBtn.setAttribute("aria-selected", String(isPreview));
    previewFrame.hidden = !isPreview;
    bodySlot.hidden = isPreview;
  }
  async function showPreview(): Promise<void> {
    setComposerMode("preview");
    const res = await commands.emailPreviewRender(
      ctx.projectPath,
      ctx.articleId,
      state.subject || ctx.subject,
      state.preview,
      currentBody(state),
      ctx.siteBaseUrl,
      ctx.siteName,
      ctx.articleScope,
    );
    previewFrame.srcdoc = res.status === "ok" ? res.data : "";
  }
  writeBtn.addEventListener("click", () => setComposerMode("write"));
  previewBtn.addEventListener("click", () => {
    void showPreview();
  });

  // Send-disabled-reason strip — always in the DOM (before the body slot, not
  // in the title bar so it does not collide with the traffic-light zone).
  // Strip is always constructed and assigned to disabledReasonEl so
  // updateSendState() can toggle it when the multi-group select changes scope.
  // hidden until updateSendState() decides it should be visible.
  const disabledReasonStrip = document.createElement("div");
  disabledReasonStrip.setAttribute("data-role", "send-disabled-reason");
  disabledReasonStrip.className = "moss-composer__send-disabled-reason";
  // Text and visibility are both set by the very next updateSendState()
  // call below (the reason now depends on the moss verdict too,
  // not only the audience count, so there is no single static default).
  disabledReasonStrip.hidden = true;
  root.insertBefore(disabledReasonStrip, bodySlot);
  disabledReasonEl = disabledReasonStrip;

  // Initial send-state render — sets button label, aria-label, disabled, and
  // strip visibility. Uses initialCount (normally ctx.audienceCount, or the
  // count for the corrected scope if a desync fix changed state.audienceScope).
  updateSendState(initialCount);

  container.appendChild(root);

  // --- Keyboard model -------------------------------------------------------
  // Esc closes the topmost overlay first, then the composer.
  function escHierarchy(): void {
    // A send in flight owns the panel: leaving now would drop its result event.
    if (state.sending) return;
    if (state.recapOpen) return closeRecap(state);
    leave("email-room-closed");
  }

  /** Shut unsent, which stops the run, or skipped, which goes on. `resolved` keeps destroy() from saying it again. */
  function leave(how: "email-room-closed" | "email-room-skipped"): void {
    if (state.sending) return;
    if (state.saveTimer) {
      clearTimeout(state.saveTimer);
      state.saveTimer = null;
    }
    if (state.dirty) flushDraftSave(state);
    state.resolved = true;
    if (state.sentEarlier !== undefined) void emit(EMAIL_SEND_RESULT_EVENT, { sent: state.sentEarlier, failed: 0 });
    else void emit(how, how === "email-room-skipped" ? { article_id: ctx.articleId } : {});
    deps.onClose();
  }

  root.addEventListener("keydown", (e: KeyboardEvent) => {
    // IME guard: while composing (CJK input), Enter/Escape belong to the IME —
    // don't hijack them as send/close shortcuts.
    if (e.isComposing) return;
    if (e.key === "Escape") {
      // A widget inside the composer already used this Escape (CM6's slash
      // menu / completion popup, the sender-name InlineEdit): it marks the
      // event handled with preventDefault, and the event still bubbles here.
      // Leaving the composer on top of that would throw the draft context away
      // for a keypress that only meant to close a popup.
      if (e.defaultPrevented) return;
      e.preventDefault();
      escHierarchy();
      return;
    }
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      // Only trigger send when focus is outside the CM6 editor body.
      // This lets CM6 handle its own Cmd+Enter (e.g. exit code block) without
      // hijacking it as a send shortcut.
      const active = document.activeElement;
      const inCm = active?.closest(".moss-composer__body, .cm-editor");
      if (!inCm) {
        e.preventDefault();
        if (state.recapOpen) {
          // Recap is open — Cmd+Enter confirms the send.
          state.recapEl?.querySelector<HTMLButtonElement>('[data-action="recap-send"]')?.click();
        } else {
          // Recap is not open yet — open it first.
          openRecap(state, deps);
        }
      }
    }
  });

  // Mount the CM6 body editor on the draft body; edits auto-save to the draft.
  // `getFromFile` is the article's registry-relative path so that
  // `livePreviewExtension` can render inline images via moss-source://.
  // The draft body references assets relative to the ORIGINAL ARTICLE (not the
  // draft path), so ctx.articleId (the article's project-relative source path)
  // is the correct resolver context — mirroring how the main editor passes the
  // active file's path as `getFromFile`.
  state.bodyEditor = mountBodyEditor({
    container: bodySlot,
    initialContent: ctx.body,
    onChange: () => scheduleDraftSave(state),
    getFromFile: () => ctx.articleId,
  });

  return {
    destroy(): void {
      if (state.saveTimer) {
        clearTimeout(state.saveTimer);
        state.saveTimer = null;
      }
      if (state.dirty) flushDraftSave(state); // before destroying CM6 (reads getContent)
      if (!state.resolved) {
        state.resolved = true;
        void emit("email-room-closed", {});
      }
      // Destroy InlineEdit to remove its 3 input listeners.
      state.audiencePill?.destroy();
      state.nameEdit?.destroy();
      state.nameEdit = null;
      state.bodyEditor?.destroy();
      state.bodyEditor = null;
    },
    shut: () => leave("email-room-closed"),
    async flush(): Promise<void> {
      // Mid-send the draft is about to be deleted server-side; writing it now
      // would bring it back.
      if (state.sending) return;
      if (state.saveTimer) {
        clearTimeout(state.saveTimer);
        state.saveTimer = null;
      }
      if (state.dirty) await flushDraftSave(state);
    },
    setVerdict(verdict: PublishVerdict | null): void {
      state.mossVerdict = verdict;
      updateSendState(lastCount);
    },
  };
}

/**
 * Open the pre-send recap overlay. Locks the audience at this moment
 * (from state.audienceScope) so the server cannot drift between open and click.
 */
function openRecap(state: ComposerState, deps: ComposerDeps): void {
  // Guard against double-open: rapid double-click or Cmd+Enter racing the repaint
  // would otherwise append two .moss-composer__recap overlays and orphan the first.
  if (state.recapOpen) return;

  const { ctx } = state;

  // Lock the audience from state.audienceScope (per-draft override, may differ
  // from ctx.audienceScope when user changed the multi-group select).
  const locked: SendArticleArgs["audience"] =
    state.audienceScope === ""
      ? { type: "all" }
      : { type: "scope", value: state.audienceScope };
  state.lockedAudience = locked;

  // Compute the count for the LOCKED audience — may be less than the open-time total
  // when the locked scope is narrower than "all". For type:'all', use the pre-computed
  // ctx.audienceCount (consistent with how the send button label is set); for a scoped
  // lock, use netFor to get the scope's net count directly from subscribers.
  // One net count for the heading, the TO rows and the Send button: deliverable
  // in the locked scope, minus the addresses left out of this send.
  const lockedNet = netFor(state, locked.type === "scope" ? locked.value : "");
  const lockedCount = lockedNet.total;
  state.lockedLeftOut = lockedNet.leftOut;
  state.lockedExcluded = [...state.excluded];

  // Build From display: "{fromName} <noreply@mosspub.com>"
  // Always use the shared noreply address — this is the real From: header (built
  // server-side); the per-site siteEmailLocalPart is not the actual sender.
  const senderAddr = "noreply@mosspub.com";

  // Build To breakdown: use scopeToHumanName + netFor for per-language rows.
  const scopesToShow: Array<{ scope: string; humanName: string }> = [];
  if (ctx.emailAudiences.length > 0) {
    for (const a of ctx.emailAudiences) {
      if (a.scope !== "") {
        const hn = scopeToHumanName(a.scope, ctx.emailAudiences) || a.scope;
        scopesToShow.push({ scope: a.scope, humanName: hn });
      }
    }
  }

  // Recap overlay element.
  const recap = document.createElement("div");
  recap.className = "moss-composer__recap";
  recap.setAttribute("role", "dialog");
  recap.setAttribute("aria-modal", "true");
  recap.setAttribute("aria-labelledby", "composer-recap-heading");

  // Heading: "Send to N subscribers?" — uses lockedCount so a scoped lock shows
  // the scope's count, not the open-time total for all subscribers.
  const heading = document.createElement("h2");
  heading.id = "composer-recap-heading";
  heading.className = "moss-composer__recap-heading";
  heading.textContent = t(
    lockedCount === 1 ? "composer.recapHeadingOne" : "composer.recapHeadingOther",
    { count: formatCount(lockedCount) },
  );
  recap.appendChild(heading);

  // Rows section.
  const rows = document.createElement("dl");
  rows.className = "moss-composer__recap-rows";

  function addRecapRow(label: string, buildValue: (el: HTMLElement) => void): void {
    const dt = document.createElement("dt");
    dt.className = "moss-composer__recap-label";
    dt.textContent = label;
    const dd = document.createElement("dd");
    dd.className = "moss-composer__recap-value";
    buildValue(dd);
    rows.appendChild(dt);
    rows.appendChild(dd);
  }

  // FROM row.
  addRecapRow(t("composer.recapFrom"), (el) => {
    el.textContent = `${state.fromName} <${senderAddr}>`;
  });

  // TO row — per-language breakdown if available, else just the count.
  addRecapRow(t("composer.recapTo"), (el) => {
    if (scopesToShow.length > 0) {
      for (const { scope, humanName } of scopesToShow) {
        // Only show scopes that are in the locked audience's scope (or all).
        if (locked.type !== "all" && locked.type === "scope" && locked.value !== scope) continue;
        const counts = netFor(state, scope);
        if (counts.total === 0) continue;
        const span = document.createElement("span");
        span.className = "moss-composer__recap-to-row";
        const isCjk = /[^ -ÿ]/.test(humanName);
        if (isCjk) {
          const langSpan = document.createElement("span");
          // BCP-47 casing (zh-hans → zh-Hans).
          langSpan.setAttribute("lang", bcp47(scope || "und"));
          langSpan.textContent = humanName;
          span.appendChild(langSpan);
          span.appendChild(document.createTextNode(` · ${formatCount(counts.total)}`));
        } else {
          span.textContent = `${humanName} · ${formatCount(counts.total)}`;
        }
        el.appendChild(span);
      }
      // Fallthrough: if nothing rendered (e.g. filtered out), show the total count.
      if (!el.textContent) {
        el.textContent = formatCount(lockedCount);
      }
    } else {
      el.textContent = formatCount(lockedCount);
    }
  });

  // LEFT OUT row — names the people so the irreversible send is checked against them.
  if (lockedNet.leftOut.length > 0) {
    addRecapRow(t("composer.recapLeftOut"), (el) => {
      const shown = lockedNet.leftOut.slice(0, 5);
      for (const email of shown) {
        const span = document.createElement("span");
        span.className = "moss-composer__recap-to-row";
        span.setAttribute("data-role", "recap-left-out");
        span.textContent = email;
        el.appendChild(span);
      }
      const more = lockedNet.leftOut.length - shown.length;
      if (more > 0) {
        const span = document.createElement("span");
        span.className = "moss-composer__recap-to-row moss-composer__recap-more";
        span.textContent = t("composer.recapAndMore", { count: String(more) });
        el.appendChild(span);
      }
    });
  }

  // SUBJECT row.
  addRecapRow(t("composer.recapSubject"), (el) => {
    el.textContent = state.subject || ctx.subject;
  });

  // PREVIEW row.
  addRecapRow(t("composer.recapPreview"), (el) => {
    el.textContent = state.preview;
  });

  recap.appendChild(rows);

  // Arrives after the sheet opens; Send does not wait for it.
  const duration = document.createElement("p");
  duration.className = "moss-composer__recap-duration";
  duration.setAttribute("role", "status");
  recap.appendChild(duration);
  void commands.emailSendDays(ctx.projectPath, locked, state.lockedExcluded)
    .then((days) => { duration.textContent = daysText("composer.recapDays", days); })
    .catch(() => { /* an estimate only: say nothing */ });

  // In the page from the start, so that a screen reader announces the words when they come.
  const wait = document.createElement("p");
  wait.className = "moss-composer__recap-duration";
  wait.setAttribute("role", "status");
  wait.setAttribute("data-role", "recap-wait");
  recap.appendChild(wait);

  // Button row. Footer contract: Cancel/Back leading, the default/primary
  // trailing — DOM order is left-to-right in this plain flex row, so Back is
  // appended first. `.moss-btn`/`.moss-btn-primary`/`.moss-btn-secondary`
  // replace the recap's own `.moss-composer__btn*` classes (the composer
  // toolbar's OTHER buttons keep those; this pair is the one place the
  // audit found them standing in for the shared modal footer).
  const btnRow = document.createElement("div");
  btnRow.className = "moss-composer__recap-btns";

  const backBtn = document.createElement("button");
  backBtn.type = "button";
  backBtn.className = "moss-btn moss-btn-secondary";
  backBtn.setAttribute("data-action", "recap-back");
  backBtn.textContent = t("action.go_back");
  backBtn.addEventListener("click", () => closeRecap(state));
  btnRow.appendChild(backBtn);

  const sendBtn = document.createElement("button");
  sendBtn.type = "button";
  sendBtn.className = "moss-btn moss-btn-primary";
  sendBtn.setAttribute("data-action", "recap-send");
  // Explicit aria-label with count.
  sendBtn.setAttribute("aria-label", t("composer.recapConfirmAria", { count: formatCount(lockedCount) }));
  sendBtn.textContent = t("composer.recapSendNow", { count: formatCount(lockedCount) });
  sendBtn.addEventListener("click", () => void confirmSend(state, deps, state.lockedAudience, lockedCount));
  btnRow.appendChild(sendBtn);

  recap.appendChild(btnRow);

  state.root.appendChild(recap);
  state.recapEl = recap;
  state.recapOpen = true;

  // Focus trap — set inert on all root children except the recap itself
  // so Tab cycles only within the recap dialog.
  for (const child of Array.from(state.root.children)) {
    if (child !== recap) {
      (child as HTMLElement).setAttribute("inert", "");
    }
  }

  // Move focus to the Send now button.
  sendBtn.focus();
}

/**
 * Close and remove the recap overlay, returning focus to the
 * main send-now button.
 */
function closeRecap(state: ComposerState): void {
  if (state.recapEl?.contains(state.banner)) clearBanner(state);
  state.recapEl?.remove();
  state.recapEl = null;
  state.recapOpen = false;
  // Restore interactivity — remove inert from all root children.
  for (const child of Array.from(state.root.children)) {
    (child as HTMLElement).removeAttribute("inert");
  }
  state.sendBtn.focus();
}

/**
 * The confirmed send path. Called only from the recap's "Send now"
 * button with the audience locked at recap-open time — never null.
 * Preserves all prior guarantees: body seal, banner, ack, emit, onClose.
 */
async function confirmSend(
  state: ComposerState,
  deps: ComposerDeps,
  lockedAudience: SendArticleArgs["audience"],
  lockedCount: number,
): Promise<void> {
  state.sending = true;
  state.sendBtn.disabled = true;
  state.bodyEditor?.setHeld(true); // while the send is in flight
  clearBanner(state);
  if (state.saveTimer) {
    clearTimeout(state.saveTimer);
    state.saveTimer = null;
  }
  const recap = state.recapEl;
  const buttons = Array.from(recap?.querySelectorAll<HTMLButtonElement>(".moss-composer__recap-btns button") ?? []);
  for (const button of buttons) button.disabled = true;
  const wait = recap?.querySelector<HTMLElement>('[data-role="recap-wait"]');
  void commands.emailAwaitedReaders(state.ctx.projectPath)
    .then((r) => {
      if (wait && state.sending && r.status === "ok" && r.data.length > 0) wait.textContent = t("composer.readersWaiting");
    })
    .catch(() => { /* the send itself reports a failure */ });

  try {
    // The real send carries the list that applies to the locked audience;
    // a test send (emailSendTest) never does.
    const result = await commands.emailSendDraft(buildSendArgs(state, lockedAudience, state.lockedExcluded));
    if (result.status === "ok" && result.data.deduped) {
      // An earlier send of this article already went out (crash-then-retry reuses its send id),
      // so nothing was sent now and the list may not have applied.
      state.dirty = false;
      state.resolved = true;
      state.sentEarlier = result.data.recipient_count;
      const applied = new Set((result.data.left_out ?? []).map((a) => a.toLowerCase()));
      // Every name shown was applied, and nobody else but names the author left out.
      const same = state.lockedLeftOut.every((a) => applied.has(a.toLowerCase())) && [...applied].every((a) => state.lockedExcluded.includes(a));
      closeRecap(state);
      showBanner(state, [
        t("composer.alreadySent", { count: formatCount(result.data.recipient_count) }),
        same ? "" : t("composer.leftOutNotApplied"),
      ].filter(Boolean).join(" "));
      return;
    }
    if (result.status === "ok") {
      const { send_id: sendId, recipient_count: sent } = result.data;
      const total = result.data.audience_size ?? lockedCount;
      const summary = (count: number) =>
        formatSendSummary(count, lockedAudience, state.ctx.subscribers, state.ctx.emailAudiences, new Date());
      const held = Boolean(result.data.held_reason);
      // A large list: the server answered before it finished, and finishes in
      // the background while the publish moves on.
      if (held || result.data.state === "sending") {
        followSend({
          sendId, sent, total, held, daysLeft: result.data.days_left,
          check: () => commands.emailSendProgress(state.ctx.projectPath, sendId),
          onSent: (count) => {
            showAck(summary(count), { persistent: true });
            void emit(EMAIL_SEND_RESULT_EVENT, { sent: count, failed: 0, followed: true });
          },
          onStopped: (count) => void emit(EMAIL_SEND_RESULT_EVENT, { sent: count, failed: total - count, followed: true }),
        });
      } else {
        showAck(summary(sent), { persistent: true });
      }
      // The send deleted the draft: clear dirty so teardown's flush does not
      // re-create it, and mark resolved so teardown emits no phantom skip.
      state.dirty = false;
      state.resolved = true;
      void emit(EMAIL_SEND_RESULT_EVENT, { sent, failed: held ? total - sent : 0 });
      deps.onClose();
      return;
    }
    handleSendError(state, String(result.error), deps);
  } catch (err) {
    handleSendError(state, String(err), deps);
  } finally {
    state.sending = false;
    if (wait) wait.textContent = "";
    for (const button of buttons) button.disabled = false;
    if (recap?.isConnected) buttons.at(-1)?.focus(); // a disabled button lets go of the focus
    state.sendBtn.disabled = state.resolved;
    state.bodyEditor?.setHeld(false); // a no-op once closed on success
  }
}

function handleSendError(state: ComposerState, msg: string, deps: ComposerDeps): void {
  if (
    msg.includes("Unauthorized") ||
    msg.toLowerCase().includes("not signed in") ||
    msg.toLowerCase().includes("not authenticated")
  ) {
    showToast({ what: t("composer.signInToSend"), severity: "Blocking" });
    deps.onClose();
    return;
  }
  showBanner(state, msg === "readers_uploading" ? t("composer.readersUploading")
    : msg === "readers_not_online" ? t("composer.readersNotOnline")
    : msg === "readers_unchecked" ? t("composer.readersUnchecked") : msg);
  // The banner IS the surface for network errors — no double-signal toast.
}

function showBanner(state: ComposerState, msg: string): void {
  if (!state.banner) {
    const banner = document.createElement("div");
    banner.setAttribute("role", "alert");
    banner.setAttribute("data-role", "composer-banner");
    banner.className = "moss-composer__banner";
    // Over the letter while the confirm sheet is open, where the press was.
    const next = state.recapEl?.querySelector(".moss-composer__recap-btns") ?? state.root.querySelector(".moss-composer__body");
    if (next) next.before(banner);
    else state.root.appendChild(banner);
    state.banner = banner;
  }
  state.banner.textContent = msg;
}

function clearBanner(state: ComposerState): void {
  state.banner?.remove();
  state.banner = null;
}
