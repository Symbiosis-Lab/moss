/**
 * Design prototype of the Forms tab.
 * Mounts the shipped SettingsTabs rail in the real settings modal box and paints
 * a Forms section from fixture data with the app's own classes. Nothing here is
 * product code: no IPC, no i18n keys, no section registration.
 * scripts/forms-tab-prototype.mjs drives it scene by scene for the pictures.
 */
import { SETTINGS_TABS, SettingsTabs } from '../../../../app/settings/settings-tabs';
import { FORMS, RESPONSES, csvFor, type Answer, type Delivery, type Response } from './forms-tab-fixture';

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));

const forms = { id: 'forms', hasDot: true, label: 'Forms' } as (typeof SETTINGS_TABS)[number];
SETTINGS_TABS.splice(SETTINGS_TABS.findIndex((t) => t.id === 'email') + 1, 0, forms);

const backdrop = document.createElement('div');
backdrop.className = 'moss-modal-backdrop visible';
document.body.appendChild(backdrop);
const modal = document.createElement('div');
modal.className = 'moss-modal moss-modal--settings visible';
document.body.appendChild(modal);
const tabs = new SettingsTabs((id) => tabs.setActiveItem(id), () => {});
tabs.render(modal);
for (const id of ['deployment', 'services', 'ai', 'analytics', 'email', 'forms', 'channels']) tabs.setAvailable(id, true);
tabs.updateDot('deployment', 'current');
tabs.updateDot('forms', 'attention');
tabs.setActiveItem('forms');
const content = document.createElement('div');
content.className = 'moss-settings-content';
content.setAttribute('role', 'tabpanel');
modal.appendChild(content);

const LAMP: Record<Delivery, { dot: string; words: string }> = {
  sent: { dot: 'current', words: 'Sent' },
  waiting: { dot: 'pending', words: 'Waiting for confirmation' },
  failed: { dot: 'attention', words: 'Not sent' },
};
const lamp = (d: Delivery) =>
  `<span class="proto-lamp"><span class="moss-settings-tabs-dot moss-settings-tabs-dot--${LAMP[d].dot}" aria-hidden="true"></span>${LAMP[d].words}</span>`;
const when = (iso: string) => {
  const d = new Date(iso);
  const mon = d.toLocaleString('en-GB', { month: 'short', timeZone: 'Asia/Taipei' });
  const day = d.toLocaleString('en-GB', { day: 'numeric', timeZone: 'Asia/Taipei' });
  const time = d.toLocaleString('en-GB', { hour: '2-digit', minute: '2-digit', hour12: false, timeZone: 'Asia/Taipei' });
  return `${day} ${mon}, ${time}`;
};
const answerText = (a: Answer) =>
  a.value.length === 0 ? '<span class="proto-none">No answer</span>'
    : a.value.map((v) => esc(v)).join('<br>');
const failedOf = (formId: string) => RESPONSES[formId].filter((r) => r.delivery === 'failed').length;

function back(label: string, to: string): string {
  return `<button class="moss-link--subtle proto-back" data-go="${to}">‹ ${esc(label)}</button>`;
}

function list(): string {
  const rows = FORMS.map((f) => {
    const failed = failedOf(f.id);
    return `
      <tr data-form="${f.id}">
        <td><span class="proto-strong">${esc(f.name)}</span></td>
        <td class="proto-muted">${esc(f.page)}</td>
        <td class="proto-num">${f.total}</td>
        <td>${esc(f.list)}${failed ? ` <span class="proto-lamp"><span class="moss-settings-tabs-dot moss-settings-tabs-dot--attention" aria-hidden="true"></span>${failed} not sent</span>` : ''}</td>
      </tr>`;
  }).join('');
  return `
    <div class="moss-section">
      <div class="moss-section__header">
        <div class="moss-subscribers__titlebar">
          <h2 class="moss-section__title">Forms <span class="moss-subscribers__count">${FORMS.length}</span></h2>
        </div>
      </div>
      <table class="moss-subscribers__table proto-click">
        <thead><tr><th>Form</th><th>Page</th><th class="proto-num">Responses</th><th>Sent to</th></tr></thead>
        <tbody>${rows}</tbody>
      </table>
    </div>`;
}

