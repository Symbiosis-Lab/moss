/** Reach's label, and which files are the theme's stylesheets. */
import { describe, expect, test } from 'vitest';
import { reachLabel, themeSheet } from '../preview-reach';

describe('reach', () => {
  test('acts on the theme folder stylesheets only', () => {
    expect(themeSheet('.moss/theme/style.css')).toBe('style.css');
    expect(themeSheet('.moss/theme/css/print.css')).toBe('css/print.css');
    expect(themeSheet('assets/style.css')).toBeNull();
    expect(themeSheet('.moss/theme/script.js')).toBeNull();
  });

  test('labels the token, its line and its count here, and says when it was measured on the root', () => {
    const at = { path: '.moss/theme/style.css', line: 14, token: '--accent', selector: ':root', ordinal: 0 };
    expect(reachLabel(at, { count: 6, via: 'rule' })).toBe('--accent · style.css:14 · 6 here');
    expect(reachLabel(at, { count: 0, via: 'root' })).toBe('--accent · style.css:14 · 0 here · measured on :root');
    expect(reachLabel(at, { count: null, via: 'rule' })).toBe('--accent · style.css:14');
  });
});
