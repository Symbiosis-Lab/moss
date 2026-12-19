import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  cadenceVerdict,
  sealSettled,
  wipeBuildState,
  logCursor,
  readSince,
  countReloadFallbacks,
  genEquationHeavyMarkdown,
  mutateEquationOnly,
  mutateFrontmatterTitle,
  parseCputime,
  focusPointLegs,
  liveLegs,
  writeVisualEditingFixture,
} from '../lib.mjs';

describe('parseCputime', () => {
  it('parses MM:SS.ff, the common case observed from macOS ps', () => {
    expect(parseCputime('0:00.01')).toBeCloseTo(0.01, 5);
    expect(parseCputime('0:01.03')).toBeCloseTo(1.03, 5);
  });

  it('parses HH:MM:SS', () => {
    expect(parseCputime('1:02:03')).toBe(3723);
  });

  it('parses DD-HH:MM:SS', () => {
    expect(parseCputime('2-00:00:00')).toBe(2 * 86400);
  });

  it('parses a bare seconds value', () => {
    expect(parseCputime('45')).toBe(45);
  });

  it('rejects unrecognised input rather than silently returning NaN', () => {
    expect(() => parseCputime('not-a-time')).toThrow();
  });
});

describe('countReloadFallbacks', () => {
  it('is zero for a log slice with no reload fallback', () => {
    const text = '[INFO] run_pipeline started\n[INFO] run_pipeline completed in 12ms\n';
    expect(countReloadFallbacks(text)).toBe(0);
  });

  it('counts one morph-failed line', () => {
    const text = '[WARN] [NavigationManager] morph failed: Error: morph fetch 404 → reload fallback\n';
    expect(countReloadFallbacks(text)).toBe(1);
  });

  it('counts multiple occurrences across a slice, including a changedScripts suffix', () => {
    const text = [
      '[WARN] [NavigationManager] morph failed: unknown [beacon.js] → reload fallback',
      '[INFO] some other line',
      '[WARN] [NavigationManager] morph failed: Error: morph fetch 404 → reload fallback',
    ].join('\n');
    expect(countReloadFallbacks(text)).toBe(2);
  });

  it('does not count the timeout fallback, which is a different message', () => {
    const text = '[WARN] [NavigationManager] morph timed out → reload fallback\n';
    expect(countReloadFallbacks(text)).toBe(0);
  });
});

describe('genEquationHeavyMarkdown', () => {
  it('defaults to 100 display + 100 inline = 200 equations', () => {
    const md = genEquationHeavyMarkdown();
    const inline = md.match(/\$E_\{\d+\}/g) || [];
    const display = md.match(/\$\$\na_\{\d+\}/g) || [];
    expect(inline.length).toBe(100);
    expect(display.length).toBe(100);
  });

  it('honours explicit counts and totals to displayCount + inlineCount', () => {
    const md = genEquationHeavyMarkdown({ displayCount: 3, inlineCount: 5 });
    const inline = md.match(/\$E_\{\d+\}/g) || [];
    const display = md.match(/\$\$\na_\{\d+\}/g) || [];
    expect(inline.length).toBe(5);
    expect(display.length).toBe(3);
  });

  it('never places a second $ on the same line as an inline span (the CJK price false-positive doctor.rs guards against)', () => {
    const md = genEquationHeavyMarkdown({ displayCount: 1, inlineCount: 10 });
    for (const line of md.split('\n')) {
      const count = (line.match(/\$/g) || []).length;
      expect(count === 0 || count === 2).toBe(true);
    }
  });

  it('produces a valid leading frontmatter block with a title', () => {
    const md = genEquationHeavyMarkdown();
    expect(md.startsWith('---\n')).toBe(true);
    expect(/^title:/m.test(md)).toBe(true);
  });
});

