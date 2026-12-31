/**
 * PublishPreflightModal — the report shell shown when a completed build found
 * unresolved asset occurrences. This module owns presentation only: the
 * future publish gate and projection store supply rows, and the future editor
 * bridge consumes `onOpenAtLine`.
 *
 * `RemovedAddressModal` below is the second pre-publish gate's report. Both
 * are uses of `PreflightReportModal`, which owns the skeleton (title, optional
 * body, rows, actions) and the focus rule; each supplies its words, rows and footer
 * buttons. When the build would take offline a page the
 * author did not remove, or would open a members-only address to everyone,
 * the publish waits for an answer — keep it working (a redirect) or for
 * members, or accept the change here. A moved page's row offers the
 * redirect the engine proposes; Cancel changes nothing; "Publish anyway"
 * records the acceptance of what is still pending and lets the publish that
 * was started continue. The caller owns both effects; this module owns
 * words and layout.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { BaseModal } from '@symbiosis-lab/moss-ui/ui/shared/ui/base-modal';
import type { DraftLinkOccurrence, ReferenceOccurrence, PublishPreflightProjection, PendingRemoval, PendingRemovals, ProposedRedirect, UnlinkedFolder, MembersFile } from '../../platform/fs';
import { PublishPreflightStore } from '@symbiosis-lab/moss-ui/ui/shared/preflight-store';

export type { ReferenceOccurrence, PublishPreflightProjection } from '../../platform/fs';
export { PublishPreflightStore, primePublishPreflight } from '@symbiosis-lab/moss-ui/ui/shared/preflight-store';

/** What a pre-publish report says, in the order it is laid out. */
interface PreflightReport {
  title: string;
  body?: string;
  rowsLabel: string;
  rows: HTMLLIElement[];
  actions: HTMLButtonElement[];
}

/** The shared skeleton of a pre-publish report; a use supplies the content. */
abstract class PreflightReportModal extends BaseModal {
  private title: HTMLHeadingElement | null = null;
  private body: HTMLParagraphElement | null = null;

  constructor() {
    super();
    this.container.classList.add('moss-modal--confirm', 'moss-modal--publish-preflight');
  }

  protected abstract report(): PreflightReport;

  renderContent(): HTMLElement {
    const report = this.report();
    const root = document.createElement('div');
    root.className = 'moss-publish-preflight moss-stack';

    this.title = document.createElement('h2');
    this.title.className = 'moss-modal-title';
    this.title.tabIndex = -1;

    const rows = document.createElement('ul');
    rows.className = 'moss-publish-preflight-rows';
    rows.setAttribute('aria-label', report.rowsLabel);
    rows.append(...report.rows);

    const actions = document.createElement('div');
    actions.className = 'moss-modal-actions';
    actions.append(...report.actions);

    root.append(this.title, rows, actions);
    this.retitle(report.title, report.body);
    return root;
  }

  /** Write the title and the body under it; no body text removes the body. */
  protected retitle(title: string, body?: string): void {
    if (!this.title) return;
    this.title.textContent = title;
    if (!body) {
      this.body?.remove();
      this.body = null;
      return;
    }
    if (!this.body) {
      this.body = document.createElement('p');
      this.body.className = 'moss-modal-body moss-text--muted';
      this.title.after(this.body);
    }
    this.body.textContent = body;
  }

  protected initialFocus(): HTMLElement | null {
    return this.title;
  }

