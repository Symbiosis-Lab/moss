/**
 * The instruction block.
 *
 * Every assertion below traces to a design decision: where the
 * records go and what that heading may never say, the destination's vocabulary
 * on the columns, and the chip/bare-text contrast that carries the copy
 * instruction without stating it.
 */

import { describe, it, expect, vi, afterEach } from 'vitest';
import { renderRecordsTable, wireRecordChips, COPIED_MS } from '../records-table';
import type { RecordsModel } from '../types';

function mount(html: string): HTMLElement {
  const host = document.createElement('div');
  host.innerHTML = html;
  document.body.appendChild(host);
  return host;
}

afterEach(() => {
  document.body.innerHTML = '';
  vi.useRealTimers();
});

/** A link as seta signs it. */
const APPLY_URL =
  'https://dcc.godaddy.com/v2/domainTemplates/providers/mosspub.com/services/website/apply?domain=example.com&sig=abc';

/** The three acceleration records, DNS at Cloudflare. */
const ACCEL: RecordsModel = {
  provider: 'Cloudflare',
  autoSetupUrl: APPLY_URL,
  rows: [
    { type: 'CNAME', name: 'www', value: 'sites.mosspub.com' },
    { type: 'CNAME', name: '_acme-challenge.www', value: 'a7f3c9e1b2.dcv.cloudflare.com' },
    { type: 'TXT', name: '_cf-custom-hostname.www', value: '00000000-0000-4000-8000-000000000000' },
  ],
};

/** Another deployer's records, and nobody identified the DNS host. */
const PAGES: RecordsModel = {
  nameservers: ['ns1.dreamhost.com', 'ns2.dreamhost.com'],
  rows: [
    { type: 'A', name: '@', value: '185.199.108.153' },
    { type: 'CNAME', name: 'www', value: 'user.example' },
  ],
  note: 'GitHub Pages issues the certificate once these resolve.',
};

describe('renderRecordsTable — where the records go', () => {
  it('names the discovered DNS host when there is one', () => {
    const el = mount(renderRecordsTable(ACCEL, 'example.com'));
    expect(el.querySelector('.moss-domain-dns-heading')!.textContent).toContain(
      'DNS settings at Cloudflare',
    );
  });

  it('prints the nameservers when nobody was identified — always true, never a guess', () => {
    const el = mount(renderRecordsTable(PAGES, 'example.com'));
    const heading = el.querySelector('.moss-domain-dns-heading')!;
    expect(heading.textContent).toContain('example.com is served by');
    expect(heading.querySelector('.moss-domain-dns-ns')!.textContent).toBe(
      'ns1.dreamhost.com, ns2.dreamhost.com',
    );
  });

  it("falls back to wherever the nameservers point when even those are unknown", () => {
    const el = mount(renderRecordsTable({ rows: PAGES.rows }, 'example.com'));
    expect(el.querySelector('.moss-domain-dns-heading')!.textContent).toContain(
      "wherever example.com's nameservers point",
    );
  });

  it('never says "registrar" — records go where the nameservers point, and the registrar often is not the DNS host', () => {
    for (const model of [ACCEL, PAGES, { rows: PAGES.rows }]) {
      const el = mount(renderRecordsTable(model, 'example.com'));
      expect(el.textContent!.toLowerCase()).not.toContain('registrar');
    }
  });
});

