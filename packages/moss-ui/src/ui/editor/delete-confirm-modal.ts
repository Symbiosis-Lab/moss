/**
 * DeleteConfirmModal — the one surface a delete goes through.
 *
 * It opens in the click's frame with the question ("Move X to Trash?") and
 * runs the project-wide reference scan BEHIND it; the scan resolves into the
 * modal rather than in front of it.
 *
 * Its state is the scan: null while it runs, then its hits and the pages it
 * could not read because they are still in the cloud. Everything on screen
 * derives from it:
 *
 *   null  → the question, a "checking" status line, Cancel / Move to Trash
 *   empty → the question, status "nothing else links here", same buttons
 *   else  → the question, then "Deleting this breaks N links", the capped list
 *           (breaks first, then the unread pages), Cancel / Trash anyway /
 *           Remove links and trash
 *
 * Without a scan it is the question alone; without `onTrash` it is a refusal,
 * with the reason in `detail` and OK as its only button.
 *
 * Pressing Move to Trash while the scan is still running is `runAction` over
 * the scan promise: the button paints busy in the click's frame, a second
 * press is refused by runAction's guard, and the success handler trashes only
 * when the scan it is handed is empty — a non-empty scan has become the
 * disclosure, and the handler does nothing.
 *
 * Renders with the shared `.moss-modal-title` / `.moss-modal-body` /
 * `.moss-modal-actions` classes inside a `.moss-stack`, styled by
 * `styles/shared/modal.css`, which both webviews import.
 */

import { OutcomeModal } from "../shared/ui/outcome-modal";
import type { ReferenceScan } from '@symbiosis-lab/moss-ui';
import { runAction } from "../shared/ui/run-action";
import { t } from "../i18n/index";

const MAX_LIST_ITEMS = 5;

let titleIdCounter = 0;

/** A scan with nothing to disclose. */
export function isEmptyScan(scan: ReferenceScan): boolean {
  return scan.hits.length === 0 && scan.in_cloud.length === 0;
}

/** The question the modal asks while the scan runs. */
export interface DeleteQuestion {
  /** "Move "X" to Trash?" / "Move N items to Trash?" */
  title: string;
  /** What the title leaves out: "It contains N items.", or why a delete is refused. */
  detail?: string | Node;
}

export interface DeleteConfirmOptions {
  question: DeleteQuestion;
  /**
   * The reference scan. MUST NOT reject: the caller owns the failure policy
   * (TreeOps.scanReferences resolves a failed scan to an empty one with a
   * warning), and a second catch here would duplicate it. A caller that
   * already holds the scan passes `Promise.resolve(scan)`; the continuation
   * then runs before the task ends, so the question is never painted. Absent
   * when no file can link to what is deleted.
   */
  scan?: Promise<ReferenceScan>;
  /**
   * Trash without touching other files. May reject or throw: `run()` then
   * rejects with it, so the caller's `runAction` reports the failure — the
   * modal has no reporting surface of its own and adds none. Absent when the
   * delete is refused.
   */
  onTrash?: () => Promise<void>;
  /** Remove every reference, then trash. Same failure contract. Comes with `scan`. */
  onCleanAndTrash?: () => Promise<void>;
}

export class DeleteConfirmModal extends OutcomeModal {
  private scan: ReferenceScan | null = null;
  private root!: HTMLElement;
  private statusText!: HTMLElement;
  /** The trash callback's promise once a trash button has been pressed. */
  private outcome: Promise<void> = Promise.resolve();
  private readonly decided: Promise<void>;
  private readonly titleId: string;

  constructor(private readonly opts: DeleteConfirmOptions) {
    let decide!: () => void;
    const decided = new Promise<void>(resolve => { decide = resolve; });
    // OutcomeModal's boolean is a loose fit for three exits, but the modal
    // carries the exits out itself, so `onDone` only has to mean "decided".
    super(() => decide());
    this.decided = decided;
    this.titleId = `moss-delete-confirm-title-${titleIdCounter++}`;
    this.container.classList.add('moss-modal--confirm', 'moss-modal--delete-confirm');
    this.container.setAttribute('aria-labelledby', this.titleId);
  }