  protected button(className: string, action: string, label: string, press: (button: HTMLButtonElement) => void): HTMLButtonElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = className;
    button.dataset.action = action;
    button.textContent = label;
    button.addEventListener('click', () => press(button));
    return button;
  }

  /** Saves a row's answer with its `buttons` off. When it fails, or `took` finds
   *  the row still asking, they come back with the row saying so. A failure may be
   *  the write or the build after it, so the words claim neither. */
  protected async answer<T>(
    row: HTMLLIElement,
    buttons: HTMLButtonElement[],
    pressed: HTMLButtonElement,
    save: () => Promise<T | null>,
    took: (saved: T) => boolean,
  ): Promise<void> {
    row.querySelector('[role="alert"]')?.remove();
    for (const button of buttons) button.disabled = true;
    pressed.setAttribute('aria-busy', 'true');
    const saved = await save().catch(() => null);
    pressed.removeAttribute('aria-busy');
    if (saved !== null && took(saved)) return;
    for (const button of buttons) button.disabled = false;
    const failed = document.createElement('div');
    failed.className = 'moss-publish-preflight-source moss-publish-preflight-cause';
    failed.setAttribute('role', 'alert');
    failed.textContent = t('publish_check.answer_failed');
    row.append(failed);
  }

  /** The title of a section below the first. */
  protected heading(text: string): HTMLLIElement {
    const item = document.createElement('li');
    item.className = 'moss-text--muted';
    item.textContent = text;
    return item;
  }
}

export interface PublishPreflightOpenRequest {
  path: string;
  buildGeneration: number;
  /** Absent for a draft link, which has no recorded revision to check. */
  sourceRevision?: string;
  sourceSpan?: ReferenceOccurrence['source_span'];
}

export interface PublishPreflightModalOptions {
  projection: PublishPreflightProjection;
  /** Required navigation intent; the shell owns opening the editor. */
  onOpenAtLine: (request: PublishPreflightOpenRequest) => void;
}

export class PublishPreflightModal extends PreflightReportModal {
  constructor(private readonly options: PublishPreflightModalOptions) {
    super();
  }

  protected report(): PreflightReport {
    const missing = this.options.projection.missing_references;
    const drafts = this.options.projection.drafts_linked ?? [];
    const close = document.createElement('button');
    close.type = 'button';
    close.className = 'moss-btn moss-btn-primary';
    close.dataset.action = 'close';
    close.textContent = t('publish_preflight.close');
    close.addEventListener('click', () => this.close());
    // Missing files lead; each class that is present adds its title and guidance.
    const classes: { title: string; guidance: string; rows: HTMLLIElement[] }[] = [];
    const add = (rows: HTMLLIElement[], title: string, guidance: string): void => {
      if (rows.length) classes.push({ title, guidance, rows });
    };
    const count = (n: number) => ({ count: n });
    add(
      missing.map((occurrence) => this.row(occurrence)),
      t(missing.length === 1 ? 'publish_preflight.title_one' : 'publish_preflight.title_many', count(missing.length)),
      t('publish_preflight.guidance'),
    );
    const written = drafts.filter((link) => !link.empty);
    add(
      written.map((occurrence) => this.draftRow(occurrence)),
      t(written.length === 1 ? 'publish_preflight.draft_title_one' : 'publish_preflight.draft_title_many', count(written.length)),
      t('publish_preflight.draft_guidance'),
    );
    const empty = drafts.filter((link) => link.empty);
    add(
      empty.map((occurrence) => this.draftRow(occurrence)),
      t(empty.length === 1 ? 'publish_preflight.empty_title_one' : 'publish_preflight.empty_title_many', count(empty.length)),
      t('publish_preflight.empty_guidance'),
    );
    return {
      title: classes[0]?.title ?? '',
      body: classes.map((c) => c.guidance).join(' '),
      rowsLabel: t('publish_preflight.rows_aria'),
      rows: classes.flatMap((c, i) => (i === 0 ? c.rows : [this.heading(c.title), ...c.rows])),
      actions: [close],
    };
  }

  /** A link to a draft or an empty page: the same row as a missing reference, minus the revision
   *  evidence the editor would check, and with no line when none was found. */
  private draftRow(occurrence: DraftLinkOccurrence): HTMLLIElement {
    return buildOccurrenceRow(occurrence.reference, occurrence.source_path, occurrence.line, () => {
      this.close();
      this.options.onOpenAtLine({ path: occurrence.source_path, buildGeneration: this.options.projection.build_generation });
    });
  }

  private row(occurrence: ReferenceOccurrence): HTMLLIElement {
    return buildOccurrenceRow(occurrence.reference, occurrence.source_path, occurrence.source_span.line, () => {
      this.close();
      this.options.onOpenAtLine(occurrenceOpenRequest(occurrence, this.options.projection.build_generation));
    });
  }
}

