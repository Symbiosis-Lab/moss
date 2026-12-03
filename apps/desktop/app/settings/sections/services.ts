/**
 * Services Settings Section — toggle-only.
 *
 * Rows (Comments, RSS footer, Floating navigation, Quote cards, Search),
 * always editable. Analytics has no switch: the build reads none. Toggling a service ahead of the first deploy is
 * fine — it just takes effect once the site goes live. Do not reintroduce
 * hosting-method or deploy-status gating (disabled toggles, "available with
 * moss hosting" hints, pre-deploy banners) — it forced the user to learn moss's
 * hosting/deploy model before they could even try a toggle in local preview.
 *
 * Toggles persist to .moss/config.toml as [services.comments].enabled or a
 * [site] bool (rss_footer, floating_nav, search, selection_tools) via
 * save_features_toggle. Any config values that exist under [services.<kind>]
 * remain valid in config.toml — this surface just does not edit them.
 *
 * Comment-sync status is failure-only: sync runs automatically after every
 * build, so the healthy state renders nothing beyond the toggle + helper. When
 * the last sync attempt failed, one quiet line appears ("Last synced 2d ago —
 * no internet connection.") with an inline Retry that calls
 * trigger_comment_sync. State comes from get_comment_sync_state (persisted by
 * the backend); the BackgroundProgress task='comment-sync' completion event is
 * a pure change signal that triggers a refetch — never parse advisory text.
 *
 * Retry runs through runAction, and the in-progress surface is the STATUS LINE,
 * not the button: that line is where the stale failure sits, so it is what the
 * user is looking at when they click. It reads "Syncing comments…" from the
 * click's own frame until the sync actually finishes — trigger_comment_sync
 * returns as soon as the worker is spawned, so waiting on the command alone
 * would flash the busy text for a few milliseconds and then restore the stale
 * failure, which is what a dead button looks like.
 *
 * The retry ends by saying one of three things, and it may only say the one it
 * can actually justify: the sync failed (a fresh state read says so), it is
 * still going (the wait timed out), or nothing at all (the surface went away
 * mid-sync — the sync is still running and its outcome is unknown here).
 */

import { invoke } from '../../platform/invoke';
import { analyticsServiceDeps, mountAnalyticsService } from './services/analytics-service';
import { commands } from '../../bindings';
import type { CommentSyncState } from '../../bindings';
import { createToggle } from '@symbiosis-lab/moss-ui/ui/shared/ui/toggle';
import { createPillSelect, createPillInput } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';
import { createHeaderRow } from './services/header-row';
import { bindAction } from '@symbiosis-lab/moss-ui/ui/shared/ui/run-action';
import { formatRelativeTime } from './analytics-widgets';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { UiStringMap } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { SettingsSection } from './base-section';
import { onMossEvent } from '@symbiosis-lab/moss-ui/ui/utils/moss-events';
import {
  attachmentExampleLine,
  composeAttachmentFolder,
  folderNameFromRaw,
  modeForRawValue,
  samplePagePath,
  validateAttachmentFolder,
  type AttachmentMode,
} from '../attachment-placement';

interface ServiceDef {
  key: string;
  /** i18n key for the toggle label. Resolved via t() at render time. */
  labelKey: keyof UiStringMap;
  /** i18n key for the toggle description. Resolved via t() at render time. */
  descKey: keyof UiStringMap;
}

export const SERVICES: ServiceDef[] = [
  {
    key: 'comments',
    labelKey: 'services.comments.label',
    descKey: 'services.comments.desc',
  },
  {
    key: 'rss_footer',
    labelKey: 'services.rss.label',
    descKey: 'services.rss.desc',
  },
  {
    // `[site].colophon`, the "Published with moss" line; on unless written false.
    key: 'colophon',
    labelKey: 'services.colophon.label',
    descKey: 'services.colophon.desc',
  },
  {
    // Reader-facing chrome, not an external service — the same
    // reasoning that puts `rss_footer` and `search` on this tab. Opt-in:
    // a second navigation bar is an
    // addition to someone's site, and additions are asked for rather than
    // inherited. Matches `rss_footer`'s precedent on this same tab.
    key: 'floating_nav',
    labelKey: 'services.floating_nav.label',
    descKey: 'services.floating_nav.desc',
  },
  {
    // Quote cards from selected text: reader-facing, and opt-in like
    // `floating_nav`. Off also means the site publishes no QR codes.
    key: 'selection_tools',
    labelKey: 'services.selection_tools.label',
    descKey: 'services.selection_tools.desc',
  },
  {
    key: 'search',
    labelKey: 'services.search.label',
    descKey: 'services.search.desc',
  },
];

