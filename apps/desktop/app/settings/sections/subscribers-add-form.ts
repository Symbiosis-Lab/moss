/**
 * The Subscribers panel's inline +Add form — extracted from subscribers.ts
 * (which otherwise crossed the file's line-count ratchet) so the section
 * class stays focused on state/lifecycle and this stays focused on one
 * self-contained piece of DOM.
 *
 * A free function taking its dependencies by injection, not a class: the
 * form has no state of its own once closed, and the section already owns
 * everything it needs (project path, site langs, the open/pending flags a
 * background sync's deferred-repaint logic reads).
 *
 * Takes `submitImport` rather than importing `commands` itself: this file
 * is new code, and `interim-bindings-tauri-importers` (.dependency-cruiser.cjs)
 * only grandfathers bindings.ts imports already in its baseline — new files
 * go through the platform seam or, as here, take the call as an injected
 * dependency from a file (subscribers.ts) that's already on the allowlist.
 */

import { checkboxRow } from '@symbiosis-lab/moss-ui/ui/shared/ui/toggle';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
// Reused rather than re-declared (and rather than imported from
// subscribers.ts, which would close a cycle: that file is this one's
// caller). escapeAttr in subscribers.ts is just escapeHtml under another
// name — HTML-escaping is the same operation for both purposes there.
import { escapeHtml } from './deployment/caption';

/** Structurally matches bindings.ts's `ImportRow`, without importing it. */
interface ImportRowLike {
  email: string;
  scope: string;
}

export interface AddFormDeps {
  siteLangs: string[];
  isMultiLang: boolean;
  scopeLabel: (scope: string) => string;
  /** Set exactly once, true on open and false on close (submit or cancel) —
   *  the section's `shouldDeferRepaint()` reads it. */
  setOpen: (open: boolean) => void;
  /** Called on cancel, and whenever the textarea empties back out — the
   *  moments a repaint deferred while this form was busy becomes safe again. */
  applyPendingRepaintIfPossible: () => void;
  /** Called right before a successful submit's own refresh, so that refresh
   *  supersedes rather than doubles a deferred repaint. */
  clearPendingRepaint: () => void;
  clearSectionError: () => void;
  setSectionError: (msg: string) => void;
  refresh: () => Promise<void>;
  emitSubscribersChanged: () => void;
  /** `commands.emailImportSubscribers(this.projectPath, rows)` — injected so
   *  this file never imports bindings.ts directly. */
  statementAvailable: () => Promise<boolean>;
  submitImport: (rows: ImportRowLike[], stated: boolean) => Promise<{ status: 'ok' } | { status: 'error'; error: string }>;
}

/** Mount the form into `form` (the `.moss-subscribers__add-form` placeholder
 *  `render()` always emits, hidden). Idempotent per call — `showAddForm()`
 *  calls this once per open. */
