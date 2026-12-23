/**
 * Design prototype: a request form's entries as pages in an inbox folder.
 * Mounts the shipped SettingsTabs rail in the real settings modal box and paints
 * the Forms tab from fixture data with the app's own classes. Nothing here is
 * product code: no IPC, no i18n keys, no section registration.
 * scripts/forms-inbox-prototype.mjs drives it scene by scene for the pictures.
 */
import { SETTINGS_TABS, SettingsTabs } from '../../../../app/settings/settings-tabs';

type Place = 'inbox' | 'published' | 'held' | 'rejected' | 'same';
interface Entry {
  seq: number; at: string; org: string; what: string; source: string; region: string;
  place: Place; path?: string; sameAs?: number; reason?: string;
  log: Array<{ at: string; words: string }>;
}

const FORM = { name: 'Report a funding cut', page: 'Report/', inbox: 'Inbox', published: 'Reports' };
const ENTRIES: Entry[] = [
  { seq: 31, at: '2026-12-11T14:02Z', org: 'Northgate Youth House', what: 'Programme grant not renewed for 2027', source: 'northgate-news.example/2026/12/youth-house', region: 'North', place: 'inbox', path: 'Inbox/2026-12-11-northgate-youth-house.md', log: [{ at: '2026-12-11T14:02Z', words: 'Arrived' }] },
  { seq: 30, at: '2026-12-11T09:40Z', org: 'Northgate Youth House', what: 'Grant cut', source: 'northgate-news.example/2026/12/youth-house/', region: 'North', place: 'same', sameAs: 31, log: [{ at: '2026-12-11T09:40Z', words: 'Arrived; same organisation and source as an earlier entry, so no page was written' }] },
  { seq: 29, at: '2026-12-10T18:15Z', org: 'Harbour Counselling Centre', what: 'Counselling posts reduced from four to two', source: 'harbour-council.example/minutes/2026-11', region: 'Coast', place: 'published', path: 'Reports/2026-12-10-harbour-counselling-centre.md', log: [{ at: '2026-12-10T18:15Z', words: 'Arrived' }, { at: '2026-12-11T10:31Z', words: 'Published by Mira Vale' }] },
  { seq: 28, at: '2026-12-10T11:03Z', org: 'Eastfield Democracy Workshop', what: 'Told funding ends in March', source: '', region: 'East', place: 'held', path: 'Inbox/On hold/2026-12-10-eastfield-democracy-workshop.md', reason: 'No source yet; asked the reporter for the letter', log: [{ at: '2026-12-10T11:03Z', words: 'Arrived' }, { at: '2026-12-10T16:47Z', words: 'Moved to On hold in the folder' }] },
  { seq: 27, at: '2026-12-09T20:51Z', org: 'Win a free phone', what: 'Click here', source: 'spam.example', region: '', place: 'rejected', path: 'Inbox/Rejected/2026-12-09-win-a-free-phone.md', reason: 'Advertising', log: [{ at: '2026-12-09T20:51Z', words: 'Arrived' }, { at: '2026-12-10T08:02Z', words: 'Rejected by Jonas Reed' }] },
  { seq: 26, at: '2026-12-09T13:20Z', org: 'Riverside Library Reading Club', what: 'Room hire subsidy withdrawn', source: 'riverside.example/budget-2027.pdf', region: 'Centre', place: 'published', path: 'Reports/2026-12-09-riverside-library-reading-club.md', log: [{ at: '2026-12-09T13:20Z', words: 'Arrived' }, { at: '2026-12-09T17:58Z', words: 'Published by Jonas Reed' }] },
];

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));
const when = (iso: string) => {
  const d = new Date(iso);
  const o = { timeZone: 'Europe/Berlin' } as const;
  return `${d.toLocaleString('en-GB', { ...o, day: 'numeric' })} ${d.toLocaleString('en-GB', { ...o, month: 'short' })}, ${d.toLocaleString('en-GB', { ...o, hour: '2-digit', minute: '2-digit', hour12: false })}`;
};

const PLACE: Record<Place, { dot: string; words: (e: Entry) => string }> = {
  inbox: { dot: 'attention', words: () => 'In inbox' },
  published: { dot: 'current', words: () => 'Published' },
  held: { dot: 'pending', words: () => 'On hold' },
  rejected: { dot: 'grey', words: () => 'Rejected' },
  same: { dot: 'grey', words: () => 'Already reported' },
};
const lamp = (e: Entry) =>
  `<span class="proto-lamp"><span class="moss-settings-tabs-dot ${PLACE[e.place].dot === 'grey' ? 'proto-dot-grey' : `moss-settings-tabs-dot--${PLACE[e.place].dot}`}" aria-hidden="true"></span>${esc(PLACE[e.place].words(e))}</span>`;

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
tabs.updateDot('deployment', 'live');
tabs.updateDot('forms', 'attention');
tabs.setActiveItem('forms');
const content = document.createElement('div');
content.className = 'moss-settings-content';
content.setAttribute('role', 'tabpanel');
modal.appendChild(content);

