/**
 * publish-form — the first-publish surface. ONE form that grows.
 *
 * The governing rule, and it is an implementation rule rather than a metaphor:
 * **shared elements keep their DOM identity and their screen position.** The
 * email `<input>` is created once and is the same node in every phase; it is
 * never replaced, only toggled `readonly`. That buys a real morph instead of a
 * cross-fade between look-alikes, and it means focus is never destroyed
 * mid-flow.
 *
 * Nearly all appearance is driven by `data-phase` on the root — that attribute
 * IS the "as little as possible changes" mechanism. `setPhase` wraps its DOM
 * mutations in `morphHeight` so the surface grows downward and the rows above
 * the growth point do not move.
 */

import { displayUrl } from '@symbiosis-lab/moss-ui/ui/shared/display-url';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { fadeOutRow, flipRows, morphHeight, revealRow } from '@symbiosis-lab/moss-ui/ui/shared/ui/morph';
import { createPublishDisclosure, type PublishDisclosure } from './publish-disclosure';
import {
  createSubdomainField,
  type SiteIdCommands,
  type SubdomainField,
} from './site-id-setup';

export type Phase = 'email' | 'awaiting' | 'site' | 'publishing';

/**
 * The trailing mark on the address row. `aria-hidden`; both visible states are
 * also carried in words or in what the surface does next.
 *
 * There is no resting mark and no waiting mark: a marker that means "nothing
 * has happened yet" is decoration, and the waiting is narrated by the loader on
 * the status line that explains it.
 */
export type SealState = 'none' | 'confirmed' | 'bounced';

/** Which status line is currently waiting, if any. See `setWaiting`. */
export type WaitingSlot = 'inbox' | 'site' | null;

export interface Notice {
  tone: 'calm' | 'error';
  text: string;
}

export interface PublishFormOptions {
  /**
   * Backend seam for the subdomain availability check, passed straight to
   * `createSubdomainField`. Injected rather than imported so this module and
   * `site-id-setup.ts` stay pure — the modal owns the `commands` object.
   */
  commands: SiteIdCommands;
  subdomainSuffix: string;
  /** The host the suffix is under (`mosspub.com`), as the title and the button name it. */
  host: string;
  domain?: string;
  /** The folder's name, which the title and the sign-in button say. */
  folderName: string;
  initialEmail: string;
  initialSubdomain: string;
  /**
   * The box whose height is animated. Per the design this is the MODAL
   * container, not the inner form, so the border and shadow travel with the
   * content.
   */
  morphTarget: HTMLElement;
  onSendLink(email: string): Promise<void>;
  onResend(): Promise<{ ok: true } | { ok: false; error: string }>;
  onPublish(subdomain: string): Promise<void>;
  /** "Use a different address" — the modal stops the poller. */
  onEditEmail(): void;
  /**
   * "Continue in the background" — offered ONLY in `publishing`. The first
   * upload of a media-heavy site runs for minutes; the registration and push
   * carry on without this surface, and the nav-pill hairline + progress panel
   * are the ambient encoding of the rest. See the modal's `dismissable()`.
   */
  onBackground(): void;
}

export interface PublishFormHandle {
  el: HTMLElement;
  /** Resolves once the height morph has settled. */
  setPhase(phase: Phase): Promise<void>;
  phase(): Phase;
  setNotice(notice: Notice | null): void;
  /** The narration line. `error` makes it the surface's primary message. */
  setCaption(text: string, tone?: 'calm' | 'error'): void;
  /** Move the dot loader to the line that is waiting, or `null` to stop it. */
  setWaiting(where: WaitingSlot): void;
  setSeal(state: SealState): void;
  setTitle(text: string): void;
  setHost(host: string, suffix: string): void;
  setDomain(domain: string | null): void;
  setSubdomain(value: string): void;
  setEmailValue(value: string): void;
  /** Reveal the "Didn't get it?" offer (escalation beat 1). */
  showDisclosure(): void;
  /** Open the advice block (escalation beat 2, or a user click). */
  expandDisclosure(): void;
  /** Arms the resend cooldown — call on every successful send. */
  armResend(): void;
  /** Ends the cooldown early (the session expired; the cooldown is moot). */
  enableResend(): void;
  /**
   * Re-state the awaiting narration and restart the escalation beats, for a
   * NEW link sent onto a surface that is already waiting. Without it a
   * successful resend leaves whatever the previous link's outcome said —
   * "That link expired" — sitting above a perfectly good pending link.
   */
  refreshAwaiting(): void;
  /** Leave the `resolving` sub-phase: reveal the CTA and take focus. */
  settle(): void;
  email(): string;
  subdomain(): string;
  isDirty(): boolean;
  focusPrimary(): void;
  focusEmail(select?: boolean): void;
  destroy(): void;
}

