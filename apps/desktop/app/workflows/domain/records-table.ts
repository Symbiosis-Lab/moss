/**
 * The instruction block — what the user has to add, and where.
 *
 * It renders whatever `DnsTarget` a deployer supplies: moss hosting's single
 * apex A record, GitHub Pages' four A records plus a `www` CNAME, the three
 * acceleration records. Nothing in here knows about moss hosting specifically —
 * every word it prints comes out of the `RecordsModel` it is handed.
 *
 * Rules enforced at render level by `tests/render-gates/app/domain-row.spec.ts`.
 *
 * SAY WHERE, AND FIND OUT RATHER THAN GUESS. "Add this where you manage
 * example.com" is not merely vague, it is frequently wrong: records go wherever
 * the NAMESERVERS point, and a domain bought at Namecheap with DNS at
 * Cloudflare is ordinary. So the heading names the discovered DNS host; failing
 * that it prints the nameservers, which is always true; failing that it says
 * "wherever {host}'s nameservers point". The word "registrar" never appears —
 * naming the registrar is the exact bug this block exists to avoid.
 *
 * MIRROR THE DESTINATION'S VOCABULARY, DO NOT IMPROVE ON IT. The user's task
 * here is transcription: read this, go to another screen, match the fields.
 * Friendlier labels ("Record kind", "Points at") make matching harder. The
 * columns are therefore Type / Host / Value — the plurality choice among
 * registrars, since the industry has no shared wording (Namecheap and Porkbun
 * say Host, GoDaddy and Cloudflare say Name; the value is Value, Data, Answer
 * or Content depending where you land).
 *
 * THE TWO WARNINGS LIVE ON THE COLUMN HEADERS. What `@` means, that a subdomain
 * goes in bare (`www`, never `www.example.com` — which silently produces
 * `www.example.com.example.com`), and the synonym list are all real, and as
 * standing text they were two lines of small print above a three-line table. As
 * help-on-hover they cost nothing until asked for.
 *
 * CHIPS ARE COPYABLE, BARE TEXT IS NOT, AND THAT CONTRAST IS THE INSTRUCTION.
 * Five "Copy" buttons in one small block is five repetitions of a word the user
 * must read before they can ignore it, so there are none. A short label (`@`,
 * `www`) stays bare text — it is typed, not copied, and a chip around one
 * character is noise; longer names and every value are chips. The difference is
 * visible in one glance rather than only on hover, which matters because a
 * hover-only affordance does not exist on a first look. On click the chip reads
 * "Copied" IN PLACE for a beat: the feedback lands on the thing acted upon, not
 * in a corner of the window.
 *
 * A long value may wrap inside its chip. That is deliberate — it was
 * unacceptable while the value was bare text to transcribe (`...dcv.clo` /
 * `udflare.com` across two lines) and is harmless once the chip is the copy
 * control rather than something to read character by character.
 *
 * The CSS lives with the rest of the domain primitives in
 * `@symbiosis-lab/moss-ui/ui/styles/shared/primitives.css`.
 */

import type { DnsRow, RecordsModel } from './types';

/** Local escape — `workflows/domain/` may not import from `settings/`. */
const esc = (s: string): string =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/**
 * A name this short is typed, not copied, so it stays bare text and lets the
 * chips beside it read as objects. `@` and `www` are the whole of the set in
 * practice; `_acme-challenge.www` is not.
 */
const BARE_NAME_MAX = 4;

/** Column headers, in the destination's words. Not ours to improve. */
const COLUMN_LABELS = { type: 'Type', name: 'Host', value: 'Value' } as const;

/** The `Value` column's synonyms, as help-on-hover. */
const VALUE_HELP = 'Some providers label this column Answer, Content, Data or Points to.';

/** The `Host` column's help: what `@` is, and the bare-subdomain trap. */
const hostHelp = (host: string): string =>
  `@ means ${host} itself. A subdomain goes in on its own — www, not www.${host}. ` +
  `Some providers label this column Name.`;

/** What the chip says while it is confirming, in place. */
const COPIED_LABEL = 'Copied';

/** How long the confirmation stands before the chip returns to its value. */
export const COPIED_MS = 1100;

/**
 * Where the records go.
 *
 * Three answers in preference order, and all three are true statements — the
 * fallback prints the nameservers rather than guessing at "your registrar".
 */
function headingHtml(r: RecordsModel, host: string): string {
  if (r.provider) return `DNS settings at ${esc(r.provider)}`;
  if (r.nameservers?.length) {
    return (
      `DNS settings — ${esc(host)} is served by ` +
      `<span class="moss-domain-dns-ns">${r.nameservers.map(esc).join(', ')}</span>`
    );
  }
  return `DNS settings — wherever ${esc(host)}'s nameservers point`;
}

/**
 * The provider's own manual-DNS screen.
 *
 * Only rendered when the provider supplied a URL, and only for `https:` — this
 * string arrives from a network lookup (the Domain Connect settings endpoint),
 * so a `javascript:` href would be a remotely supplied script in our window.
 *
 * `data-domain-action="open-provider"` is the caller's hook, and it is not
 * decoration: `target="_blank"` alone does nothing useful in a Tauri webview,
 * so the owning view has to intercept the click and hand the href to
 * `plugin-opener` (the pattern `settings/sections/deployment.ts` already uses
 * for `open-deployed-host`). This module cannot do that itself — it may not
 * import `@tauri-apps/*` — so it must at least be addressable.
 */
