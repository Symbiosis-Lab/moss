/**
 * Prototype harness for publishing one post to many places.
 *
 * The page is the shell's own index.html markup and stylesheet; the preview
 * frame shows a real built moss site; channel buttons are drawn by the shipped
 * `createChannelIcon` + `channelBadge`, and every receipt by the shipped
 * `PublishReceiptModal` / `showPublishReceipt`. Only the editor pane (a separate
 * webview in the app) and alternative B's sheet are drawn here.
 */
import { createChannelIcon } from '@symbiosis-lab/moss-ui/ui/components/channel-icon';
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { BaseModal } from '@symbiosis-lab/moss-ui/ui/shared/ui/base-modal';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { channelBadge, lampTooltip, type ChannelLampState, type ChannelOrigin } from '../../../../app/workflows/publication/channel-badge';
import { SchemaFieldRenderer } from '../../../../app/settings/schema-field-renderer';
import type { PluginConfigInfo, SettingField } from '../../../../app/bindings';
import {
  PublishReceiptModal,
  showPublishReceipt,
  type PublishReceipt,
} from '../../../../app/workflows/deploy/publish-receipt';
import { copyFromSent, type ReceiptCopies, type ReceiptCopy } from '../../../../app/workflows/deploy/receipt-copies';
import { ShipRing } from '../../../../app/workflows/deploy/ship-ring';
import { buildMark, type MarkState } from '../../../../app/workflows/deploy/receipt-row';

declare const MATTERS_ICON: string;
declare const EDITOR_CSS: string;
declare const CHANNEL_ICONS: Partial<Record<'bluesky' | 'mastodon' | 'xcom', string>>;
declare const BLUESKY_MANIFEST: { contributes: { channel: { setup: { settings: Array<SettingField & { type: string }> } } } } | null;

const GLOBE = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M2 12h20"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>';
const MAIL = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="16" x="2" y="4" rx="2"/><path d="m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7"/></svg>';

interface Chip {
  id: string;
  name: string;
  svg?: string;
  letter: string;
  selected: boolean;
  lamp: ChannelLampState;
  tip: string;
}

const HOST = 'mira-vale.example';
let siteOrigin = 'http://127.0.0.1:8771';
let composerOrigin = 'http://127.0.0.1:5237';

function setTheme(theme: 'light' | 'dark'): void {
  document.documentElement.dataset.theme = theme;
}

function preview(path: string): void {
  const frame = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
  frame.src = siteOrigin + path;
  document.getElementById('moss-url-text')!.textContent = decodeURI(path);
  document.getElementById('moss-preview-overlay')?.classList.remove('visible', 'home-gate-active');
}

function paintChip(button: HTMLElement, chip: Chip): void {
  button.innerHTML = '';
  button.dataset.platform = chip.id;
  button.dataset.tooltip = chip.tip;
  button.dataset.tooltipPosition = 'left';
  button.setAttribute('aria-pressed', String(chip.selected));
  button.setAttribute('aria-pressed', String(chip.selected));
  button.appendChild(createChannelIcon({ iconSvg: chip.svg ?? null, fallbackLetter: chip.letter, badge: channelBadge(chip.lamp) }));
}

function chips(list: Chip[]): void {
  const website = document.querySelector<HTMLElement>('.moss-syndication-button-primary')!;
  paintChip(website, list[0]);
  const box = document.getElementById('moss-syndication-buttons')!;
  box.innerHTML = '';
  for (const chip of list.slice(1)) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'moss-syndication-button';
    paintChip(b, chip);
    box.appendChild(b);
  }
  const publish = document.querySelector<HTMLButtonElement>('.moss-publish-button')!;
  publish.disabled = false;
}

const FOLDER = '随记';

function postChips(lamps: Partial<Record<string, ChannelLampState>>, tips: Partial<Record<string, string>> = {}): Chip[] {
  const base: Array<[string, string, string | undefined, string, boolean]> = [
    ['website', 'Website', GLOBE, 'W', true],
    ['email', 'Newsletter', MAIL, 'E', false],
    ['bluesky', 'Bluesky', CHANNEL_ICONS.bluesky, 'B', true],
    ['mastodon', 'Mastodon', CHANNEL_ICONS.mastodon, 'M', true],
    ['x', 'X', CHANNEL_ICONS.xcom, 'X', true],
    ['matters', 'Matters', MATTERS_ICON, 'M', true],
  ];
  return base.map(([id, name, svg, letter, selected]) => {
    const lamp = lamps[id] ?? (selected ? 'pending' : 'off');
    const sel = lamp !== 'off';
    const tip =
      tips[id] ??
      (id === 'website'
        ? 'Website — changes waiting to publish'
        : id === 'email'
          ? `Newsletter — not sent for posts in ${FOLDER} · click to send this one`
          : `${name} — copied with every new post in ${FOLDER} · click to leave this post out`);
    return { id, name, svg, letter, selected: sel, lamp, tip };
  });
}

function receipt(over: Partial<PublishReceipt>): PublishReceipt {
  return {
    target: 'moss',
    url: `https://${HOST}`,
    host: HOST,
    first_publish: false,
    generation_id: 'g-1106',
    uploaded: { files_uploaded: 3, files_removed: 0, pages_added: 1, pages_updated: 2, pages_moved: 0, pages_removed: 0 },
    pages: [{ kind: 'added', title: '2026-11-05 2210', path: '/notes/2026-11-05-2210/' }],
    removed_public_addresses: [],
    hidden_rows: 0,
    live: 'live',
    newsletter: null,
    domain: null,
    addresses: [],
    ...over,
  };
}

const BSKY = 'https://bsky.app/profile/mira-vale.example/post/3m4xq2fzk2c2';
const MASTO = 'https://mastodon.example/@miravale/113452907112';
const XURL = 'https://x.com/example/status/1854012239';
const MATTERS = 'https://matters.town/@example/moments/88123';

