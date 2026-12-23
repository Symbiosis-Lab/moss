// Falsifier suite for scripts/extract-inline-tests.mjs.
//
// Every case below is a shape that a LINE-BASED matcher gets wrong. They exist
// because moss test fixtures embed CSS and markdown in multi-line raw strings
// whose interiors contain column-0 `{`/`}` — `build/page/template.rs` and
// `ast/shortcode_extract.rs` both do. A line-based extractor truncates those
// blocks, and a hand-rolled dedent corrupts the fixture text itself. If this
// tool ever regresses to line matching, these go red.

import { describe, it, expect } from 'vitest';
import { planExtraction, matchBrace, findTopLevelMods } from '../extract-inline-tests.mjs';

const bodyOf = (src) => {
  const plan = planExtraction(src);
  expect(plan.ok, plan.reason).toBe(true);
  return plan.body;
};

describe('extract-inline-tests: block bounds', () => {
  it('a raw string with a column-0 } does not end the module (template.rs shape)', () => {
    const src = [
      'fn prod() {}',
      '',
      '#[cfg(test)]',
      'mod tests {',
      '    #[test]',
      '    fn css() {',
      '        let input = r#":root {',
      '  --moss-color-bg: #faf8f5;',
      '}',
      '',
      '@media (max-width: 48rem) {',
      '  .nav { display: none; }',
      '}"#;',
      '        assert!(!input.is_empty());',
      '    }',
      '}',
      '',
    ].join('\n');
    const body = bodyOf(src);
    expect(body).toContain('--moss-color-bg');
    // the SECOND column-0 `}` must not have truncated the body
    expect(body).toContain('@media');
    expect(body).toContain('assert!(!input.is_empty());');
  });

  it('preserves raw-string interior indentation byte-for-byte', () => {
    const src = ['#[cfg(test)]', 'mod tests {', '    let s = r#"a', '      indented', '"#;', '}', ''].join('\n');
    // The two leading spaces of `      indented` are CONTENT. A hand dedent eats them.
    expect(bodyOf(src)).toContain('\n      indented\n');
  });

  it('handles hashed raw strings containing the terminator prefix', () => {
    expect(bodyOf('#[cfg(test)]\nmod tests {\n let s = r##"a "# } b"##;\n}\n')).toContain('a "# } b');
  });

  it("char literals '{' and '}' do not shift brace depth", () => {
    const plan = planExtraction("#[cfg(test)]\nmod tests {\n let o = '{'; let c = '}';\n}\n");
    expect(plan.ok).toBe(true);
    expect(plan.modName).toBe('tests');
  });

  it("a lifetime 'a is not mistaken for a char literal", () => {
    const src = "#[cfg(test)]\nmod tests {\n fn f<'a>(x: &'a str) -> &'a str { x }\n}\n";
    expect(bodyOf(src)).toContain("&'a str");
  });

  it('escaped quotes inside a normal string', () => {
    expect(bodyOf('#[cfg(test)]\nmod tests {\n let s = "a \\" } b";\n}\n')).toContain('a \\" } b');
  });

  it('braces in line comments and nested block comments', () => {
    expect(bodyOf('#[cfg(test)]\nmod tests {\n // closing } here\n let x = 1;\n}\n')).toContain('closing }');
    expect(bodyOf('#[cfg(test)]\nmod tests {\n /* outer /* inner } */ still */ let x = 1;\n}\n')).toContain('still */');
  });

  it('picks the OUTER module when tests contain a nested mod', () => {
    const body = bodyOf('#[cfg(test)]\nmod tests {\n mod inner { fn a() {} }\n fn b() {}\n}\n');
    expect(body).toContain('fn b()');
    expect(body).toContain('mod inner');
  });
});

describe('extract-inline-tests: refusals', () => {
  it('refuses when code follows the module', () => {
    const plan = planExtraction('#[cfg(test)]\nmod tests {\n let x = 1;\n}\n\nfn after() {}\n');
    expect(plan.ok).toBe(false);
  });

  it('refuses a trailing module that is not #[cfg(test)]-gated', () => {
    const plan = planExtraction('mod helpers {\n fn a() {}\n}\n');
    expect(plan.ok).toBe(false);
    expect(plan.reason).toMatch(/not #\[cfg\(test\)\]-gated/);
  });

  it('refuses a file already extracted', () => {
    const plan = planExtraction('#[cfg(test)]\n#[path = "x_tests.rs"]\nmod tests;\n');
    expect(plan.ok).toBe(false);
  });

  it('matchBrace reports unbalanced input', () => {
    expect(matchBrace('{ a b c', 0)).toBe(-1);
  });
});

describe('extract-inline-tests: declaration rewrite', () => {
  it('keeps the module name and visibility, and carries sibling attributes', () => {
    const src = '#[cfg(test)]\n#[allow(clippy::unwrap_used)]\npub mod tests {\n fn a() {}\n}\n';
    const plan = planExtraction(src);
    expect(plan.ok).toBe(true);
    expect(plan.decl).toBe('pub mod tests');
    expect(plan.attrs).toContain('#[allow(clippy::unwrap_used)]');
  });

  it('findTopLevelMods ignores modules nested inside other items', () => {
    const mods = findTopLevelMods('fn f() { mod inner { } }\n#[cfg(test)]\nmod tests { }\n');
    expect(mods.map((m) => m.name)).toEqual(['tests']);
  });
});