/**
 * How long a manual Retry keeps its "Syncing comments…" state before giving up
 * on the completion event. The backend emits one on success AND on failure, so
 * this bound only covers the pathological case (worker died, app tearing down)
 * — its job is to guarantee the busy state cannot wedge forever.
 */
const MANUAL_SYNC_TIMEOUT_MS = 60_000;

/** Localized, cause-neutral reason for a sync failure kind. */
function syncReasonText(kind: string): string {
  return t(
    kind === 'offline'
      ? 'services.comments.reason_offline'
      : kind === 'server'
        ? 'services.comments.reason_server'
        : 'services.comments.reason_internal'
  );
}

// --- Section ---

export interface ServicesSectionOptions {
  projectPath: string;
  /**
   * The page to use in the attachment example line, absolute, or null for
   * "nothing open". A getter rather than a value: the section is constructed
   * once at app start and the open page changes under it.
   */
  openPagePath?: () => string | null;
  /**
   * The host's folder dialog. With it the site-wide folder is picked; without
   * it (the browser carrier) the folder is typed.
   */
  pickFolder?: (defaultPath?: string) => Promise<string | null>;
}

/** Unique id suffix per rendered attachment row — `<label for>` and
 *  `aria-describedby` need ids that survive a second mount. */
let attachmentRowSeq = 0;

export class ServicesSection implements SettingsSection {
  readonly id = 'services';

  private projectPath: string;
  private container: HTMLElement | null = null;
  private toggleStates: Map<string, boolean> = new Map();

  /** Persisted last comment-sync outcome, refetched on each completion event. */
  private commentSyncState: CommentSyncState | null = null;
  /** Unlisten function for the BackgroundProgress subscription. */
  private unlistenCommentSync: (() => void) | null = null;
  /**
   * Resolvers waiting for the next comment-sync completion (a manual Retry).
   * Settled AFTER the row has been rebuilt from freshly fetched state, so the
   * retry's restore never repaints the line the rebuild just replaced.
   *
   * The boolean carries the settle's MEANING and every caller must supply it
   * honestly: `true` = "the outcome is now in `commentSyncState`", `false` =
   * "you are released, the outcome is unknown". Settling `true` from a release
   * path (unmount, a failed refetch) makes the retry read the OLD `last_error`
   * — which is always populated, because Retry only exists after a failure —
   * and report a failure that never happened.
   */
  private syncCompletionWaiters: Array<(completed: boolean) => void> = [];

  /**
   * Raw `[editor].attachment_folder` value ('' = next to the page,
   * './name' = sibling subfolder of the page's folder, 'path' = root-relative
   * site folder).
   */
  private attachmentFolder = '';

  /**
   * The folder name the user last typed, held HERE rather than on the input
   * elements so that switching placement re-encodes the same word instead of
   * discarding it: type "media" under "in a subfolder", switch to "site-wide",
   * and the stored value flips from `./media` to `media` — the word survives.
   *
   * Switching to "next to the page" stores `""`, which carries no name at all.
   * The name stays here so switching back restores it, but only for as long as
   * this section lives: reopen Settings and it reads `assets` again, because
   * `""` is all the config had to say. That is the honest consequence of one
   * key holding both the placement and the name, not an oversight.
   */
  private attachmentName = 'assets';

  private headerRow: HTMLElement | null = null;

  /** See ServicesSectionOptions.openPagePath. */
  private openPagePath: () => string | null;
  private pickFolder: ServicesSectionOptions['pickFolder'];

