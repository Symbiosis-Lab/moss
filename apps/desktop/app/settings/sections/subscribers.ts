/** Subscribers settings: local-first data, keyed rows, and guarded removals.
 * Removed rows keep their footprint until the pointer leaves the list. Sync runs only with a
 * deployed site_id; it refreshes when the panel gets attention, and a background
 * failure stays quiet. */

// popup-dismiss: a native pill select; the OS picker owns dismissal.
import type { UnlistenFn } from '../../platform/listen';
import { commands } from '../../bindings';
import { mossConfirm } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';
import type { NotAdded, ReadersWait, Subscriber } from '../../bindings';
import type { SettingsSection } from './base-section';
import { AttentionRefreshScheduler, type RefreshReason } from '@symbiosis-lab/moss-ui/ui/shared/attention-refresh';
import { mountAddForm } from './subscribers-add-form';
import { escapeHtml, relativeTime } from './deployment/caption';
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { langName } from '@symbiosis-lab/moss-ui/ui/i18n/lang-names';
import { formatNumber, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { UiStringMap } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createDisclosureRow } from '@symbiosis-lab/moss-ui/ui/shared/settings-controls/disclosure-row';
import { createPillSelect } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';
import { mountReplyTo } from './subscribers/reply-to';
import { mountWaitingReaders } from './subscribers/waiting-readers';
import { mountServiceRow, type NewsletterServiceHooks } from './subscribers/newsletter-service-deps';
import { onPointerOutside } from '../../shared/pointer-outside';
import { countDeliverable } from '../../workflows/email/audience-display';
import { downloadCsv } from '../../shared/csv';

/** Freshness uses a successful sync, else the cache mtime; never invent an age. */
export function computeStampLabel(opts: { lastKnownMs: number | null; failed: boolean; nowMs: number }): string {
  const { lastKnownMs, failed, nowMs } = opts;
  if (lastKnownMs === null) return '';
  const time = relativeTime(new Date(lastKnownMs), new Date(nowMs));
  return failed ? t('subscribers.stamp_offline', { time }) : t('subscribers.stamp_updated', { time });
}

export interface SubscribersSectionOptions {
  projectPath: string;
  newsletter?: NewsletterServiceHooks;
  localOnly?: boolean;
}

type StatusIcon = { locked?: 'local' | 'held'; glyph: string; tooltipKey: keyof UiStringMap };

const STATUS_ICONS: Record<string, StatusIcon> = {
  held:         { locked: 'held', glyph: '◷', tooltipKey: 'subscribers.import_held' },
  queued:       { locked: 'local', glyph: '◷', tooltipKey: 'subscribers.status_queued' },
  uncertain:    { locked: 'local', glyph: '◇', tooltipKey: 'subscribers.status_uncertain' },
  confirmed:    { glyph: '✓', tooltipKey: 'subscribers.status_confirmed' },
  unverified:   { glyph: '⚠', tooltipKey: 'subscribers.status_unverified' },
  pending:      { glyph: '⊝', tooltipKey: 'subscribers.status_pending' },
  bounced:      { glyph: '✗', tooltipKey: 'subscribers.status_bounced' },
  complained:   { glyph: '⚑', tooltipKey: 'subscribers.status_complained' },
  unsubscribed: { glyph: '⊘', tooltipKey: 'subscribers.status_unsubscribed' },
};

const savedOnly = (s: Subscriber) => STATUS_ICONS[s.status]?.locked === 'local';

export class SubscribersSection implements SettingsSection {
  readonly id = 'email';

  private projectPath: string;
  private container: HTMLElement | null = null;

  /** Attention-based background pull: focus/visibility/online plus a steady cadence, quiet on failure. */
  private scheduler: AttentionRefreshScheduler | null = null;
  /** An explicit refresh is in flight; a repaint mid-flight keeps the button busy. */
  private refreshing = false;
  /** subscribers.csv's mtime (ms): the stamp's fallback until a sync succeeds this session. */
  private cacheMtimeMs: number | null = null;
  /** Error text of the latest failed sync; shown only when an explicit refresh fails. */
  private lastSyncErrorText: string | null = null;
  /** Whether the latest sync changed subscribers.csv; an unchanged one updates only the stamp. */
  private lastSyncChanged = false;
  private unsubscribeSubscribersChanged: (() => void) | null = null;

  /** Defer cache reconciliation while an add form or scope editor has unfinished input. */
  private addFormOpen = false;
  private scopeEditOpen = false;
  private pendingSubscribersRepaint = false;

  private subscribers: Subscriber[] = [];
  private readonly removing = new Set<string>();
  private readonly removed = new Set<string>();
  private readEpoch = 0;
  /** Until the first question about waiting readers, which also has the site asked again. */
  private opened = true;
  /** Readers the first publish will add, as last answered. */
  private atPublish = 0;
  private stopPointerWatch: (() => void) | null = null;
  /** `[members] reply_to`; empty means replies reach the login email. */
  private replyTo = '';
  private loginEmail = '';
  /** Wire scope values, root ("") first, e.g. ["", "en"]. */
  private siteLangs: string[] = [];
  /** scope → language code for labeling (root "" → the site's detected lang). */
  private scopeLang: Record<string, string> = {};
  private isMultiLang = false;
  private currentFilter: string = 'all';