const EMAIL_REGEX = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

export function renderPublishForm(options: PublishFormOptions): PublishFormHandle {
  let phase: Phase = 'email';
  let host = options.host;
  let resolving = true;
  let dirty = false;
  let destroyed = false;
  let busy = false;
  // Tracked, not read from `options`: the modal resolves the deploy config
  // AFTER the form is built, so a custom domain usually arrives via setDomain.
  let domain: string | null = options.domain ?? null;

  const root = document.createElement('div');
  root.className = 'first-publish-form moss-stack';
  root.dataset.phase = 'email';
  root.dataset.resolving = 'true';

  // ── Title (anchor 1) ──────────────────────────────────────────────────────
  // Dual-classed with `.moss-modal-title` (contract: one structure) — kept
  // alongside `fp-title` rather than renamed, since `.first-publish-form h2`
  // (22px) already outranks the shared 1.125rem rule by specificity, so this
  // is purely structural (it's what lets BaseModal's wireAriaLabel() find it).
  const title = document.createElement('h2');
  title.className = 'fp-title moss-modal-title';
  title.textContent = options.domain
    ? t('publish.setup_title_domain', { domain: options.domain })
    : t('publish.setup_title', { folder: options.folderName, host: options.host });
  root.appendChild(title);

  // ── Email row: the one email input (anchor 2) + a TRAILING seal ───────────
  //
  // Nothing sits in front of the input. A marker in a leading gutter indents
  // the address away from the title and every other row, and at rest it is a
  // dot that means nothing yet. The row starts at the margin like everything
  // else, and the seal appears AFTER the address at the two moments it has
  // something to say: confirmed, and bounced.
  const emailRow = document.createElement('div');
  emailRow.className = 'fp-email-row';

  const emailInput = document.createElement('input');
  emailInput.type = 'email';
  emailInput.className = 'moss-input fp-email-input';
  emailInput.placeholder = 'you@example.com';
  emailInput.autocomplete = 'email';
  emailInput.value = options.initialEmail;
  emailInput.setAttribute('aria-label', t('publish.email'));
  emailRow.appendChild(emailInput);

  const seal = document.createElement('span');
  seal.className = 'fp-seal';
  seal.dataset.state = 'none';
  // Decorative: both states it depicts are also stated in words — `bounced` in
  // the notice, and `confirmed` by the subdomain field simply being there.
  seal.setAttribute('aria-hidden', 'true');
  emailRow.appendChild(seal);
  root.appendChild(emailRow);

  // ── Status row: phase narration (permanent live region), then the loader ──
  //
  // The loader trails the sentence it belongs to, and it is a SIBLING of the
  // caption, never a child: `setCaption` writes `textContent`, which would
  // delete any element inside it. It is also outside the live region on purpose
  // — a decorative node appearing inside `role=status` changes the region, and
  // screen readers would re-announce the sentence every time the dots move.
  const statusRow = document.createElement('div');
  statusRow.className = 'fp-status';

  const caption = document.createElement('div');
  caption.className = 'fp-caption';
  caption.setAttribute('role', 'status');
  caption.setAttribute('aria-live', 'polite');
  caption.textContent = t('publish.email_caption');
  statusRow.appendChild(caption);
  root.appendChild(statusRow);

  /**
   * ONE loader, moved to whichever status line is currently waiting.
   *
   * There are two: the top one narrates the inbox wait, and the site one
   * narrates the registration. A second loader node parked in the other slot
   * would need CSS to keep exactly one of them visible; moving the single node
   * makes "the loader is where the waiting is" true by construction.
   */
  const loader = document.createElement('span');
  loader.className = 'fp-loader';
  loader.setAttribute('aria-hidden', 'true');
  loader.append(
    document.createElement('span'),
    document.createElement('span'),
    document.createElement('span'),
  );

  // ── Disclosure: "Didn't get it?" → advice + resend + other address ────────
  //
  // Its own module: the offer, the two remedies, and the schedule they appear
  // on are one concern, and the form only ever needs to say WHEN.
  const disclosure: PublishDisclosure = createPublishDisclosure({
    morphTarget: options.morphTarget,
    onResend: () => options.onResend(),
    onStatus: (n) => setNotice(n),
    onUseOtherAddress: () => options.onEditEmail(),
  });
  root.appendChild(disclosure.el);

  // ── Subdomain field — revealed in `site` ──────────────────────────────────
  const subdomainWrap = document.createElement('div');
  subdomainWrap.className = 'fp-subdomain';
  subdomainWrap.hidden = true;

  const subdomainField: SubdomainField = createSubdomainField({
    commands: options.commands,
    initialValue: options.initialSubdomain,
    suffix: options.subdomainSuffix,
    host: options.host,
    domain: options.domain,
    onDirty: () => {
      dirty = true;
    },
    onEnter: () => primary.click(),
  });
  subdomainWrap.appendChild(subdomainField.el);

  // The line under the subdomain field is one slot with two tenants: the hint
  // that explains the field, and — while the registration runs — the status of
  // that registration. They never both apply, and the status belongs to the
  // field it is registering, not to the address row three lines up.
  const siteStatusRow = document.createElement('div');
  siteStatusRow.className = 'fp-status fp-site-status';

  const siteCaption = document.createElement('div');
  siteCaption.className = 'fp-caption fp-site-caption';
  siteCaption.setAttribute('role', 'status');
  siteCaption.setAttribute('aria-live', 'polite');
  siteCaption.textContent = t('publish.site_caption');
  siteStatusRow.appendChild(siteCaption);
  subdomainWrap.appendChild(siteStatusRow);
  root.appendChild(subdomainWrap);

  // ── Primary CTA — one node, relabelled; never resized ─────────────────────
  //
  // The same button carries the whole flow: Send link → Publish → Publishing….
  // It is the surface's one commit point and it never moves, so "the thing I
  // press to go forward" is in the same place from the first screen to the
  // last.
  // Dual-classed with `.moss-modal-actions` (contract: one structure). The
  // existing `.fp-actions` rule was re-scoped to `.first-publish-form
  // .fp-actions` (style.css) so its own 16px gap wins by specificity
  // regardless of stylesheet order — not the shared class's 8px.
  const actions = document.createElement('div');
  actions.className = 'fp-actions moss-modal-actions';

  const primary = document.createElement('button');
  primary.type = 'button';
  primary.className = 'moss-btn moss-btn-primary fp-primary';
  primary.textContent = t('publish.send_link', { folder: options.folderName, host });
  // Hidden while resolving: focusing an input whose CTA is about to change is
  // worse than a ~100ms wait for reconcile to settle.
  primary.hidden = true;
  actions.appendChild(primary);

  actions.hidden = true;
  root.appendChild(actions);

  // ── "Continue in the background" — the publishing phase's way out ─────────
  // Below the frozen CTA, and present in exactly one phase. Escape and a
  // backdrop click do the same thing, but neither is discoverable while a
  // progress label is the only thing moving on screen. A real secondary
  // button per the modal contract ("Later"/"Skip"/"Background" are buttons
  // too, not text links) — it stays the quietest thing on the surface
  // because it's secondary next to the frozen primary CTA, not because it's
  // styled as a link.
  const backgroundBtn = document.createElement('button');
  backgroundBtn.type = 'button';
  backgroundBtn.className = 'moss-btn moss-btn-secondary fp-background';
  backgroundBtn.textContent = t('publish.background');
  backgroundBtn.hidden = true;
  backgroundBtn.addEventListener('click', () => options.onBackground());
  root.appendChild(backgroundBtn);

  // ── Notice: outcomes and reasons (permanent live region) ──────────────────
  const notice = document.createElement('div');
  notice.className = 'fp-notice';
  notice.setAttribute('role', 'status');
  notice.setAttribute('aria-live', 'polite');
  root.appendChild(notice);

  // ── Behaviour ─────────────────────────────────────────────────────────────

  function setNotice(next: Notice | null): void {
    notice.textContent = next?.text ?? '';
    if (next) {
      notice.dataset.tone = next.tone;
    } else {
      delete notice.dataset.tone;
    }
    // Mirrored onto the ROOT so CSS can reorder the surface for the one state
    // where the notice carries the primary message (a bounce, an expired link
    // routed back here): the reason must read above the remedy, and both above
    // the button. The notice element itself never moves in the
    // DOM — it is a permanent live region, and one that is re-parented per
    // render is not reliably announced.
    if (next) {
      root.dataset.notice = next.tone;
    } else {
      delete root.dataset.notice;
    }
  }

  function setSeal(state: SealState): void {
    seal.dataset.state = state;
  }

  /**
   * The narration line, and the tone it reads in.
   *
   * `error` is what a dead end looks like HERE rather than in the notice: an
   * expired link is not an extra fact about the surface, it is what the surface
   * now says. Writing it into both channels printed the same sentence twice,
   * once grey and once red, six pixels apart.
   */
  function setCaption(text: string, tone: 'calm' | 'error' = 'calm'): void {
    caption.textContent = text;
    if (tone === 'error') caption.dataset.tone = 'error';
    else delete caption.dataset.tone;
    // A status line with nothing to say is not a blank row, it is no row.
    statusRow.hidden = text === '';
  }

  /**
   * WHERE the surface is waiting, or `null` when it is not.
   *
   * `inbox` — the top status line, for the magic link.
   * `site`  — under the subdomain field, for the registration round trip.
   *
   * It is NOT derivable from `data-phase`: an expired link stays in `awaiting`
   * while nothing is pending any more, and a loader still running there would
   * claim a link is on its way that never is.
   */
  function setWaiting(where: WaitingSlot): void {
    if (where === null) loader.remove();
    else (where === 'inbox' ? statusRow : siteStatusRow).appendChild(loader);
  }

  /** Show/hide the CTA. An empty action row still takes a stack margin. */
  function showPrimary(on: boolean): void {
    primary.hidden = !on;
    actions.hidden = primary.hidden;
  }


  /** The line under the subdomain field: the field's hint, or its status. */
  function setSiteCaption(text: string): void {
    siteCaption.textContent = text;
    // Same rule as the top status line: nothing to say is no row, not a blank
    // one.
    siteStatusRow.hidden = text === '';
  }

  emailInput.addEventListener('input', () => {
    dirty = true;
    setNotice(null);
    if (seal.dataset.state === 'bounced') setSeal('none');
  });
  emailInput.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    if (e.key === 'Enter') primary.click();
  });

  /**
   * Busy is `aria-disabled` + a guard flag, NEVER the `disabled` property.
   *
   * Per the HTML spec, an element that becomes non-focusable while focused is
   * unfocused — activeElement falls to <body>. On the Linux and Windows shells
   * a click focuses the button, so `primary.disabled = true` would drop focus
   * OUT of the modal, where BaseModal's container-scoped keydown trap can no
   * longer see the next Tab — leaving Tab to walk the app underneath a dialog
   * that is still on screen, for the whole setupMossHost + pushSite round trip.
   */
  function setBusy(on: boolean): void {
    busy = on;
    if (on) {
      primary.setAttribute('aria-disabled', 'true');
      primary.setAttribute('aria-busy', 'true');
    } else {
      primary.removeAttribute('aria-disabled');
      primary.removeAttribute('aria-busy');
    }
  }

  primary.addEventListener('click', () => {
    // Re-entrancy guard: the handler spans up to two network round-trips.
    if (busy) return;
    if (phase === 'email') {
      const email = emailInput.value.trim();
      if (!email || !EMAIL_REGEX.test(email)) {
        setNotice({ tone: 'error', text: t('publish.email_invalid') });
        return;
      }
      void runBusy(() => options.onSendLink(email));
    } else if (phase === 'site') {
      void runBusy(async () => {
        const check = await subdomainField.checkAvailable();
        // A false result is already explained in InlineEdit's status slot.
        if (!check.ok) return;
        await options.onPublish(check.slug);
      });
    }
  });

  /**
   * Busy state must be visible synchronously on click — everything past this
   * point is network. The label swap is instant and the button's min-width is
   * frozen in CSS, so nothing reflows.
   */
  async function runBusy(fn: () => Promise<void>): Promise<void> {
    const idleLabel = primary.textContent;
    setBusy(true);
    primary.textContent = t('publish.sending');
    try {
      await fn();
    } catch (e) {
      setNotice({ tone: 'error', text: e instanceof Error ? e.message : String(e) });
    } finally {
      // `publishing` keeps the busy state — the run is still going, it just
      // moved off this function's stack.
      if (!destroyed && phase !== 'publishing') {
        setBusy(false);
        // The phase may have moved on; only restore when it did not.
        if (primary.textContent === t('publish.sending')) {
          primary.textContent = idleLabel;
        }
      }
    }
  }

  /** The node that must hold focus BEFORE `mutate()` removes anything. */
  function survivingFocusTarget(next: Phase): HTMLElement | null {
    switch (next) {
      case 'email':
      case 'awaiting':
      case 'site':
        return emailInput;
      case 'publishing':
        // The CTA stays focusable while busy (see setBusy), but never bet the
        // focus trap on that: an unfocusable target would silently leave
        // activeElement on <body>, outside the modal.
        return primary.hidden ? emailInput : primary;
    }
  }

  function applyPhase(next: Phase, previous: Phase): void {
    root.dataset.phase = next;
    // The escape hatch exists only while the publish is in flight; every other
    // phase is either interactive or over.
    backgroundBtn.hidden = next !== 'publishing';
    switch (next) {
      case 'email':
        emailInput.readOnly = false;
        setSeal('none');
        setWaiting(null);
        setSiteCaption(t('publish.site_caption'));
        setCaption(t('publish.email_caption'));
        disclosure.reset();
        subdomainWrap.hidden = true;
        showPrimary(!resolving);
        primary.textContent = t('publish.send_link', { folder: options.folderName, host });
        break;
      case 'awaiting':
        emailInput.readOnly = true;
        setSeal('none');
        setCaption(t('publish.awaiting_status'));
        setWaiting('inbox');
        subdomainWrap.hidden = true;
        // Silence is the design: at t=0 there is only the status line. The
        // "Didn't get it?" offer arrives on its own beat (startEscalation).
        disclosure.hide();
        // The CTA collapses out — there is nothing to do but wait.
        showPrimary(false);
        break;
      case 'site':
        emailInput.readOnly = true;
        // The check mark after the address IS the confirmation. A "Confirmed."
        // line under it would restate a glyph the user is already looking at,
        // and it would sit exactly where the next instruction should be.
        setSeal('confirmed');
        setWaiting(null);
        setCaption('');
        setSiteCaption(t('publish.site_caption'));
        disclosure.reset();
        subdomainWrap.hidden = false;
        subdomainField.el.hidden = false;
        subdomainField.setInert(false);
        showPrimary(true);
        primary.textContent = t('publish.publish_btn');
        // Coming BACK from a failed registration, the rows are already there:
        // re-playing their entrance animation would make an error look like a
        // fresh arrival. Only a first entry into `site` reveals.
        if (previous !== 'publishing') {
          revealRow(subdomainWrap);
          revealRow(primary);
        }
        break;
      case 'publishing':
        emailInput.readOnly = true;
        setSeal('confirmed');
        // The registration narrates itself UNDER the field it is registering,
        // in the slot the field's hint occupies the rest of the time — the hint
        // is advice for a decision already made, and the status belongs beside
        // the name it is claiming, not beside the address three rows up.
        setCaption('');
        setSiteCaption(t('publish.loading'));
        setWaiting('site');
        subdomainWrap.hidden = false;
        // The form freezes: the field the registration is running against must
        // stop looking editable. `aria-disabled` + `readonly`, never the
        // `disabled` property — see setBusy for why that would strand focus
        // outside the modal.
        subdomainField.setInert(true);
        showPrimary(true);
        setBusy(true);
        // A SHORT label, not the status line's sentence: the CTA's min-width
        // is frozen in CSS so the box never resizes when it swaps, and the
        // explanation already sits in the line above it.
        primary.textContent = t('publish.publishing_btn');
        revealRow(backgroundBtn);
        break;
    }
  }

  async function setPhase(next: Phase): Promise<void> {
    if (destroyed) return;
    const previous = phase;
    phase = next;
    disclosure.clearEscalation();
    if (next === 'awaiting') disclosure.startEscalation();
    await morphHeight(options.morphTarget, () => {
      // Focus moves to the incoming target FIRST. On the click path focus sits
      // on the CTA, which `awaiting` removes — and a removed focused element
      // drops focus to <body>, outside the modal, where BaseModal's
      // keydown-scoped trap can no longer catch the next Tab.
      survivingFocusTarget(next)?.focus();
      applyPhase(next, previous);
    });
    if (destroyed) return;
    // Post-morph landing: the subdomain input is only focused once the space
    // for it exists and has stopped translating.
    if (next === 'site' && previous !== 'site') {
      subdomainField.focus();
    }
  }

  return {
    el: root,
    setPhase,
    phase: () => phase,
    setNotice,
    setCaption,
    setWaiting,
    setSeal,
    setTitle: (text: string) => {
      title.textContent = text;
    },
    setHost: (next: string, suffix: string) => {
      host = next;
      subdomainField.setHost(next, suffix);
      if (phase === 'email') primary.textContent = t('publish.send_link', { folder: options.folderName, host });
    },
    setDomain: (next: string | null) => {
      domain = next;
      subdomainField.setDomain(next);
    },
    setSubdomain: (value: string) => subdomainField.setValue(value),
    setEmailValue: (value: string) => {
      emailInput.value = value;
    },
    showDisclosure: () => disclosure.show(),
    expandDisclosure: () => disclosure.expand(),
    settle() {
      // Idempotent: whichever of the reconcile and the grace timer arrives
      // first settles the surface; the second must not re-take focus.
      if (!resolving) return;
      resolving = false;
      delete root.dataset.resolving;
      if (phase === 'email') {
        showPrimary(true);
        emailInput.focus();
      }
    },
    email: () => emailInput.value.trim(),
    subdomain: () => subdomainField.value(),
    isDirty: () => dirty,
    focusPrimary() {
      // While resolving, focus is deliberately WITHHELD: putting the caret in
      // an input that is about to morph away under it is worse than a ~100ms
      // wait for the reconcile to settle.
      if (resolving) return;
      if (phase === 'email') emailInput.focus();
      else if (phase === 'site') subdomainField.focus();
      else if (!primary.hidden) primary.focus();
      else emailInput.focus();
    },
    focusEmail(select = false) {
      emailInput.focus();
      if (select) emailInput.select();
    },
    armResend: () => disclosure.armResend(),
    enableResend: () => disclosure.enableResend(),
    refreshAwaiting() {
      if (phase !== 'awaiting') return;
      setCaption(t('publish.awaiting_status'));
      setSeal('none');
      setWaiting('inbox');
      // The disclosure is left exactly as the user left it — this is a new
      // link, not a new phase, and re-collapsing what they opened would be
      // the surface arguing with them.
      disclosure.startEscalation();
    },
    destroy() {
      destroyed = true;
      disclosure.destroy();
      subdomainField.destroy();
    },
  };
}