export function occurrenceOpenRequest(occurrence: ReferenceOccurrence, buildGeneration: number): PublishPreflightOpenRequest {
  return { path: occurrence.source_path, buildGeneration, sourceRevision: occurrence.source_revision, sourceSpan: occurrence.source_span };
}

/**
 * One reference a page holds: what it says, the page and line, and Open at
 * that line. `open` runs after the click; a caller in a dialog closes it first,
 * since the editor is another webview and the dialog's focus trap would
 * otherwise own focus while it opens.
 */
export function buildOccurrenceRow(referenceText: string, sourcePath: string, lineNumber: number | null, open: () => void): HTMLLIElement {
  const row = document.createElement('li');
  row.className = 'moss-publish-preflight-row';

  const reference = document.createElement('code');
  reference.className = 'moss-publish-preflight-reference';
  reference.textContent = referenceText;
  row.appendChild(reference);

  const source = document.createElement('div');
  source.className = 'moss-publish-preflight-source';
  const path = document.createElement('span');
  path.className = 'moss-publish-preflight-path';
  path.textContent = sourcePath;
  // The full path only while the row cuts it short.
  path.addEventListener('pointerenter', () => {
    if (path.scrollWidth - path.clientWidth > 1) path.dataset.tooltip = sourcePath;
    else delete path.dataset.tooltip;
  });
  source.appendChild(path);
  if (lineNumber !== null) {
    const line = document.createElement('span');
    line.textContent = t('publish_preflight.line', { line: lineNumber });
    source.appendChild(line);
  }
  row.appendChild(source);

  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'moss-link--subtle moss-publish-preflight-open';
  button.dataset.action = 'open-at-line';
  button.textContent = lineNumber === null ? t('publish_preflight.open') : t('publish_preflight.open_at_line', { line: lineNumber });
  button.addEventListener('click', open);
  row.appendChild(button);
  return row;
}

export async function refreshAndOpenPublishPreflight(
  store: PublishPreflightStore<PublishPreflightProjection>,
  folder: string,
  onOpenAtLine: (request: PublishPreflightOpenRequest) => void,
): Promise<boolean> {
  return openPublishPreflightIfBroken(await store.refresh(folder), onOpenAtLine);
}

/**
 * Present a completed broken projection.
 * The event payload is deliberately complete even though the editor currently
 * only opens the file; its exact selection/revision behavior lands next.
 */
export function openPublishPreflightIfBroken(
  projection: PublishPreflightProjection | null,
  onOpenAtLine: (request: PublishPreflightOpenRequest) => void,
): boolean {
  if (!projection?.missing_references.length && !projection?.drafts_linked?.length) return false;
  new PublishPreflightModal({
    projection,
    onOpenAtLine,
  }).open();
  return true;
}

/** The host of the site's address, or `''` when it is unknown or unparsable. */
export function hostOf(siteUrl: string | null | undefined): string {
  if (!siteUrl) return '';
  try {
    return new URL(siteUrl.includes('://') ? siteUrl : `https://${siteUrl}`).host;
  } catch {
    return '';
  }
}

/** In the order shown: pages in a form's inbox are public until a publish
 *  takes them down, opened addresses become public, lost pages go offline. */
const REMOVAL_SECTIONS = ['inbox', 'opened', 'lost'] as const;
type RemovalSection = typeof REMOVAL_SECTIONS[number];

/** Which section a removal goes in, and its row's words (an opened row's
 *  title already says them). No default: a new cause fails typecheck here
 *  until it has both. */
function described(cause: PendingRemoval['cause']): { section: RemovalSection; text: string | null } {
  switch (cause.kind) {
    case 'in_inbox': return { section: 'inbox', text: cause.source };
    case 'opened': return { section: 'opened', text: null };
    case 'moved': return { section: 'lost', text: t('removed_addresses.cause_moved', { to: cause.to }) };
    case 'still_in_folder': return { section: 'lost', text: t('removed_addresses.cause_in_folder') };
    case 'generated': return { section: 'lost', text: t('removed_addresses.cause_generated') };
  }
}

