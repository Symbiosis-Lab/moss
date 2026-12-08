// The publish pill is INK, not green.
//
// Green was carrying six unrelated jobs in the chrome at once, and the resting
// change-set ring that encircles this button needs green for "added" — a green
// arc on a green disc reads as one blob, so the composition it is trying to
// show disappears. Ink also gives `.success` something to say: flashing
// --moss-success over ink is a state change, not a shade shift.
//
// These assertions are cheap text checks on the emitted CSS. They exist because
// the failure mode is silent: reintroducing `--filled` on the button, or
// letting `.moss-glass-pill`'s own background win the cascade, looks fine in
// isolation and only goes wrong once the ring is painted over it.

import { packageDir } from "../../../../../scripts/asset-aliases.mjs";
import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


const root = path.resolve(__dirname, '../..');
const style = fs.readFileSync(UI + "/style.css", 'utf-8');
const tokens = fs.readFileSync(UI + "/styles/shared/tokens.css", 'utf-8');
const html = fs.readFileSync(path.join(root, 'index.html'), 'utf-8');

function rule(selector: string): string {
  const re = new RegExp(`${selector}\\s*\\{([^}]*)\\}`);
  const m = style.match(re);
  if (!m) throw new Error(`No rule found for ${selector}`);
  return m[1];
}

describe('publish button ink treatment', () => {
  it('paints from the chrome-publish tokens, not the filled-pill green', () => {
    const body = rule('\\.moss-publish-button\\.moss-glass-pill(?!:)');
    expect(body).toMatch(/background:\s*var\(--moss-chrome-publish-bg\)/);
    expect(body).toMatch(/color:\s*var\(--moss-chrome-publish-fg\)/);
    expect(body).not.toMatch(/--moss-pill-filled/);
  });

  it('wins the cascade over .moss-glass-pill regardless of stylesheet order', () => {
    // Single-class `.moss-publish-button` would tie with `.moss-glass-pill` and
    // be decided by whichever file the bundler emitted last — a real hazard,
    // since the two rules live in different stylesheets.
    expect(style).toMatch(/\.moss-publish-button\.moss-glass-pill\s*\{/);
  });

  it('does not carry --filled in the markup (its last consumer)', () => {
    const tag = html.match(/<button[^>]*moss-publish-button[^>]*>/)?.[0] ?? '';
    expect(tag).toContain('moss-glass-pill');
    expect(tag).not.toContain('moss-glass-pill--filled');
  });

  it('inverts to bone over a dark page, keyed on the backdrop not the app theme', () => {
    // --moss-chrome-* tracks [data-chrome-theme] (the previewed page's
    // backdrop). Keying this off [data-theme] instead would leave a dark pill
    // on a dark site whenever the app and the site disagree.
    const dark = tokens.match(/\[data-chrome-theme="dark"\]\s*\{([^}]*)\}/)?.[1] ?? '';
    expect(dark).toMatch(/--moss-chrome-publish-bg:\s*#ece7e0/);
    expect(dark).toMatch(/--moss-chrome-publish-fg:\s*#1a1816/);
  });

  it('keeps success as a real colour change on top of ink', () => {
    // `.moss-publish-button.success` must still outrank the ink rule: same
    // specificity, so it has to come later in the file.
    const ink = style.indexOf('.moss-publish-button.moss-glass-pill {');
    const success = style.indexOf('.moss-publish-button.success');
    expect(ink).toBeGreaterThan(-1);
    expect(success).toBeGreaterThan(ink);
    expect(rule('\\.moss-publish-button\\.success')).toMatch(/var\(--moss-success\)/);
  });
});
