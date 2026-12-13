import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { FormResponse, FormSummary, ListedForm } from '../../../platform/forms';

const { emailListForms, emailFormResponses, emailRetryDelivery, downloadCsv } = vi.hoisted(() => ({
  emailListForms: vi.fn(),
  emailFormResponses: vi.fn(),
  emailRetryDelivery: vi.fn(),
  downloadCsv: vi.fn(),
}));
vi.mock('../../../platform/forms', async (original) => ({
  ...(await original<typeof import('../../../platform/forms')>()),
  formsCommands: { listForms: emailListForms, formResponses: emailFormResponses, retryDelivery: emailRetryDelivery },
}));
vi.mock('../../../shared/csv', () => ({ downloadCsv }));
vi.mock('@symbiosis-lab/moss-ui/ui/context/event-bus', () => ({
  eventBus: { emit: vi.fn() },
  Events: { OPEN_SETTINGS_MODAL: 'settings:open' },
}));
// Keys stand in for words, with their parameters, so a test can tell "Export all 3" from "Export these 1".
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/index', () => ({
  t: (k: string, p?: Record<string, unknown>) => (p ? `${k}${JSON.stringify(p)}` : k),
  formatDate: (d: Date) => d.toISOString(),
}));
vi.mock('@symbiosis-lab/moss-ui/ui/components/tooltip', () => ({ initTooltips: vi.fn() }));

import { FormsSection, questionColumns, responseRows, stampWithZone } from '../forms';

const QUESTIONS = [{ name: 'your_name' }, { name: 'email' }, { name: 'favorite_plants' }];
const ZH: ListedForm = {
  kind: 'subscribe', scope: '', pages: ['/%E8%A8%82%E9%96%B1/'], responses: 3, notSent: 1, questions: QUESTIONS,
  sentTo: { provider: 'sendgrid', list: '11111111-1111-4111-8111-111111111111' },
};
const CONTACT: ListedForm = { kind: 'subscribe', scope: 'en', pages: ['/en/contact/'], responses: 1, notSent: 0, questions: QUESTIONS.slice(0, 2), sentTo: null };

const response = (id: string, at: number, delivery: FormResponse['delivery'], answers: FormResponse['answers'], extra: Partial<FormResponse> = {}): FormResponse =>
  ({ id, at, page: '/訂閱/', answers, questions: null, delivery, revision: delivery === 'failed' ? Number(id.slice(1)) : null, subscriber: null, ...extra });

const ZH_RESPONSES = [
  response('r3', 1_763_800_000, 'failed', { your_name: ['Lin'], email: ['lin@example.com'], favorite_plants: ['Facebook', '其他：苔蘚'] }),
  response('r2', 1_763_700_000, 'sent', { your_name: ['Wu'], email: ['wu@example.com'], favorite_plants: [] }),
  response('r1', 1_763_600_000, 'sent', { your_name: ['Old'], email: ['old@example.com'], city: ['Taipei'] },
    { questions: [{ name: 'your_name' }, { name: 'city' }] }),
];

const ok = <T>(data: T) => ({ status: 'ok' as const, data });
const flush = () => new Promise((r) => setTimeout(r, 0));

async function mountSection(forms = [ZH, CONTACT]) {
  emailListForms.mockResolvedValue(ok(forms));
  emailFormResponses.mockImplementation(async (_p: string, f: ListedForm) => ok(f.kind === 'subscribe' && f.scope === '' ? ZH_RESPONSES : []));
  const onAttention = vi.fn();
  const section = new FormsSection({ projectPath: '/site', openPage: vi.fn(), editPage: vi.fn(), onAttention });
  const el = document.createElement('div');
  document.body.appendChild(el);
  await section.mount(el);
  return { section, el, onAttention };
}

async function openZh(el: HTMLElement) {
  el.querySelector<HTMLElement>('[data-form="subscribe:"]')!.click();
  await flush();
}

beforeEach(() => {
  vi.clearAllMocks();
  document.body.innerHTML = '';
});

