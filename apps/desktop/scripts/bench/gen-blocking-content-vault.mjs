#!/usr/bin/env node
/**
 * gen-blocking-content-vault.mjs — generate a synthetic vault shaped like a
 * real measured site (226 pages, 876 images), so the question of whether
 * `generate_blocking_content` (~60% of a one-page rebuild) scales with the
 * corpus or with the edit can be reproduced on any machine without the real
 * site.
 *
 * This is a generator, not a fixture: re-run it to change the shape
 * (--pages/--images) rather than editing checked-in markdown by hand.
 *
 * Usage:
 *   node scripts/bench/gen-blocking-content-vault.mjs <dir> [--pages 226] [--images 876]
 */
import fs from 'node:fs';
import path from 'node:path';

function parseArgs(argv) {
  const out = { pages: 226, images: 876 };
  const positional = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--pages') out.pages = Number(argv[++i]);
    else if (a === '--images') out.images = Number(argv[++i]);
    else positional.push(a);
  }
  out.dir = positional[0];
  return out;
}

// A 1x1 transparent PNG — enough for moss's image scan to have a real file
// to stat/decode; content is irrelevant to this bench, only the count and
// the fact that each page's cover resolves to a real file.
const TINY_PNG = Buffer.from(
  '89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000a4944415478da6360000002000155bce9520000000049454e44ae426082',
  'hex',
);

function main() {
  const { dir, pages, images } = parseArgs(process.argv.slice(2));
  if (!dir) {
    console.error('usage: gen-blocking-content-vault.mjs <dir> [--pages N] [--images N]');
    process.exit(1);
  }
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  fs.mkdirSync(path.join(dir, 'assets'), { recursive: true });
  fs.mkdirSync(path.join(dir, 'posts'), { recursive: true });

  for (let i = 0; i < images; i++) {
    fs.writeFileSync(path.join(dir, 'assets', `img-${i}.png`), TINY_PNG);
  }

  for (let i = 0; i < pages; i++) {
    const cover = images > 0 ? `assets/img-${i % images}.png` : null;
    const fm = ['---', `title: "Post ${i}"`, cover ? `cover: ${cover}` : null, '---'].filter(Boolean).join('\n');
    const body = `${fm}\n\n# Post ${i}\n\nBody text for post ${i}. ${'Lorem ipsum dolor sit amet. '.repeat(20)}\n`;
    fs.writeFileSync(path.join(dir, 'posts', `post-${i}.md`), body);
  }

  fs.writeFileSync(
    path.join(dir, 'index.md'),
    `---\ntitle: "Home"\n---\n\n# Home\n\n![[/posts/|limit:20]]\n`,
  );

  console.log(`generated ${pages} pages, ${images} images at ${dir}`);
}

main();