function sectionWords(section: RemovalSection, count: number): { title: string; body?: string; rowsLabel: string } {
  const one = count === 1;
  switch (section) {
    case 'inbox': return {
      title: t(one ? 'removed_addresses.inbox_title_one' : 'removed_addresses.inbox_title_many', { count }),
      body: t(one ? 'removed_addresses.inbox_body_one' : 'removed_addresses.inbox_body_many'),
      rowsLabel: t('removed_addresses.inbox_rows_aria'),
    };
    case 'opened': return {
      title: t(one ? 'removed_addresses.opened_title_one' : 'removed_addresses.opened_title_many', { count }),
      body: t(one ? 'removed_addresses.opened_body_one' : 'removed_addresses.opened_body_many'),
      rowsLabel: t('removed_addresses.opened_rows_aria'),
    };
    case 'lost': return {
      title: t(one ? 'removed_addresses.title_one' : 'removed_addresses.title_many', { count }),
      rowsLabel: t('removed_addresses.rows_aria'),
    };
  }
}

export interface RemovedAddressModalOptions {
  /** The engine's answer, as `get_pending_removals` returned it. */
  pending: PendingRemovals;
  /** The site's host (`www.example.com`), or `''` to print bare addresses. */
  host: string;
  /** Write one proposed redirect and answer with what is still pending once
   *  it has built, or `null` when it could not be written. */
  onRedirect: (from: string, to: string) => Promise<PendingRemovals | null>;
  /** Redirects left nothing pending: the modal has closed, so carry on with
   *  the publish that opened it. */
  onCleared: () => void;
  /** Record the acceptance of exactly these shown rows; `true` closes the
   *  modal and continues the publish. */
  onAccept: (paths: string[]) => Promise<boolean>;
}

export class RemovedAddressModal extends PreflightReportModal {
  private accepting = false;
  /** Output paths still pending, after any redirect written here. */
  private stillPending: Set<string>;

  constructor(private readonly options: RemovedAddressModalOptions) {
    super();
    this.stillPending = new Set(options.pending.removals.map((r) => r.path));
  }

  /** Escape and a backdrop click are Cancel, except while the acceptance is
   *  being recorded: closing then would still let the publish fire. */
  protected dismissable(): boolean {
    return !this.accepting;
  }

  protected report(): PreflightReport {
    const { pending: { removals, redirects }, host } = this.options;
    const cancel = this.button('moss-btn moss-btn-secondary', 'cancel', t('removed_addresses.cancel'), () => this.close());
    const accept = this.button('moss-btn moss-btn-primary', 'publish-anyway', '', () => {
      this.accepting = true;
      accept.disabled = cancel.disabled = true;
      // Only rows still pending are accepted: a redirected address is kept, not lost.
      void this.options.onAccept(pending().map((r) => r.path)).then((accepted) => {
        this.accepting = false;
        // A failed record leaves the modal up for another try, rather than
        // publishing something the engine will still refuse.
        if (accepted) this.close();
        else accept.disabled = cancel.disabled = false;
      });
    });
    const pending = () => removals.filter((r) => this.stillPending.has(r.path));
    // The sections with pages still pending, ordered as in `moss publish`'s
    // refusal, each counting only its own: the header at first draw and after
    // every redirect.
    const live = () => REMOVAL_SECTIONS.flatMap((section) => {
      const count = pending().filter((r) => described(r.cause).section === section).length;
      return count ? [{ section, ...sectionWords(section, count) }] : [];
    });
    // The inbox title and body already say what publishing does, so nothing is done "anyway".
    const relabel = (): void => {
      accept.textContent = t(live().every((s) => s.section === 'inbox') ? 'toolbar.publish' : 'removed_addresses.publish_anyway');
    };
    relabel();
    const answered = (fresh: PendingRemovals): void => {
      this.stillPending = new Set(fresh.removals.map((r) => r.path));
      const [top, ...below] = live();
      if (top) this.retitle(top.title, top.body);
      relabel();
      // A section with no pending pages, or now named by the title, loses its heading.
      for (const [section, heading] of headings) {
        const words = below.find((s) => s.section === section);
        heading.hidden = !words;
        if (words) heading.textContent = words.title;
      }
      // Two redirects in flight may both answer empty; only the first continues.
      if (fresh.removals.length || !this.isOpen()) return;
      this.close();
      this.options.onCleared();
    };

    const keptBy = new Map(redirects.flatMap((r) => r.paths.map((path) => [path, r] as const)));
    const drawn = new Set<ProposedRedirect>();
    const rows: Record<RemovalSection, HTMLLIElement[]> = { inbox: [], opened: [], lost: [] };
    for (const removal of removals) {
      const { section, text } = described(removal.cause);
      const redirect = keptBy.get(removal.path);
      if (!redirect) rows[section].push(this.row(`${host}${removal.address}`, text).row);
      else if (!drawn.has(redirect)) {
        drawn.add(redirect);
        rows[section].push(this.redirectRow(redirect, host, answered));
      }
    }
    const sections = live();
    const [first, ...rest] = sections;
    const headings = new Map(rest.map((s) => [s.section, this.heading(s.title)] as const));
    return {
      title: first.title,
      body: first.body,
      rowsLabel: sections.map((s) => s.rowsLabel).join(' · '),
      rows: sections.flatMap(({ section }) => [...(headings.has(section) ? [headings.get(section)!] : []), ...rows[section]]),
      actions: [cancel, accept],
    };
  }