export function mountAddForm(form: HTMLElement, deps: AddFormDeps): void {
  deps.setOpen(true);

  // Audience scope for the whole batch — picked FIRST (above the emails), so
  // it's clear every pasted address joins it. Pills for a glanceable few
  // languages; a boxed select once there are more than three.
  const initialScope = deps.siteLangs[0] ?? '';
  let selectedScope = initialScope;
  const usePills = deps.siteLangs.length <= 3;
  const emailsLabel = (s: string) =>
    deps.isMultiLang
      ? t('subscribers.emails_label_scoped', { lang: deps.scopeLabel(s) })
      : t('subscribers.emails_label');

  form.hidden = false;
  form.innerHTML = `
    ${deps.isMultiLang ? `
    <div class="moss-field">
      <label class="moss-label">${escapeHtml(t('subscribers.lang_label'))}</label>
      ${usePills ? `
      <div class="moss-subscribers__lang-pills" role="group" aria-label="${escapeHtml(t('subscribers.lang_label'))}">
        ${deps.siteLangs.map((l) => `<button type="button" class="moss-subscribers__lang-pill${l === initialScope ? ' is-active' : ''}" aria-pressed="${l === initialScope}" data-lang="${escapeHtml(l)}">${escapeHtml(deps.scopeLabel(l))}</button>`).join('')}
      </div>` : `
      <select class="moss-select moss-select--pill" data-field="scope">
        ${deps.siteLangs.map((l) => `<option value="${escapeHtml(l)}"${l === initialScope ? ' selected' : ''}>${escapeHtml(deps.scopeLabel(l))}</option>`).join('')}
      </select>`}
    </div>` : ''}
    <div class="moss-field">
      <label class="moss-label" data-slot="emails-label">${escapeHtml(emailsLabel(initialScope))}</label>
      <textarea class="moss-input" data-field="emails" rows="4" placeholder="${escapeHtml(t('subscribers.emails_placeholder'))}"></textarea>
    </div>
    <p class="moss-subscribers__add-note">${escapeHtml(t('subscribers.added_no_email'))}</p>
    <div class="moss-subscribers__add-actions">
      <button class="moss-btn moss-btn-secondary moss-btn--small" data-action="cancel">${escapeHtml(t('subscribers.cancel'))}</button>
      <button class="moss-btn moss-btn-primary moss-btn--small" data-action="submit">${escapeHtml(t('subscribers.add_btn'))}</button>
    </div>
  `;

  const actions = form.querySelector('.moss-subscribers__add-actions')!;
  let statement: HTMLInputElement | undefined;
  if (!deps.isMultiLang) {
    void deps.statementAvailable().then(available => {
      if (!available || !form.contains(actions)) return;
      const { row, input } = checkboxRow(t('subscribers.import_statement'));
      statement = input;
      actions.before(row);
    }).catch(() => { /* Without the optional statement the ordinary limits apply. */ });
  }

  const close = () => {
    form.hidden = true;
    form.innerHTML = '';
    deps.setOpen(false);
  };

  // Selecting a language updates the chosen scope + the emails label (no
  // re-render, so the textarea content is preserved).
  const labelEl = form.querySelector<HTMLElement>('[data-slot="emails-label"]');
  const selectScope = (next: string) => {
    selectedScope = next;
    if (labelEl) labelEl.textContent = emailsLabel(next);
  };
  form.querySelectorAll<HTMLButtonElement>('.moss-subscribers__lang-pill').forEach((pill) => {
    pill.addEventListener('click', () => {
      selectScope(pill.getAttribute('data-lang') ?? '');
      form.querySelectorAll('.moss-subscribers__lang-pill').forEach((p) => {
        const active = p === pill;
        p.classList.toggle('is-active', active);
        p.setAttribute('aria-pressed', String(active));
      });
    });
  });
  form.querySelector<HTMLSelectElement>('[data-field="scope"]')?.addEventListener('change', (e) => {
    selectScope((e.currentTarget as HTMLSelectElement).value);
  });

  form.querySelector('[data-action="cancel"]')?.addEventListener('click', () => {
    close();
    // Cancelling (unlike submitting) triggers no refresh of its own, so a
    // background sync that arrived while this form was open must apply now.
    deps.applyPendingRepaintIfPossible();
  });

  // A background sync that arrived while the form had content defers (see
  // the section's shouldDeferRepaint()); clearing the textarea back to empty
  // removes the reason to keep deferring, so apply it the moment that happens.
  const emailsField = form.querySelector<HTMLTextAreaElement>('[data-field="emails"]');
  emailsField?.addEventListener('input', () => {
    if (emailsField.value.trim().length === 0) deps.applyPendingRepaintIfPossible();
  });

  const submit = form.querySelector<HTMLButtonElement>('[data-action="submit"]')!;
  submit.addEventListener('click', async () => {
    if (submit.disabled) return;
    const emailsEl = form.querySelector<HTMLTextAreaElement>('[data-field="emails"]');
    if (!emailsEl) return;

    const scope = selectedScope;
    const emails = emailsEl.value
      .split('\n')
      .map((s) => s.trim())
      .filter(Boolean);
    if (emails.length === 0) return;

    // Clear any stale error from a PRIOR attempt now, before this op runs.
    // Anything shown afterward — a rejection/partial advisory raised via the
    // email_op_rejected / email_op_partial events during the sync, or a hard
    // error below — then reflects THIS submit.
    deps.clearSectionError();

    const rows: ImportRowLike[] = emails.map((email) => ({ email, scope }));
    submit.disabled = true;
    const result = await deps.submitImport(rows, statement?.checked === true)
      .finally(() => { submit.disabled = false; });
    if (!form.contains(actions)) return;
    if (result.status === 'error') {
      deps.setSectionError(t('subscribers.add_failed', { error: result.error }));
      return;
    }
    // Do NOT clear the error here: a rejection/partial advisory may have been
    // set by the sync events during the await above, and it must survive the
    // form close (it persists in the section's error slot across re-render).
    close();
    // The refresh() below repaints with current truth regardless, so any
    // background sync that was deferred while this form was open is moot —
    // clear it rather than doubling the repaint.
    deps.clearPendingRepaint();
    await deps.refresh();
    deps.emitSubscribersChanged();
  });

  // Focus the textarea so the user can paste immediately.
  form.querySelector<HTMLTextAreaElement>('[data-field="emails"]')?.focus();
}