function thread(): Pick<ReceiptCopies['copies'][number], 'form' | 'parts'> {
  return { form: 'thread', parts: 3 };
}

let modal: BaseModal | null = null;

function openReceipt(r: PublishReceipt, sendEmail = false, onAdopt?: (channel: string, url: string) => Promise<string | null>): void {
  modal?.close();
  const m = new PublishReceiptModal(r, { openUrl: () => {}, onAdopt }, sendEmail ? { onSendEmail: () => {}, onSkipEmail: () => {} } : undefined);
  m.open();
  modal = m;
}

// The app's split (../../crates/moss-desktop/src/system/utils/geometry.rs): the panel opens at 500 px,
// neither side goes under 390, and below 780 the panel fills the window.
const PANEL_DEFAULT = 500;
const PANE_MIN = 390;
const TWO_PANE_MIN = 2 * PANE_MIN;

function panelWidth(): number {
  const w = window.innerWidth;
  return w < TWO_PANE_MIN ? w : Math.max(PANE_MIN, Math.min(PANEL_DEFAULT, w - PANE_MIN));
}

/**
 * Put a panel on the left the way the app does. The editor's webview tiles the
 * preview at the seam (body inset, `preview-tiled`) and draws the seam on its own
 * right edge (DIVIDER_EDGE_SCRIPT's 2 px `__moss_edge` in --moss-border-medium); a
 * browser panel insets the shell by --action-panel-width and the shell's
 * divider draws the hairline. Either way the 32 px drag strip sits on the seam.
 */
function mountPanel(el: HTMLElement, tiled: boolean, top = '0px'): number {
  document.getElementById('proto-editor')?.remove();
  document.getElementById('proto-seam')?.remove();
  const w = panelWidth();
  el.id = 'proto-editor';
  Object.assign(el.style, { position: 'fixed', left: '0', top, height: `calc(100vh - ${top})`, width: `${w}px`, border: '0', zIndex: '1', boxSizing: 'border-box', background: 'var(--moss-color-bg)' });
  document.documentElement.appendChild(el);
  // Any panel occupant hides the shell's pencil (app.ts syncPencilVisibility).
  const pencil = document.getElementById('moss-edit-button');
  if (pencil) pencil.style.display = 'none';
  const root = document.documentElement.style;
  // A browser panel sits below the shell's opaque title bar (showActionPanelTitlebar).
  if (!tiled) {
    document.body.classList.add('moss-action-panel-below-titlebar');
    root.setProperty('--action-panel-width', `${w}px`);
  }
  if (w >= window.innerWidth) {
    // The panel fills the window and the preview waits behind it, so the preview's
    // address controls go too; inset by the whole window they would spill off its edge.
    document.querySelector<HTMLElement>('.moss-nav-pill')!.style.display = 'none';
    return w;
  }
  document.getElementById('moss-webview-divider')!.style.display = 'block';
  document.body.classList.add('moss-action-panel-open');
  if (tiled) {
    document.body.classList.add('preview-tiled');
    root.setProperty('--action-panel-width', '0px');
    root.setProperty('--preview-width-inset', `${w}px`);
    document.body.style.marginLeft = `${w}px`; // stands in for the preview webview's native origin
    const seam = document.createElement('div');
    seam.id = 'proto-seam';
    seam.setAttribute('aria-hidden', 'true');
    Object.assign(seam.style, { position: 'fixed', top: '0', left: `${w - 2}px`, width: '2px', height: '100vh', background: 'var(--moss-border-medium)', zIndex: '2', pointerEvents: 'none' });
    document.documentElement.appendChild(seam);
  }
  return w;
}

/** The editor webview, drawn with the editor's own stylesheet in a frame of its own, as in the app. */
function editorPane(body: string): void {
  const frame = document.createElement('iframe');
  const theme = document.documentElement.dataset.theme ?? 'light';
  frame.srcdoc = `<!doctype html><html data-theme="${theme}"><head><meta charset="utf-8"><style>${EDITOR_CSS}
    body { margin: 0; }
    .proto-editor { padding: 64px clamp(20px, 6vw, 40px) 40px; font-family: var(--moss-font-body, system-ui); color: var(--moss-color-text); background: var(--moss-color-bg); min-height: 100vh; box-sizing: border-box; }
    .proto-editor p { font-size: 15px; line-height: 1.75; margin: 0 0 14px; }
    .proto-editor .rule { color: var(--moss-color-text-secondary); margin: 0 0 14px; }
    .proto-note { display: flex; flex-wrap: wrap; gap: 4px 8px; align-items: baseline; margin: 6px 0 24px; font-size: 12px; color: var(--moss-color-text-secondary); }
    .proto-editor .editor-heading { padding-inline: 0; margin: 0 0 4px; text-wrap: balance; }
    .proto-note button { white-space: nowrap; font: inherit; background: none; border: 0; padding: 0; color: var(--moss-color-accent); text-decoration: underline; text-underline-offset: 2px; cursor: pointer; }
    .proto-copy { border: 1px solid var(--moss-border-light); border-radius: 12px; padding: 12px 14px; margin: 0 0 10px; background: var(--moss-color-surface); }
    .proto-copy p { margin: 0; font-size: 14px; line-height: 1.6; }
    .proto-copy small { display: block; margin-top: 6px; font-size: 11px; color: var(--moss-color-text-secondary); font-variant-numeric: tabular-nums; }
    .proto-h { font-size: 13px; color: var(--moss-color-text-secondary); margin: 20px 0 8px; letter-spacing: .02em; }
    .proto-back { font-size: 13px; color: var(--moss-color-accent); background: none; border: 0; padding: 0; cursor: pointer; }
    .proto-sealed { opacity: .55; }
    </style></head><body><div class="moss-editor proto-editor">${body}</div></body></html>`;
  mountPanel(frame, true);
}

const THREAD = [
  '而潮水，每天都会准时来到岸边。',
  '你沿着堤岸慢慢走，走过渔市和旧码头，走过灯塔下的石阶，走到风停下来。',
  '海雾盖住了整个港口，白茫茫的，温柔而安静。',
];

