/**
 * Pure onion-name validation, split out of onionpress-publish-modal.ts. No DOM here — onionpress-publish-modal.test.ts covers the
 * rendered-status-line integration.
 */

import { describe, it, expect } from 'vitest';
import { validateOnionName, describeOnionNameError } from '../onionpress-name-validation';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

describe('validateOnionName', () => {
  it('accepts a 5–40 char name in the allowed charset', () => {
    expect(validateOnionName('my-blog').ok).toBe(true);
    expect(validateOnionName('a.b_c-1').ok).toBe(true);
  });
  it('rejects too-short names with a distinct code', () => {
    const v = validateOnionName('abcd');
    expect(v.ok).toBe(false);
    if (!v.ok) expect(v.code).toBe('too_short');
  });
  it('rejects too-long names with a distinct code', () => {
    const v = validateOnionName('a'.repeat(41));
    expect(v.ok).toBe(false);
    if (!v.ok) expect(v.code).toBe('too_long');
  });
  it('rejects names starting/ending with a separator with a distinct code', () => {
    const v1 = validateOnionName('-blog');
    const v2 = validateOnionName('blog-');
    expect(v1.ok).toBe(false);
    expect(v2.ok).toBe(false);
    if (!v1.ok) expect(v1.code).toBe('bad_edge');
    if (!v2.ok) expect(v2.code).toBe('bad_edge');
  });
  it('rejects all-numeric names with a distinct code', () => {
    const v = validateOnionName('12345');
    expect(v.ok).toBe(false);
    if (!v.ok) expect(v.code).toBe('all_digits');
  });
  it('rejects disallowed characters and echoes the offending one', () => {
    const v1 = validateOnionName('my blog');
    const v2 = validateOnionName('my/blog');
    const v3 = validateOnionName('café-blog');
    expect(v1.ok).toBe(false);
    expect(v2.ok).toBe(false);
    expect(v3.ok).toBe(false);
    if (!v1.ok) {
      expect(v1.code).toBe('bad_char');
      expect(v1.char).toBe(' ');
    }
    if (!v2.ok) {
      expect(v2.code).toBe('bad_char');
      expect(v2.char).toBe('/');
    }
    if (!v3.ok) {
      expect(v3.code).toBe('bad_char');
      expect(v3.char).toBe('é');
    }
  });
  it('echoes a full astral (non-BMP) character, not a lone surrogate', () => {
    // Without the `u` flag on the bad-char regex, `.exec()` on an emoji
    // matches only its leading UTF-16 surrogate half.
    const v = validateOnionName('my🔥blog');
    expect(v.ok).toBe(false);
    if (!v.ok) {
      expect(v.code).toBe('bad_char');
      expect(v.char).toBe('🔥');
    }
  });
});

describe('describeOnionNameError', () => {
  it('renders distinct, non-empty text for every failure code', () => {
    const codes = ['too_short', 'too_long', 'bad_edge', 'all_digits'] as const;
    const rendered = codes.map((code) => describeOnionNameError({ code }));
    expect(new Set(rendered).size).toBe(rendered.length);
    for (const text of rendered) expect(text.length).toBeGreaterThan(0);
  });
  it('interpolates the offending character into bad_char', () => {
    expect(describeOnionNameError({ code: 'bad_char', char: '#' })).toBe(
      t('onionpress.name.error.bad_char', { char: '#' }),
    );
    expect(describeOnionNameError({ code: 'bad_char', char: '#' })).toContain('#');
  });
  it('falls back to a placeholder when no offending character was captured', () => {
    expect(describeOnionNameError({ code: 'bad_char' })).toBe(
      t('onionpress.name.error.bad_char', { char: '?' }),
    );
  });
});