function formHead(formId: string, view: 'responses' | 'delivery'): string {
  const f = FORMS.find((x) => x.id === formId)!;
  const seg = (id: typeof view, label: string) =>
    `<button class="proto-seg${id === view ? ' is-active' : ''}" aria-pressed="${id === view}">${label}</button>`;
  return `
    ${back('Forms', 'list')}
    <div class="moss-section__header proto-formhead">
      <div class="moss-subscribers__titlebar">
        <h2 class="moss-section__title">${esc(f.name)}</h2>
        <span class="proto-actions">
          <button class="moss-btn moss-btn-secondary moss-btn--small">Open page</button>
          <button class="moss-btn moss-btn-secondary moss-btn--small">Edit questions</button>
        </span>
      </div>
      <div class="proto-muted">${esc(f.page)}${f.provider ? ` · sent to ${esc(f.list)} on ${esc(f.provider)}` : ''}</div>
    </div>
    ${f.provider ? `<div class="proto-segs" role="group">${seg('responses', 'Responses')}${seg('delivery', 'Delivery')}</div>` : ''}`;
}

function responses(formId: string, filter: 'all' | Delivery, layout: 'list' | 'grid'): string {
  const f = FORMS.find((x) => x.id === formId)!;
  const all = RESPONSES[formId];
  const shown = filter === 'all' ? all : all.filter((r) => r.delivery === filter);
  const failed = failedOf(formId);
  const sends = !!f.provider;
  const total = filter === 'all' ? f.total : shown.length;
  const count = filter === 'all' ? `${f.total} responses` : `${shown.length} of ${f.total} responses`;
  const exportLabel = filter === 'all' ? `Export all ${f.total}` : `Export these ${shown.length}`;
  const opt = (v: string, label: string) => `<option value="${v}"${v === filter ? ' selected' : ''}>${label}</option>`;
  const head = layout === 'list'
    ? `<tr><th>Received</th><th>${esc(f.questions[0])}</th><th>${esc(f.questions[1])}</th>${sends ? '<th>Delivery</th>' : ''}</tr>`
    : `<tr><th>Received</th>${f.questions.map((q) => `<th>${esc(q)}</th>`).join('')}<th>Delivery</th></tr>`;
  const row = (r: Response) => layout === 'list'
    ? `<tr data-response="${r.id}"><td class="proto-muted proto-nowrap">${when(r.at)}</td><td>${answerText(r.answers[0])}</td><td>${answerText(r.answers[1])}</td>${sends ? `<td>${lamp(r.delivery)}</td>` : ''}</tr>`
    : `<tr data-response="${r.id}"><td class="proto-muted proto-nowrap">${when(r.at)}</td>${r.answers.map((a) => `<td class="proto-cell">${a.value.length ? esc(a.value.join('; ')) : '<span class="proto-none">No answer</span>'}</td>`).join('')}<td>${lamp(r.delivery)}</td></tr>`;
  return `
    <div class="moss-section">
      ${formHead(formId, 'responses')}
      ${failed && filter === 'all' ? `
      <div class="proto-alert" role="status">
        <span class="moss-settings-tabs-dot moss-settings-tabs-dot--attention" aria-hidden="true"></span>
        <span>${failed} not sent: ${esc(f.provider)} didn't respond.</span>
        <button class="moss-btn moss-btn-secondary moss-btn--small">Retry ${failed}</button>
      </div>` : ''}
      <div class="moss-subscribers__filter-row proto-toolbar">
        <span class="proto-muted">${count}</span>
        ${sends ? `<select class="moss-select moss-select--pill" aria-label="Delivery">
          ${opt('all', 'All deliveries')}${opt('sent', 'Sent')}${opt('waiting', 'Waiting for confirmation')}${opt('failed', 'Not sent')}
        </select>` : ''}
        <span class="proto-spacer"></span>
        <button class="moss-btn moss-btn-secondary moss-btn--small" data-total="${total}">${exportLabel}</button>
      </div>
      <div class="${layout === 'grid' ? 'proto-scroll-x' : ''}">
        <table class="moss-subscribers__table proto-click${layout === 'grid' ? ' proto-grid' : ''}">
          <thead>${head}</thead>
          <tbody>${shown.map(row).join('')}</tbody>
        </table>
      </div>
      ${filter === 'all' && f.total > shown.length ? `<div class="moss-subscribers__list-footer"><button class="moss-btn moss-btn-secondary moss-btn--small">Show ${f.total - shown.length} more</button></div>` : ''}
    </div>`;
}

