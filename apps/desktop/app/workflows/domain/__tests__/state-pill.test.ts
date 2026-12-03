/**
 * The state pill — the dot + word that rides the domain's own line.
 *
 * Every assertion below traces to the hierarchy
 * rule and its one-elaboration-at-a-time rule. Markup trivia is
 * deliberately not tested; the rules are.
 */

import { describe, it, expect } from 'vitest';
import { renderStatePill, renderStatePillForPanel } from '../state-pill';
import type { StateModel } from '../types';

/** Parse the fragment so assertions read against the DOM, not against strings. */
function parse(html: string): HTMLElement | null {
  const host = document.createElement('div');
  host.innerHTML = html;
  return host.firstElementChild as HTMLElement | null;
}

const connected: StateModel = {
  tone: 'ok',
  label: 'Connected',
  detail: 'finishing acceleration',
};

describe('renderStatePill', () => {
  it('renders one inline element, so it can ride the pill row rather than start a row of its own', () => {
    const host = document.createElement('div');
    host.innerHTML = renderStatePill(connected);
    // Hierarchy: the state sits beside the pill. One node, and it is a <span> —
    // a block-level wrapper is what made "Connected" read as the ledger's first
    // entry in the rejected draft.
    expect(host.children).toHaveLength(1);
    expect(host.firstElementChild?.tagName).toBe('SPAN');
  });

  it('says nothing at all when there is no state (the empty domain row)', () => {
    expect(renderStatePill(undefined)).toBe('');
  });

  it('shows the detail phrase, in its own element, when nothing else elaborates the state', () => {
    const el = parse(renderStatePill(connected));
    expect(el?.querySelector('.moss-domain-state-detail')?.textContent).toBe(
      'finishing acceleration',
    );
    // Truncation needs the phrase separate from the label, never concatenated in:
    // the ellipsis rule has to have something of its own to hang on.
    expect(el?.querySelector('.moss-domain-state-label')?.textContent).toBe('Connected');
  });

  it('suppresses the detail phrase while a ledger is open — one elaboration at a time', () => {
    const el = parse(renderStatePill(connected, { hasLedger: true }));
    expect(el?.querySelector('.moss-domain-state-detail')).toBeNull();
    // The state word itself stays: the ledger replaces the phrase, not the state.
    expect(el?.querySelector('.moss-domain-state-label')?.textContent).toBe('Connected');
  });

  it('drops the detail at rest — a settled state is furniture, not news', () => {
    const el = parse(renderStatePill(connected, { resting: true }));
    expect(el?.querySelector('.moss-domain-state-detail')).toBeNull();
    expect(el?.querySelector('.moss-domain-state-label')?.textContent).toBe('Connected');
  });

  it('puts the resting facts on the dot as data-tooltip, never title', () => {
    const hover = 'Served from the edge · checked 4 minutes ago';
    const el = parse(renderStatePill({ tone: 'ok', label: 'Live' }, { resting: true, hover }));
    expect(el?.getAttribute('data-tooltip')).toBe(hover);
    // A native title would paint an OS bubble that ignores moss's tokens.
    expect(renderStatePill({ tone: 'ok', label: 'Live' }, { hover })).not.toContain('title=');
  });

  it('carries no tooltip when there are no facts to offer on demand', () => {
    const el = parse(renderStatePill(connected));
    expect(el?.hasAttribute('data-tooltip')).toBe(false);
  });

  it.each(['pending', 'ok', 'warn'] as const)(
    'gives the %s tone its own class on both the row and the dot',
    (tone) => {
      const el = parse(renderStatePill({ tone, label: 'x' }));
      // Three tones, one class each: pending is a hollow ring, ok a filled
      // accent, warn a filled muted — all decided in CSS off these classes.
      expect(el?.classList.contains(`moss-domain-state--${tone}`)).toBe(true);
      expect(
        el?.querySelector('.moss-domain-dot')?.classList.contains(`moss-domain-dot--${tone}`),
      ).toBe(true);
    },
  );

  it('escapes every interpolated string', () => {
    const html = renderStatePill(
      { tone: 'ok', label: '<b>Live</b>', detail: 'a & "b"' },
      { hover: '" onmouseover="alert(1)' },
    );
    expect(html).not.toContain('<b>');
    expect(html).toContain('&lt;b&gt;');
    expect(html).toContain('&amp;');
    const el = parse(html);
    expect(el?.getAttribute('onmouseover')).toBeNull();
    expect(el?.getAttribute('data-tooltip')).toBe('" onmouseover="alert(1)');
    expect(el?.querySelector('.moss-domain-state-detail')?.textContent).toBe('a & "b"');
  });
});

describe('renderStatePillForPanel', () => {
  it('derives the ledger suppression itself, so no caller can get it wrong', () => {
    const withLedger = renderStatePillForPanel({
      state: connected,
      resting: false,
      ledger: { steps: [{ label: 'Cloudflare hostname created', state: 'done', at: '2:44 pm' }] },
    });
    expect(withLedger).not.toContain('moss-domain-state-detail');

    const withoutLedger = renderStatePillForPanel({ state: connected, resting: false });
    expect(withoutLedger).toContain('moss-domain-state-detail');
  });

  it('renders the resting panel as the same row with less in it', () => {
    const resting = parse(
      renderStatePillForPanel({
        state: { tone: 'ok', label: 'Live' },
        resting: true,
        hover: 'Served by GitHub Pages · checked a minute ago',
      }),
    );
    const busy = parse(renderStatePillForPanel({ state: connected, resting: false }));
    // Same construction — the eye finds the state in the same place either way.
    expect(resting?.className).toBe(busy?.className);
    expect(resting?.querySelector('.moss-domain-dot')).not.toBeNull();
    expect(resting?.querySelector('.moss-domain-state-detail')).toBeNull();
  });
});