describe('renderRecordsTable — the destination\'s vocabulary', () => {
  it('labels the columns Type / Host / Value, the plurality choice among registrars', () => {
    // The task is transcription: friendlier labels make matching harder.
    const el = mount(renderRecordsTable(PAGES, 'example.com'));
    const cols = [...el.querySelector('.moss-domain-dns-cols')!.children].map((c) => c.textContent);
    expect(cols).toEqual(['Type', 'Host', 'Value']);
  });

  it('carries the @ meaning and the bare-subdomain trap on the Host header, as help-on-hover', () => {
    // Standing text, this was two lines of small print above a three-line table.
    const el = mount(renderRecordsTable(PAGES, 'example.com'));
    const help = [...el.querySelectorAll('.moss-domain-dns-help')];
    const host = help.find((h) => h.textContent === 'Host')!;
    expect(host.getAttribute('data-tooltip')).toBe(
      '@ means example.com itself. A subdomain goes in on its own — www, not www.example.com. ' +
        'Some providers label this column Name.',
    );
    // The one place www.{host} appears is as the mistake, not as standing text.
    expect(el.textContent).not.toContain('www.example.com');
  });

  it('carries the value-column synonyms on the Value header', () => {
    const el = mount(renderRecordsTable(PAGES, 'example.com'));
    const value = [...el.querySelectorAll('.moss-domain-dns-help')].find(
      (h) => h.textContent === 'Value',
    )!;
    expect(value.getAttribute('data-tooltip')).toBe(
      'Some providers label this column Answer, Content, Data or Points to.',
    );
  });

  it('uses data-tooltip and never the native title attribute', () => {
    const el = mount(renderRecordsTable(ACCEL, 'example.com'));
    expect(el.querySelectorAll('[title]')).toHaveLength(0);
  });
});

describe('renderRecordsTable — chips are copyable, bare text is not', () => {
  it('emits no per-row copy control — the contrast IS the instruction', () => {
    const el = mount(renderRecordsTable(PAGES, 'example.com'));
    expect(el.textContent!.toLowerCase()).not.toContain('copy');
    // Two rows, two values, and one name long enough to be a chip: none.
    expect(el.querySelectorAll('button')).toHaveLength(2);
  });

  it('leaves a short name as bare text and makes a long one a chip', () => {
    const el = mount(renderRecordsTable(ACCEL, 'example.com'));
    const rows = [...el.querySelectorAll('.moss-domain-dns-row')];
    // "www" is typed, not copied; a chip around it would be noise.
    expect(rows[0].querySelector('.moss-domain-dns-name')!.textContent).toBe('www');
    expect(rows[0].querySelectorAll('.moss-domain-chip')).toHaveLength(1);
    // "_acme-challenge.www" is nobody's idea of something to type.
    expect(rows[1].querySelector('.moss-domain-dns-name')).toBeNull();
    expect(rows[1].querySelectorAll('.moss-domain-chip')).toHaveLength(2);
  });

  it('makes every value a chip, whatever its length', () => {
    const el = mount(renderRecordsTable(PAGES, 'example.com'));
    const values = [...el.querySelectorAll('.moss-domain-dns-row')].map(
      (r) => r.lastElementChild as HTMLElement,
    );
    expect(values.map((v) => v.className)).toEqual(['moss-domain-chip', 'moss-domain-chip']);
    expect(values.map((v) => v.textContent)).toEqual(['185.199.108.153', 'user.example']);
  });

  it('gives every chip a button type, so it never submits a surrounding form', () => {
    const el = mount(renderRecordsTable(ACCEL, 'example.com'));
    for (const chip of el.querySelectorAll('.moss-domain-chip')) {
      expect(chip.tagName).toBe('BUTTON');
      expect(chip.getAttribute('type')).toBe('button');
    }
  });
});