function response(formId: string, responseId: string): string {
  const f = FORMS.find((x) => x.id === formId)!;
  const r = RESPONSES[formId].find((x) => x.id === responseId)!;
  const qa = f.questions.map((q, i) => `
    <div class="proto-qa"><dt>${esc(q)}</dt><dd>${answerText(r.answers[i])}</dd></div>`).join('');
  return `
    <div class="moss-section">
      ${back(f.name, 'responses')}
      <div class="moss-section__header">
        <div class="moss-subscribers__titlebar">
          <h2 class="moss-section__title">${esc(r.answers[0].value[0] ?? r.answers[1].value[0])}</h2>
          <span class="proto-actions"><button class="moss-btn moss-btn-secondary moss-btn--small">‹</button><button class="moss-btn moss-btn-secondary moss-btn--small">›</button></span>
        </div>
        <div class="proto-muted">${when(r.at)} · ${esc(f.page)}</div>
      </div>
      <dl class="proto-answers">${qa}</dl>
      <div class="proto-delivery-row">
        <span class="proto-muted">${esc(f.provider)}</span>
        ${lamp(r.delivery)}
        ${r.delivery === 'failed' ? `<span class="proto-muted">${esc(f.provider)} didn't respond.</span><span class="proto-spacer"></span><button class="moss-btn moss-btn-secondary moss-btn--small">Retry</button>` : ''}
      </div>
      ${r.subscriber ? `<div class="proto-delivery-row"><span class="proto-muted">Subscriber</span><span>${esc(r.subscriber)}</span><span class="proto-spacer"></span><button class="moss-link--subtle">View subscriber</button></div>` : ''}
    </div>`;
}

function delivery(formId: string): string {
  const f = FORMS.find((x) => x.id === formId)!;
  const failed = failedOf(formId);
  const rows = f.fields.map(([q, field]) => `
    <tr><td>${esc(q)}</td><td>${field ? esc(field) : '<span class="proto-none">Kept in moss only</span>'}</td></tr>`).join('');
  return `
    <div class="moss-section">
      ${formHead(formId, 'delivery')}
      <div class="moss-field moss-field--inline proto-field">
        <span class="moss-label">Answers go to</span>
        <div class="moss-field-body proto-inline">
          <span>${esc(f.provider)} · ${esc(f.list)}</span>
          <span class="proto-spacer"></span>
          <button class="moss-link">Change in Subscribers</button>
        </div>
      </div>
      <table class="moss-subscribers__table">
        <thead><tr><th>Question</th><th>${esc(f.provider)} field</th></tr></thead>
        <tbody>${rows}</tbody>
      </table>
      <div class="proto-delivery-row proto-gap">
        <span class="proto-muted">Last 30 days</span>
        ${lamp('sent')}<span class="proto-num">${f.sent30}</span>
        ${lamp('waiting')}<span class="proto-num">${f.waiting30}</span>
        ${failed ? `${lamp('failed')}<span class="proto-num">${failed}</span><span class="proto-spacer"></span><button class="moss-btn moss-btn-secondary moss-btn--small">Retry ${failed}</button>` : ''}
      </div>
    </div>`;
}

function csvSheet(formId: string): string {
  const rows = csvFor(formId).replace(/^﻿/, '').trim().split('\r\n').map(parseCsvLine);
  const [head, ...body] = rows;
  return `
    <div class="proto-sheet">
      <div class="proto-sheet-bar">${esc(FORMS.find((x) => x.id === formId)!.file)}</div>
      <table>
        <thead><tr><th></th>${head.map((_, i) => `<th>${String.fromCharCode(65 + i)}</th>`).join('')}</tr></thead>
        <tbody>
          <tr class="proto-sheet-head"><th>1</th>${head.map((h) => `<td>${esc(h)}</td>`).join('')}</tr>
          ${body.map((r, i) => `<tr><th>${i + 2}</th>${r.map((c) => `<td>${esc(c)}</td>`).join('')}</tr>`).join('')}
        </tbody>
      </table>
    </div>`;
}

function parseCsvLine(line: string): string[] {
  const out: string[] = []; let cur = ''; let q = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (q) { if (c === '"' && line[i + 1] === '"') { cur += '"'; i++; } else if (c === '"') q = false; else cur += c; }
    else if (c === '"') q = true; else if (c === ',') { out.push(cur); cur = ''; } else cur += c;
  }
  out.push(cur); return out;
}

(window as unknown as { formsProto: unknown }).formsProto = {
  csv: csvFor,
  show(scene: string, theme: 'light' | 'dark') {
    document.documentElement.setAttribute('data-theme', theme);
    document.body.classList.toggle('proto-sheet-mode', scene === 'csv');
    const html: Record<string, () => string> = {
      list: () => list(),
      responses: () => responses('zh', 'all', 'list'),
      filtered: () => responses('zh', 'failed', 'list'),
      grid: () => responses('zh', 'all', 'grid'),
      response: () => response('zh', 'r3'),
      delivery: () => delivery('zh'),
      general: () => responses('contact', 'all', 'list'),
      csv: () => csvSheet('zh'),
    };
    if (scene === 'csv') { document.getElementById('proto-sheet')?.remove(); const d = document.createElement('div'); d.id = 'proto-sheet'; d.innerHTML = html.csv(); document.body.appendChild(d); return; }
    content.innerHTML = html[scene]();
    content.scrollTop = 0;
  },
};