describe('the export', () => {
  it('has a column per question in form order, then a question only an older response answered', () => {
    expect(questionColumns(ZH, ZH_RESPONSES).map((q) => q.name)).toEqual(['your_name', 'email', 'favorite_plants', 'city']);
  });

  it('writes an unanswered question as an empty cell and a multiselect one pick per line', () => {
    const [header, r3, r2, r1] = responseRows(ZH, ZH_RESPONSES);
    expect(header).toEqual(['forms.col_received', 'forms.col_page', 'Your name', 'Email', 'Favorite plants', 'City', 'forms.seg_delivery']);
    expect(r3.slice(2)).toEqual(['Lin', 'lin@example.com', 'Facebook\n其他：苔蘚', '', 'forms.delivery_failed']);
    expect(r2[4]).toBe('');
    expect(r1.slice(2, 6)).toEqual(['Old', 'old@example.com', '', 'Taipei']);
  });

  it('puts an Other box right after its question, headed with both, wherever the form listed it', () => {
    const form: FormSummary = { ...CONTACT, questions: [{ name: 'heard_other', label: 'Where else', other_of: 'heard' }, { name: 'your_name' }, { name: 'heard' }] };
    const [header, row] = responseRows(form, [response('r9', 1_763_800_000, null, { your_name: ['Lin'], heard: ['A friend', 'Other'], heard_other: ['A podcast'] })]);
    expect(header.slice(2)).toEqual(['Your name', 'Heard', 'Heard — Where else']);
    expect(row.slice(2)).toEqual(['Lin', 'A friend\nOther', 'A podcast']);
  });

  it('has no delivery column for a form that sends its answers nowhere', () => {
    expect(responseRows(CONTACT, [])[0]).toEqual(['forms.col_received', 'forms.col_page', 'Your name', 'Email']);
  });

  it('stamps the received time with its zone', () => {
    expect(stampWithZone(1_763_800_000, 480)).toBe('2025-11-22 16:26 +08:00');
    expect(stampWithZone(1_763_800_000, -300)).toBe('2025-11-22 03:26 -05:00');
  });
});