describe('renderRecordsTable — one-click setup and the provider link', () => {
  it('offers the Domain Connect button with the table demoted to "or add them by hand"', () => {
    const el = mount(renderRecordsTable(ACCEL, 'example.com'));
    expect(el.querySelector('[data-domain-action="auto-setup"]')).not.toBeNull();
    expect(el.querySelector('.moss-domain-dns-or')!.textContent).toBe('or add them by hand');
    // Above the table: the button is the instruction, the rows are the fallback.
    const kids = [...el.querySelector('.moss-domain-dns')!.children].map((c) => c.className);
    expect(kids.indexOf('moss-domain-dns-or')).toBeLessThan(kids.indexOf('moss-domain-dns-cols'));
  });

  it('carries its destination on the button, so a repaint cannot separate them', () => {
    const el = mount(renderRecordsTable(ACCEL, 'example.com'));
    const btn = el.querySelector('[data-domain-action="auto-setup"]')!;
    expect(btn.getAttribute('data-domain-apply')).toBe(APPLY_URL);
  });

  it('draws no button at all for a non-https apply URL, rather than an inert one', () => {
    // The URL is built from a host named in a `_domainconnect` TXT record, so
    // it is remote input. Refusing it at render leaves nothing on screen to
    // click — a button that silently does nothing is the worse failure.
    const el = mount(
      renderRecordsTable({ ...ACCEL, autoSetupUrl: 'javascript:alert(1)' }, 'example.com'),
    );
    expect(el.querySelector('[data-domain-action="auto-setup"]')).toBeNull();
    expect(el.querySelector('.moss-domain-dns-or')).toBeNull();
    // The records survive — they are how the user finishes without the button.
    expect(el.querySelectorAll('.moss-domain-dns-row')).toHaveLength(ACCEL.rows.length);
  });

  it('drops "or add them by hand" when there is no table to add them to', () => {
    const el = mount(renderRecordsTable({ provider: 'GoDaddy', autoSetupUrl: APPLY_URL, rows: [] }, 'example.com'));
    expect(el.querySelector('[data-domain-action="auto-setup"]')).not.toBeNull();
    expect(el.querySelector('.moss-domain-dns-or')).toBeNull();
  });

  it('links to the provider\'s own DNS screen only when auto-setup is unavailable and a URL was supplied', () => {
    const known = { provider: 'Cloudflare', rows: PAGES.rows };
    expect(mount(renderRecordsTable(known, 'example.com')).querySelector('a')).toBeNull();

    const el = mount(
      renderRecordsTable({ ...known, providerUrl: 'https://dash.cloudflare.com/dns' }, 'example.com'),
    );
    const link = el.querySelector('a.moss-link--subtle') as HTMLAnchorElement;
    expect(link.textContent).toBe('Open Cloudflare');
    expect(link.getAttribute('href')).toBe('https://dash.cloudflare.com/dns');
    // target="_blank" does nothing on its own inside a Tauri webview, so the
    // owning view has to intercept this and hand the href to plugin-opener.
    // Without a hook it could not find the link to intercept.
    expect(link.getAttribute('data-domain-action')).toBe('open-provider');

    // Auto-setup wins: one destination, not two.
    expect(
      mount(
        renderRecordsTable(
          { ...known, autoSetupUrl: APPLY_URL, providerUrl: 'https://dash.cloudflare.com/dns' },
          'example.com',
        ),
      ).querySelector('a'),
    ).toBeNull();
  });

  it('refuses a non-https provider URL — it arrives from a network lookup', () => {
    const el = mount(
      renderRecordsTable(
        { provider: 'Evil', providerUrl: 'javascript:alert(1)', rows: PAGES.rows },
        'example.com',
      ),
    );
    expect(el.querySelector('a')).toBeNull();
  });
});

describe('renderRecordsTable — nothing to instruct', () => {
  it('draws nothing when there are no rows and no one-click setup', () => {
    expect(renderRecordsTable({ provider: 'Cloudflare', rows: [] }, 'example.com')).toBe('');
  });

  it('renders the note only when the deployer supplied one', () => {
    expect(mount(renderRecordsTable(PAGES, 'example.com')).querySelector('.moss-domain-dns-note')!
      .textContent).toBe('GitHub Pages issues the certificate once these resolve.');
    expect(
      mount(renderRecordsTable(ACCEL, 'example.com')).querySelector('.moss-domain-dns-note'),
    ).toBeNull();
  });

  it('escapes every interpolated field', () => {
    const el = mount(
      renderRecordsTable(
        {
          provider: '<img src=x onerror=alert(1)>',
          nameservers: ['<b>ns</b>'],
          note: 'a "quoted" & <script>bad</script>',
          rows: [{ type: 'TXT', name: '"><script>x</script>', value: '<b>v</b>' }],
        },
        '<i>example.com</i>',
      ),
    );
    expect(el.querySelectorAll('img, b, i, script')).toHaveLength(0);
    expect(el.querySelector('.moss-domain-dns-note')!.textContent).toBe(
      'a "quoted" & <script>bad</script>',
    );
    expect((el.querySelector('.moss-domain-chip') as HTMLElement).dataset.copy).toBe(
      '"><script>x</script>',
    );

    // The nameserver fallback is a separate branch — `provider` shadows it
    // above, so it needs its own render or its escaping is never exercised.
    const ns = mount(
      renderRecordsTable(
        { nameservers: ['<b>ns1</b>', 'ns2"onmouseover=x'], rows: PAGES.rows },
        'example.com',
      ),
    );
    expect(ns.querySelectorAll('b')).toHaveLength(0);
    expect(ns.querySelector('.moss-domain-dns-ns')!.textContent).toBe(
      '<b>ns1</b>, ns2"onmouseover=x',
    );
  });
});