  /** A moved page, or a folder of them, with the redirect that keeps it. */
  private redirectRow(redirect: ProposedRedirect, host: string, answered: (fresh: PendingRemovals) => void): HTMLLIElement {
    const count = redirect.paths.length;
    const { row, cause } = this.row(
      `${host}${redirect.from}`,
      count > 1
        ? t('removed_addresses.cause_folder_moved', { count, to: redirect.to })
        : t('removed_addresses.cause_moved', { to: redirect.to }),
    );
    const button = this.button('moss-link--subtle moss-publish-preflight-open', 'redirect', t('removed_addresses.redirect'), () => {
      void this.answer(row, [button], button, () => this.options.onRedirect(redirect.from, redirect.to), (fresh) => {
        answered(fresh);
        if (redirect.paths.some((path) => this.stillPending.has(path))) return false;
        if (cause) cause.textContent = t('removed_addresses.redirects_to', { to: redirect.to });
        button.remove();
        return true;
      });
    });
    row.appendChild(button);
    return row;
  }

  /** A row and its cause line, which a redirect rewrites in place. */
  private row(reference: string, causeText: string | null): { row: HTMLLIElement; cause: HTMLSpanElement | null } {
    const row = document.createElement('li');
    row.className = 'moss-publish-preflight-row';

    const code = document.createElement('code');
    code.className = 'moss-publish-preflight-reference';
    code.textContent = reference;
    row.appendChild(code);
    if (causeText === null) return { row, cause: null };

    const cause = document.createElement('div');
    cause.className = 'moss-publish-preflight-source';
    const text = document.createElement('span');
    text.className = 'moss-publish-preflight-cause';
    text.textContent = causeText;
    cause.appendChild(text);
    row.appendChild(cause);
    return { row, cause: text };
  }
}

export interface UnlinkedFoldersModalOptions {
  folders: UnlinkedFolder[];
  /** Write one folder's answer on its home page; resolves to the folders still
   *  unanswered once it has built, or `null` when it could not be written. */
  onAnswer: (home: string, links: boolean) => Promise<UnlinkedFolder[] | null>;
  /** Go on with this publish: every folder has answered, or the author chose to
   *  publish as it is. */
  onPublish: () => void;
}

/** Folders ordered by hand whose pages don't link to the previous and next
 *  page. It never holds a publish: an unanswered folder goes out as it is. */
export class UnlinkedFoldersModal extends PreflightReportModal {
  constructor(private readonly options: UnlinkedFoldersModalOptions) {
    super();
  }