  /** Human label for a wire scope: routes through its (possibly detected)
   *  language so the root reads e.g. "简体中文" instead of "Default". */
  private scopeLabel(scope: string): string {
    return langName(this.scopeLang[scope] ?? scope);
  }

  private rejectedUnlisten: UnlistenFn | null = null;
  private partialUnlisten: UnlistenFn | null = null;

  /**
   * Whether the site has a deployed site_id. Syncing against the server is
   * impossible before that — not a network problem, so it must never route
   * through the offline hint. Starts false and flips permanently true on
   * FIRST_PUBLISH_COMPLETE, which also fires the first real sync attempt.
   */
  private hasDeployment = false;
  private unsubscribeFirstPublish: (() => void) | null = null;

  private notAdded?: { said: string; emails: Set<string>; el: HTMLElement };

  /** Persists across re-renders; null = no error showing. */
  private _sectionError: string | null = null;

  constructor(private readonly options: SubscribersSectionOptions) {
    this.projectPath = options.projectPath;
  }

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;
    if (this.options.localOnly) return this.refresh();
    this.removing.clear();
    this.removed.clear();
    this.stopPointerWatch = onPointerOutside(() => this.container?.querySelector('table'), () => {
      if (!this.removing.size) this.collapseRemoved(); // A confirmation over the list is not leaving it.
    });

    // Local-first: paint the on-disk cache immediately, then pull the server's
    // canonical audience in the background and repaint (mirrors AnalyticsSection).
    // Create the scheduler before any await so a race can't call triggerBackground
    // on a null field.
    this.scheduler = new AttentionRefreshScheduler({
      refresh: (reason) => this.doSync(reason),
      // Fires AFTER the scheduler's own lastSuccessAtMs/lastAttemptFailed are
      // current, so the stamp this triggers a repaint for reads the right
      // numbers — reacting inside doSync() itself would repaint one step too
      // early, before the scheduler recorded the success it's reporting.
      onSettled: (ok, reason) => {
        if (!ok) return; // quiet — handleRefreshClick() handles the explicit-failure message itself
        if (reason === 'explicit') this.clearSectionError();
        if (!this.lastSyncChanged) {
          // Nothing to repaint — update only the stamp. This is also what
          // keeps a 60s-cadence background tick from ever touching the list
          // (and the add-form / inline edit around it) when it finds nothing new.
          this.updateStamp();
          return;
        }
        this.requestRepaint();
        eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
      },
    });

    // Recovery may finish before the first cache read and language metadata.
    // Re-read after mounting so an older result cannot retire a recovered row.
    let opening = true;
    let changedWhileOpening = false;
    this.unsubscribeSubscribersChanged = eventBus.on(Events.EMAIL_SUBSCRIBERS_CHANGED, () => {
      if (opening) changedWhileOpening = true;
      else this.requestRepaint();
    });

    // Load site langs + subscribers in parallel; both are cheap LOCAL reads.
    // Deployment status is also local (reads .moss/state.toml) — it decides
    // whether a background sync attempt makes sense at all. The cache's mtime
    // backs the freshness stamp until a sync succeeds this session.
    const [langsResult, subsResult, deployStatusResult, cacheAgeResult, replyToResult, identityResult] = await Promise.all([
      commands.emailSiteLangs(this.projectPath),
      commands.emailListSubscribers(this.projectPath),
      commands.getDeploymentStatus(this.projectPath).catch(() => null),
      commands.emailSubscribersCacheAge(this.projectPath).catch(() => null),
      commands.emailGetReplyTo(this.projectPath).catch(() => null),
      commands.getIdentity().catch(() => null),
    ]);
    if (replyToResult?.status === 'ok') this.replyTo = replyToResult.data ?? '';
    if (identityResult?.status === 'ok') this.loginEmail = identityResult.data?.email ?? '';
    if (cacheAgeResult?.status === 'ok' && cacheAgeResult.data) {
      const parsed = Date.parse(cacheAgeResult.data);
      this.cacheMtimeMs = Number.isFinite(parsed) ? parsed : null;
    }

    const audiences = langsResult.status === 'ok' ? langsResult.data : [];
    this.siteLangs = audiences.map((a) => a.scope);
    this.scopeLang = Object.fromEntries(audiences.map((a) => [a.scope, a.lang]));
    this.isMultiLang = this.siteLangs.length > 1;
    // A failed read is NOT an empty audience. Rendering it as one would tell
    // the user their subscribers are gone.
    this.subscribers = subsResult.status === 'ok' ? subsResult.data : [];
    if (subsResult.status !== 'ok') {
      console.error('[subscribers] emailListSubscribers failed:', subsResult.error);
      this._sectionError = t('subscribers.load_failed', { error: subsResult.error });
    }
    this.hasDeployment = deployStatusResult?.status === 'ok' && deployStatusResult.data.has_deployment;
    // Snapshot: the FIRST_PUBLISH_COMPLETE handler below can flip
    // `this.hasDeployment` and fire its own sync during the awaits still ahead
    // in this method (dynamic import + listen). The tail-end check must use
    // this snapshot, not re-read the mutable field, or a publish landing mid-
    // mount triggers two concurrent syncs.
    const hadDeploymentAtMount = this.hasDeployment;