describe('wireRecordChips — the confirmation lands on the thing acted upon', () => {
  function wired(model: RecordsModel = ACCEL) {
    const root = mount(renderRecordsTable(model, 'example.com'));
    const copied: string[] = [];
    const teardown = wireRecordChips(root, (t) => {
      copied.push(t);
    });
    return { root, copied, teardown };
  }

  it('copies the chip\'s value, not its rendered label', () => {
    const { root, copied } = wired();
    const chips = [...root.querySelectorAll<HTMLButtonElement>('.moss-domain-chip')];
    chips[0].click(); // "_acme-challenge.www" is chip 1; chip 0 is the www CNAME value
    expect(copied).toEqual(['sites.mosspub.com']);
  });

  it('reads "Copied" in place and reverts after a beat', () => {
    vi.useFakeTimers();
    const { root } = wired();
    const chip = root.querySelector<HTMLButtonElement>('.moss-domain-chip')!;
    chip.click();
    expect(chip.textContent).toBe('Copied');
    expect(chip.classList.contains('is-copied')).toBe(true);
    vi.advanceTimersByTime(COPIED_MS - 1);
    expect(chip.textContent).toBe('Copied');
    vi.advanceTimersByTime(1);
    expect(chip.textContent).toBe('sites.mosspub.com');
    expect(chip.classList.contains('is-copied')).toBe(false);
  });

  it('restarts the beat on a second click rather than reverting mid-confirmation', () => {
    vi.useFakeTimers();
    const { root, copied } = wired();
    const chip = root.querySelector<HTMLButtonElement>('.moss-domain-chip')!;
    chip.click();
    vi.advanceTimersByTime(COPIED_MS - 10);
    chip.click();
    vi.advanceTimersByTime(20);
    expect(chip.textContent).toBe('Copied');
    expect(copied).toHaveLength(2);
    vi.advanceTimersByTime(COPIED_MS);
    expect(chip.textContent).toBe('sites.mosspub.com');
  });

  it('confirms even when the clipboard rejects — the beat is about the click', () => {
    const root = mount(renderRecordsTable(ACCEL, 'example.com'));
    wireRecordChips(root, () => Promise.reject(new Error('denied')));
    const chip = root.querySelector<HTMLButtonElement>('.moss-domain-chip')!;
    expect(() => chip.click()).not.toThrow();
    expect(chip.textContent).toBe('Copied');
  });

  it('ignores clicks on bare text — only chips are copyable', () => {
    const { root, copied } = wired();
    (root.querySelector('.moss-domain-dns-name') as HTMLElement).click();
    (root.querySelector('.moss-domain-dns-type') as HTMLElement).click();
    (root.querySelector('.moss-domain-dns-help') as HTMLElement).click();
    expect(copied).toEqual([]);
  });

  it('teardown stops copying and leaves no chip stuck reading "Copied"', () => {
    vi.useFakeTimers();
    const { root, copied, teardown } = wired();
    const chip = root.querySelector<HTMLButtonElement>('.moss-domain-chip')!;
    chip.click();
    teardown();
    expect(chip.textContent).toBe('sites.mosspub.com');
    chip.click();
    expect(copied).toHaveLength(1);
  });
});