  protected report(): PreflightReport {
    return {
      title: this.heads(this.options.folders),
      rowsLabel: t('unlinked_folders.rows_aria'),
      rows: this.options.folders.map((folder) => this.folderRow(folder)),
      actions: [
        this.button('moss-btn moss-btn-secondary', 'cancel', t('removed_addresses.cancel'), () => this.close()),
        this.button('moss-btn moss-btn-primary', 'publish', t('toolbar.publish'), () => this.publish()),
      ],
    };
  }

  private heads(folders: UnlinkedFolder[]): string {
    return folders.length === 1
      ? t('unlinked_folders.title_one', { folder: folders[0].folder })
      : t('unlinked_folders.title_many', { count: folders.length });
  }

  private publish(): void {
    this.close();
    this.options.onPublish();
  }

  private folderRow({ folder, home, step_in }: UnlinkedFolder): HTMLLIElement {
    const row = document.createElement('li');
    row.className = 'moss-publish-preflight-row';
    const name = document.createElement('span');
    name.className = 'moss-publish-preflight-reference';
    name.textContent = folder;
    const note = document.createElement('div');
    note.className = 'moss-publish-preflight-source moss-publish-preflight-cause';
    note.textContent = step_in === null ? '' : t('unlinked_folders.step_in', { folder: step_in });
    row.append(name, note);

    const answers = document.createElement('div');
    answers.className = 'moss-publish-preflight-answers';
    const choice = (action: string, label: string, links: boolean, done: string) =>
      this.button('moss-link--subtle moss-publish-preflight-open', action, label, (pressed) => {
        void this.answer(row, buttons, pressed, () => this.options.onAnswer(home, links), (left) => {
          if (left.some((f) => f.home === home)) return false;
          // Publish or Cancel may have been pressed while the answer was built.
          if (!this.isOpen()) return true;
          if (left.length) {
            this.retitle(this.heads(left));
            note.textContent = done;
            answers.remove();
            this.initialFocus()?.focus();
          } else this.publish();
          return true;
        });
      });
    const buttons = [
      choice('show-links', t('unlinked_folders.show_links'), true, t('unlinked_folders.links_shown')),
      choice('no-links', t('unlinked_folders.no_links'), false, t('unlinked_folders.no_links')),
    ];
    answers.append(...buttons);
    row.append(answers);
    return row;
  }
}

function whoCanOpen({ page, state }: MembersFile): string {
  const on = page ?? '';
  switch (state.is) {
    case 'open_kind': return page === null ? t('members_files.open') : t('members_files.open_on', { page });
    case 'open_used_by': return state.by === page
      ? t('members_files.open_part', { page })
      : t('members_files.open_used_by', { page: on, by: state.by });
    case 'left_out': return t('members_files.left_out', { page: on, by: state.by });
    case 'closed': return t('members_files.closed', { page: on });
  }
}

/** The files of members pages whose readers the author may not expect. It
 *  never holds a publish: it says who can open each before it goes out. */
export class MembersFilesModal extends PreflightReportModal {
  constructor(private readonly options: { files: MembersFile[]; onPublish: () => void }) {
    super();
  }

  protected report(): PreflightReport {
    return {
      title: t('members_files.title'),
      rowsLabel: t('members_files.title'),
      rows: this.options.files.map((file) => {
        const row = document.createElement('li');
        row.className = 'moss-publish-preflight-row';
        const name = document.createElement('span');
        name.className = 'moss-publish-preflight-reference';
        name.textContent = file.file;
        const note = document.createElement('div');
        note.className = 'moss-publish-preflight-source moss-publish-preflight-cause';
        note.textContent = whoCanOpen(file);
        row.append(name, note);
        return row;
      }),
      actions: [
        this.button('moss-btn moss-btn-secondary', 'cancel', t('removed_addresses.cancel'), () => this.close()),
        this.button('moss-btn moss-btn-primary', 'publish', t('toolbar.publish'), () => {
          this.close();
          this.options.onPublish();
        }),
      ],
    };
  }
}