const SCENES: Record<string, () => void> = {
  'post-note'() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({}, { bluesky: `Bluesky — a thread of 3 · copied with every new post in ${FOLDER} · click to leave this post out` }));
    editorPane(`
      <div class="editor-heading">2026-11-05 2210</div>
      <div class="proto-note"><span>Bluesky and X get a thread of 3 · Mastodon and Matters get it as written</span><button>Preview copies</button></div>
      <p>${THREAD[0]}</p><p class="rule">---</p><p>${THREAD[1]}</p><p class="rule">---</p><p>${THREAD[2]}</p>`);
  },
  'copy-preview'() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({}));
    editorPane(`
      <button class="proto-back">‹ Back to the post</button>
      <div class="proto-h">BLUESKY AND X · A THREAD OF 3</div>
      ${THREAD.map((p, i) => `<div class="proto-copy"><p>${p}</p><small>${i + 1}/3 · ${[...p].length} of 300 characters</small></div>`).join('')}
      <div class="proto-h">MASTODON AND MATTERS · AS WRITTEN</div>
      <div class="proto-copy"><p>The post as you wrote it, with its breaks shown as paragraphs.</p></div>
      <div class="proto-note"><span>Written with breaks; each part is one post. Change the breaks in the post to change the thread.</span></div>`);
  },
  sending() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({}));
    openReceipt(receipt({
      copies: { kind: 'new', copies: [
        { channel: 'bluesky', name: 'Bluesky', state: 'posted', url: BSKY, ...thread() },
        { channel: 'mastodon', name: 'Mastodon', state: 'sending' },
        { channel: 'x', name: 'X', state: 'waiting', ...thread() },
        { channel: 'matters', name: 'Matters', state: 'waiting' },
      ] },
    }));
    document.querySelector<HTMLButtonElement>('[data-row="copies"] .moss-link--subtle')?.click();
  },
  failed() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({ x: 'attention' }));
    openReceipt(receipt({
      copies: { kind: 'new', copies: [
        { channel: 'bluesky', name: 'Bluesky', state: 'posted', url: BSKY, ...thread() },
        { channel: 'mastodon', name: 'Mastodon', state: 'posted', url: MASTO },
        { channel: 'x', name: 'X', state: 'failed', cause: 'auth', message: 'The sign-in has expired' },
        { channel: 'matters', name: 'Matters', state: 'posted', url: MATTERS },
      ] },
    }));
  },
  uncertain() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({ mastodon: 'attention' }));
    openReceipt(receipt({
      copies: { kind: 'new', copies: [
        { channel: 'bluesky', name: 'Bluesky', state: 'posted', url: BSKY, ...thread() },
        { channel: 'mastodon', name: 'Mastodon', state: 'uncertain' },
        { channel: 'x', name: 'X', state: 'posted', url: XURL, ...thread() },
        { channel: 'matters', name: 'Matters', state: 'posted', url: MATTERS },
      ] },
    }));
  },
  'essay-email'() {
    preview('/writings/');
    chips(postChips({ email: 'pending', mastodon: 'off', x: 'off', matters: 'off' }));
    openReceipt(receipt({
      pages: [{ kind: 'added', title: '入冬的第一碗热汤', path: '/writings/winter-soup/' }],
      newsletter: { armed: true, subscribers: 128 },
      copies: { kind: 'new', copies: [
        { channel: 'bluesky', name: 'Bluesky', state: 'posted', url: BSKY, form: 'teaser' },
        { channel: 'linkedin', name: 'LinkedIn', state: 'posted', url: 'https://www.linkedin.com/feed/update/urn:li:share:7261', form: 'teaser' },
        { channel: 'substack', name: 'Substack', state: 'handoff' },
      ] },
    }), true);
  },
  'quiet-toast'() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({ bluesky: 'current', mastodon: 'current', x: 'current', matters: 'current', website: 'current' }));
    showPublishReceipt(receipt({
      pages: [],
      copies: { kind: 'new', copies: ['bluesky', 'mastodon', 'x', 'matters'].map((c) => ({ channel: c, name: c, state: 'posted' as const })) },
    }));
  },
  afterwards() {
    preview('/notes/2026-11-04-2140/');
    chips(postChips(
      { website: 'current', bluesky: 'current', mastodon: 'current', matters: 'current', x: 'off' },
      {
        bluesky: 'Bluesky — copied 11-04 21:40 · 3 replies, shown under the post',
        mastodon: 'Mastodon — copied 11-04 21:40 · 1 reply',
        matters: 'Matters — copied 11-04 21:41',
        x: `X — left out of this post · click to copy it there on the next publish`,
      },
    ));
  },
  edited() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({ website: 'current', bluesky: 'current', mastodon: 'current', x: 'current', matters: 'current' }));
    showPublishReceipt(receipt({
      pages: [],
      uploaded: { files_uploaded: 1, files_removed: 0, pages_added: 0, pages_updated: 1, pages_moved: 0, pages_removed: 0 },
      copies: { kind: 'edit', copies: [
        { channel: 'bluesky', name: 'Bluesky', state: 'kept' },
        { channel: 'mastodon', name: 'Mastodon', state: 'updated', url: MASTO },
        { channel: 'x', name: 'X', state: 'kept' },
        { channel: 'matters', name: 'Matters', state: 'updated', url: MATTERS },
      ] },
    }));
  },
  'b-review-sheet'() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({}));
    class ReviewSheet extends BaseModal {
      constructor() {
        super();
        this.container.classList.add('moss-modal--receipt');
      }
      renderContent(): HTMLElement {
        const wrap = document.createElement('div');
        wrap.className = 'moss-stack';
        wrap.innerHTML = `
          <h2 class="moss-modal-title">Publish 2026-11-05 2210</h2>
          <ul class="receipt">
            ${[
              ['Website', `${HOST}/notes/2026-11-05-2210`, true, ''],
              ['Bluesky', THREAD[0], true, 'thread of 3 · Edit for Bluesky'],
              ['Mastodon', THREAD[0], true, 'as written · Edit for Mastodon'],
              ['X', THREAD[0], true, 'thread of 3 · Edit for X'],
              ['Matters', THREAD[0], true, 'as written · Edit for Matters'],
              ['Newsletter', '128 subscribers', false, 'not sent for this folder'],
            ].map(([label, text, on, note]) => `
              <li class="receipt-row" style="grid-template-columns: 14px 6.5em 1fr">
                <input type="checkbox" ${on ? 'checked' : ''} style="margin:0.2em 0 0;accent-color:var(--moss-color-accent)">
                <span class="receipt-label">${label}</span>
                <span class="receipt-detail"><span class="receipt-detail-line1">${text}</span>${note ? `<span class="receipt-detail-line2">${note}</span>` : ''}</span>
              </li>`).join('')}
          </ul>
          <div class="moss-modal-actions"><button class="moss-btn moss-btn-secondary">Cancel</button><button class="moss-btn moss-btn-primary">Publish to 5 places</button></div>`;
        return wrap;
      }
    }
    modal?.close();
    modal = new ReviewSheet();
    modal.open();
  },
  'c-background'() {
    preview('/notes/2026-11-05-2210/');
    chips(postChips({ website: 'current', bluesky: 'current', mastodon: 'current', matters: 'current', x: 'attention' }, {
      x: 'X — the copy didn’t go out: the sign-in has expired · click to try again',
    }));
    showToast({ what: 'Your site is live · copies sent to 3 places', severity: 'ShippedDegraded' });
    showToast({ what: 'X didn’t take the copy: the sign-in has expired', severity: 'NeedsAction' }, { actions: [{ label: 'Reconnect', onClick: () => {} }] });
  },
};