describe('mutateEquationOnly', () => {
  it('changes only the first display block, byte-identical elsewhere', () => {
    const md = genEquationHeavyMarkdown({ displayCount: 3, inlineCount: 2 });
    const mutated = mutateEquationOnly(md);
    expect(mutated).not.toBe(md);

    // Every inline equation and every OTHER display block is untouched.
    const firstBlockEnd = md.indexOf('$$', md.indexOf('$$') + 2) + 2;
    expect(mutated.slice(firstBlockEnd)).toBe(md.slice(firstBlockEnd));
    expect(mutated.slice(0, md.indexOf('$$'))).toBe(md.slice(0, md.indexOf('$$')));
  });

  it('is pure: the same input always produces the same mutation (no hidden clock/random dependency)', () => {
    const md = genEquationHeavyMarkdown({ displayCount: 1, inlineCount: 1 });
    expect(mutateEquationOnly(md)).toBe(mutateEquationOnly(md));
  });

  it('is safe to chain (mutate∘mutate): applying it to its own prior output still only touches the first display block, and does not throw', () => {
    const md = genEquationHeavyMarkdown({ displayCount: 2, inlineCount: 1 });
    const once = mutateEquationOnly(md);
    const twice = mutateEquationOnly(once);
    expect(twice).not.toBe(once);
    const secondBlockStart = md.indexOf('$$', md.indexOf('$$', md.indexOf('$$') + 2) + 2);
    expect(twice.slice(secondBlockStart)).toBe(md.slice(secondBlockStart));
  });

  it('throws on text with no display math block', () => {
    expect(() => mutateEquationOnly('no equations here')).toThrow();
  });
});

describe('mutateFrontmatterTitle', () => {
  const page = [
    '---',
    'title: "潮間帶觀察筆記（上）"',
    'uid: "5d2c7a10"',
    'author: "沈潮汐"',
    '---',
    '',
    '## body heading',
    '',
    'body prose with a title: field-looking line that must not be touched',
  ].join('\n');

  it('changes only the frontmatter title value, quoting preserved', () => {
    const mutated = mutateFrontmatterTitle(page, ' (bench)');
    expect(mutated).toContain('title: "潮間帶觀察筆記（上） (bench)"');
    expect(mutated).toContain('uid: "5d2c7a10"');
    expect(mutated).toContain('author: "沈潮汐"');
  });

  it('leaves the body untouched, including a body line that looks like a title: field', () => {
    const mutated = mutateFrontmatterTitle(page, ' (bench)');
    const body = mutated.split('\n').slice(5).join('\n');
    const originalBody = page.split('\n').slice(5).join('\n');
    expect(body).toBe(originalBody);
  });

  it('preserves an unquoted scalar title without adding quotes', () => {
    const bare = '---\ntitle: Bare Title\n---\n\nbody\n';
    const mutated = mutateFrontmatterTitle(bare, '!');
    expect(mutated).toContain('title: Bare Title!');
    expect(mutated).not.toContain('"Bare Title!"');
  });

  it('throws when there is no frontmatter block', () => {
    expect(() => mutateFrontmatterTitle('no frontmatter here', 'x')).toThrow();
  });

  it('inserts a title field when the frontmatter has none, rather than refusing — a missing title is valid moss content (filename fallback)', () => {
    const noTitle = '---\nuid: "x"\n---\n\nbody\n';
    const mutated = mutateFrontmatterTitle(noTitle, ' suffix');
    expect(mutated).toContain('title: "bench suffix"');
    expect(mutated).toContain('uid: "x"');
    expect(mutated).toContain('\nbody\n');
  });
});

describe('cadenceVerdict', () => {
  it('reports the pin moss logs at startup', () => {
    const v = cadenceVerdict('INFO [moss::system::cadence] Cadence pinned to Live by MOSS_WATCH_CADENCE=live');
    expect(v).toEqual({ label: expect.stringMatching(/^live \(pinned/), background: false });
  });

  it('flags a run that dropped to Background', () => {
    expect(cadenceVerdict('INFO [moss::system::cadence] Cadence → Background (previous state lasted 0.4s)').background).toBe(true);
  });

  it('treats a log with neither line as Live', () => {
    expect(cadenceVerdict('Preview window opened for: /v').background).toBe(false);
  });
});

describe('readSince', () => {
  // The plugin rolls by renaming moss.log and reopening the same name, so
  // the path a reader holds names a different file afterwards.
  it('reads across a roll, in order, from the cursor to the end', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'bench-log-'));
    const live = path.join(dir, 'moss.log');
    fs.writeFileSync(live, 'before\n');
    const from = logCursor(dir);
    fs.appendFileSync(live, 'a\n');
    fs.renameSync(live, path.join(dir, 'moss_2026-01-02_03-04-05.log'));
    fs.utimesSync(path.join(dir, 'moss_2026-01-02_03-04-05.log'), new Date(1000), new Date(1000));
    fs.writeFileSync(live, 'b\n');
    const mid = logCursor(dir);
    fs.appendFileSync(live, 'c\n');
    expect(readSince(from)).toBe('a\nb\nc\n');
    expect(readSince(from, mid)).toBe('a\nb\n');
    fs.rmSync(dir, { recursive: true, force: true });
  });
});