function providerLinkHtml(r: RecordsModel): string {
  if (!r.provider || r.autoSetupUrl || !r.providerUrl) return '';
  if (!/^https:\/\//i.test(r.providerUrl)) return '';
  return (
    `<a class="moss-link--subtle" data-domain-action="open-provider" ` +
    `href="${esc(r.providerUrl)}" target="_blank" rel="noreferrer">Open ${esc(r.provider)}</a>`
  );
}

/** A copyable token. The border and surface are what say "click me". */
function chipHtml(text: string): string {
  return `<button class="moss-domain-chip" type="button" data-copy="${esc(text)}">${esc(text)}</button>`;
}

function rowHtml(row: DnsRow): string {
  const name =
    row.name.length > BARE_NAME_MAX
      ? chipHtml(row.name)
      : `<span class="moss-domain-dns-name">${esc(row.name)}</span>`;
  return (
    `<div class="moss-domain-dns-row">` +
    `<span class="moss-domain-dns-type">${esc(row.type)}</span>` +
    name +
    chipHtml(row.value) +
    `</div>`
  );
}

/**
 * Render the instruction block.
 *
 * `host` is the domain being set up: it appears in the fallback headings and in
 * the `Host` column's help, which is the one place `www.{host}` is named — as
 * the mistake to avoid.
 *
 * With no rows and no one-click setup there is no instruction to give, so
 * nothing is drawn rather than an empty table with headers over it.
 */
export function renderRecordsTable(records: RecordsModel, host: string): string {
  // `https:` only — the URL is built from a host named in a DNS record, so a
  // `javascript:` one would be remotely supplied script in our own window.
  // Rejecting it here rather than at the click means a rejected URL leaves no
  // button behind, so nothing on screen is inert.
  const autoUrl = records.autoSetupUrl?.startsWith('https://') ? records.autoSetupUrl : undefined;

  if (records.rows.length === 0 && !autoUrl) return '';

  // Domain Connect: the ~20 providers that implement it (GoDaddy, IONOS,
  // Cloudflare, Squarespace, WordPress.com, Plesk — ~35% of the .com zone) can
  // apply the records themselves once the user signs in and approves. Where
  // that exists the table is the fallback, not the instruction — hence the "or".
  // "or add them by hand" names the table below it, so it is only true when
  // there IS a table — a deployer that offers one-click setup and no rows would
  // otherwise offer a hand alternative that is not on screen.
  //
  // The destination rides on the button, the same way the provider link carries
  // its own href: this module may not open a URL (no `@tauri-apps/*` here), so
  // the owning view intercepts the click and needs somewhere to read it from.
  const auto = autoUrl
    ? `<div class="moss-domain-dns-auto">` +
      `<button class="moss-domain-action-btn moss-domain-action-btn--go" type="button" ` +
      `data-domain-action="auto-setup" data-domain-apply="${esc(autoUrl)}">Login and setup</button>` +
      `</div>` +
      (records.rows.length > 0 ? `<div class="moss-domain-dns-or">or add them by hand</div>` : '')
    : '';

  const table =
    records.rows.length > 0
      ? `<div class="moss-domain-dns-cols">` +
        `<span>${COLUMN_LABELS.type}</span>` +
        `<span class="moss-domain-dns-help" data-tooltip-position="top" data-tooltip="${esc(hostHelp(host))}">${COLUMN_LABELS.name}</span>` +
        `<span class="moss-domain-dns-help" data-tooltip-position="top" data-tooltip="${esc(VALUE_HELP)}">${COLUMN_LABELS.value}</span>` +
        `</div>` +
        records.rows.map(rowHtml).join('')
      : '';

  // Only where the deployer's flow needs a sentence the rows cannot say.
  const note = records.note ? `<div class="moss-domain-dns-note">${esc(records.note)}</div>` : '';

  return (
    `<div class="moss-domain-dns">` +
    `<div class="moss-domain-dns-heading"><span>${headingHtml(records, host)}</span>` +
    providerLinkHtml(records) +
    `</div>` +
    auto +
    table +
    note +
    `</div>`
  );
}

/**
 * Wire the chips inside `root` to copy on click.
 *
 * The clipboard itself is the caller's business — `navigator.clipboard` is not
 * reachable from a jsdom test and is not this module's concern. Delegated from
 * `root`, so re-rendering the block does not need re-wiring.
 *
 * Returns a teardown that removes the listener, cancels any pending revert, and
 * puts every mid-confirmation chip back to its value — otherwise a chip could
 * be left reading "Copied" forever after the panel is replaced.
 */
export function wireRecordChips(
  root: HTMLElement,
  copy: (text: string) => Promise<void> | void,
): () => void {
  const pending = new Map<HTMLButtonElement, ReturnType<typeof setTimeout>>();

  const restore = (chip: HTMLButtonElement): void => {
    chip.textContent = chip.dataset.copy ?? '';
    chip.classList.remove('is-copied');
  };

  const onClick = (e: Event): void => {
    const chip = (e.target as HTMLElement | null)?.closest<HTMLButtonElement>('.moss-domain-chip');
    if (!chip || !root.contains(chip)) return;
    const value = chip.dataset.copy ?? '';

    // Fire and forget: a clipboard rejection must not swallow the click, and the
    // confirmation is about the click, not about the platform.
    void Promise.resolve(copy(value)).catch(() => {});

    // Feedback in place, on the thing acted upon.
    const already = pending.get(chip);
    if (already !== undefined) clearTimeout(already);
    chip.textContent = COPIED_LABEL;
    chip.classList.add('is-copied');
    pending.set(
      chip,
      setTimeout(() => {
        pending.delete(chip);
        restore(chip);
      }, COPIED_MS),
    );
  };

  root.addEventListener('click', onClick);
  return () => {
    root.removeEventListener('click', onClick);
    for (const [chip, timer] of pending) {
      clearTimeout(timer);
      restore(chip);
    }
    pending.clear();
  };
}
