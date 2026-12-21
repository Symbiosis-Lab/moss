/**
 * The TypeScript half of the attachment-placement contract.
 *
 * Both halves read crates/moss-core/tests/fixtures/attachment-placement.vectors.json
 * — the same file crates/moss-core/src/attachment_tests.rs reads. That is
 * the whole point: the settings row's live preview and the folder an image
 * actually lands in are two implementations of one rule, and this file is
 * what stops them drifting. Add cases to the vectors, not here.
 */
import { describe, test, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { crateDir } from '../../../../../scripts/asset-aliases.mjs';
import {
  attachmentDirForPage,
  validateAttachmentFolder,
  attachmentExampleLine,
  composeAttachmentFolder,
  modeForRawValue,
  folderNameFromRaw,
  samplePagePath,
} from '../attachment-placement';

interface PlacementVector { raw: string; page: string; dir: string; note?: string }
interface ValidationVector { raw: string; error: string | null; note?: string }

const vectors = JSON.parse(
  readFileSync(
    join(crateDir('moss-core'), 'tests/fixtures/attachment-placement.vectors.json'),
    'utf8',
  ),
);
const placement = vectors.placement as PlacementVector[];
const validation = vectors.validation as ValidationVector[];

describe('attachment placement — shared vectors', () => {
  test('the fixture is actually loaded (a silent empty table would pass everything)', () => {
    expect(placement.length).toBeGreaterThan(10);
    expect(validation.length).toBeGreaterThan(10);
  });

  test.each(placement)('$raw + $page -> $dir', ({ raw, page, dir }) => {
    expect(attachmentDirForPage(raw, page)).toBe(dir);
  });

  test.each(validation)('validate($raw) -> $error', ({ raw, error }) => {
    expect(validateAttachmentFolder(raw)).toBe(error);
  });
});

describe('the example line', () => {
  test('reads as page -> stored file, computed from the placement rule', () => {
    expect(attachmentExampleLine('./assets', 'posts/on-gardens.md')).toBe(
      'posts/on-gardens.md → posts/assets/photo.png'
    );
    expect(attachmentExampleLine('', 'posts/on-gardens.md')).toBe(
      'posts/on-gardens.md → posts/photo.png'
    );
    expect(attachmentExampleLine('media', 'posts/on-gardens.md')).toBe(
      'posts/on-gardens.md → media/photo.png'
    );
  });

  test('a page at the site root drops the folder segment entirely', () => {
    expect(attachmentExampleLine('', 'index.md')).toBe('index.md → photo.png');
  });
});

describe('which page the line talks about', () => {
  test('the open page, made site-relative', () => {
    expect(samplePagePath('/home/me/site/posts/p.md', '/home/me/site')).toBe('posts/p.md');
    expect(samplePagePath('/home/me/site/index.md', '/home/me/site/')).toBe('index.md');
  });

  test('a stand-in when nothing is open', () => {
    expect(samplePagePath(null, '/home/me/site')).toBe('posts/on-gardens.md');
    expect(samplePagePath(undefined, '/home/me/site')).toBe('posts/on-gardens.md');
  });

  test('a stand-in when the preview is on a PDF or a picture', () => {
    expect(samplePagePath('/home/me/site/doc.pdf', '/home/me/site')).toBe('posts/on-gardens.md');
    expect(samplePagePath('/home/me/site/photos/beach.jpg', '/home/me/site')).toBe('posts/on-gardens.md');
  });

  test('a page outside this site is discarded, not shown', () => {
    expect(samplePagePath('/etc/hosts', '/home/me/site')).toBe('posts/on-gardens.md');
  });
});

describe('encoding a placement + name', () => {
  test('the same name encodes two ways, which is what lets it carry across', () => {
    expect(composeAttachmentFolder('beside', 'media')).toBe('./media');
    expect(composeAttachmentFolder('root', 'media')).toBe('media');
    expect(composeAttachmentFolder('page', 'media')).toBe('');
  });

  test('round-trips: a stored value decodes to the placement and name that made it', () => {
    for (const [mode, name] of [['beside', 'assets'], ['root', 'media/img']] as const) {
      const raw = composeAttachmentFolder(mode, name);
      expect(modeForRawValue(raw)).toBe(mode);
      expect(folderNameFromRaw(raw)).toBe(name);
    }
    expect(modeForRawValue('')).toBe('page');
  });
});