// ── The journey on a sample site, option B: everything is decided at
// Publish, then the run reports. Site, then email, then each network, in that order.

const MIRA = 'mira-vale.example';
const ISSUE = { kind: 'added' as const, title: 'Tide Notes 4', path: '/td/tide-notes-4/' };
const LIST = 300;
const BSKY_MIRA = 'https://bsky.app/profile/mira-vale.example/post/3m5ab7kq2s2';
const MATTERS_MIRA = 'https://matters.town/@example/tide-notes-4';
const OPEN = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 17 17 7"/><path d="M7 7h10v10"/></svg>';
const BSKY_ICON = '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6.3 3.9C8.6 5.6 11 9.1 12 11c1-1.9 3.4-5.4 5.7-7.1C19.4 2.7 22 1.7 22 4.8c0 .6-.4 5.2-.6 5.9-.7 2.5-3.3 3.2-5.6 2.8 4 .7 5.1 3 2.9 5.2-4.2 4.3-6-1.1-6.5-2.5L12 15.8l-.2.4c-.5 1.4-2.3 6.8-6.5 2.5-2.2-2.2-1.1-4.5 2.9-5.2-2.3.4-4.9-.3-5.6-2.8C2.4 10 2 5.4 2 4.8 2 1.7 4.6 2.7 6.3 3.9Z"/></svg>';

type Ch = 'website' | 'email' | 'bluesky' | 'matters';
type Net = 'bluesky' | 'matters';
const ICON: Record<Ch, string> = { website: GLOBE, email: MAIL, bluesky: BSKY_ICON, matters: MATTERS_ICON };
const NAME: Record<Ch, string> = { website: 'Website', email: 'Newsletter', bluesky: 'Bluesky', matters: 'Matters' };

/** The rail: a chip per place, in the run's order. The chip's pressed state says on or off; its tooltip names what it will do. */
function miraChips(lamps: Partial<Record<Ch, ChannelLampState>>, nets: Net[], tips: Partial<Record<Ch, string>> = {}): void {
  const tip: Record<Ch, string> = {
    website: tips.website ?? 'Website',
    email: tips.email ?? `Newsletter · ${LIST}`,
    bluesky: tips.bluesky ?? 'Bluesky · teaser and link',
    matters: tips.matters ?? 'Matters · article copy',
  };
  const ids: Ch[] = ['website', 'email', ...nets];
  chips(ids.map((id) => ({ id, name: NAME[id], svg: ICON[id], letter: NAME[id][0], selected: true, lamp: lamps[id] ?? 'pending', tip: tip[id] })));
}

/** The shipped ring around the Publish button, advanced to the given outcomes. */
function ring(total: number, done: Array<'sent' | 'failed' | 'skipped'>, checking = false): void {
  const button = document.querySelector<HTMLElement>('.moss-publish-button')!;
  const r = new ShipRing(button);
  r.setSegments(total, Array.from({ length: total }, (_, i) => String(i)));
  if (checking) r.markChecking();
  done.forEach((d, i) => r.settle(String(i), d));
}

/** The one polite status line; the scene shows what it last said. */
function announce(text: string): void {
  let el = document.getElementById('moss-publish-status');
  if (!el) {
    el = document.createElement('div');
    el.id = 'moss-publish-status';
    el.setAttribute('role', 'status');
    el.setAttribute('aria-live', 'polite');
    Object.assign(el.style, { position: 'absolute', width: '1px', height: '1px', overflow: 'hidden', clip: 'rect(0 0 0 0)' });
    document.body.appendChild(el);
  }
  el.textContent = text;
}

/** While the run goes, the Publish button names the step it is on. */
function busyTip(step: number, of: number, place: string): void {
  const b = document.querySelector<HTMLElement>('.moss-publish-button')!;
  b.dataset.tooltip = `${step} of ${of} · ${place}`;
  b.dataset.tooltipPosition = 'left';
  b.setAttribute('aria-label', `Publishing, step ${step} of ${of}: ${place}. Show the steps`);
}

