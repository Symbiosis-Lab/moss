/**
 * The freshness stamp — the recheck control.
 *
 * Every assertion traces to the design rule that the
 * freshness stamp is the recheck control. The wording
 * cases are the expected strings, panel by panel.
 */

import { describe, it, expect } from 'vitest';
import { renderStamp, freshnessLabel } from '../stamp';

function parse(html: string): HTMLElement | null {
  const host = document.createElement('div');
  host.innerHTML = html;
  return host.firstElementChild as HTMLElement | null;
}

/** UNIX SECONDS, as the Rust probe returns them. */
const NOW = 1_760_000_000;
const ago = (seconds: number) => NOW - seconds;

describe('renderStamp', () => {
  it('is one button, not a caption — the thing that says how stale the answer is refreshes it', () => {
    const host = document.createElement('div');
    host.innerHTML = renderStamp('checked 30 seconds ago');
    // One node, so the ledger can foot itself with it.
    expect(host.children).toHaveLength(1);
    const el = host.firstElementChild!;
    expect(el.tagName).toBe('BUTTON');
    // type=button, or it submits the settings form it sits inside.
    expect(el.getAttribute('type')).toBe('button');
    expect(el.textContent).toBe('checked 30 seconds ago');
  });

  it('is the same control in the warn tone — only its name changes', () => {
    // No separate "Check now" chrome standing beside the real content: the
    // element, the tag and the class are identical.
    const warn = parse(renderStamp('Check now'))!;
    const pending = parse(renderStamp('checked 30 seconds ago'))!;
    expect(warn.tagName).toBe(pending.tagName);
    expect(warn.className).toBe(pending.className);
    expect(warn.textContent).toBe('Check now');
  });

  it('renders nothing when there is nothing to say', () => {
    expect(renderStamp('')).toBe('');
    expect(renderStamp('   ')).toBe('');
  });

  it('escapes the label', () => {
    const html = renderStamp('<img src=x onerror="alert(1)"> & "y"');
    expect(html).not.toContain('<img');
    expect(html).toContain('&amp;');
    expect(parse(html)?.querySelector('img')).toBeNull();
  });
});

describe('freshnessLabel', () => {
  it.each([
    [8, 'checked 8 seconds ago'],
    [30, 'checked 30 seconds ago'],
    [59, 'checked 59 seconds ago'],
  ])('under a minute it counts seconds: %i -> %s', (seconds, expected) => {
    // These strings are the panels' wording.
    expect(freshnessLabel(ago(seconds), NOW, 'pending')).toBe(expected);
  });

  it('says "a minute ago", not "1 minute ago", at exactly one minute', () => {
    // On hover: "Served by GitHub Pages · checked a minute ago".
    expect(freshnessLabel(ago(60), NOW, 'ok')).toBe('checked a minute ago');
    expect(freshnessLabel(ago(119), NOW, 'ok')).toBe('checked a minute ago');
  });

  it.each([
    [120, 'checked 2 minutes ago'],
    [4 * 60, 'checked 4 minutes ago'],
    [59 * 60 + 59, 'checked 59 minutes ago'],
  ])('counts minutes up to the hour: %i -> %s', (seconds, expected) => {
    expect(freshnessLabel(ago(seconds), NOW, 'ok')).toBe(expected);
  });

  it('carries the same word-for-one register into hours and days', () => {
    expect(freshnessLabel(ago(3600), NOW, 'ok')).toBe('checked an hour ago');
    expect(freshnessLabel(ago(5 * 3600), NOW, 'ok')).toBe('checked 5 hours ago');
    expect(freshnessLabel(ago(86400), NOW, 'ok')).toBe('checked a day ago');
    expect(freshnessLabel(ago(3 * 86400), NOW, 'ok')).toBe('checked 3 days ago');
  });

  it('labels itself "Check now" in the warn tone, whatever the timestamp says', () => {
    // The one moment the user is hunting for the control rather than reading
    // the timestamp: the site is not answering.
    expect(freshnessLabel(ago(20), NOW, 'warn')).toBe('Check now');
    expect(freshnessLabel(ago(3 * 86400), NOW, 'warn')).toBe('Check now');
  });

  it('never says "0 seconds ago", including under a clock that ran backwards', () => {
    // checkedAt is UNIX seconds off a different clock than `now` may be, so a
    // future timestamp is reachable; a stamp reading "0 seconds ago" or
    // "-2 seconds ago" would read as broken rather than fresh.
    expect(freshnessLabel(NOW, NOW, 'ok')).toBe('checked 1 second ago');
    expect(freshnessLabel(NOW + 30, NOW, 'ok')).toBe('checked 1 second ago');
  });

  it('names the control rather than inventing a freshness from an unusable timestamp', () => {
    // `checked_at` crosses the wire as a string (specta renders the Rust i64
    // that way), so a failed parse arrives here as NaN. "checked NaN seconds
    // ago" is worse than offering the recheck.
    expect(freshnessLabel(Number.NaN, NOW, 'ok')).toBe('Check now');
    expect(freshnessLabel(Number.POSITIVE_INFINITY, NOW, 'ok')).toBe('Check now');
  });
});
