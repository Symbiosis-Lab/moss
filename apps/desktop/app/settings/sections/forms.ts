/**
 * The Forms tab: each form whose answers moss keeps, its responses newest
 * first, one response whole, and where its answers were sent on.
 */
import { formKey, formsCommands, type ListedForm, type FormQuestion, type FormResponse, type FormSummary, type ResponseDelivery } from '../../platform/forms';
import type { SettingsSection } from './base-section';
import { escapeHtml } from './deployment/caption';
import { downloadCsv } from '../../shared/csv';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { createSegmented } from '@symbiosis-lab/moss-ui/ui/shared/settings-controls/segmented';
import { formatDate, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { UiStringMap } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';

export interface FormsSectionOptions {
  projectPath: string;
  openPage: (urlPath: string) => void;
  editPage: (urlPath: string) => void;
  /** Lights the rail's attention dot when a response was not delivered. */
  onAttention: (notSent: boolean) => void;
}

type Filter = 'all' | ResponseDelivery;
type View =
  | { kind: 'list' }
  | { kind: 'form'; key: string; segment: 'responses' | 'delivery'; filter: Filter; shown: number; choosingPage: boolean }
  | { kind: 'response'; key: string; id: string };

const PAGE_SIZE = 50;
const DELIVERY_ORDER: ResponseDelivery[] = ['sent', 'sending', 'unconfirmed', 'failed', 'replaced'];
const LAMP_DOT: Record<ResponseDelivery, 'current' | 'pending' | 'attention' | 'none'> = {
  sent: 'current', sending: 'pending', unconfirmed: 'pending', failed: 'attention', replaced: 'none',
};

export const deliveryWords = (d: ResponseDelivery): string => t(`forms.delivery_${d}` as keyof UiStringMap);

/**
 * A request form is named by the entry name its author wrote (`{#report}`), so two forms on one page differ.
 * A subscribe form has no such name, so it is named after its page: `/訂閱/` reads 訂閱.
 */
export function formName(form: Pick<ListedForm, 'kind' | 'pages' | 'scope'>): string {
  if (form.kind === 'request' && form.scope) return form.scope;
  const segment = (form.pages[0] ?? '').split('/').filter(Boolean).pop()?.replace(/\.html$/, '');
  if (!segment) return form.scope || t('forms.title');
  try { return decodeURIComponent(segment); } catch { return segment; }
}

/** Questions in the form's current order, then those only older responses answered. */
export function questionColumns(form: FormSummary, responses: readonly FormResponse[]): FormQuestion[] {
  const out = new Map<string, FormQuestion>();
  for (const q of form.questions ?? []) out.set(q.name, q);
  for (const r of responses) {
    for (const q of r.questions ?? []) if (!out.has(q.name)) out.set(q.name, q);
    for (const name of Object.keys(r.answers)) if (!out.has(name)) out.set(name, { name });
  }
  return boxesAfterQuestions([...out.values()]);
}

/** An "Other" box goes right after the question it belongs to. */
function boxesAfterQuestions(questions: FormQuestion[]): FormQuestion[] {
  const names = new Set(questions.map((q) => q.name));
  const isBox = (q: FormQuestion) => !!q.other_of && names.has(q.other_of);
  return questions.filter((q) => !isBox(q)).flatMap((q) => [q, ...questions.filter((b) => isBox(b) && b.other_of === q.name)]);
}

/** moss derives a Latin question's name as its words joined by `_` (`your_name`); read it back as words. */
const label = (q: FormQuestion) => {
  if (q.label) return q.label;
  if (!/^[a-z0-9]+(_[a-z0-9]+)*$/i.test(q.name)) return q.name;
  const words = q.name.replace(/_/g, ' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
};

/** seta names a provider by its id; a SendGrid list is a bare id, so the provider's name is what a person recognises. */
const PROVIDER_NAMES: Record<string, string> = { sendgrid: 'SendGrid' };
const providerName = (provider: string) => PROVIDER_NAMES[provider] ?? provider;

/** A received time a spreadsheet sorts, with its zone (`YYYY-MM-DD HH:MM +08:00`). */
export function stampWithZone(unixSeconds: number, offsetMinutes = -new Date(unixSeconds * 1000).getTimezoneOffset()): string {
  const local = new Date(unixSeconds * 1000 + offsetMinutes * 60_000);
  const pad = (n: number) => String(n).padStart(2, '0');
  const sign = offsetMinutes < 0 ? '-' : '+';
  const abs = Math.abs(offsetMinutes);
  return `${local.toISOString().slice(0, 10)} ${local.toISOString().slice(11, 16)} ${sign}${pad(Math.floor(abs / 60))}:${pad(abs % 60)}`;
}

/** The export: received time, page, a column per question, and delivery when the form sends on. */
export function responseRows(form: FormSummary, responses: readonly FormResponse[]): string[][] {
  const questions = questionColumns(form, responses);
  const sends = form.sentTo !== null;
  const byName = new Map(questions.map((q) => [q.name, q]));
  const heading = (q: FormQuestion) => {
    const of = q.other_of ? byName.get(q.other_of) : undefined;
    return of ? `${label(of)} — ${label(q)}` : label(q);
  };
  const header = [t('forms.col_received'), t('forms.col_page'), ...questions.map(heading), ...(sends ? [t('forms.seg_delivery')] : [])];
  const body = responses.map((r) => [
    stampWithZone(r.at),
    r.page ?? '',
    // One pick per line: a choice is one line, so no pick can be misread as two.
    ...questions.map((q) => (r.answers[q.name] ?? []).join('\n')),
    ...(sends ? [r.delivery ? deliveryWords(r.delivery) : ''] : []),
  ]);
  return [header, ...body];
}

export class FormsSection implements SettingsSection {
  readonly id = 'forms';
  private container: HTMLElement | null = null;
  private forms: ListedForm[] | null = null;
  private responses = new Map<string, FormResponse[]>();
  private view: View = { kind: 'list' };
  private error: string | null = null;
  private busy = false;
  private epoch = 0;

  constructor(private readonly options: FormsSectionOptions) {}

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;
    this.view = { kind: 'list' };
    container.addEventListener('click', this.onClick);
    container.addEventListener('change', this.onChange);
    this.render();
    await this.loadForms();
  }

  unmount(): void {
    this.container?.removeEventListener('click', this.onClick);
    this.container?.removeEventListener('change', this.onChange);
    this.container?.replaceChildren();
    this.container = null;
    this.epoch++;
  }

  async refresh(): Promise<void> {
    this.responses.clear();
    await this.loadForms();
  }

  /** The rail dot, read before the tab is ever opened. */
  async checkAttention(): Promise<void> {
    try {
      const result = await formsCommands.listForms(this.options.projectPath);
      if (result.status === 'ok') this.options.onAttention(result.data.some((f) => f.notSent > 0));
    } catch {
      // Quiet: the tab says why when it is opened.
    }
  }

  private async loadForms(): Promise<void> {
    const epoch = ++this.epoch;
    const result = await formsCommands.listForms(this.options.projectPath)
      .catch((e: unknown) => ({ status: 'error' as const, error: String(e) }));
    if (epoch !== this.epoch) return;
    if (result.status === 'ok') {
      this.forms = result.data;
      this.error = null;
      this.options.onAttention(result.data.some((f) => f.notSent > 0));
    } else {
      this.error = t('forms.load_failed', { error: result.error });
    }
    this.render();
    if (this.view.kind !== 'list') await this.loadResponses(this.view.key);
  }

  private async loadResponses(key: string): Promise<void> {
    const epoch = this.epoch;
    const form = this.form(key);
    if (!form) return;
    const result = await formsCommands.formResponses(this.options.projectPath, form)
      .catch((e: unknown) => ({ status: 'error' as const, error: String(e) }));
    if (epoch !== this.epoch) return;
    if (result.status === 'ok') this.responses.set(key, result.data);
    else this.error = t('forms.load_failed', { error: result.error });
    this.render();
  }

  private form(key: string): ListedForm | undefined {
    return this.forms?.find((f) => formKey(f) === key);
  }

  private shownResponses(key: string, filter: Filter): FormResponse[] {
    const all = this.responses.get(key) ?? [];
    return filter === 'all' ? all : all.filter((r) => r.delivery === filter);
  }

  private readonly onClick = (e: Event): void => {
    const target = (e.target as HTMLElement).closest<HTMLElement>('[data-action], [data-form], [data-response]');
    if (!target) return;
    const v = this.view;
    const action = target.dataset.action;
    if (target.dataset.form !== undefined && !action) return this.openForm(target.dataset.form);
    if (target.dataset.response && v.kind === 'form' && !action) {
      this.view = { kind: 'response', key: v.key, id: target.dataset.response };
      return this.render();
    }
    switch (action) {
      case 'back-list': this.view = { kind: 'list' }; return this.render();
      case 'back-form': if (v.kind === 'response') this.openForm(v.key); return;
      case 'more': if (v.kind === 'form') { this.view = { ...v, shown: v.shown + PAGE_SIZE }; this.render(); } return;
      case 'open-page': return this.options.openPage(target.dataset.page ?? '');
      case 'edit': return this.edit(target.dataset.page);
      case 'export': return this.exportShown();
      case 'retry': void this.retry(target.dataset.revision ? [Number(target.dataset.revision)] : null); return;
      case 'step': return this.step(Number(target.dataset.step));
      case 'subscribers': eventBus.emit(Events.OPEN_SETTINGS_MODAL, { section: 'email' }); return;
    }
  };

  private readonly onChange = (e: Event): void => {
    const select = e.target as HTMLSelectElement;
    if (select.dataset.action !== 'filter' || this.view.kind !== 'form') return;
    this.view = { ...this.view, filter: select.value as Filter, shown: PAGE_SIZE };
    this.render();
  };

  private openForm(key: string): void {
    this.view = { kind: 'form', key, segment: 'responses', filter: 'all', shown: PAGE_SIZE, choosingPage: false };
    this.render();
    if (!this.responses.has(key)) void this.loadResponses(key);
  }

  private edit(page: string | undefined): void {
    const v = this.view;
    if (v.kind !== 'form') return;
    const pages = this.form(v.key)?.pages ?? [];
    if (page !== undefined || pages.length === 1) return this.options.editPage(page ?? pages[0]);
    this.view = { ...v, choosingPage: !v.choosingPage };
    this.render();
  }

  private step(delta: number): void {
    const v = this.view;
    if (v.kind !== 'response') return;
    const all = this.responses.get(v.key) ?? [];
    const next = all[all.findIndex((r) => r.id === v.id) + delta];
    if (next) { this.view = { ...v, id: next.id }; this.render(); }
  }

  private exportShown(): void {
    const v = this.view;
    const form = v.kind === 'form' ? this.form(v.key) : undefined;
    if (v.kind !== 'form' || !form) return;
    const date = new Date().toISOString().slice(0, 10);
    try {
      downloadCsv(t('forms.file_name', { form: formName(form), date }), responseRows(form, this.shownResponses(v.key, v.filter)));
    } catch (err) {
      this.error = t('subscribers.export_failed', { error: err instanceof Error ? err.message : String(err) });
      this.render();
    }
  }

  /** Retry the given deliveries, or every failed one of the open form. */
  private async retry(revisions: number[] | null): Promise<void> {
    const v = this.view;
    if (v.kind === 'list' || this.busy) return;
    const failed = (this.responses.get(v.key) ?? []).filter((r) => r.delivery === 'failed' && r.revision !== null);
    const targets = revisions ?? [...new Set(failed.map((r) => r.revision as number))];
    this.busy = true;
    this.render();
    for (const revision of targets) {
      const result = await formsCommands.retryDelivery(this.options.projectPath, revision)
        .catch((e: unknown) => ({ status: 'error' as const, error: String(e) }));
      if (result.status === 'error') this.error = t('forms.retry_failed', { error: result.error });
    }
    this.busy = false;
    this.responses.delete(v.key);
    await this.loadForms();
  }

  // --- Painting ------------------------------------------------------------

  private render(): void {
    if (!this.container) return;
    const v = this.view;
    const body = v.kind === 'list' ? this.renderList()
      : v.kind === 'form' ? this.renderForm(v)
      : this.renderResponse(v.key, v.id);
    const error = this.error ? `<p class="moss-forms__error" role="alert">${escapeHtml(this.error)}</p>` : '';
    this.container.innerHTML = `<div class="moss-section moss-forms">${error}${body}</div>`;
    const segments = this.container.querySelector('[data-slot="segments"]');
    if (segments && v.kind === 'form') segments.replaceWith(this.segments(v));
    initTooltips();
  }

  private renderList(): string {
    const head = `<div class="moss-section__header"><div class="moss-subscribers__titlebar">
      <h2 class="moss-section__title">${t('forms.title')}${this.forms ? ` <span class="moss-subscribers__count">${this.forms.length}</span>` : ''}</h2>
    </div></div>`;
    if (!this.forms) return head;
    if (this.forms.length === 0) return `${head}<p class="moss-forms__muted">${t('forms.empty')}</p>`;
    const rows = this.forms.map((f) => `
      <tr data-form="${escapeHtml(formKey(f))}" tabindex="0">
        <td class="moss-forms__strong">${escapeHtml(formName(f))}</td>
        <td class="moss-forms__muted">${f.pages.map((p) => escapeHtml(decodePath(p))).join(', ')}</td>
        <td class="moss-forms__num">${f.responses}</td>
        <td>${f.sentTo ? escapeHtml(providerName(f.sentTo.provider)) : ''}${f.notSent ? ` ${lamp('attention', t('forms.not_sent', { count: f.notSent }))}` : ''}</td>
      </tr>`).join('');
    return `${head}<table class="moss-subscribers__table moss-forms__rows">
      <thead><tr><th>${t('forms.col_form')}</th><th>${t('forms.col_page')}</th><th class="moss-forms__num">${t('forms.col_responses')}</th><th>${t('forms.col_sent_to')}</th></tr></thead>
      <tbody>${rows}</tbody></table>`;
  }

  private segments(v: Extract<View, { kind: 'form' }>): HTMLElement {
    const { el } = createSegmented({
      options: [{ value: 'responses', label: t('forms.seg_responses') }, { value: 'delivery', label: t('forms.seg_delivery') }],
      value: v.segment,
      ariaLabel: formName(this.form(v.key)!),
      onChange: (segment) => {
        this.view = { ...v, segment: segment as 'responses' | 'delivery' };
        this.render();
        this.container?.querySelector<HTMLElement>('.moss-forms__segs [aria-checked="true"]')?.focus();
      },
    });
    el.classList.add('moss-forms__segs');
    return el;
  }

  private renderFormHead(form: ListedForm, v: Extract<View, { kind: 'form' }>): string {
    const pages = form.pages.map(decodePath).join(', ');
    const sentTo = form.sentTo ? ` · ${escapeHtml(t('forms.sent_to_line', { provider: providerName(form.sentTo.provider) }))}` : '';
    const choose = v.choosingPage
      ? `<div class="moss-forms__choose"><span class="moss-forms__muted">${t('forms.edit_which')}</span>${form.pages.map((p) =>
        `<button class="moss-link" data-action="edit" data-page="${escapeHtml(p)}">${escapeHtml(decodePath(p))}</button>`).join('')}</div>`
      : '';
    return `
      <button class="moss-link--subtle moss-forms__back" data-action="back-list">‹ ${t('forms.title')}</button>
      <div class="moss-section__header">
        <div class="moss-subscribers__titlebar">
          <h2 class="moss-section__title">${escapeHtml(formName(form))}</h2>
          <span class="moss-forms__actions">
            ${form.pages[0] ? `<button class="moss-btn moss-btn-secondary moss-btn--small" data-action="open-page" data-page="${escapeHtml(form.pages[0])}">${t('forms.open_page')}</button>` : ''}
            ${form.pages.length ? `<button class="moss-btn moss-btn-secondary moss-btn--small" data-action="edit">${t('forms.edit_questions')}</button>` : ''}
          </span>
        </div>
        <div class="moss-forms__muted">${escapeHtml(pages)}${sentTo}</div>
        ${choose}
      </div>
      ${form.sentTo ? '<div data-slot="segments"></div>' : ''}`;
  }

  private renderForm(v: Extract<View, { kind: 'form' }>): string {
    const form = this.form(v.key);
    if (!form) return '';
    const head = this.renderFormHead(form, v);
    const all = this.responses.get(v.key);
    if (!all) return head;
    return head + (v.segment === 'delivery' && form.sentTo ? this.renderDelivery(form, all) : this.renderResponses(form, all, v));
  }

  private retryButton(count: number, revision?: number): string {
    const words = revision === undefined ? t('forms.retry_count', { count }) : t('forms.retry');
    return `<button class="moss-btn moss-btn-secondary moss-btn--small" data-action="retry"${revision === undefined ? '' : ` data-revision="${revision}"`}${this.busy ? ' aria-busy="true" disabled' : ''}>${words}</button>`;
  }

  private renderResponses(form: FormSummary, all: FormResponse[], v: Extract<View, { kind: 'form' }>): string {
    const sends = form.sentTo !== null;
    const shown = this.shownResponses(v.key, v.filter);
    const failed = all.filter((r) => r.delivery === 'failed').length;
    const [q1, q2] = questionColumns(form, all).filter((q) => !q.other_of);
    const present = DELIVERY_ORDER.filter((d) => all.some((r) => r.delivery === d));
    const filter = sends && present.length > 1 ? `<select class="moss-select moss-select--pill" data-action="filter" aria-label="${t('forms.seg_delivery')}">
        <option value="all"${v.filter === 'all' ? ' selected' : ''}>${t('forms.filter_all')}</option>
        ${present.map((d) => `<option value="${d}"${v.filter === d ? ' selected' : ''}>${deliveryWords(d)}</option>`).join('')}
      </select>` : '';
    const count = v.filter === 'all' ? t('forms.count', { count: all.length }) : t('forms.count_filtered', { shown: shown.length, count: all.length });
    const exportWords = v.filter === 'all' ? t('forms.export_all', { count: all.length }) : t('forms.export_these', { count: shown.length });
    const alert = failed && (v.filter === 'all' || v.filter === 'failed') && form.sentTo ? `
      <div class="moss-forms__alert" role="status">${dot('attention')}
        <span>${escapeHtml(t('forms.alert_not_sent', { count: failed, provider: providerName(form.sentTo.provider) }))}</span>${this.retryButton(failed)}
      </div>` : '';
    const cellFor = (r: FormResponse, q: FormQuestion | undefined) => (q ? answerHtml(r.answers[q.name]) : '');
    const rows = shown.slice(0, v.shown).map((r) => `
      <tr data-response="${escapeHtml(r.id)}" tabindex="0">
        <td class="moss-forms__muted moss-forms__nowrap">${escapeHtml(when(r.at))}</td>
        <td>${cellFor(r, q1)}</td><td>${cellFor(r, q2)}</td>
        ${sends ? `<td>${r.delivery ? lampFor(r.delivery) : ''}</td>` : ''}
      </tr>`).join('');
    const more = shown.length > v.shown
      ? `<div class="moss-subscribers__list-footer"><button class="moss-btn moss-btn-secondary moss-btn--small" data-action="more">${t('forms.show_more', { count: Math.min(PAGE_SIZE, shown.length - v.shown) })}</button></div>`
      : '';
    return `${alert}
      <div class="moss-forms__toolbar">
        <span class="moss-forms__muted">${count}</span>${filter}<span class="moss-forms__spacer"></span>
        <button class="moss-btn moss-btn-secondary moss-btn--small" data-action="export"${shown.length ? '' : ' disabled'}>${exportWords}</button>
      </div>
      <table class="moss-subscribers__table moss-forms__rows">
        <thead><tr><th>${t('forms.col_received')}</th><th>${headerCell(q1)}</th><th>${headerCell(q2)}</th>${sends ? `<th>${t('forms.seg_delivery')}</th>` : ''}</tr></thead>
        <tbody>${rows}</tbody>
      </table>${more}`;
  }

  private renderResponse(key: string, id: string): string {
    const form = this.form(key);
    const all = this.responses.get(key) ?? [];
    const index = all.findIndex((r) => r.id === id);
    const r = all[index];
    if (!form || !r) return '';
    const questions = r.questions ? boxesAfterQuestions(r.questions) : questionColumns(form, [r]);
    const title = questions.map((q) => r.answers[q.name]?.[0]).find(Boolean) ?? formName(form);
    const stepper = (delta: number, glyph: string, label: 'forms.previous' | 'forms.next') =>
      `<button class="moss-btn moss-btn-secondary moss-btn--small" data-action="step" data-step="${delta}" aria-label="${t(label)}" data-tooltip="${t(label)}"${all[index + delta] ? '' : ' disabled'}>${glyph}</button>`;
    // An Other box's text sits under its question's picks, not as a question of its own.
    const boxed = (q: FormQuestion) => {
      const box = questions.find((b) => b.other_of === q.name);
      const text = box ? r.answers[box.name]?.[0] : undefined;
      return text ? `<br><span class="moss-forms__muted">${escapeHtml(label(box!))} —</span> ${escapeHtml(text)}` : '';
    };
    const qa = questions.filter((q) => !q.other_of || !questions.some((p) => p.name === q.other_of))
      .map((q) => `<div class="moss-forms__qa"><dt>${escapeHtml(label(q))}</dt><dd>${answerHtml(r.answers[q.name])}${boxed(q)}</dd></div>`).join('');
    const delivery = form.sentTo && r.delivery ? `
      <div class="moss-forms__line"><span class="moss-forms__muted">${escapeHtml(providerName(form.sentTo.provider))}</span>${lampFor(r.delivery)}
        ${r.delivery === 'failed' && r.revision !== null ? `<span class="moss-forms__spacer"></span>${this.retryButton(1, r.revision)}` : ''}
      </div>` : '';
    const subscriber = r.subscriber ? `
      <div class="moss-forms__line"><span class="moss-forms__muted">${t('forms.subscriber')}</span><span>${escapeHtml(subscriberStatus(r.subscriber))}</span>
        <span class="moss-forms__spacer"></span><button class="moss-link--subtle" data-action="subscribers">${t('forms.view_subscriber')}</button>
      </div>` : '';
    return `
      <button class="moss-link--subtle moss-forms__back" data-action="back-form">‹ ${escapeHtml(formName(form))}</button>
      <div class="moss-section__header">
        <div class="moss-subscribers__titlebar">
          <h2 class="moss-section__title">${escapeHtml(title)}</h2>
          <span class="moss-forms__actions">${stepper(-1, '‹', 'forms.previous')}${stepper(1, '›', 'forms.next')}</span>
        </div>
        <div class="moss-forms__muted">${escapeHtml(when(r.at))}${r.page ? ` · ${escapeHtml(decodePath(r.page))}` : ''}</div>
      </div>
      <dl class="moss-forms__answers">${qa}</dl>${delivery}${subscriber}`;
  }

  private renderDelivery(form: FormSummary, all: FormResponse[]): string {
    const since = Date.now() / 1000 - 30 * 86_400;
    const recent = all.filter((r) => r.at >= since);
    const counts = DELIVERY_ORDER
      .map((d) => [d, recent.filter((r) => r.delivery === d).length] as const)
      .filter(([, n]) => n > 0)
      .map(([d, n]) => `${lampFor(d)}<span class="moss-forms__num">${n}</span>`).join('');
    const failed = all.filter((r) => r.delivery === 'failed').length;
    return `
      <div class="moss-forms__line">
        <span class="moss-forms__muted">${t('forms.answers_go_to')}</span>
        <span>${escapeHtml(`${providerName(form.sentTo!.provider)} · ${form.sentTo!.list}`)}</span>
        <span class="moss-forms__spacer"></span>
        <button class="moss-link" data-action="subscribers">${t('forms.change_in_subscribers')}</button>
      </div>
      <div class="moss-forms__line">
        <span class="moss-forms__muted">${t('forms.last_30_days')}</span>${counts}
        ${failed ? `<span class="moss-forms__spacer"></span>${this.retryButton(failed)}` : ''}
      </div>`;
  }
}

// --- Helpers ---------------------------------------------------------------

const dot = (state: 'current' | 'pending' | 'attention' | 'none') =>
  `<span class="moss-settings-tabs-dot moss-settings-tabs-dot--${state}" aria-hidden="true"></span>`;
const lamp = (state: 'current' | 'pending' | 'attention' | 'none', words: string) =>
  `<span class="moss-forms__lamp">${state === 'none' ? '' : dot(state)}${escapeHtml(words)}</span>`;
const lampFor = (d: ResponseDelivery) => lamp(LAMP_DOT[d], deliveryWords(d));

/** A question's column head: two lines at most, the whole question on hover. */
const headerCell = (q: FormQuestion | undefined) =>
  q ? `<span class="moss-forms__clamp" data-tooltip="${escapeHtml(label(q))}">${escapeHtml(label(q))}</span>` : '';

function answerHtml(answer: string[] | undefined): string {
  if (!answer || answer.length === 0) return `<span class="moss-forms__none">${t('forms.no_answer')}</span>`;
  return answer.map(escapeHtml).join('<br>');
}

function when(unixSeconds: number): string {
  return formatDate(new Date(unixSeconds * 1000), { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hour12: false });
}

function decodePath(path: string): string {
  try { return decodeURI(path); } catch { return path; }
}

function subscriberStatus(status: string): string {
  const key = `subscribers.status_${status}` as keyof UiStringMap;
  const words = t(key);
  return words === key ? status : words;
}