describe('FormsSection', () => {
  it('lists each form with its responses and lights the rail dot when one was not sent', async () => {
    const { el, onAttention } = await mountSection();
    const rows = el.querySelectorAll('tbody tr');
    expect(rows).toHaveLength(2);
    expect(rows[0].textContent).toContain('訂閱');
    expect(rows[0].textContent).toContain('forms.not_sent{"count":1}');
    expect(rows[0].querySelector('td:nth-child(4)')?.textContent).toMatch(/^SendGrid/);
    expect(onAttention).toHaveBeenLastCalledWith(true);
  });

  it('exports what the filter shows, and its button says so', async () => {
    const { el } = await mountSection();
    await openZh(el);
    const exportButton = () => el.querySelector<HTMLButtonElement>('[data-action="export"]')!;
    expect(exportButton().textContent).toBe('forms.export_all{"count":3}');

    const filter = el.querySelector<HTMLSelectElement>('[data-action="filter"]')!;
    filter.value = 'failed';
    filter.dispatchEvent(new Event('change', { bubbles: true }));
    expect(exportButton().textContent).toBe('forms.export_these{"count":1}');

    exportButton().click();
    const [, rows] = downloadCsv.mock.calls[0];
    expect(rows).toHaveLength(2);
    expect(rows[1][2]).toBe('Lin');
  });

  it('retries every failed delivery, once a revision', async () => {
    emailRetryDelivery.mockResolvedValue(ok('queued'));
    const { el } = await mountSection();
    await openZh(el);
    el.querySelector<HTMLElement>('.moss-forms__alert [data-action="retry"]')!.click();
    await flush();
    expect(emailRetryDelivery.mock.calls).toEqual([['/site', 3]]);
  });

  it('keeps the not-sent alert and its Retry under the "Not sent" filter', async () => {
    const { el } = await mountSection();
    await openZh(el);
    const filter = el.querySelector<HTMLSelectElement>('[data-action="filter"]')!;
    filter.value = 'failed';
    filter.dispatchEvent(new Event('change', { bubbles: true }));
    expect(el.querySelector('.moss-forms__alert [data-action="retry"]')).not.toBeNull();
    const again = el.querySelector<HTMLSelectElement>('[data-action="filter"]')!;
    again.value = 'sent';
    again.dispatchEvent(new Event('change', { bubbles: true }));
    expect(el.querySelector('.moss-forms__alert')).toBeNull();
  });

  it('a retry a newer answer made unneeded is no error', async () => {
    emailRetryDelivery.mockResolvedValue(ok('replaced'));
    const { el } = await mountSection();
    await openZh(el);
    el.querySelector<HTMLElement>('.moss-forms__alert [data-action="retry"]')!.click();
    await flush();
    await flush();
    expect(el.textContent).not.toContain('forms.retry_failed');
  });

  it('gives each question column head its whole question on hover', async () => {
    const { el } = await mountSection();
    await openZh(el);
    const heads = [...el.querySelectorAll('thead .moss-forms__clamp')].map((h) => h.getAttribute('data-tooltip'));
    expect(heads).toEqual(['Your name', 'Email']);
  });

  it('shows an Other box\'s words under its question, not as a question of its own', async () => {
    const questions = [{ name: 'heard' }, { name: 'heard_other', label: 'Where else', other_of: 'heard' }];
    const r = response('r8', 1_763_900_000, 'sent', { your_name: ['Ko'], heard: ['Other'], heard_other: ['A podcast'] }, { questions });
    emailListForms.mockResolvedValue(ok([ZH]));
    emailFormResponses.mockResolvedValue(ok([r]));
    const section = new FormsSection({ projectPath: '/site', openPage: vi.fn(), editPage: vi.fn(), onAttention: vi.fn() });
    const el = document.createElement('div');
    document.body.appendChild(el);
    await section.mount(el);
    await openZh(el);
    el.querySelector<HTMLElement>('[data-response="r8"]')!.click();
    const qa = [...el.querySelectorAll('.moss-forms__qa')].map((d) => [d.querySelector('dt')!.textContent, d.querySelector('dd')!.textContent]);
    expect(qa).toEqual([['Heard', 'OtherWhere else — A podcast']]);
  });

  it('opens one response with every question, saying so when one was not answered', async () => {
    const { el } = await mountSection();
    await openZh(el);
    el.querySelector<HTMLElement>('[data-response="r2"]')!.click();
    const answers = [...el.querySelectorAll('.moss-forms__qa dd')].map((dd) => dd.textContent);
    expect(answers).toEqual(['Wu', 'wu@example.com', 'forms.no_answer']);
  });

  it('turns to Delivery and back, the part in view marked and focused', async () => {
    const { el } = await mountSection();
    await openZh(el);
    const part = (value: string) => el.querySelector<HTMLElement>(`.moss-forms__segs [data-value="${value}"]`)!;
    document.body.appendChild(el);
    part('delivery').click();
    expect(part('delivery').getAttribute('aria-checked')).toBe('true');
    expect(document.activeElement).toBe(part('delivery'));
    expect(el.querySelector('[data-action="export"]')).toBeNull();

    part('responses').click();
    expect(el.querySelector('[data-action="export"]')).not.toBeNull();
    el.remove();
  });

  it('shows no delivery for a form that sends nowhere', async () => {
    const { el } = await mountSection();
    el.querySelector<HTMLElement>('[data-form="subscribe:en"]')!.click();
    await flush();
    expect(el.querySelector('.moss-forms__segs')).toBeNull();
    expect(el.querySelector('thead')!.textContent).not.toContain('forms.seg_delivery');
  });

  // The owner's case: a site whose request form collected answers, and Settings › Forms showed nothing.
  const REPORT: ListedForm = { kind: 'request', scope: 'report', pages: ['/add/'], responses: 1, notSent: 0, questions: [{ name: 'program' }, { name: 'topics' }], sentTo: null };
  const REPORT_ANSWERS = [response('7', 1_700_000_000, null, { program: ['Kulturfonds'], topics: ['Culture', 'Youth'] }, { page: '/add/' })];

  it('lists a request form and opens it to its answers, with no delivery', async () => {
    const { el } = await mountSection([REPORT]);
    emailFormResponses.mockResolvedValue(ok(REPORT_ANSWERS));
    el.querySelector<HTMLElement>('[data-form="request:report"]')!.click();
    await flush();
    expect(emailFormResponses).toHaveBeenCalledWith('/site', REPORT);
    expect(el.querySelector('[data-response="7"]')!.textContent).toContain('Kulturfonds');
    expect(el.querySelector('.moss-forms__segs')).toBeNull();
    expect(el.querySelector('thead')!.textContent).not.toContain('forms.seg_delivery');
  });

  it('keeps a subscribe form and a request form of one name apart', async () => {
    const { el } = await mountSection([{ ...CONTACT, scope: 'report' }, REPORT]);
    expect(el.querySelectorAll('[data-form]')).toHaveLength(2);
    emailFormResponses.mockImplementation(async (_p: string, f: ListedForm) => ok(f.kind === 'request' ? REPORT_ANSWERS : []));
    el.querySelector<HTMLElement>('[data-form="request:report"]')!.click();
    await flush();
    expect(el.querySelector('[data-response="7"]')).not.toBeNull();
    el.querySelector<HTMLElement>('[data-action="back-list"]')!.click();
    el.querySelector<HTMLElement>('[data-form="subscribe:report"]')!.click();
    await flush();
    expect(el.querySelector('[data-response="7"]')).toBeNull();
  });

  it('names a request form by its entry name, so two forms on one page differ', async () => {
    const { el } = await mountSection([REPORT, { ...REPORT, scope: 'feedback' }]);
    const names = [...el.querySelectorAll('[data-form] .moss-forms__strong')].map((n) => n.textContent);
    expect(names).toEqual(['report', 'feedback']);
  });

  it('says why when seta cannot list the forms', async () => {
    emailListForms.mockResolvedValue({ status: 'error', error: 'HTTP 404' });
    const section = new FormsSection({ projectPath: '/site', openPage: vi.fn(), editPage: vi.fn(), onAttention: vi.fn() });
    const el = document.createElement('div');
    await section.mount(el);
    expect(el.querySelector('[role="alert"]')!.textContent).toBe('forms.load_failed{"error":"HTTP 404"}');
  });
});