  /**
   * Open, and resolve once the decision has been carried out or abandoned.
   * BaseModal refuses a second instance of the class silently (it focuses the
   * live one), so a still-closed modal after `open()` resolves at once.
   */
  run(): Promise<void> {
    this.open();
    if (!this.isOpen()) return Promise.resolve();
    void this.opts.scan?.then(scan => this.settleScan(scan));
    return this.decided.then(() => this.outcome);
  }

  renderContent(): HTMLElement {
    const root = document.createElement('div');
    root.className = 'moss-delete-confirm-modal moss-stack';
    this.renderQuestion(root);
    this.root = root;
    return root;
  }

  private settleScan(scan: ReferenceScan): void {
    if (!this.isOpen()) return;
    this.scan = scan;
    if (!isEmptyScan(scan)) {
      this.renderDisclosure(this.root, scan);
      // The morph replaced the focused button; keep focus inside the trap on
      // the safe default (Cancel is first).
      this.focusFirstElement();
      return;
    }
    this.statusText.parentElement!.classList.replace('is-running', 'is-succeeded');
    this.statusText.textContent = t('tree.delete_no_links');
  }

  /** Close, then carry the decision out; `run()` settles after the callback. */
  private act(cb: (() => Promise<void>) | undefined): void {
    if (cb) this.outcome = cb();
    this.finish(true);
  }

  private renderQuestion(root: HTMLElement): void {
    root.appendChild(this.title(this.opts.question.title));

    if (this.opts.question.detail) {
      const p = document.createElement('p');
      p.className = 'moss-modal-body';
      p.append(this.opts.question.detail);
      root.appendChild(p);
    }

    const { scan, onTrash } = this.opts;
    if (!onTrash) {
      const ok = this.button('ok', 'moss-btn-primary', t('dialog.ok'));
      ok.addEventListener('click', () => this.close());
      root.appendChild(this.actions(ok));
      return;
    }
    if (scan) root.appendChild(this.scanStatus());

    // Recoverable (OS Trash) and deliberately chosen — the destructive-red
    // rule (design-vocabulary.md "Modals", quoting HIG Alerts' Empty Trash
    // example) reserves red for a consequence the user did NOT choose; the
    // primary/default treatment is correct here.
    const trashBtn = this.button('trash', 'moss-btn-primary', t('tree.delete_trash'));
    trashBtn.addEventListener('click', () => {
      if (!scan || this.scan !== null) {
        this.act(onTrash);
        return;
      }
      void runAction({
        name: 'tree.delete-confirm',
        trigger: trashBtn,
        busyLabel: t('tree.delete_checking_links'),
        run: () => scan,
        // Closed (the container left the document) or morphed into the
        // disclosure (the question's DOM was replaced): either way the
        // button is gone, and so is anything to restore.
        stale: () => !trashBtn.isConnected,
        onOk: found => {
          if (isEmptyScan(found)) this.act(onTrash);
        },
      });
    });

    root.appendChild(this.actions(this.cancelButton(), trashBtn));
  }

  private scanStatus(): HTMLElement {
    // A fixed slot: the text changes when the scan lands, the geometry does not.
    const status = document.createElement('p');
    status.className = 'moss-inline-status is-running';
    status.setAttribute('aria-live', 'polite');
    const glyph = document.createElement('span');
    glyph.className = 'moss-inline-status__glyph';
    this.statusText = document.createElement('span');
    this.statusText.textContent = t('tree.delete_checking_links');
    status.append(glyph, this.statusText);
    return status;
  }