    this.render();
    opening = false;
    if (changedWhileOpening) this.requestRepaint();

    // Once the first deploy lands, retry immediately instead of waiting for
    // the next mount — the site now has a site_id and can actually sync.
    this.unsubscribeFirstPublish = eventBus.on(Events.FIRST_PUBLISH_COMPLETE, () => {
      if (this.hasDeployment) return;
      this.hasDeployment = true;
      this.scheduler?.start();
      void this.scheduler?.triggerBackground();
    });

    // Subscribe to backend op-rejection/partial-result events. Dynamic import
    // keeps Tauri's event runtime off the cold-load path for sections that
    // never get opened.
    const { listen } = await import('../../platform/listen');
    this.rejectedUnlisten = await listen<{ id: string; reason: string }>(
      'email_op_rejected',
      (e) => {
        this.setSectionError(t('subscribers.update_rejected', { reason: e.payload.reason }));
      },
    );
    this.partialUnlisten = await listen<{
      op_id: string;
      rows_applied: number;
      rows_remaining: number;
      reason: string;
    }>('email_op_partial', (e) => {
      const { rows_applied, rows_remaining, reason } = e.payload;
      // Route inline as an advisory (NeedsAction) — not a blocking error.
      this.setSectionError(
        t('subscribers.import_partial', { applied: rows_applied, skipped: rows_remaining, reason }),
      );
      // Refresh to reflect newly-applied rows.
      void this.refresh().then(() => {
        eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
      });
    });