/** The post in the editor, sealed while it publishes. */
function postPane(sealed: boolean): void {
  editorPane(`<div class="${sealed ? 'proto-sealed' : ''}">
    <div class="editor-heading">Tide Notes 4</div>
    <p>The tide gauge at the old pier was read by hand for the last time on Friday. From now on a float and a pencil drum will do it, and the keeper will only need to change the paper once a month.</p>
    <p>It is a quiet change for the boats that rely on it.</p></div>`);
}

/** The real composer, unchanged, in the editor's panel. */
function composerPane(): void {
  const frame = document.createElement('iframe');
  frame.title = 'Email composer';
  frame.src = `${composerOrigin}/composer-harness.html?compose=td/tide-notes-4.md&fixture=issue`;
  mountPanel(frame, true);
}

// ── The run sheet: one row per place, in order. The mark, the place's icon and its
// link carry the state; words appear only where the author can act.

type RowState = 'wait' | 'busy' | 'done' | 'attention' | 'you';
interface RunRow { ch: Ch; state: RowState; note?: string; link?: string; tip?: string; actions?: string[] }

const MARK: Record<RowState, MarkState> = { wait: 'unknown', busy: 'pending', done: 'done', attention: 'attention', you: 'unknown' };
const SAY: Record<RowState, string> = { wait: 'waiting', busy: 'in progress', done: 'done', attention: 'needs you', you: 'your turn' };
/** What the sheet's footer offers: the email's question in its turn, Close while the run goes on, Done after. */
type Footer = 'email' | 'close' | 'done';