  private renderDisclosure(root: HTMLElement, scan: ReferenceScan): void {
    root.innerHTML = '';
    const n = scan.hits.length;
    root.appendChild(this.title(this.opts.question.title));

    const found = document.createElement('p');
    found.className = 'moss-modal-body';
    found.textContent = n === 0 ? t('tree.delete_unchecked_title') : n === 1 ? t('tree.delete_breaks_one') : t('tree.delete_breaks_n', { n });
    found.id = `${this.titleId}-found`;
    this.container.setAttribute('aria-describedby', found.id);
    root.appendChild(found);

    const p = document.createElement('p');
    p.className = 'moss-modal-body moss-text--muted';
    p.textContent = n === 0 ? t('tree.delete_unchecked_note') : t('tree.delete_ref_note');
    root.appendChild(p);

    // Capped index of the inbound links about to break, then the pages not
    // read. Each row is two lines: the referencing FILE (full path on the
    // portal tooltip, per the data-tooltip convention) over the link TEXT.
    const rows = [
      ...scan.hits.map(hit => ({ path: hit.referencing_file, ref: hit.ref_text })),
      ...scan.in_cloud.map(path => ({ path, ref: t('tree.delete_ref_in_cloud') })),
    ];
    const ul = document.createElement('ul');
    ul.className = 'moss-modal-ref-list';
    for (const { path, ref } of rows.slice(0, MAX_LIST_ITEMS)) {
      const li = document.createElement('li');
      li.className = 'moss-modal-ref-item';
      const file = document.createElement('span');
      file.className = 'moss-modal-ref-file';
      file.setAttribute('data-tooltip', path);
      file.textContent = path.split('/').pop() || path;
      const text = document.createElement('code');
      text.className = 'moss-modal-ref-text';
      text.textContent = ref;
      li.append(file, text);
      ul.appendChild(li);
    }
    if (rows.length > MAX_LIST_ITEMS) {
      const li = document.createElement('li');
      li.className = 'moss-modal-ref-item moss-modal-ref-more';
      li.textContent = t('tree.delete_ref_more', { n: rows.length - MAX_LIST_ITEMS });
      ul.appendChild(li);
    }
    root.appendChild(ul);

    // Exactly ONE emphasized (danger) action, the recommended one, last; the
    // quieter escape hatches are secondary. "Trash anyway" sits in the slot
    // "Move to Trash" occupied a moment ago, so a press that lands during the
    // morph does what the user meant.
    const trashAnyway = this.button('trash-anyway', 'moss-btn-secondary', t('tree.delete_trash_anyway'));
    trashAnyway.addEventListener('click', () => this.act(this.opts.onTrash));
    // Stays red: `clean_references_and_delete` (moss-build's command table) rewrites every
    // REFERENCING file's content in place before trashing the target, with
    // no OS Trash and no undo_id for that rewrite — unlike the trash-only
    // buttons above, this half of the action has no recovery path at all.
    const clean = this.button('clean-and-trash', 'moss-btn-danger', t('tree.delete_clean_and_trash'));
    clean.addEventListener('click', () => this.act(this.opts.onCleanAndTrash));
    root.appendChild(this.actions(this.cancelButton(), trashAnyway, clean));
  }

  private title(text: string): HTMLElement {
    const h = document.createElement('h2');
    h.className = 'moss-modal-title';
    h.id = this.titleId;
    h.textContent = text;
    return h;
  }

  /** `data-action` is the stable hook for tests, decoupled from the colour class. */
  private button(action: string, tone: string, label: string): HTMLButtonElement {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `moss-btn ${tone}`;
    btn.dataset.action = action;
    btn.textContent = label;
    return btn;
  }

  private cancelButton(): HTMLButtonElement {
    const btn = this.button('cancel', 'moss-btn-secondary', t('tree.delete_cancel'));
    btn.addEventListener('click', () => this.close());
    return btn;
  }

  private actions(...buttons: HTMLElement[]): HTMLElement {
    const row = document.createElement('div');
    row.className = 'moss-modal-actions';
    row.append(...buttons);
    return row;
  }
}