    // Paint the cache before pulling; a pre-deploy site has no server audience.
    if (hadDeploymentAtMount) {
      this.scheduler?.start();
      void this.scheduler?.triggerBackground();
    }
  }

  unmount(): void {
    this.opened = true;
    ++this.readEpoch;
    this.stopPointerWatch?.();
    this.stopPointerWatch = null;
    this.scheduler?.stop();
    this.scheduler = null;
    this.unsubscribeSubscribersChanged?.();
    this.unsubscribeSubscribersChanged = null;
    this.rejectedUnlisten?.();
    this.partialUnlisten?.();
    this.rejectedUnlisten = null;
    this.partialUnlisten = null;
    this.unsubscribeFirstPublish?.();
    this.unsubscribeFirstPublish = null;
    if (this.container) {
      this.container.innerHTML = '';
      this.container = null;
    }
  }

  private async showLocal(epoch: number): Promise<void> {
    const result = await commands.localGhostSubscribers(this.projectPath, true).catch(() => null);
    if (!this.container || epoch !== this.readEpoch) return;
    this.subscribers = result?.status === 'ok' ? result.data.rows : [];
    const failed = result?.status !== 'ok';
    const label = failed ? t('subscribers.load_failed', { error: result?.error ?? '' }) : this.summary(this.subscribers);
    this.container.innerHTML = `
      <div class="moss-section">
        <div class="moss-section__header">
          <h2 class="moss-section__title">${escapeHtml(t('subscribers.title'))}</h2>
          <div class="moss-subscribers__summary" role="${failed ? 'alert' : 'status'}">${escapeHtml(label)}</div>
        </div>
        ${failed ? '' : this.renderTable(this.subscribers)}
      </div>`;
  }

  async refresh(): Promise<void> {
    if (!this.container) return;
    const epoch = ++this.readEpoch;
    if (this.options.localOnly) return this.showLocal(epoch);
    const result = await commands.emailListSubscribers(this.projectPath);
    if (!this.container || epoch !== this.readEpoch) return;
    this.subscribers = result.status === 'ok' ? result.data.filter((s) => !this.removed.has(s.email)) : this.subscribers;
    if (result.status === 'ok') {
      this.clearSectionError();
    } else {
      console.error('[subscribers] emailListSubscribers failed:', result.error);
      this._sectionError = t('subscribers.load_failed', { error: result.error });
    }
    this.render();
  }

  /** Background reads preserve unrelated mutation errors. */
  private async repaintFromLocalCache(): Promise<void> {
    if (!this.container) return;
    const epoch = ++this.readEpoch;
    const result = await commands.emailListSubscribers(this.projectPath);
    if (!this.container || epoch !== this.readEpoch) return;
    if (result.status === 'ok') {
      this.subscribers = result.data.filter((s) => !this.removed.has(s.email));
    } else {
      console.error('[subscribers] emailListSubscribers failed after sync:', result.error);
      this._sectionError = t('subscribers.load_failed', { error: result.error });
    }
    this.render();
  }

  /** Sync records its outcome only. Repainting is the scheduler's onSettled job: here it would run
   *  before the scheduler's lastSuccessAtMs reflects this attempt. */
  private async doSync(reason: RefreshReason): Promise<boolean> {
    const result = await commands.emailSyncSubscribers(this.projectPath).catch((err: unknown) => {
      const error = err instanceof Error ? err.message : String(err);
      console.warn(`[subscribers] emailSyncSubscribers threw (${reason}):`, err);
      return { status: 'error' as const, error };
    });
    if (result.status === 'error') {
      console.warn(`[subscribers] emailSyncSubscribers returned error (${reason}):`, result.error);
      this.lastSyncErrorText = result.error;
      return false;
    }
    this.lastSyncErrorText = null;
    this.lastSyncChanged = result.data;
    return true;
  }

  /** An explicit refresh may surface a failure; background failures stay quiet. */
  private async handleRefreshClick(): Promise<void> {
    if (!this.scheduler || this.refreshing) return;
    this.refreshing = true;
    this.container?.querySelector('.moss-subscribers__refresh')?.setAttribute('aria-busy', 'true');
    const ok = await this.scheduler.refreshNow();
    this.refreshing = false;
    this.container?.querySelector('.moss-subscribers__refresh')?.removeAttribute('aria-busy');
    if (!ok) {
      this.setSectionError(t('subscribers.refresh_failed', { error: this.lastSyncErrorText ?? '' }));
      this.updateStamp();
    }
  }

  // --- Deferred repaint (background sync vs. an open form/edit) ----------

  /** A repaint mid-add-form is only a problem while there's something in it
   *  to lose; an inline scope-edit has no such distinction — it's binary. */
  private shouldDeferRepaint(): boolean {
    if (this.scopeEditOpen) return true;
    if (document.activeElement?.matches('.moss-subscribers__reply-to input')) return true;
    if (!this.addFormOpen) return false;
    const emailsEl = this.container?.querySelector<HTMLTextAreaElement>(
      '.moss-subscribers__add-form [data-field="emails"]',
    );
    return !!emailsEl && emailsEl.value.trim().length > 0;
  }

  /** The one repaint entry point, so no caller bypasses the deferral for unfinished input. */
  private requestRepaint(): void {
    if (this.shouldDeferRepaint()) {
      this.pendingSubscribersRepaint = true;
      this.updateStamp();
      return;
    }
    void this.repaintFromLocalCache();
  }

  /** Called whenever the add-form closes or empties, or an inline edit
   *  commits — the moments a deferred repaint becomes safe again. */
  private applyPendingRepaintIfPossible(): void {
    if (!this.pendingSubscribersRepaint) return;
    if (this.shouldDeferRepaint()) return;
    this.pendingSubscribersRepaint = false;
    void this.repaintFromLocalCache();
    eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
  }

  private stampLabel(): string {
    return computeStampLabel({
      lastKnownMs: this.scheduler?.lastSuccessAtMs ?? this.cacheMtimeMs,
      failed: this.scheduler?.lastAttemptFailed ?? false,
      nowMs: Date.now(),
    });
  }

  /** The update time as plain text, then the button that refreshes the list. */
  private stampHtml(label: string): string {
    if (!label) return '';
    const name = escapeHtml(t('app.reload'));
    return `<span class="moss-subscribers__stamp">${escapeHtml(label)}</span>`
      + `<button class="moss-subscribers__refresh" type="button" aria-label="${name}" data-tooltip-position="top" data-tooltip="${name}"${this.refreshing ? ' aria-busy="true"' : ''}><span aria-hidden="true">↻</span></button>`;
  }

  /** Update freshness without disturbing forms or row nodes. */
  private updateStamp(): void {
    if (!this.container) return;
    const stampLabel = this.stampLabel();
    let row = this.container.querySelector<HTMLElement>('.moss-subscribers__stamp-row');
    if (!stampLabel) {
      row?.remove();
      return;
    }
    if (!row) {
      const header = this.container.querySelector<HTMLElement>('.moss-section__header');
      if (!header) return;
      row = document.createElement('div');
      row.className = 'moss-subscribers__stamp-row';
      header.appendChild(row);
    }
    row.innerHTML = this.stampHtml(stampLabel);
    this.attachRefreshListener(row);
  }

  private attachRefreshListener(scope: ParentNode): void {
    scope.querySelector('.moss-subscribers__refresh')?.addEventListener('click', () => {
      void this.handleRefreshClick();
    });
  }

  // --- Rendering ---------------------------------------------------------

  /** A refused reader stays in the saved list as queued; shown, that row would say they are still waiting. */
  private listed(): Subscriber[] {
    return this.subscribers.filter((s) => !(savedOnly(s) && this.notAdded?.emails.has(s.email.toLowerCase())));
  }

  private listView(): { filtered: Subscriber[]; audience: string; summary: string; atPublish: boolean } {
    const listed = this.listed();
    const count = countDeliverable(listed, '').total;
    // Readers only saved here are not a count of none: they are still to be added.
    const atPublish = count === 0 && this.atPublish > 0;
    return {
      filtered: this.currentFilter === 'all' ? listed : listed.filter((s) => s.scope === this.currentFilter),
      audience: atPublish ? this.readersWaiting('at_publish', this.atPublish)
        : count === listed.length ? String(count) : t('subscribers.eligible_count', { count }),
      summary: this.summary(listed, atPublish),
      atPublish,
    };
  }

  private readersWaiting(when: ReadersWait, count: number): string {
    const words = `subscribers.${when}` as const;
    return t(count === 1 ? `${words}_one` : `${words}_other`, { count: formatNumber(count) });
  }

  private updateList(): void {
    const { filtered, audience, summary } = this.listView();
    this.reconcileRows(filtered);
    this.container!.querySelector('.moss-subscribers__count')!.textContent = audience;
    this.container!.querySelector('.moss-subscribers__summary')!.textContent = summary;
  }

  private render(): void {
    if (!this.container) return;
    if (this.container.querySelector('.moss-section')) {
      this.updateList();
      this.container.querySelector<HTMLElement>('.moss-subscribers__list-footer')!.hidden = this.subscribers.length === 0;
      this.updateStamp();
      this._applyErrorSlot();
      void this.showReadersToAdd();
      return;
    }

    const { filtered, audience, summary } = this.listView();
    const stampLabel = this.stampLabel();
    const stamp = this.stampHtml(stampLabel);

    this.container.innerHTML = `
      <div class="moss-section">
        <div class="moss-section__header">
          <div class="moss-subscribers__titlebar">
            <h2 class="moss-section__title">${escapeHtml(t('subscribers.title'))} <span class="moss-subscribers__count">${escapeHtml(audience)}</span></h2>
            <button class="moss-btn moss-btn-primary moss-btn--small" data-action="add">${escapeHtml(t('subscribers.add'))}</button>
          </div>
          <div class="moss-subscribers__summary" role="status">${escapeHtml(summary)}</div>
          ${stamp ? `<div class="moss-subscribers__stamp-row">${stamp}</div>` : ''}
        </div>
        <div class="moss-subscribers__waiting" role="status" hidden></div>
        <div class="moss-newsletter-service"></div>
        <div class="moss-field moss-field--inline moss-subscribers__reply-to"></div>
        ${this.isMultiLang ? `<div class="moss-subscribers__filter-row">${this.renderFilter()}</div>` : ''}
        <div class="moss-subscribers__add-form" hidden></div>
        <div data-slot="readers-to-add" class="moss-subscribers__waiting" role="status" hidden><p></p></div>
        <div data-slot="readers-not-added" class="moss-subscribers__not-added" hidden></div>
        <div data-slot="subscribers-error" class="moss-subscribers__inline-error" role="alert" hidden></div>
        ${filtered.length === 0 ? this.renderEmpty() : this.renderTable(filtered)}
        <div class="moss-subscribers__list-footer" ${this.subscribers.length ? '' : 'hidden'}>
          <button class="moss-btn moss-btn-secondary moss-btn--small" data-action="export">${escapeHtml(t('subscribers.export_csv'))}</button>
        </div>
      </div>
    `;
    const replyToRow = this.container.querySelector<HTMLElement>('.moss-subscribers__reply-to');
    if (replyToRow) mountReplyTo(replyToRow, { value: this.replyTo, placeholder: this.loginEmail, save: (value) => commands.emailSetReplyTo(this.projectPath, value),
      onSaved: (value) => { this.replyTo = value; this.clearSectionError(); }, onError: (message) => this.setSectionError(message) });
    mountServiceRow(this.container.querySelector<HTMLElement>('.moss-newsletter-service')!, commands, this.projectPath, this.options.newsletter);
    void mountWaitingReaders(this.container.querySelector<HTMLElement>('.moss-subscribers__waiting')!, {
      pending: () => commands.pendingImportMembers(this.projectPath),
      add: (id) => commands.addImportMembers(this.projectPath, id),
      discard: (id) => commands.discardImportMembers(this.projectPath, id),
      onAdded: () => { void this.refresh(); eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {}); },
      onError: (message) => this.setSectionError(message),
    });
    void this.showReadersToAdd();
    this.attachListeners();
    // Re-apply any persisted error so it survives re-renders.
    this._applyErrorSlot();
    initTooltips();
  }

  private async showReadersToAdd(): Promise<void> {
    const epoch = this.readEpoch;
    const opened = this.opened;
    this.opened = false;
    const result = await commands.readersToAdd(this.projectPath, opened);
    const slot = this.container?.querySelector<HTMLElement>('[data-slot="readers-to-add"]');
    if (!slot || epoch !== this.readEpoch) return;
    if (result.status === 'error') return console.error('[subscribers] readersToAdd failed:', result.error);
    const { count, when, not_added } = result.data;
    // The import's record does not hear of a reader added by hand, by paste or from a CSV.
    const added = new Set(this.subscribers.filter((s) => !savedOnly(s)).map((s) => s.email.toLowerCase()));
    this.showNotAdded(not_added.filter((r) => !added.has(r.email.toLowerCase())));
    this.atPublish = when === 'at_publish' ? count : 0;
    this.updateList();
    // Before the first publish the heading says it, so the line below does not.
    slot.hidden = count === 0 || this.listView().atPublish;
    if (!slot.hidden) slot.querySelector('p')!.textContent = this.readersWaiting(when, count);
  }

  private showNotAdded(readers: NotAdded[]): void {
    const slot = this.container!.querySelector<HTMLElement>('[data-slot="readers-not-added"]')!;
    slot.hidden = readers.length === 0;
    if (slot.hidden) {
      if (this.notAdded) {
        this.notAdded = undefined;
        this.updateList();
      }
      return;
    }
    const said = JSON.stringify(readers);
    // The same row goes back after a refresh, open or closed as the author left it.
    if (said !== this.notAdded?.said) {
      const { el } = createDisclosureRow({
        name: t(readers.length === 1 ? 'subscribers.not_added_one' : 'subscribers.not_added_other', { count: formatNumber(readers.length) }),
        draw: (body) => {
          body.innerHTML = `<ul>${readers.map(({ email, reason }) =>
            `<li><span>${escapeHtml(email)}</span> <span>${escapeHtml(t(`subscribers.not_added_${reason}`))}</span></li>`).join('')}</ul>`;
        },
      });
      this.notAdded = { said, emails: new Set(readers.map((r) => r.email.toLowerCase())), el };
      this.updateList();
    }
    if (this.notAdded.el.parentElement !== slot) slot.replaceChildren(this.notAdded.el);
  }

  /**
   * Write a persistent inline error/advisory at the [data-slot="subscribers-error"]
   * element. Errors persist across re-renders until the next successful op
   * clears them.
   */
  private setSectionError(msg: string): void {
    this._sectionError = msg;
    this._applyErrorSlot();
  }

  /** Clear the inline error slot after a successful operation. */
  private clearSectionError(): void {
    this._sectionError = null;
    this._applyErrorSlot();
  }

  /** Apply the current `_sectionError` state to the slot in the live DOM. */
  private _applyErrorSlot(): void {
    const slot = this.container?.querySelector<HTMLElement>('[data-slot="subscribers-error"]');
    if (!slot) return;
    slot.textContent = this._sectionError ?? '';
    slot.hidden = !this._sectionError;
  }

  /** Shared table header — used by both the populated table and the empty state
   *  so the empty state reads as the (empty) list, not a failed load. */
  private renderTableHead(): string {
    return `
      <thead>
        <tr>
          <th class="moss-subscribers__th-email">${escapeHtml(t('subscribers.col_email'))}</th>
          ${this.isMultiLang ? `<th class="moss-subscribers__th-lang">${escapeHtml(t('subscribers.col_lang'))}</th>` : ''}
          <th class="moss-subscribers__th-status">${escapeHtml(t('subscribers.col_status'))}</th>
          <th class="moss-subscribers__th-date">${escapeHtml(t('subscribers.col_added'))}</th>
          ${this.options.localOnly ? '' : '<th class="moss-subscribers__th-actions"></th>'}
        </tr>
      </thead>`;
  }

  private renderEmpty(): string {
    // Dimmed table chrome with a 3-word STATE LABEL (not the instructional
    // "click +Add to seed the list" filler the brief removed). The named columns
    // anchor the eye and distinguish "empty list" from "failed to load".
    const cols = this.isMultiLang ? 5 : 4;
    const label = this.listed().length === 0
      ? t('subscribers.empty')
      : t('subscribers.empty_lang');
    return `
      <table class="moss-subscribers__table">
        ${this.renderTableHead()}
        <tbody>
          <tr class="moss-subscribers__empty-row"><td colspan="${cols}">${escapeHtml(label)}</td></tr>
        </tbody>
      </table>`;
  }

  private renderTable(rows: Subscriber[]): string {
    return `
      <table class="moss-subscribers__table">
        ${this.renderTableHead()}
        <tbody>${rows.map((s) => this.renderRow(s)).join('')}</tbody>
      </table>`;
  }

  private renderRow(s: Subscriber): string {
    const statusDef = STATUS_ICONS[s.status];
    const glyph = statusDef?.glyph ?? '?';
    const tooltip = statusDef ? t(statusDef.tooltipKey) : s.status;
    const date = this.formatDate(s.subscribedAt);
    return `
      <tr data-email="${escapeHtml(s.email)}">
        <td class="moss-subscribers__td-email">${escapeHtml(s.email)}</td>
        ${!this.isMultiLang ? '' : statusDef?.locked
          ? `<td>${escapeHtml(this.scopeLabel(s.scope))}</td>`
          : `<td class="moss-subscribers__lang-cell" data-action="edit-scope" data-scope="${escapeHtml(s.scope)}" data-tooltip-position="top" data-tooltip="${escapeHtml(t('subscribers.click_to_change'))}">${escapeHtml(this.scopeLabel(s.scope))}</td>`}
        <td class="moss-subscribers__td-status" data-tooltip-position="top" data-tooltip="${escapeHtml(tooltip)}" aria-label="${escapeHtml(tooltip)}">${glyph}</td>
        <td class="moss-subscribers__td-date">${escapeHtml(date)}</td>
        ${this.options.localOnly ? '' : `<td class="moss-subscribers__td-actions">
          <button class="moss-link--subtle moss-subscribers__remove" data-action="remove" data-local="${statusDef?.locked === 'local'}" aria-label="${escapeHtml(t('subscribers.remove_aria', { email: s.email }))}">×</button>
        </td>`}
      </tr>`;
  }

  private renderFilter(): string {
    const opts = ['all', ...this.siteLangs];
    return `
      <select class="moss-select moss-select--pill moss-subscribers__filter" data-action="filter" aria-label="${escapeHtml(t('subscribers.filter_by_lang'))}">
        ${opts.map((o) => `<option value="${escapeHtml(o)}" ${o === this.currentFilter ? 'selected' : ''}>${o === 'all' ? escapeHtml(t('subscribers.all_languages')) : escapeHtml(this.scopeLabel(o))}</option>`).join('')}
      </select>`;
  }

  private summary(listed: Subscriber[], atPublish = false): string {
    const parts = this.isMultiLang && !atPublish ? this.siteLangs.map(scope =>
      `${this.scopeLabel(scope)} ${countDeliverable(listed, scope).total.toLocaleString()}`) : [];
    for (const [status, icon] of Object.entries(STATUS_ICONS)) {
      if (!icon.locked || (atPublish && icon.locked === 'local')) continue;
      const n = listed.filter(s => s.status === status).length;
      if (n) parts.push(`${t(icon.tooltipKey)} ${n.toLocaleString()}`);
    }
    return parts.join('  ·  ');
  }

  // --- Listeners ---------------------------------------------------------

  private attachListeners(): void {
    if (!this.container) return;

    const table = this.container.querySelector<HTMLTableElement>('table')!;
    table.tabIndex = -1;
    table.addEventListener('click', (event) => {
      const target = event.target as HTMLElement;
      const row = target.closest<HTMLTableRowElement>('tr[data-email]');
      const email = row?.dataset.email;
      if (!email || this.removed.has(email) || this.removing.has(email)) return;
      if (target.closest('[data-action="remove"]')) void this.removeSubscriber(row!, email);
      const cell = target.closest<HTMLElement>('[data-action="edit-scope"]');
      if (cell && !cell.querySelector('select')) this.startEditScope(cell);
    });

    const filterEl = this.container.querySelector<HTMLSelectElement>('[data-action="filter"]');
    filterEl?.addEventListener('change', () => {
      this.currentFilter = filterEl.value;
      table.querySelector('tbody')!.replaceChildren();
      this.render();
    });

    this.attachRefreshListener(this.container);

    this.container.querySelector('[data-action="add"]')?.addEventListener('click', () => this.showAddForm());
    this.container.querySelector('[data-action="export"]')?.addEventListener('click', () => this.exportCsv());

  }

  private reconcileRows(rows: Subscriber[]): void {
    const body = this.container!.querySelector('tbody')!;
    const current = new Map(Array.from(body.querySelectorAll<HTMLTableRowElement>('tr[data-email]'), (row) => [row.dataset.email!, row]));
    const incoming = new Set(rows.map((s) => s.email));
    for (const [email, row] of current) {
      if (incoming.has(email) || this.removing.has(email)) continue;
      // Not a removal: the address may be added again by hand, and then its row returns.
      if (this.notAdded?.emails.has(email.toLowerCase())) {
        if (row.contains(document.activeElement)) this.focusAfter(row);
        row.remove();
      } else this.markRemoved(row);
    }
    for (const subscriber of rows) {
      if (this.removed.has(subscriber.email)) continue;
      const old = current.get(subscriber.email);
      if (!old) {
        body.insertAdjacentHTML('beforeend', this.renderRow(subscriber));
      } else if (!this.removing.has(subscriber.email)) {
        const template = document.createElement('template');
        template.innerHTML = this.renderRow(subscriber);
        const next = template.content.firstElementChild as HTMLTableRowElement;
        Array.from(old.cells).forEach((cell, i) => {
          if (cell.dataset.action !== next.cells[i].dataset.action) {
            cell.replaceWith(next.cells[i].cloneNode(true));
            return;
          }
          if (!cell.isEqualNode(next.cells[i])) cell.replaceChildren(...Array.from(next.cells[i].childNodes));
          for (const attr of Array.from(next.cells[i].attributes)) cell.setAttribute(attr.name, attr.value);
        });
      }
    }
    this.updateEmptyRow();
  }

  private markRemoved(row: HTMLTableRowElement): void {
    if (row.dataset.removed) return;
    this.removed.add(row.dataset.email!);
    const focused = row.contains(document.activeElement);
    row.dataset.removed = 'true';
    const button = row.querySelector<HTMLButtonElement>('[data-action="remove"]')!;
    button.disabled = true;
    button.setAttribute('aria-label', t('channels.removed', { name: row.dataset.email! }));
    button.setAttribute('aria-busy', 'false');
    if (focused) this.focusAfter(row);
  }

  private focusAfter(row: HTMLTableRowElement): void {
    let next = row.nextElementSibling;
    while (next && (next.hasAttribute('data-removed') || this.removing.has((next as HTMLElement).dataset.email!))) next = next.nextElementSibling;
    (next?.querySelector<HTMLButtonElement>('[data-action="remove"]') ?? this.container?.querySelector<HTMLTableElement>('table'))?.focus();
  }

  private collapseRemoved(): void {
    this.container?.querySelectorAll<HTMLElement>('[data-removed]').forEach((row) => {
      this.removed.delete(row.dataset.email!);
      row.remove();
    });
    this.updateEmptyRow();
  }

  private updateEmptyRow(): void {
    const body = this.container?.querySelector('tbody');
    if (!body) return;
    if (body.querySelector('[data-email]')) body.querySelector('.moss-subscribers__empty-row')?.remove();
    else if (!body.firstElementChild) {
      const template = document.createElement('template');
      template.innerHTML = this.renderEmpty();
      body.appendChild(template.content.querySelector('tbody')!.firstElementChild!);
    }
  }

  private async removeSubscriber(row: HTMLTableRowElement, email: string): Promise<void> {
    const container = this.container;
    const button = row.querySelector<HTMLButtonElement>('[data-action="remove"]')!;
    const local = button.dataset.local === 'true';
    this.removing.add(email);
    button.disabled = true;
    button.setAttribute('aria-busy', 'true');
    try {
      const proceed = await mossConfirm(t('subscribers.remove_confirm', { email }), {
        confirmLabel: t('subscribers.remove_action'), destructive: true,
      });
      if (!proceed || this.container !== container) return;
      const result = await commands.emailRemoveSubscriber(this.projectPath, email, local);
      if (this.container !== container) return;
      if (result.status === 'error') throw result.error;
      ++this.readEpoch; // An older cache read cannot resurrect the removed row.
      this.markRemoved(row);
      this.focusAfter(row);
      this.subscribers = this.subscribers.filter((s) => s.email !== email);
      this.clearSectionError();
      this.render();
      eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
    } catch (error) {
      if (this.container === container) this.setSectionError(t('subscribers.remove_failed', { error: String(error) }));
    } finally {
      this.removing.delete(email);
      if (!this.removed.has(email)) button.disabled = false;
      button.setAttribute('aria-busy', 'false');
    }
  }

  /** Body lives in subscribers-add-form.ts (kept subscribers.ts under the
   *  file-size ratchet); this wires the section's own state into it. */
  private showAddForm(): void {
    if (!this.container) return;
    const form = this.container.querySelector<HTMLElement>('.moss-subscribers__add-form');
    if (!form) return;
    mountAddForm(form, {
      siteLangs: this.siteLangs,
      isMultiLang: this.isMultiLang,
      scopeLabel: (s) => this.scopeLabel(s),
      setOpen: (open) => { this.addFormOpen = open; },
      applyPendingRepaintIfPossible: () => this.applyPendingRepaintIfPossible(),
      clearPendingRepaint: () => { this.pendingSubscribersRepaint = false; },
      clearSectionError: () => this.clearSectionError(),
      setSectionError: (msg) => this.setSectionError(msg),
      refresh: () => this.refresh(),
      emitSubscribersChanged: () => eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {}),
      statementAvailable: () => commands.subscriberStatementAvailable(this.projectPath),
      submitImport: (rows, stated) => commands.emailImportSubscribers(this.projectPath, rows, stated),
    });
  }

  private startEditScope(cell: HTMLElement): void {
    const row = cell.closest('tr');
    const email = row?.getAttribute('data-email');
    if (!email) return;

    // Read the raw scope code from data-scope (the cell now displays the
    // friendly langName, which must not be used as the value).
    const current = cell.getAttribute('data-scope') || '';

    // Guard against double-commit on change-then-blur.
    let committed = false;
    this.scopeEditOpen = true;
    const commit = async (newScope: string) => {
      if (committed) return;
      committed = true;
      this.scopeEditOpen = false;
      if (newScope !== current) {
        const result = await commands.emailSetSubscriberScope(this.projectPath, email, newScope);
        if (result.status === 'error') {
          this.setSectionError(t('subscribers.update_failed', { error: result.error }));
        } else {
          this.clearSectionError();
          // The refresh() below repaints with current truth regardless, so a
          // deferred background sync is moot — clear it rather than doubling.
          this.pendingSubscribersRepaint = false;
          await this.refresh();
          eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
          return;
        }
      }
      // Unlike the successful-write branch above (which always refetches),
      // "nothing changed" and "the write failed" must not just discard a
      // background repaint that arrived while this editor was open — apply
      // it now that scopeEditOpen is false, the same way the add form's
      // cancel path does. When nothing is pending this is just the normal
      // close-the-dropdown render.
      if (this.pendingSubscribersRepaint) {
        this.applyPendingRepaintIfPossible();
      } else {
        this.render();
      }
    };

    const dropdown = createPillSelect({
      options: this.siteLangs.map((l) => ({ value: l, label: this.scopeLabel(l) })),
      value: current,
      onChange: commit,
    });
    cell.innerHTML = '';
    cell.appendChild(dropdown);
    dropdown.focus();
    dropdown.addEventListener('blur', () => commit(dropdown.value));
  }

  private exportCsv(): void {
    // The header matches `.moss/data/email/subscribers.csv`.
    const header = ['email', 'scope', 'status', 'subscribedAt', 'legacyPreScope'];
    const rows = this.subscribers.map((s) => [s.email, s.scope, s.status, s.subscribedAt, String(s.legacyPreScope)]);
    try {
      downloadCsv('subscribers.csv', [header, ...rows]);
      this.clearSectionError();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      this.setSectionError(t('subscribers.export_failed', { error: msg }));
    }
  }

  // --- Utilities ---------------------------------------------------------

  private formatDate(iso: string): string {
    const d = new Date(iso);
    if (isNaN(d.getTime())) return iso;
    return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' });
  }
}