class RunSheet extends BaseModal {
  constructor(private readonly heading: string, private readonly rows: RunRow[], private readonly footer: Footer) {
    super();
    this.container.classList.add('moss-modal--receipt', 'proto-run');
  }
  renderContent(): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'moss-stack';
    const h = document.createElement('h2');
    h.className = 'moss-modal-title proto-run-title';
    h.textContent = this.heading;
    h.dataset.tooltip = this.heading;
    const list = document.createElement('ol');
    list.className = 'receipt proto-run-list';
    for (const r of this.rows) {
      const li = document.createElement('li');
      li.className = 'proto-run-row';
      li.dataset.row = r.ch;
      li.dataset.state = r.state;
      const mark = buildMark(MARK[r.state]);
      const icon = document.createElement('span');
      icon.className = 'proto-run-icon';
      icon.innerHTML = ICON[r.ch];
      const name = document.createElement('span');
      name.className = 'proto-run-name';
      name.textContent = NAME[r.ch];
      const status = document.createElement('span');
      status.className = 'visually-hidden';
      status.textContent = `, ${SAY[r.state]}${r.note ? `: ${r.note}` : ''}`;
      name.appendChild(status);
      li.append(mark, icon, name);
      const end = document.createElement('span');
      end.className = 'proto-run-end';
      if (r.note) {
        const note = document.createElement('span');
        note.className = 'proto-run-note';
        note.textContent = r.note;
        if (r.tip) Object.assign(note.dataset, { tooltip: r.tip, tooltipPosition: 'top' });
        end.appendChild(note);
      }
      if (r.link) {
        const a = document.createElement('a');
        a.className = 'proto-run-open';
        a.href = r.link;
        a.innerHTML = OPEN;
        a.setAttribute('aria-label', `Open on ${NAME[r.ch]}`);
        Object.assign(a.dataset, { tooltip: r.link.replace(/^https?:\/\//, ''), tooltipPosition: 'top' });
        end.appendChild(a);
      }
      li.appendChild(end);
      if (r.actions?.length) {
        const acts = document.createElement('span');
        acts.className = 'proto-run-actions';
        for (const label of r.actions) {
          const b = document.createElement('button');
          b.type = 'button';
          b.className = 'moss-link';
          b.dataset.action = label.toLowerCase().replace(/\s+/g, '-');
          b.textContent = label;
          acts.appendChild(b);
        }
        li.appendChild(acts);
      }
      list.appendChild(li);
    }
    const actions = document.createElement('div');
    actions.className = 'moss-modal-actions';
    const button = (label: string, kind: 'primary' | 'secondary', action: string, tip?: string): HTMLButtonElement => {
      const b = document.createElement('button');
      b.className = `moss-btn moss-btn-${kind}`;
      b.dataset.action = action;
      b.textContent = label;
      if (tip) Object.assign(b.dataset, { tooltip: tip, tooltipPosition: 'top' });
      actions.appendChild(b);
      return b;
    };
    if (this.footer === 'email') {
      // The one question: the email cannot be taken back. Esc skips it, as today.
      button('Skip email', 'secondary', 'skip-email', 'The site stays published; the networks go next');
      this.primary = button('Review email', 'primary', 'review-email');
    } else {
      this.primary = button(this.footer === 'done' ? 'Done' : 'Close', 'primary', 'close', this.footer === 'close' ? 'Publishing carries on' : undefined);
    }
    wrap.append(h, list, actions);
    return wrap;
  }
  private primary: HTMLButtonElement | null = null;
  protected initialFocus(): HTMLElement | null {
    return this.primary;
  }
}

function runSheet(heading: string, rows: RunRow[], footer: Footer = 'close'): void {
  modal?.close();
  modal = new RunSheet(heading, rows, footer);
  modal.open();
}

/**
 * The phone's plan (the iOS app's, drawn here at a phone's size): the same rows, each
 * with a tick. A place the phone cannot send is a state, "On a computer", not an error;
 * the computer that opens the folder next offers it.
 */
function phonePlan(): void {
  document.getElementById('proto-phone')?.remove();
  const shell = document.createElement('div');
  shell.id = 'proto-phone';
  const rows: Array<[Ch, boolean, string]> = [
    ['website', true, ''],
    ['email', false, 'On a computer'],
    ['bluesky', false, 'On a computer'],
    ['matters', false, 'On a computer'],
  ];
  shell.innerHTML = `<div class="proto-phone-screen" role="dialog" aria-label="Publish Tide Notes 4">
    <h2 class="moss-modal-title">${ISSUE.title}</h2>
    <ul class="receipt proto-run-list">${rows.map(([ch, can, why]) => `
      <li class="proto-run-row proto-phone-row" data-row="${ch}" data-state="${can ? 'wait' : 'elsewhere'}">
        <input type="checkbox" ${can ? 'checked' : 'disabled'} aria-label="${NAME[ch]}${why ? `: ${why.toLowerCase()}` : ''}">
        <span class="proto-run-icon">${ICON[ch]}</span>
        <span class="proto-run-name">${NAME[ch]}</span>
        <span class="proto-run-end">${why ? `<span class="proto-run-note">${why}</span>` : ''}</span>
      </li>`).join('')}</ul>
    <button class="moss-btn moss-btn-primary proto-phone-go">Publish site</button>
  </div>`;
  document.documentElement.appendChild(shell);
}

const site = (state: RowState): RunRow => ({ ch: 'website', state, link: state === 'done' ? `https://${MIRA}${ISSUE.path}` : undefined });
const mail = (state: RowState): RunRow => ({
  ch: 'email',
  state,
  note: state === 'done' || state === 'you' ? `${LIST}` : undefined,
  tip: state === 'done' ? `Sent to ${LIST} subscribers` : state === 'you' ? `${LIST} subscribers` : undefined,
});

// Harness-only styles: the run sheet's row grid.
const PROTO_CSS = `
.proto-run { width: min(calc(100% - 32px), 400px); }
.proto-run-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.proto-run-list { gap: var(--moss-space-xs); }
.proto-run-row { display: grid; grid-template-columns: 14px 16px minmax(0, 1fr) auto; align-items: center; column-gap: var(--moss-space-xs); min-height: 28px; }
.proto-run-row[data-state="wait"] { color: var(--moss-color-text-secondary); }
.proto-run-row[data-state="you"] { margin-inline: calc(-1 * var(--moss-space-xs)); padding-inline: var(--moss-space-xs); border-radius: 8px; background: var(--moss-color-surface); }
.proto-run-row[data-state="you"] .proto-run-name { font-weight: 600; }
.proto-run-icon { display: inline-flex; width: 16px; height: 16px; color: var(--moss-color-text-secondary); }
.proto-run-icon svg { width: 16px; height: 16px; }
.proto-run-name { font-size: 0.875rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.proto-run-end { display: inline-flex; align-items: center; gap: var(--moss-space-xs); font-size: 0.8125rem; color: var(--moss-color-text-secondary); font-variant-numeric: tabular-nums; white-space: nowrap; }
.proto-run-open { display: inline-grid; place-items: center; width: 24px; height: 24px; border-radius: 6px; color: var(--moss-color-accent); }
.proto-run-open svg { width: 14px; height: 14px; }
.proto-run-open:focus-visible { outline: 2px solid var(--moss-color-accent); outline-offset: 1px; }
.proto-run-actions { grid-column: 3 / -1; display: flex; flex-wrap: wrap; gap: 2px var(--moss-space-sm); font-size: 0.8125rem; padding-block-end: 2px; }
.proto-run .moss-modal-actions { justify-content: flex-end; }
.visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
#proto-phone { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: color-mix(in oklab, var(--moss-color-text) 40%, transparent); }
.proto-phone-screen { box-sizing: border-box; width: min(calc(100% - 32px), 390px); max-height: calc(100% - 32px); overflow: auto; padding: 20px 16px; border-radius: 28px; background: var(--moss-color-bg); color: var(--moss-color-text); display: flex; flex-direction: column; gap: 12px; box-shadow: var(--moss-elevation-3); }
.proto-phone-row { grid-template-columns: 20px 16px minmax(0, 1fr) auto; min-height: 44px; }
.proto-phone-row input { width: 20px; height: 20px; margin: 0; accent-color: var(--moss-color-accent); }
.proto-phone-row[data-state="elsewhere"] .proto-run-name { color: var(--moss-color-text-secondary); }
.proto-phone-go { min-height: 44px; }
`;

function protoStyles(): void {
  if (document.getElementById('proto-css')) return;
  const st = document.createElement('style');
  st.id = 'proto-css';
  st.textContent = PROTO_CSS;
  document.head.appendChild(st);
}

const NETS: RunRow[] = [{ ch: 'bluesky', state: 'wait' }, { ch: 'matters', state: 'wait' }];

const JOURNEY: Record<string, () => void> = {
  // 0. Before Publish: the post in the editor; the rail is the plan, top to bottom.
  'j0-before'() {
    preview(ISSUE.path);
    miraChips({}, ['bluesky', 'matters']);
    postPane(false);
  },
  // 1. Publish: the site goes first and is checked. The email is the sheet's one question
  // from the start; its Send waits for the site to be live.
  'j1-checking'() {
    preview(ISSUE.path);
    miraChips({ website: 'pending' }, ['bluesky', 'matters']);
    postPane(true);
    ring(4, [], true);
    busyTip(1, 4, 'Website');
    announce('Checking your site is live.');
    runSheet(ISSUE.title, [site('busy'), mail('you'), ...NETS], 'email');
  },
  // 2. Live: the email's turn. Review email has focus; Skip email or Esc skips it.
  'j2-email-question'() {
    preview(ISSUE.path);
    miraChips({ website: 'current' }, ['bluesky', 'matters']);
    postPane(true);
    ring(4, ['sent']);
    busyTip(2, 4, 'Newsletter');
    announce(`Site live. Newsletter ready to send to ${LIST} subscribers.`);
    runSheet(ISSUE.title, [site('done'), mail('you'), ...NETS], 'email');
  },
  // 3. Review email: the shipped composer takes the panel; the networks wait behind it.
  'j3-composer'() {
    preview(ISSUE.path);
    miraChips({ website: 'current' }, ['bluesky', 'matters']);
    ring(4, ['sent']);
    busyTip(2, 4, 'Newsletter');
    composerPane();
  },
  // 4. Sent: the sheet returns; Bluesky is posting, Matters is next.
  'j4-networks'() {
    preview(ISSUE.path);
    miraChips({ website: 'current', email: 'current' }, ['bluesky', 'matters'], { email: `Newsletter · sent to ${LIST}` });
    postPane(true);
    ring(4, ['sent', 'sent']);
    busyTip(3, 4, 'Bluesky');
    announce(`Email sent to ${LIST} subscribers. Posting to Bluesky.`);
    runSheet(ISSUE.title, [site('done'), mail('done'), { ch: 'bluesky', state: 'busy' }, { ch: 'matters', state: 'wait' }]);
  },
  // 6. Every step done: a toast, and the rail's lamps are the record.
  'j6-done'() {
    preview(ISSUE.path);
    miraChips({ website: 'current', email: 'current', bluesky: 'current', matters: 'current' }, ['bluesky', 'matters'], {
      email: `Newsletter · sent to ${LIST}`, bluesky: 'Bluesky · posted', matters: 'Matters · published',
    });
    postPane(false);
    ring(4, ['sent', 'sent', 'sent', 'sent']);
    announce('Published everywhere.');
    showToast({ what: 'Published everywhere', severity: 'ShippedDegraded' }, { actions: [{ label: 'Show steps', onClick: () => {} }] });
  },
  // The steps, opened from that toast.
  'j6b-every-step'() {
    preview(ISSUE.path);
    miraChips({ website: 'current', email: 'current', bluesky: 'current', matters: 'current' }, ['bluesky', 'matters']);
    postPane(false);
    runSheet(ISSUE.title, [site('done'), mail('done'), { ch: 'bluesky', state: 'done', link: BSKY_MIRA }, { ch: 'matters', state: 'done', link: MATTERS_MIRA }], 'done');
  },
  // 7. One network fails: its cause in a few words and its fixes; Matters still goes.
  'j7-one-fails'() {
    preview(ISSUE.path);
    miraChips({ website: 'current', email: 'current', bluesky: 'attention' }, ['bluesky', 'matters'], { bluesky: 'Bluesky · sign-in expired' });
    postPane(true);
    ring(4, ['sent', 'sent', 'failed']);
    busyTip(4, 4, 'Matters');
    announce('Bluesky didn’t take the copy: the sign-in has expired. Next: Matters.');
    runSheet(ISSUE.title, [site('done'), mail('done'), { ch: 'bluesky', state: 'attention', note: 'Sign-in expired', actions: ['Reconnect', 'Skip'] }, { ch: 'matters', state: 'wait' }]);
  },
  // 7b. A channel moss refuses (admission) is asked before the first upload: skipped from
  // the first frame, with its fix; everything else goes ahead.
  'j7b-refused'() {
    preview(ISSUE.path);
    miraChips({ website: 'pending', matters: 'attention' }, ['bluesky', 'matters'], { matters: 'Matters · needs an update' });
    postPane(true);
    ring(3, [], true);
    busyTip(1, 3, 'Website');
    announce('Matters is skipped: it needs an update to work with this moss. Checking your site is live.');
    runSheet(ISSUE.title, [site('busy'), mail('you'), { ch: 'bluesky', state: 'wait' }, { ch: 'matters', state: 'attention', note: 'Skipped · needs an update', tip: 'Matters doesn’t work with moss 0.15.21. Version 1.7.0 does.', actions: ['Update'] }], 'email');
  },
  // Networks off (a preview feature): the same journey is the site and the email.
  'g1-email-question'() {
    preview(ISSUE.path);
    miraChips({ website: 'current' }, []);
    postPane(true);
    ring(2, ['sent']);
    busyTip(2, 2, 'Newsletter');
    announce(`Site live. Newsletter ready to send to ${LIST} subscribers.`);
    runSheet(ISSUE.title, [site('done'), mail('you')], 'email');
  },
  'g2-composer'() {
    preview(ISSUE.path);
    miraChips({ website: 'current' }, []);
    ring(2, ['sent']);
    composerPane();
  },
  'g3-sent'() {
    preview(ISSUE.path);
    miraChips({ website: 'current', email: 'current' }, [], { email: `Newsletter · sent to ${LIST}` });
    postPane(false);
    ring(2, ['sent', 'sent']);
    announce(`Email sent to ${LIST} subscribers.`);
    showToast({ what: `Sent to ${LIST} subscribers`, severity: 'ShippedDegraded' });
  },
  // Across devices: the phone can publish the site only. Each place's
  // state for this post lives in the folder, so the computer that opens it later shows
  // what is left, and Publish runs exactly that, in the same order.
  'p1-phone'() {
    preview(ISSUE.path);
    miraChips({}, ['bluesky', 'matters']);
    phonePlan();
  },
  // The computer opens the same folder later: the site is live from the phone, the rest
  // is not sent. The rail's lamps say which; the Publish button's ring is a run a quarter done.
  'p2-rest'() {
    preview(ISSUE.path);
    miraChips({ website: 'current' }, ['bluesky', 'matters'], { website: 'Website · from iPhone, 10:02' });
    postPane(false);
    ring(4, ['sent']);
    const b = document.querySelector<HTMLElement>('.moss-publish-button')!;
    b.dataset.tooltip = 'Send the rest · 3 places';
    b.dataset.tooltipPosition = 'left';
    b.setAttribute('aria-label', 'Send the rest: Newsletter, Bluesky and Matters. The site is live from iPhone.');
  },
  // Send the rest: the site is already live at this version, so the email's question
  // comes at once; nothing is uploaded again.
  'p3-rest-question'() {
    preview(ISSUE.path);
    miraChips({ website: 'current' }, ['bluesky', 'matters'], { website: 'Website · from iPhone, 10:02' });
    postPane(true);
    ring(4, ['sent']);
    busyTip(2, 4, 'Newsletter');
    runSheet(ISSUE.title, [{ ...site('done'), note: 'iPhone · 10:02' }, mail('you'), ...NETS], 'email');
  },
  // The post changed after the phone published it. The site is the source of truth, so
  // Publish republishes it first; no place is sent a version the site doesn't show.
  'p4-changed'() {
    preview(ISSUE.path);
    miraChips({ website: 'pending' }, ['bluesky', 'matters'], { website: 'Website · changed since iPhone, 10:02' });
    postPane(false);
    const b = document.querySelector<HTMLElement>('.moss-publish-button')!;
    b.dataset.tooltip = 'Publish · the site again first, then the 3 left';
    b.dataset.tooltipPosition = 'left';
    b.setAttribute('aria-label', 'Publish: the post changed since it went live from iPhone, so the site goes again first, then Newsletter, Bluesky and Matters.');
  },
};

/** The rail on a post, Bluesky's chip telling why it is on or off. */
function chipWhy(lamp: ChannelLampState, origin: ChannelOrigin): void {
  preview('/');
  chips(postChips({ bluesky: lamp, mastodon: 'off', x: 'off', matters: 'off', email: 'off' }, { bluesky: lampTooltip('Bluesky', lamp, origin) }));
}

/** A channel's section of Folder Settings, from the registry's real Bluesky manifest. */
function settingsPage(signedIn: boolean): void {
  preview('/');
  const declared = BLUESKY_MANIFEST!.contributes.channel.setup.settings;
  const config = {
    plugin_id: 'bluesky',
    plugin_name: 'Bluesky',
    settings: declared,
    config_values: { service: 'https://bsky.social', ...(signedIn ? { handle: 'mira-vale.example' } : {}) },
    declared_credentials: declared.filter((f) => f.type === 'secret').map((f) => ({ key: f.key, label: f.label, help_url: null, stored: signedIn })),
    login_capable: false,
  } as unknown as PluginConfigInfo;
  const overlay = document.createElement('div');
  overlay.className = 'moss-modal moss-modal--settings visible proto-settings';
  // The app's settings frame is one fixed size for every tab; this scene shows one section's contents.
  overlay.style.height = 'auto';
  const content = document.createElement('div');
  content.className = 'moss-settings-content';
  const section = document.createElement('div');
  section.className = 'moss-settings-section';
  const header = document.createElement('div');
  header.className = 'moss-settings-section-header';
  const h2 = document.createElement('h2');
  h2.className = 'moss-settings-section-title';
  h2.textContent = 'Bluesky';
  header.appendChild(h2);
  section.append(header);
  const fields = document.createElement('div');
  new SchemaFieldRenderer({ pluginName: 'bluesky' }).render(fields, config);
  section.appendChild(fields);
  content.appendChild(section);
  overlay.appendChild(content);
  document.body.appendChild(overlay);
}

function recoveryRows(copies: ReceiptCopy[], onAdopt?: (channel: string, url: string) => Promise<string | null>): void {
  preview('/');
  chips(postChips({ bluesky: 'attention', mastodon: 'off', x: 'off', matters: 'off', email: 'off' }));
  openReceipt(receipt({ copies: { kind: 'new', copies, post: 'notes/a.md' } }), false, onAdopt);
}

const adopting = (err: string | null) => () => {
  recoveryRows([{ channel: 'mastodon', name: 'Mastodon', state: 'uncertain' }, { channel: 'bluesky', name: 'Bluesky', state: 'posted', url: BSKY }], async () => err);
  const it = document.querySelector<HTMLButtonElement>('[data-row="copy-mastodon"] [data-action="adopt"]')!;
  it.click();
  if (err) {
    const input = document.querySelector<HTMLInputElement>('.receipt-copy-adopt input')!;
    input.value = 'https://example.com/a';
    document.querySelector<HTMLFormElement>('.receipt-copy-adopt')!.requestSubmit();
  }
};

Object.assign(SCENES, {
  'k1-from-folder'() { chipWhy('pending', 'folder'); },
  'k2-left-out'() { chipWhy('off', 'left-out'); },
  'k3-this-post'() { chipWhy('pending', 'post'); },
  'k4-live-before'() { chipWhy('off', 'live-before'); },
  // Each state on a real logo: selected and waiting, selected and done, failed, not selected.
  'k7-states'() {
    preview('/');
    chips(postChips({ bluesky: 'pending', mastodon: 'current', x: 'attention', matters: 'off', email: 'off' }));
  },
  's1-account'() { settingsPage(false); },
  'r1-refusal'() {
    recoveryRows([
      { channel: 'bluesky', name: 'Bluesky', state: 'failed', cause: 'content', message: 'The post has more than 300 characters and no break to split it at' },
      { channel: 'mastodon', name: 'Mastodon', state: 'failed', cause: 'auth', message: 'The app password was revoked' },
      { channel: 'matters', name: 'Matters', state: 'uncertain' },
    ]);
  },
  'r2-adopt': adopting(null),
  'r3-wrong-host': adopting('That address isn’t on mastodon.social'),
  'r4-skipped'() {
    recoveryRows([
      { channel: 'bluesky', name: 'Bluesky', state: 'skipped' },
      { channel: 'mastodon', name: 'Mastodon', state: 'posted', url: MASTO, unrecorded: true },
    ]);
  },
  // The row as the app builds it from a run's answer, so the words are the shipped ones.
  'r5-other-account'() {
    recoveryRows([
      copyFromSent('bluesky', 'Bluesky', [{ source_path: 'notes/a.md', channel: 'bluesky', outcome: 'held', why: 'other_account', reason: 'posted from another account. Sign in to that account.' }], 'notes/a.md'),
      { channel: 'mastodon', name: 'Mastodon', state: 'posted', url: MASTO },
    ]);
  },
});

Object.assign(SCENES, JOURNEY);

function scene(name: string, origin?: string, composer?: string): void {
  if (origin) siteOrigin = origin;
  if (composer) composerOrigin = composer;
  protoStyles();
  SCENES[name]();
}

initTooltips();
(window as unknown as { proto: unknown }).proto = { scene, setTheme, names: Object.keys(SCENES) };