function entries(): string {
  const waiting = ENTRIES.filter((e) => e.place === 'inbox').length;
  const rows = ENTRIES.map((e) => `
    <tr><td class="proto-muted proto-nowrap">${when(e.at)}</td><td>${esc(e.org)}</td><td>${esc(e.what)}</td><td>${lamp(e)}</td></tr>`).join('');
  return `
    <div class="moss-section">
      <button class="moss-link--subtle proto-back">‹ Forms</button>
      <div class="moss-section__header">
        <div class="moss-subscribers__titlebar">
          <h2 class="moss-section__title">${esc(FORM.name)}</h2>
          <span class="proto-actions"><button class="moss-btn moss-btn-secondary moss-btn--small">Open page</button></span>
        </div>
        <div class="proto-muted">${esc(FORM.page)} · new entries arrive as pages in the folder ${esc(FORM.inbox)}</div>
      </div>
      <div class="proto-alert" role="status">
        <span class="moss-settings-tabs-dot moss-settings-tabs-dot--attention" aria-hidden="true"></span>
        <span>${waiting} new in ${esc(FORM.inbox)}, not on the site until you publish it.</span>
        <button class="moss-btn moss-btn-secondary moss-btn--small">Show in folder</button>
      </div>
      <div class="moss-subscribers__filter-row proto-toolbar">
        <span class="proto-muted">${ENTRIES.length} entries</span>
        <select class="moss-select moss-select--pill" aria-label="Where"><option>All</option><option>In inbox</option><option>Published</option><option>On hold</option><option>Rejected</option></select>
        <span class="proto-spacer"></span>
        <button class="moss-btn moss-btn-secondary moss-btn--small">Export all ${ENTRIES.length}</button>
      </div>
      <table class="moss-subscribers__table proto-click">
        <thead><tr><th>Received</th><th>Organisation</th><th>What happened</th><th>Where it is</th></tr></thead>
        <tbody>${rows}</tbody>
      </table>
    </div>`;
}

function entry(seq: number, asking?: 'reject'): string {
  const e = ENTRIES.find((x) => x.seq === seq)!;
  const qa = ([['Organisation', e.org], ['What happened', e.what], ['Source (link)', e.source], ['Region', e.region]] as const)
    .map(([q, a]) => `<div class="proto-qa"><dt>${q}</dt><dd>${a ? esc(a) : '<span class="proto-none">No answer</span>'}</dd></div>`).join('');
  const actions = e.place === 'inbox' || e.place === 'held'
    ? `<button class="moss-btn moss-btn-primary moss-btn--small">Publish to ${esc(FORM.published)}</button>
       ${e.place === 'inbox' ? '<button class="moss-btn moss-btn-secondary moss-btn--small">Hold</button>' : ''}
       <button class="moss-btn moss-btn-secondary moss-btn--small">Reject</button>`
    : e.place === 'published' ? '<button class="moss-btn moss-btn-secondary moss-btn--small">Take down</button>' : '';
  const ask = asking === 'reject' ? `
      <div class="proto-ask">
        <label class="moss-label" for="proto-reason">Why? One line, kept with the entry, never published.</label>
        <div class="proto-inline">
          <input id="proto-reason" class="moss-input" value="Duplicate of a report we already published">
          <button class="moss-btn moss-btn-primary moss-btn--small">Reject</button>
          <button class="moss-btn moss-btn-secondary moss-btn--small">Cancel</button>
        </div>
      </div>` : '';
  const log = e.log.map((l) => `<li><span class="proto-muted proto-nowrap">${when(l.at)}</span> ${esc(l.words)}</li>`).join('');
  return `
    <div class="moss-section">
      <button class="moss-link--subtle proto-back">‹ ${esc(FORM.name)}</button>
      <div class="moss-section__header">
        <div class="moss-subscribers__titlebar">
          <h2 class="moss-section__title">${esc(e.org)}</h2>
          <span class="proto-actions">${lamp(e)}</span>
        </div>
        <div class="proto-muted">${when(e.at)} · ${esc(FORM.page)} · contact details stay on this computer, never in the page</div>
      </div>
      <dl class="proto-answers">${qa}</dl>
      ${e.reason ? `<div class="proto-delivery-row"><span class="proto-muted">Reason</span><span>${esc(e.reason)}</span></div>` : ''}
      ${e.path ? `<div class="proto-delivery-row"><span class="proto-muted">Page</span><code class="proto-path">${esc(e.path)}</code><span class="proto-spacer"></span><button class="moss-btn moss-btn-secondary moss-btn--small">Show in folder</button></div>` : ''}
      <div class="proto-delivery-row">${actions}</div>
      ${ask}
      ${asking ? '' : `<h3 class="proto-h3">History</h3>
      <ul class="proto-log">${log}</ul>`}
    </div>`;
}

function folder(): string {
  return `
    <div class="moss-section">
      <div class="moss-section__header"><h2 class="moss-section__title">The site folder</h2>
        <div class="proto-muted">What a person sees in Finder or a shared drive. Moving a file is the same as pressing Publish, Hold or Reject.</div></div>
      <pre class="proto-source">Riverside Funding Watch/
  Report.md                      the page with the form
  Reports/                       published
    2026-12-09-riverside-library-reading-club.md
    2026-12-10-harbour-counselling-centre.md
  Inbox/                         never published
    2026-12-11-northgate-youth-house.md
    On hold/                     set aside, with a reason
      2026-12-10-eastfield-democracy-workshop.md
    Rejected/                    kept, with a reason
      2026-12-09-win-a-free-phone.md</pre>
      <div class="proto-muted proto-caption">Inside each page: the answers, and the entry number that ties the page to its record</div>
      <pre class="proto-source">---
organisation: "Northgate Youth House"
what: "Programme grant not renewed for 2027"
source: "https://northgate-news.example/2026/12/youth-house"
region: "North"
entry: 31
---</pre>
    </div>`;
}

const SCENES: Record<string, () => string> = {
  entries,
  'entry-new': () => entry(31),
  'entry-reject': () => entry(31, 'reject'),
  'entry-held': () => entry(28),
  'entry-published': () => entry(29),
  folder,
};

declare global { interface Window { inboxProto: { show(scene: string, theme: string): void } } }
window.inboxProto = {
  show(scene, theme) {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.colorScheme = theme;
    content.innerHTML = SCENES[scene]();
  },
};
export const SCENE_NAMES = Object.keys(SCENES);