describe('sealSettled', () => {
  const built = '[phase][DEBUG] run_pipeline completed in 1.2s\n';
  it('waits for the promote after the last build', () => {
    expect(sealSettled(built)).toBe(false);
    expect(sealSettled(built + 'seal+persist: generation abc sealed (3337 files)\n')).toBe(false);
    expect(sealSettled(built + 'promoted gen abc (sealed as abc, epoch 2, render #2, 3241 files) 21113 ms after seal\n')).toBe(true);
  });

  it('does not count a promote that precedes the last build', () => {
    expect(sealSettled('promoted gen abc (sealed as abc, epoch 1, render #1, 1 files) 5 ms after seal\n' + built)).toBe(false);
  });

  it('has nothing to wait for without a build', () => {
    expect(sealSettled('Preview window opened for: /v\n')).toBe(true);
  });
});

describe('wipeBuildState', () => {
  it('keeps the site configuration and removes build output and caches', () => {
    const vault = fs.mkdtempSync(path.join(os.tmpdir(), 'bench-vault-'));
    for (const rel of ['config.toml', 'theme/site.css', 'build.nosync/hashes.json', 'cache/objects/x']) {
      fs.mkdirSync(path.dirname(path.join(vault, '.moss', rel)), { recursive: true });
      fs.writeFileSync(path.join(vault, '.moss', rel), 'x');
    }
    wipeBuildState(vault);
    expect(fs.readdirSync(path.join(vault, '.moss')).sort()).toEqual(['config.toml', 'theme']);
    fs.rmSync(vault, { recursive: true, force: true });
  });
});

describe('focusPointLegs', () => {
  const sample = { tUp: 1000, tTx: 1030, tSave: 1905, mtimeMs: 1925, rebuildMs: 86, tFileChanged: 3090, tMorph: 3113, raf1: 3121, tCleared: 1031 };

  it('splits release-to-paint into legs that sum to the total', () => {
    const l = focusPointLegs(sample);
    expect(l).toMatchObject({ transaction: 30, debounce: 875, write: 20, watcher: 1079, rebuild: 86, morph: 23, paint: 8, total: 2121, snapBack: 2082 });
    expect(l.transaction + l.debounce + l.write + l.watcher + l.rebuild + l.morph + l.paint).toBe(l.total);
  });

  it('charges no debounce when the release flushed the save inside its own transaction', () => {
    const l = focusPointLegs({ ...sample, tSave: 1020, mtimeMs: 1036 });
    expect([l.debounce, l.write]).toEqual([0, 6]);
  });

  it('ends at the morph when no frame was seen (a hidden window runs no animation frames)', () => {
    const l = focusPointLegs({ ...sample, raf1: null });
    expect(l.paint).toBeNull();
    expect(l.total).toBe(2113);
  });
});

describe('liveLegs', () => {
  it('pairs each send with its own arrival and the first ack after it', () => {
    const sends = [{ pos: '43% 43%', t: 100 }, { pos: '37% 37%', t: 200 }];
    const arrivals = [{ pos: '50% 50%', t: 50 }, { pos: '43% 43%', t: 103 }, { pos: '37% 37%', t: 204 }];
    const acks = [{ t: 60 }, { t: 104 }, { t: 206 }];
    expect(liveLegs(sends, arrivals, acks, [110, 216])).toEqual([
      { pos: '43% 43%', ipc: 3, restyle: 1, frame: 6, total: 10 },
      { pos: '37% 37%', ipc: 4, restyle: 2, frame: 10, total: 16 },
    ]);
  });

  it('skips a send the editor never emitted (a repeat of the rounded position) and pairs the next one', () => {
    const sends = [{ pos: '1% 1%', t: 10 }, { pos: '1% 1%', t: 20 }, { pos: '2% 2%', t: 30 }];
    const arrivals = [{ pos: '1% 1%', t: 12 }, { pos: '2% 2%', t: 33 }];
    const acks = [{ t: 13 }, { t: 34 }];
    expect(liveLegs(sends, arrivals, acks).map((r) => [r.pos, r.ipc])).toEqual([['1% 1%', 2], ['2% 2%', 3]]);
  });
});

describe('writeVisualEditingFixture', () => {
  it('writes the page and copies its two pictures from the repository fixture', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 've-fixture-'));
    const appRoot = path.resolve(__dirname, '../../..');
    try {
      const page = writeVisualEditingFixture(dir, appRoot);
      expect(fs.readFileSync(page, 'utf8')).toContain(':::hero {image=assets/cover1.jpg}');
      expect(fs.existsSync(path.join(dir, 'assets/cover2.jpg'))).toBe(true);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});