  constructor(options: ServicesSectionOptions) {
    this.projectPath = options.projectPath;
    this.openPagePath = options.openPagePath ?? (() => null);
    this.pickFolder = options.pickFolder;
  }

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;
    await this.loadState();
    this.render();
    // Subscribe to comment-sync BackgroundProgress completion events.
    await this._subscribeCommentSync();
  }

  unmount(): void {
    this.unlistenCommentSync?.();
    this.unlistenCommentSync = null;
    // A Retry in flight outlives the surface; release it rather than leave the
    // action's re-entrancy guard held until its timeout. Released, NOT
    // completed — the sync is still running in the backend and unmount does no
    // IPC, so nothing here knows how it turned out.
    this._settleSyncWaiters(false);
    if (this.container) {
      this.container.innerHTML = '';
    }
    this.container = null;
  }

  async refresh(): Promise<void> {
    if (!this.container) return;
    await this.loadState();
    this.container.innerHTML = '';
    this.render();
  }

  // --- Comment-sync state (failure-only status line) ---

  /**
   * Subscribe to BackgroundProgress with task='comment-sync'. The completion
   * event is a pure change signal — refetch the persisted state and rebuild
   * the Comments row from it. Never derive status from the event's advisory
   * payload (localized display text).
   */
  private async _subscribeCommentSync(): Promise<void> {
    const unlisten = await onMossEvent('BackgroundProgress', (event) => {
      const p = event.payload;
      if (p.task !== 'comment-sync' || !p.completed) return;
      // Guard against events arriving after unmount (the real unlisten is
      // async; tests' mock unlisten never deregisters).
      if (!this.container) {
        // Released, not completed: no refetch ran, so `commentSyncState` is
        // still the stale failure that made the Retry button exist.
        this._settleSyncWaiters(false);
        return;
      }
      // Waiters settle only once the refetch + row rebuild have landed — a
      // manual Retry's busy state must not end before the truth is on screen —
      // and settle as COMPLETED only if that refetch actually produced fresh
      // state.
      void this._refreshCommentSyncState().then(
        (fresh) => this._settleSyncWaiters(fresh),
        () => this._settleSyncWaiters(false)
      );
    });
    this.unlistenCommentSync = unlisten;
  }

  /**
   * Release everything waiting on a comment-sync completion.
   *
   * @param completed `true` only when `commentSyncState` has just been
   * refreshed and therefore describes THIS sync. See the field doc.
   */
  private _settleSyncWaiters(completed: boolean): void {
    const waiters = this.syncCompletionWaiters;
    this.syncCompletionWaiters = [];
    for (const settle of waiters) settle(completed);
  }

  /**
   * Wait for the next comment-sync completion.
   *
   * - `completed` — the sync finished and `commentSyncState` now describes it.
   * - `timeout` — {@link MANUAL_SYNC_TIMEOUT_MS} elapsed; it is still running.
   * - `released` — the surface went away, or the refetch failed. Nothing is
   *   known about the outcome, so the caller must not claim one.
   */
  private _awaitSyncCompletion(): Promise<'completed' | 'timeout' | 'released'> {
    return new Promise((resolve) => {
      let timer: ReturnType<typeof setTimeout>;
      let settled = false;
      const settle = (outcome: 'completed' | 'timeout' | 'released'): void => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolve(outcome);
      };
      timer = setTimeout(() => settle('timeout'), MANUAL_SYNC_TIMEOUT_MS);
      this.syncCompletionWaiters.push((completed) =>
        settle(completed ? 'completed' : 'released')
      );
    });
  }

  /**
   * Refetch persisted sync state and rebuild the Comments row in place.
   *
   * The row is located structurally (data-service marker in the live DOM),
   * never via a stored element reference — an instance field can be left
   * pointing at a detached node when a toggle rebuild and an event rebuild
   * interleave across the toggle's save await.
   *
   * @returns whether `commentSyncState` was actually refreshed. `false` means
   * the field still holds the previous outcome and nobody may read a verdict
   * out of it.
   */
  private async _refreshCommentSyncState(): Promise<boolean> {
    let fresh: CommentSyncState;
    try {
      fresh = await commands.getCommentSyncState(this.projectPath);
    } catch {
      return false; // keep showing the previous state
    }
    const prev = this.commentSyncState;
    this.commentSyncState = fresh;
    if (!this.container) return true;
    // Healthy → healthy renders nothing either way. Comment sync completes
    // after every build, so skip the rebuild churn (it would drop keyboard
    // focus from the toggle) when there is no visible change to make.
    if (!prev?.last_error && !fresh.last_error) return true;
    const def = SERVICES.find((s) => s.key === 'comments');
    if (!def) return true;
    const current = this.container.querySelector('[data-service="comments"]');
    if (!current) return true;
    current.replaceWith(this.createServiceRow(def));
    return true;
  }

  // --- Data loading ---

  private async loadState(): Promise<void> {
    // Load feature toggles
    try {
      const toggles = await invoke<Record<string, boolean>>('get_features_toggle', {
        folderPath: this.projectPath,
      });
      this.toggleStates.clear();
      for (const [key, value] of Object.entries(toggles)) {
        this.toggleStates.set(key, value);
      }
    } catch {
      // Default states will be used
    }

    const header = await commands.getSiteHeader(this.projectPath).catch(() => null);
    this.headerRow = createHeaderRow(header?.status === 'ok' ? header.data : 'brand', (value) =>
      commands.saveSiteHeader(this.projectPath, value).then((r) => r.status === 'ok', () => false));

    // Persisted comment-sync outcome (drives the failure-only status line).
    try {
      this.commentSyncState = await commands.getCommentSyncState(this.projectPath);
    } catch {
      this.commentSyncState = null;
    }

    // `[editor].attachment_folder` — invalid/missing loads as '' (default).
    try {
      const r = await commands.getAttachmentFolderSetting();
      // `data` can be non-string when the command is absent or stubbed
      // (bindings wrap a bare `invoke` result as {status:'ok', data}).
      this.attachmentFolder = r.status === 'ok' && typeof r.data === 'string' ? r.data : '';
    } catch {
      this.attachmentFolder = '';
    }
    // Seed the remembered folder name. A stored '' names no folder, so it
    // leaves whatever the user last typed in place (see `attachmentName`).
    const stored = folderNameFromRaw(this.attachmentFolder).trim();
    if (stored !== '') this.attachmentName = stored;
  }

  // --- Toggle state ---

  private async setToggleState(key: string, value: boolean): Promise<void> {
    const previousValue = this.toggleStates.get(key);
    this.toggleStates.set(key, value);
    try {
      await invoke('save_features_toggle', {
        folderPath: this.projectPath,
        key,
        value,
      });
    } catch (err) {
      if (previousValue !== undefined) {
        this.toggleStates.set(key, previousValue);
      } else {
        this.toggleStates.delete(key);
      }
      console.error(`Failed to save toggle ${key}:`, err);
    }
  }

  // --- Rendering ---

  private render(): void {
    if (!this.container) return;

    const wrapper = document.createElement('div');
    wrapper.className = 'moss-settings-section';

    for (const service of SERVICES) {
      // The header choice sits between the RSS and credit switches: all three are page chrome.
      if (service.key === 'colophon' && this.headerRow) wrapper.appendChild(this.headerRow);
      wrapper.appendChild(this.createServiceRow(service));
    }

    const attachments = this.createAttachmentRow();
    wrapper.appendChild(attachments);
    void mountAnalyticsService((row) => attachments.before(row), analyticsServiceDeps(commands, this.projectPath));

    this.container.appendChild(wrapper);
  }

  // --- The asset-path row ("Asset path", [editor].attachment_folder) ---

  /**
   * Three placements: "Next to the page" (default, ''), "In a subfolder next
   * to the page" ('./<name>'), "In one site-wide folder" ('<path>').
   * Placement never breaks existing links — wikilink resolution is
   * stem-indexed — so saving eagerly is safe.
   *
   * A subfolder next to the page is a name, used beside every page, so it is
   * typed. The site-wide folder is one folder that exists, so it is picked: a
   * button in the text field's place opens the folder dialog. Where the host
   * has no dialog, the text field serves both.
   *
   * The row is built from the app's own control vocabulary, not from clothes
   * cut for this row alone: label and controls on one line
   * (`.moss-field--inline`, as the Host and Domain rows do it), a glass-pill
   * `<select>` (`.moss-select--pill`) and a glass-pill text field
   * (`.moss-pill-input`).
   *
   * The geometry rule that matters is VERTICAL: nothing below the row may move
   * when the placement changes. That is why the error line reserves its row
   * even when empty, and why the row's own height is the pill's. The folder
   * field is HIDDEN, not disabled, for the placement that takes no folder — a
   * disabled empty box would still reserve a column to hold a horizontal edge
   * nothing below it depends on, at the cost of showing a control that does
   * nothing.
   *
   * Do not replace this with a conditional-reveal pattern that reparents a
   * revealed block and animates its `min-height` — two compounding motions
   * move the rest of the modal twice per click.
   *
   * Two more things hold here:
   *
   *  - Nothing focuses the field on `change`. Moving focus on selection means
   *    keyboard users cannot browse the options.
   *  - The example line is a description, never a live region: it is recomputed
   *    on every keystroke, and an aria-live node would read the whole line out
   *    on each one.
   */
  private createAttachmentRow(): HTMLElement {
    const uid = `moss-attachments-${++attachmentRowSeq}`;
    const labelId = `${uid}-label`;
    const fieldId = `${uid}-field`;
    const exampleId = `${uid}-example`;
    const errorId = `${uid}-error`;

    const row = document.createElement('div');
    row.className = 'moss-services-row moss-attachments-row';
    row.dataset.service = 'attachments';

    // Label and controls on ONE line, the way the Host and Domain rows read.
    const controls = document.createElement('div');
    controls.className = 'moss-field moss-field--inline moss-attachments__controls';

    const heading = document.createElement('span');
    heading.className = 'moss-label moss-attachments__label';
    heading.id = labelId;
    heading.textContent = t('site.attachments.label');

    const select = createPillSelect({
      options: [],
      extraClass: 'moss-attachments__mode',
      ariaLabelledBy: labelId,
    });
    select.id = `${uid}-mode`;

    const field = createPillInput({
      value: this.attachmentName,
      extraClass: 'moss-attachments__field',
    });
    field.id = fieldId;

    // The same pill as the text field, in the same slot.
    const pick = document.createElement('button');
    pick.type = 'button';
    pick.className = 'moss-pill-input moss-attachments__field moss-attachments__pick';
    pick.id = `${uid}-pick`;
    // Named by the row's label and its own path: "Asset path Bilder".
    pick.setAttribute('aria-labelledby', `${labelId} ${pick.id}`);
    pick.dataset.tooltip = t('site.attachments.choose_folder');

    controls.append(heading, select, field, pick);

    // Its own row, height reserved: an error that pushed the example line down
    // when it appeared would be the shift this redesign removes, arriving by a
    // different door.
    const error = document.createElement('p');
    error.className = 'moss-attachments__error';
    error.id = errorId;

    // --- the example line: what the current setting would actually do ---
    const example = document.createElement('p');
    example.className = 'moss-attachments__example';
    example.id = exampleId;

    const page = samplePagePath(this.openPagePath(), this.projectPath);
    const siteFolderName = this.projectPath.split(/[/\\]/).filter(Boolean).pop() ?? '';
    const describe = (value: string): void => {
      example.textContent = attachmentExampleLine(value, page);
    };

    let mode = modeForRawValue(this.attachmentFolder);

    /** Point both controls at whichever descriptions currently apply. */
    const syncDescriptions = (): void => {
      const ids = error.textContent ? `${errorId} ${exampleId}` : exampleId;
      field.setAttribute('aria-invalid', error.textContent ? 'true' : 'false');
      for (const control of [field, pick, select]) control.setAttribute('aria-describedby', ids);
    };

    const setError = (message: string): void => {
      error.textContent = message;
      syncDescriptions();
    };

    /** Reflect a placement in the controls. Pure DOM — it never saves, so it is
     *  safe to call from a failed save's rollback. */
    const applyMode = (next: AttachmentMode): void => {
      mode = next;
      select.value = next;
      const named = next !== 'page';
      // "Next to the page" has no folder to name, so there is no field —
      // hidden, not disabled-and-empty. Hiding it changes the row's right
      // edge and nothing else: the pill sets the row's height, so nothing
      // below moves. Restored from `attachmentName` when a placement asks
      // for a folder again.
      const picked = next === 'root' && this.pickFolder !== undefined;
      field.hidden = !named || picked;
      field.value = named ? this.attachmentName : '';
      pick.hidden = !picked;
      pick.textContent = this.attachmentFolder === ''
        ? t('site.attachments.choose_folder')
        : this.attachmentName;
      const labelKey = next === 'root'
        ? 'site.attachments.folder_path'
        : 'site.attachments.folder_name';
      // The field has no visible label — there is no room for one that would
      // not move the row. The placeholder shows what to type; `aria-label`
      // gives the same words to a screen reader, which a placeholder alone
      // would not.
      field.placeholder = t(labelKey);
      field.setAttribute('aria-label', t(labelKey));
      syncDescriptions();
    };

    // The backend decides what is storable and answers the stored form: a
    // picked folder goes in absolute and comes back as its path in the site.
    const save = async (value: string): Promise<void> => {
      let failure: string;
      try {
        const r = await commands.saveAttachmentFolderSetting(value);
        if (r.status !== 'ok') throw new Error(r.error);
        if (r.data.kind === 'stored') {
          this.attachmentFolder = r.data.folder;
          const name = folderNameFromRaw(r.data.folder);
          if (name !== '') this.attachmentName = name;
          applyMode(modeForRawValue(r.data.folder));
          describe(r.data.folder);
          return;
        }
        failure = t('site.attachments.error_outside', { folder: siteFolderName });
      } catch (err) {
        failure = t('site.attachments.save_failed', {
          err: err instanceof Error ? err.message : String(err),
        });
        console.error('Failed to save attachment folder:', err);
      }
      // Put the row back and say why, where the person is looking.
      applyMode(modeForRawValue(this.attachmentFolder));
      describe(this.attachmentFolder);
      setError(failure);
    };

    pick.addEventListener('click', async () => {
      const start = await commands.attachmentFolderDialogStart().catch(() => null);
      const picked = await this.pickFolder?.(start?.status === 'ok' ? start.data : this.projectPath);
      if (!picked) return;
      setError('');
      void save(picked);
    });

    const choices: Array<{ value: AttachmentMode; labelKey: keyof UiStringMap }> = [
      { value: 'page',   labelKey: 'site.attachments.next_to_page' },
      { value: 'beside', labelKey: 'site.attachments.beside_page'  },
      { value: 'root',   labelKey: 'site.attachments.site_folder'  },
    ];

    for (const choice of choices) {
      const option = document.createElement('option');
      option.value = choice.value;
      option.textContent = t(choice.labelKey);
      select.appendChild(option);
    }

    select.addEventListener('change', () => {
      const next = select.value as AttachmentMode;
      applyMode(next);
      setError('');
      // With nothing stored there is no folder to carry into a site-wide
      // placement: the button asks for one, and the setting waits for the pick.
      if (next === 'root' && this.pickFolder && this.attachmentFolder === '') {
        describe(this.attachmentFolder);
        return;
      }
      // Carry the remembered name across — the placement changed, not the
      // folder the user asked for.
      const value = composeAttachmentFolder(next, this.attachmentName);
      describe(value);
      void save(value);
    });

    // Typing updates the example, but does not scold: the verdict lands on
    // blur/Enter. Until the text is storable the line keeps describing what IS
    // stored, so it never previews a placement that could not happen.
    field.addEventListener('input', () => {
      const typed = field.value.trim();
      if (typed === '' || (mode === 'beside' && validateAttachmentFolder(typed) !== null)) {
        describe(this.attachmentFolder);
        return;
      }
      setError('');
      describe(composeAttachmentFolder(mode, typed));
    });

    field.addEventListener('change', () => {
      if (mode === 'page') return;
      const typed = field.value.trim();
      // Empty is invalid, not a default. Silently storing 'assets' for a box
      // the user had just cleared wrote a folder name they never chose.
      if (typed === '') {
        setError(
          t(mode === 'root' ? 'site.attachments.error_empty_path' : 'site.attachments.error_empty_name')
        );
        describe(this.attachmentFolder);
        return;
      }
      // A site-wide path is judged by the backend, by the rule a pick gets.
      const problem = mode === 'beside' ? validateAttachmentFolder(typed) : null;
      if (problem !== null) {
        setError(
          t(problem === 'dotdot' ? 'site.attachments.error_dotdot' : 'site.attachments.error_absolute')
        );
        describe(this.attachmentFolder);
        return;
      }
      setError('');
      void save(composeAttachmentFolder(mode, typed));
    });

    row.append(controls, error, example);
    applyMode(mode);
    describe(this.attachmentFolder);
    return row;
  }

  private createServiceRow(service: ServiceDef): HTMLElement {
    const row = document.createElement('div');
    row.className = 'moss-services-row';
    // Structural identity for in-place rebuilds — always resolved against the
    // live DOM at replace time, never held as an element reference.
    row.dataset.service = service.key;

    const isOn = this.toggleStates.get(service.key) ?? false;

    const toggle = createToggle({
      label: t(service.labelKey),
      description: t(service.descKey),
      checked: isOn,
      onChange: async (newValue) => {
        await this.setToggleState(service.key, newValue);
        // Re-render the row so a failed save snaps the switch back to truth.
        // The captured `row` can be detached by the time the save resolves —
        // a sync-completion event may have replaced the Comments row during
        // the await — so fall back to the live row found by its data-service
        // marker; replacing a detached node would silently no-op and leave
        // the visible row showing pre-revert state.
        const newRow = this.createServiceRow(service);
        const target = row.isConnected
          ? row
          : this.container?.querySelector(`[data-service="${service.key}"]`);
        target?.replaceWith(newRow);
      },
    });
    row.appendChild(toggle);

    if (service.key === 'comments' && isOn) {
      const helper = document.createElement('div');
      helper.className = 'moss-services-row__helper';
      helper.textContent = t('services.comments_helper');
      row.appendChild(helper);

      // Failure-only sync status: sync runs automatically after every build,
      // so a healthy row shows nothing. On failure, one quiet line + Retry
      // (the one manual affordance that matters — sync otherwise re-runs only
      // on the next build).
      const err = this.commentSyncState?.last_error ?? null;
      if (err) {
        const syncRow = document.createElement('div');
        syncRow.className = 'moss-services-row__sync';

        const statusEl = document.createElement('span');
        statusEl.className = 'moss-services-row__sync-status';
        const reason = syncReasonText(err.kind);
        const lastSuccessAt = this.commentSyncState?.last_success_at ?? null;
        statusEl.textContent =
          lastSuccessAt !== null
            ? t('services.comments.stale', {
                time: formatRelativeTime(lastSuccessAt),
                reason,
              })
            : t('services.comments.never_synced', { reason });
        syncRow.appendChild(statusEl);

        const retryBtn = document.createElement('button');
        retryBtn.className = 'moss-link moss-link--subtle';
        retryBtn.type = 'button';
        retryBtn.textContent = t('analytics.retry');
        const staleStatus = statusEl.textContent ?? '';
        // Set when the wait times out, so the restore leaves an explanation
        // instead of silently repainting the sentence the user clicked on a
        // minute ago — a dead click, just a slower one.
        let stillSyncing = false;
        bindAction(retryBtn, {
          // Keyed rather than element-identified: a build-triggered sync can
          // replace this row (and this button) mid-retry, and the guard has to
          // survive that or the fresh button would spawn a second sync.
          key: `comment-sync:${this.projectPath}`,
          busy: () => {
            stillSyncing = false;
            statusEl.textContent = t('services.comments.syncing');
          },
          restore: () => {
            statusEl.textContent = stillSyncing
              ? t('services.comments.sync_slow')
              : staleStatus;
          },
          // The completion refetch replaces the whole row; once it has, there
          // is nothing to restore and the new row is the truth.
          stale: () => !statusEl.isConnected,
          run: async () => {
            const started = await commands.triggerCommentSync(this.projectPath);
            // Err means the services config could not be read, so nothing was
            // spawned and no completion event will ever arrive. Hand the
            // envelope back and let runAction turn it into the toast.
            if (started.status === 'error') return started;
            // The command only spawns the worker. The outcome lands in the
            // persisted state that the completion refetch just read.
            const outcome = await this._awaitSyncCompletion();
            // Released (Settings closed, refetch failed): the sync is still
            // running and `commentSyncState` still holds the OLD failure that
            // put this button on screen. Reading a verdict out of it here
            // would report a failure that never happened.
            if (outcome === 'released') return started;
            // Timed out: still running, just slow. Say that rather than put the
            // old sentence back with no explanation.
            if (outcome === 'timeout') {
              stillSyncing = true;
              return started;
            }
            const failure = this.commentSyncState?.last_error;
            if (failure) throw new Error(syncReasonText(failure.kind));
            return started;
          },
          failMessage: (detail) => t('services.comments.retry_failed', { error: detail }),
        });
        syncRow.appendChild(retryBtn);

        row.appendChild(syncRow);
      }
    }

    return row;
  }
}
