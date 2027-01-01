/**
 * Typing in the browser editor, through each save and rebuild, never reloads
 * the preview, moves what the reader is looking at, shows an unstyled or
 * blank frame, or fetches a picture that did not change, while the page can be
 * morphed. The site is the shape that went wrong: a theme whose script is only
 * a comment, pictures the build converts in the background, a feed, and a
 * long home page with the caret in its middle.
 *
 * Cases, in one session so each save lands on the page the last one left:
 * ordinary text, a heading, a `:::` block added and removed, an embed line,
 * a frontmatter change to this page, a change to another page that the home
 * page's navigation shows, and a new stylesheet (its fingerprint changes).
 * A page whose own script draws into it is updated in place too: its script runs in a hidden
 * frame and what it drew is merged, except where the merge could not keep a script's work
 * (a node with a listener, a canvas, an observer), which reloads and says why in the log.
 *
 * Ports: playwright/gate-ports.ts, keys `preview-morph:ui` / `preview-morph:preview`.
 */
import { test, expect, type Frame, type Page } from '../../support/browser-test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { openEditor, useEditServe } from '../../e2e/helpers/edit-serve';
import { png } from '../../e2e/helpers/contents-ruler-site';

const INK = ['rgb(204, 0, 0)', 'rgb(0, 0, 204)'];
const THEME = (ink: string) => `h1 { color: ${ink}; }\nbody { background: rgb(250, 248, 240); }\n`;
/** Where the preview rests while the caret's line is in view: read after the editor's follow has settled, never set by hand. */
let SCROLL = 0;

test.afterEach(async ({}, testInfo) => { writeFileSync(testInfo.outputPath('server.log'), serve.output); });

const caseOf = (title: string) => title.match(/\[(\w+)\]/)?.[1] ?? '';
const MAIN = "document.querySelector('main')";
const WAV = `data:audio/wav;base64,${Buffer.concat([Buffer.from('RIFF'), Buffer.from([0x24, 0x1f, 0, 0]), Buffer.from('WAVEfmt '), Buffer.from([16, 0, 0, 0, 1, 0, 1, 0, 0x40, 0x1f, 0, 0, 0x40, 0x1f, 0, 0, 1, 0, 8, 0]), Buffer.from('data'), Buffer.from([0, 0x1f, 0, 0]), Buffer.alloc(0x1f00, 128)]).toString('base64')}`;
/** What the theme's script.js does, by the case's tag in its title: a page the preview used to reload on every save. */
const SCRIPTS: Record<string, string> = {
  draws: `${MAIN}.append(Object.assign(document.createElement('figure'), { className: 'drawn' }));\n`,
  jump: `customElements.define('reading-place', class extends HTMLElement {
    static observedAttributes = ['data-length'];
    attributeChangedCallback(_, old) { if (old !== null) window.scrollTo(0, document.body.scrollHeight); }
  });
  const mark = document.createElement('reading-place');
  mark.dataset.length = String(${MAIN}.textContent.length);
  ${MAIN}.append(mark);\n`,
  counts: `window.__runs = (window.__runs || 0) + 1; const b = document.createElement('button'); b.id = 'toggle'; b.textContent = 'Toggle'; b.addEventListener('click', () => { window.__toggles = (window.__toggles || 0) + 1; b.classList.toggle('on'); }); ${MAIN}.append(b);\n`,
  forever: `setInterval(() => { const d = document.createElement('i'); d.className = 'tick'; ${MAIN}.append(d); setTimeout(() => d.remove(), 20); }, 50);\n`,
  cards: "document.querySelectorAll('main li').forEach((li) => { li.style.cursor = 'pointer'; li.addEventListener('click', () => li.classList.toggle('picked')); });\n",
  filter: "const cards = [...document.querySelectorAll('main li')]; cards.forEach((c) => { c.classList.add('card-ready'); c.style.cursor = 'pointer'; }); document.addEventListener('click', (e) => { const c = e.target.closest && e.target.closest('li'); if (c && cards.includes(c)) c.classList.toggle('picked'); });\n",
  canvas: "document.querySelectorAll('main h1, main h2').forEach((h) => { const c = document.createElement('canvas'); c.width = 40; c.height = 20; c.className = 'mark'; const x = c.getContext('2d'); x.fillStyle = '#c00'; x.fillRect(0, 0, 40, 20); h.append(c); });\n",
  focus: `const i = document.createElement('input'); i.id = 'q'; ${MAIN}.prepend(i); i.focus();\n`,
  sound: `const a = document.createElement('audio'); a.loop = true; a.autoplay = true; a.src = '${WAV}'; a.addEventListener('playing', () => { try { window.parent.__played = (window.parent.__played || 0) + 1; } catch (e) {} }); document.body.append(a);\n`,
  disclosure: "document.querySelectorAll('main li').forEach((li) => { const a = document.createElement('div'); a.className = 'a'; a.hidden = true; a.textContent = 'Answer for ' + li.textContent; const b = document.createElement('button'); b.className = 'q'; b.setAttribute('aria-expanded', 'false'); b.textContent = 'Ask'; b.addEventListener('click', () => { const o = b.getAttribute('aria-expanded') === 'true'; b.setAttribute('aria-expanded', String(!o)); a.hidden = o; }); li.append(b, a); });\n",
  carousel: "const sl = [...document.querySelector('main ul').children]; window.__idx = 0; const show = (i) => { window.__idx = (i + sl.length) % sl.length; sl.forEach((s, j) => { s.classList.toggle('active', j === window.__idx); s.style.display = j === window.__idx ? '' : 'none'; }); }; for (const [id, d] of [['prev', -1], ['next', 1]]) { const b = document.createElement('button'); b.id = id; b.textContent = id; b.addEventListener('click', () => show(window.__idx + d)); document.querySelector('main ul').after(b); } show(0);\n",
  timer: "const sl = [...document.querySelector('main ul').children]; window.__idx = 0; const show = (i) => { window.__idx = i % sl.length; sl.forEach((s, j) => { s.classList.toggle('active', j === window.__idx); s.style.display = j === window.__idx ? '' : 'none'; }); }; show(0); setTimeout(() => show(1), 4000);\n",
  reveal: "const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) e.target.classList.add('seen'); })); document.querySelectorAll('main p').forEach((p) => io.observe(p));\n",
  field: `const i = document.createElement('input'); i.id = 'note'; ${MAIN}.append(i); i.addEventListener('input', () => {});\n`,
  details: "document.title += '';\n",
  late: "const src = [...document.querySelectorAll('main p')].find((p) => p.textContent.includes('Row 30 of')); window.addEventListener('scroll', () => { if (!document.querySelector('.late-block') && window.scrollY + window.innerHeight > src.getBoundingClientRect().top + window.scrollY + 40) { const a = document.createElement('aside'); a.className = 'late-block'; a.textContent = src.textContent; src.after(a); } });\n",
};
const WIDGETS = '\n- Card one\n- Card two\n- Card three\n\n<details open><summary>More</summary>Detail words.</details>\n';

const serve = useEditServe('preview-morph', (site, testInfo) => {
  mkdirSync(join(site, '.moss', 'theme'), { recursive: true });
  writeFileSync(join(site, '.moss', 'config.toml'), '[site]\nurl = "https://garden.example.org"\n');
  writeFileSync(join(site, '.moss', 'theme', 'style.css'), THEME('#c00'));
  // The theme's script is a comment: it draws nothing, so a morph loses nothing.
  const tag = caseOf(testInfo.title);
  writeFileSync(join(site, '.moss', 'theme', 'script.js'), tag ? SCRIPTS[tag] : testInfo.title.includes('draws') ? SCRIPTS.draws : '/* This site needs no script. */\n');
  writeFileSync(join(site, 'pic-a.png'), png(1200, 500, [150, 110, 90]));
  writeFileSync(join(site, 'pic-b.png'), png(1200, 500, [90, 120, 150]));
  writeFileSync(join(site, 'pic-c.png'), png(1200, 500, [120, 150, 90]));
  writeFileSync(join(site, 'pic-tall.png'), png(1200, 2400, [110, 130, 120]));
  writeFileSync(join(site, 'other.md'), '---\ntitle: Other\n---\nAnother page.\n');
  mkdirSync(join(site, 'notes'));
  writeFileSync(join(site, 'notes', 'frost.md'), '---\ntitle: First frost\ndate: 2026-10-01\n---\nThe beds are covered.\n');
  // CodeMirror mounts only nearby lines. Keep the editable cards beside the typing row.
  const cards = ['cards', 'filter', 'disclosure', 'carousel', 'timer'].includes(tag);
  writeFileSync(join(site, 'index.md'), '---\ntitle: Garden\n---\n# Garden\n\nHello garden.\n\n![One](pic-a.png)\n\n![Two](pic-b.png)\n\n' +
    Array.from({ length: 40 }, (_, i) => `Row ${i} of the long home page, long enough to scroll.\n\n` + (cards && i === 8 ? WIDGETS : '')).join('') +
    ':::grid\nA block that stays.\n:::\n\nThe last paragraph.\n\n[Other](other.md)\n' + (tag && !cards ? WIDGETS : '') +
    (tag === 'reveal' ? '\n<p id="observed" class="before">A marked paragraph.</p>\n' : '') +
    (testInfo.title.includes('blank lines refresh') ? '\n![[notes/frost]]\n' : '') +
    (testInfo.title.includes('tall last part') ? '\n![Tail](pic-tall.png)\n\nThe end.\n' : ''));
  if (testInfo.title.includes('long generated list')) {
    writeFileSync(join(site, 'index.md'), '---\ntitle: Garden\n---\nHello garden.\n\n' + 'A line of the page.\n\n'.repeat(25) + 'The last paragraph.\n');
    for (let i = 10; i < 40; i++) writeFileSync(join(site, 'notes', `entry-${i}.md`), `---\ntitle: Entry ${i}\ndate: 2026-09-01\n---\nAn entry.\n`);
  }
}, { MOSS_LOG_LEVEL: 'info' });

/** What the page itself records about each frame it draws, from now on. */
async function recordFrames(preview: Frame): Promise<void> {
  await preview.evaluate((inks) => {
    const w = window as unknown as { __kept: boolean; __bad: string[]; __frames: number; __fetched: string[]; __scrolls: number[] };
    w.__kept = true; w.__bad = []; w.__frames = 0; w.__fetched = []; w.__scrolls = [];
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) if ((e as PerformanceResourceTiming).initiatorType === 'img' || /\.(png|webp|jpe?g)(\?|$)/.test(e.name)) w.__fetched.push(new URL(e.name).pathname + new URL(e.name).search);
    }).observe({ type: 'resource' });
    const tick = () => {
      w.__frames++;
      const h1 = document.querySelector('h1');
      if (h1 && !inks.includes(getComputedStyle(h1).color)) w.__bad.push(`frame ${w.__frames}: unstyled heading (${getComputedStyle(h1).color})`);
      if (document.body.getBoundingClientRect().height < 200) w.__bad.push(`frame ${w.__frames}: blank page`);
      for (const img of document.images) if (img.complete && img.naturalWidth === 0 && img.src) w.__bad.push(`frame ${w.__frames}: blank picture ${img.getAttribute('src')}`);
      w.__scrolls.push(Math.round(window.scrollY));
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }, INK);
}

async function settle(preview: Frame, text: string | null): Promise<void> {
  if (text) await preview.waitForFunction((t) => document.body?.innerText.includes(t), text, { timeout: 40_000 });
  // Past the save's debounce and the build the save starts.
  await preview.waitForTimeout(4_000);
}

async function verdict(preview: Frame, label: string, allowFetch: RegExp | null = null): Promise<void> {
  const seen = await preview.evaluate(() => {
    const w = window as unknown as { __kept?: boolean; __bad: string[]; __fetched: string[]; __scrolls: number[]; __frames: number };
    return { kept: w.__kept, bad: w.__bad, fetched: w.__fetched, scrolls: [...new Set(w.__scrolls)], frames: w.__frames };
  });
  expect(seen.kept, `${label}: the preview document was reloaded`).toBe(true);
  expect(seen.scrolls, `${label}: the scroll moved`).toEqual([SCROLL]);
  expect(seen.bad, `${label}: a bad frame`).toEqual([]);
  expect(seen.fetched.filter((u) => !allowFetch?.test(u)), `${label}: a picture that did not change was fetched`).toEqual([]);
  expect(seen.frames, `${label}: frames were sampled`).toBeGreaterThan(10);
}

/**
 * Put the caret at the end of `line` and let the preview follow it, as it does for a person; the
 * place it settles at is what the cases then expect to stay. Nothing here scrolls the preview.
 */
async function moveCaret(page: Page, editor: Frame, preview: Frame, line: string | RegExp): Promise<void> {
  await editor.locator('.cm-line', { hasText: line }).first().click();
  await page.keyboard.press('End');
  await preview.waitForTimeout(2_500);
  SCROLL = await preview.evaluate(() => Math.round(window.scrollY));
  await preview.evaluate(() => { (window as unknown as { __scrolls?: number[] }).__scrolls = []; });
}

/** The preview's frame box on the page, and the height of what it shows. */
async function previewBox(preview: Frame): Promise<{ x: number; y: number; width: number; height: number }> {
  return (await (await preview.frameElement()).boundingBox())!;
}

/** The viewport top of the first block of text in the preview that holds `text`, or null. */
const topOf = (preview: Frame, text: string) => preview.evaluate((t) => {
  const el = [...document.querySelectorAll('main p, main h1, main h2')].find((e) => e.textContent?.includes(t));
  return el ? Math.round(el.getBoundingClientRect().top) : null;
}, text);

/** The shell's refresh decisions, as it logs them, since the case began. */
let LOG: string[] = [];

async function ready(page: Page): Promise<{ editor: Frame; preview: Frame }> {
  LOG = [];
  page.on('console', (m) => { if (m.text().includes('[preview-refresh]')) LOG.push(m.text()); });
  const { editor, preview } = await openEditor(page, serve, 'Hello garden');
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await expect.poll(() => serve.output, { timeout: 90_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  // Only cases measuring picture requests need the converted images to settle.
  const tag = caseOf(test.info().title);
  if (tag && tag !== 'counts' && tag !== 'draws') {
    await preview.waitForLoadState('load');
    await moveCaret(page, editor, preview, 'Row 8 of');
    await recordFrames(preview);
    return { editor, preview };
  }
  // The pictures' converted copies land in a later build; the recorder starts after it.
  await preview.waitForTimeout(8_000);
  // The first save after opening settles the pictures' readiness (a converted copy that was missing is
  // swapped in once); one throwaway save before recording leaves the steady state to measure.
  await moveCaret(page, editor, preview, 'Row 8 of');
  expect(SCROLL, 'the preview followed the caret to a line below the top').toBeGreaterThan(50);
  await page.keyboard.type('x');
  await preview.waitForTimeout(6_000);
  await page.keyboard.press('Backspace');
  await preview.waitForTimeout(6_000);
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY))).toBe(SCROLL);
  await recordFrames(preview);
  return { editor, preview };
}

test('typing text and a heading never reloads, shifts or restyles the preview', async ({ page }) => {
  const { editor, preview } = await ready(page);

  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  await verdict(preview, 'ordinary text');

  await page.keyboard.type('\n\n## Seeds\n\nSeeds go in by April.', { delay: 45 });
  await settle(preview, 'Seeds go in by April.');
  await verdict(preview, 'a heading');
});

test('typing a block, an embed, a frontmatter change and a rebuild from elsewhere never reloads, shifts or restyles the preview', async ({ page }) => {
  const { editor, preview } = await ready(page);

  // `:::` opens the block menu and nothing is written until a block is chosen; a known name and Enter
  // write the closing fence too, so none is typed.
  await page.keyboard.type('\n\n:::grid', { delay: 45 });
  await editor.waitForSelector('.cm-tooltip-autocomplete', { timeout: 10_000 });
  await page.keyboard.press('Enter');
  await page.keyboard.type('Inside the block.', { delay: 45 });
  await settle(preview, 'Inside the block.');
  await verdict(preview, 'a block added');
  await page.keyboard.press('ArrowDown'); await page.keyboard.press('End');
  await page.keyboard.press('Shift+ArrowUp'); await page.keyboard.press('Shift+ArrowUp'); await page.keyboard.press('Shift+ArrowUp');
  await page.keyboard.press('Shift+Home'); await page.keyboard.press('Backspace');
  await page.keyboard.press('Backspace');
  await settle(preview, null);
  await verdict(preview, 'a block removed');

  await page.keyboard.type('\n\n![Three](pic-c.png)', { delay: 45 });
  await settle(preview, null);
  // The new picture's converted copies land in a later build, and are fetched once each as it arrives.
  await preview.waitForFunction(() => (window as unknown as { __fetched: string[] }).__fetched.some((u) => /pic-c.*\.webp/.test(u)), null, { timeout: 40_000 });
  await settle(preview, null);
  await verdict(preview, 'an embed line', /pic-c/);
  await preview.evaluate(() => { (window as unknown as { __fetched: string[] }).__fetched = []; });

  writeFileSync(join(serve.site, 'other.md'), '---\ntitle: Another title\n---\nAnother page.\n');
  await settle(preview, null);
  await verdict(preview, 'a change to another page the navigation shows');

  writeFileSync(join(serve.site, 'notes', 'frost.md'), readFileSync(join(serve.site, 'notes', 'frost.md'), 'utf8') + '\nThe well is closed.\n');
  await settle(preview, null);
  await verdict(preview, 'a change to a note the feed and listings carry');

  writeFileSync(join(serve.site, '.moss', 'theme', 'style.css'), THEME('#00c'));
  await preview.waitForFunction(() => { const h = document.querySelector('h1'); return !!h && getComputedStyle(h).color === 'rgb(0, 0, 204)'; }, null, { timeout: 40_000 });
  await settle(preview, null);
  await verdict(preview, 'a stylesheet whose fingerprint changed');
});

test('blank lines refresh the source positions of the page and its embedded paragraph in place', async ({ page }) => {
  const index = join(serve.site, 'index.md');
  const note = join(serve.site, 'notes', 'frost.md');
  const { preview } = await openEditor(page, serve, 'Hello garden');
  for (const [file, text] of [[index, 'Hello garden.'], [note, 'The beds are covered.']]) {
    const passage = preview.locator('p[data-source-line]', { hasText: text }).first();
    await expect(passage).toBeAttached();
    const line = Number(await passage.getAttribute('data-source-line'));
    expect(line).toBeGreaterThan(0);
    const original = readFileSync(file, 'utf8');
    writeFileSync(file, original.replace(text, '\n\n\n\n\n' + text));
    await expect(passage).toHaveAttribute('data-source-line', String(line + 5), { timeout: 30_000 });
    writeFileSync(file, original);
    await expect(passage).toHaveAttribute('data-source-line', String(line), { timeout: 30_000 });
  }
});

test('a frontmatter change to this page never reloads, shifts or restyles the preview', async ({ page }) => {
  const { editor, preview } = await ready(page);
  // The title chip is not a field the editor offers (the page's heading is body text), and a click on the
  // chip bar moves the caret to the top of the page, so the front matter is changed in the file from
  // outside, as the cases below do for other pages. The editor has saved its text by now.
  const index = join(serve.site, 'index.md');
  writeFileSync(index, readFileSync(index, 'utf8').replace('title: Garden\n', 'title: Garden Notes\n'));
  // macOS can take many seconds to report the write; this case judges the preview once it has heard.
  await expect(preview.locator('header').first(), 'the new title never reached the preview: a late or lost file event from macOS, or a change moss dropped').toContainText('Garden Notes', { timeout: 40_000 });
  await settle(preview, null);
  await verdict(preview, 'a frontmatter change to this page, written to the file');
  // The page really took the new title where it shows it: the document's title and the site header.
  expect(await preview.evaluate(() => document.title), 'the new title is the document title').toContain('Garden Notes');
  expect(await preview.evaluate(() => document.querySelector('header')?.textContent ?? ''), 'the new title is in the page header').toContain('Garden Notes');
});

test('a page whose theme script draws into it is updated in place, never reloaded, and never drawn without that work', async ({ page }) => {
  const { preview } = await ready(page);
  await preview.evaluate(() => {
    const w = window as unknown as { __drawn: number[] };
    w.__drawn = [];
    const tick = () => { w.__drawn.push(document.querySelectorAll('figure.drawn').length); requestAnimationFrame(tick); };
    requestAnimationFrame(tick);
  });
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  await verdict(preview, 'a page whose script draws into it');
  const drawn = await preview.evaluate(() => [...new Set((window as unknown as { __drawn: number[] }).__drawn)]);
  expect(drawn, 'every sampled frame held the drawn figure once').toEqual([1]);
});

/** A picture above the typed line that takes a second to arrive, so the page is still short when the reload starts. */
async function holdPicturesBack(page: Page): Promise<void> {
  await page.route(/pic-[ab].*\.(png|webp)/, async (route) => { await new Promise((done) => setTimeout(done, 1_000)); await route.continue(); });
}

/** The person wheels the preview a little, to a place that still shows the line being typed, then types it; the page reloads. */
async function wheelThenType(page: Page, slow: boolean): Promise<void> {
  const { preview } = await ready(page);
  if (slow) await holdPicturesBack(page);
  // The person turns the wheel over the preview, by a few lines, to a place that still shows the line being typed.
  const box = await previewBox(preview);
  const height = await preview.evaluate(() => window.innerHeight);
  const top = (await topOf(preview, 'Row 8 of'))!;
  expect(top, 'the typed line is in view after the follow').toBeGreaterThan(0);
  let delta = Math.round(top - height * 0.6);
  if (Math.abs(delta) < 60) delta = Math.round(top - height * 0.3);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, delta);
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { message: 'the wheel scrolled the preview' }).not.toBe(SCROLL);
  await preview.waitForTimeout(1_000);
  const placed = await preview.evaluate(() => Math.round(window.scrollY));
  const lineTop = (await topOf(preview, 'Row 8 of'))!;
  expect(lineTop, 'the typed line is still in view where the person scrolled to').toBeGreaterThan(0);
  expect(lineTop).toBeLessThan(height - 20);

  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the preview document was reloaded').toBe(true);
  await preview.waitForTimeout(2_000);
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'the place the person scrolled to was kept').toBe(placed);
}

test('a page whose theme script draws into it keeps the place the person scrolled to while the typed line is in view', async ({ page }) => {
  await wheelThenType(page, false);
});

test('a page whose theme script draws into it, and whose pictures arrive late, keeps the place the person scrolled to', async ({ page }) => {
  await wheelThenType(page, true);
});

test('a page whose theme script draws into it keeps the place the person scrolled to from the end of the page', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await editor.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+End');
  await preview.waitForTimeout(2_500);
  const box = await previewBox(preview);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, -Math.round((await preview.evaluate(() => window.innerHeight)) * 0.25));
  await preview.waitForTimeout(1_000);
  const placed = await preview.evaluate(() => Math.round(window.scrollY));
  expect(placed, 'the person scrolled up from the end').toBeLessThan(await preview.evaluate(() => document.documentElement.scrollHeight - window.innerHeight));
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'typing alone left the place the person scrolled to').toBe(placed);
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the preview document was reloaded').toBe(true);
  await preview.waitForTimeout(2_000);
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'the place the person scrolled to was kept').toBe(placed);
});

test('moving the caret off screen scrolls the preview to it', async ({ page }) => {
  const { editor, preview } = await ready(page);
  // Keys carry the caret to a line far below: the editor draws only the lines near its own view.
  const caretLine = () => editor.evaluate(() => (getSelection()?.anchorNode?.parentElement?.closest('.cm-line')?.textContent ?? '').trim());
  for (let n = 0; n < 2; n++) await page.keyboard.press('PageDown');
  let text = await caretLine();
  while (!text) { await page.keyboard.press('ArrowDown'); text = await caretLine(); }
  const line = text.trim();
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'the preview moved' }).toBeGreaterThan(SCROLL);
  await expect.poll(async () => {
    const t = await topOf(preview, line);
    return t !== null && t >= 0 && t < (await preview.evaluate(() => window.innerHeight));
  }, { timeout: 10_000, message: `"${line}" is in view in the preview` }).toBe(true);
});

test('moving the caret off screen scrolls the preview to it while a picture is still on its way', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await holdPicturesBack(page);
  await editor.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+Home');
  await preview.waitForTimeout(2_500);
  const before = await preview.evaluate(() => Math.round(window.scrollY));
  for (let n = 0; n < 2; n++) await page.keyboard.press('PageDown');
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'the preview followed the caret' }).toBeGreaterThan(before);
});

test('a page whose theme script draws into it, with a tall last part, keeps the preview at its end, with the typed words in view, when the editor is there too', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await editor.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+End');
  const atEnd = () => preview.evaluate(() => Math.round(document.documentElement.scrollHeight - window.innerHeight - window.scrollY));
  await expect.poll(atEnd, { timeout: 15_000, message: 'the preview followed the editor to the end' }).toBeLessThanOrEqual(1);
  await preview.waitForTimeout(1_500);
  await holdPicturesBack(page);
  const before = await preview.evaluate(() => Math.round(window.scrollY));
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the preview document was reloaded').toBe(true);
  await preview.waitForTimeout(3_000);
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'the preview did not move up').toBeGreaterThanOrEqual(before - 1);
  const words = await preview.evaluate(() => {
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const at = node.textContent?.indexOf('The beds are dug.') ?? -1;
      if (at < 0) continue;
      const range = document.createRange();
      range.setStart(node, at);
      range.setEnd(node, at + 'The beds are dug.'.length);
      const box = range.getBoundingClientRect();
      return { top: Math.round(box.top), bottom: Math.round(box.bottom), window: window.innerHeight };
    }
    return null;
  });
  expect(words, 'the typed words are on the page').not.toBeNull();
  expect(words!.top, 'the typed words start inside the window').toBeGreaterThanOrEqual(0);
  expect(words!.bottom, 'the typed words end inside the window').toBeLessThanOrEqual(words!.window);
});

test('typing at the end of a page above a long generated list keeps the typed words in view', async ({ page }) => {
  const { editor, preview } = await openEditor(page, serve, 'Hello garden');
  await expect.poll(() => serve.output, { timeout: 90_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  await expect.poll(() => preview.evaluate(() => {
    const last = [...document.querySelectorAll('main p')].find((p) => p.textContent?.includes('The last paragraph.'));
    return !!last && document.documentElement.scrollHeight - window.innerHeight > last.getBoundingClientRect().bottom + window.scrollY;
  }), { timeout: 40_000, message: 'the end of the page is past the text' }).toBe(true);
  await editor.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+End');
  await preview.waitForTimeout(2_500);
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  const top = await topOf(preview, 'The beds are dug.');
  expect(top, 'the typed words start inside the window').toBeGreaterThanOrEqual(0);
  expect(top, 'the typed words are inside the window').toBeLessThan(await preview.evaluate(() => window.innerHeight));
});

/**
 * The person turns the wheel over the preview by `windows` window heights (negative: up) while the
 * caret stays in the editor, to a place that does not show the caret's line. Returns that place.
 */
async function handScroll(page: Page, preview: Frame, windows: number, line = 'Row 8 of'): Promise<number> {
  // The editor's own smooth scroll has finished: a wheel turned during it loses to it.
  await preview.waitForTimeout(1_500);
  const box = await previewBox(preview);
  const height = await preview.evaluate(() => window.innerHeight);
  const before = await preview.evaluate(() => Math.round(window.scrollY));
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, Math.round(height * windows));
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { message: 'the wheel scrolled the preview' }).not.toBe(before);
  await preview.waitForTimeout(1_000);
  const placed = await preview.evaluate(() => Math.round(window.scrollY));
  const lineTop = await topOf(preview, line);
  expect(lineTop === null || lineTop < 0 || lineTop > height - 20, `the caret's line (top ${lineTop}) is out of view where the person scrolled to`).toBe(true);
  await preview.evaluate(() => { (window as unknown as { __scrolls?: number[] }).__scrolls = []; });
  return placed;
}

/**
 * Text added above what the person is looking at moves it by that text's height (the browser keeps
 * what is in view where it is), so the place holds within a few lines; the fault moves it by a window.
 */
const A_FEW_LINES = 90;

/** Every frame the preview drew since the last reset sits within a few lines of `placed`. */
async function stayedAt(preview: Frame, placed: number, label: string): Promise<void> {
  const seen = await preview.evaluate(() => [...new Set((window as unknown as { __scrolls: number[] }).__scrolls)]);
  expect(seen.length, `${label}: frames were sampled`).toBeGreaterThan(0);
  for (const y of seen) expect(Math.abs(y - placed), `${label}: the preview stayed where the person scrolled to (${seen.join(', ')})`).toBeLessThanOrEqual(A_FEW_LINES);
}

for (const [way, windows] of [['down', 1], ['up', -1]] as const) {
  test(`after the person scrolls the preview ${way}, Return, typing, deleting and undo leave its place`, async ({ page }) => {
    const { editor, preview } = await ready(page);
    const placed = await handScroll(page, preview, windows);

    await page.keyboard.press('Enter');
    await preview.waitForTimeout(3_500);
    await stayedAt(preview, placed, 'Return');

    await page.keyboard.type('Sprouts appeared today.', { delay: 45 });
    await settle(preview, 'Sprouts appeared today.');
    await stayedAt(preview, placed, 'typing');
    await expect(editor.locator('.cm-content')).toContainText('Sprouts appeared today.');

    for (let n = 0; n < 7; n++) await page.keyboard.press('Backspace');
    await settle(preview, null);
    await stayedAt(preview, placed, 'deleting');

    await page.keyboard.press('ControlOrMeta+z');
    await settle(preview, null);
    await stayedAt(preview, placed, 'undo');
  });
}

test('a page whose theme script draws into it keeps the place the person scrolled to away from the typed line, through Return, typing and the reload', async ({ page }) => {
  const { preview } = await ready(page);
  const placed = await handScroll(page, preview, 1);
  await page.keyboard.press('Enter');
  await page.keyboard.type('Sprouts appeared today.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('Sprouts appeared today.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the preview document was reloaded').toBe(true);
  await preview.waitForTimeout(2_500);
  expect(Math.abs((await preview.evaluate(() => Math.round(window.scrollY))) - placed), 'the place the person scrolled to was kept').toBeLessThanOrEqual(A_FEW_LINES);
});

test('after the person scrolls the preview, each deliberate move in the editor takes it along again', async ({ page }) => {
  const { editor, preview } = await ready(page);
  const height = await preview.evaluate(() => window.innerHeight);
  const inView = async (text: string) => { const top = await topOf(preview, text); return top !== null && top >= 0 && top < height; };

  // Typing keeps the place; the click on the line just typed is a deliberate move, and brings it in.
  let placed = await handScroll(page, preview, 1);
  await page.keyboard.press('Enter');
  await page.keyboard.type('Sprouts appeared today.', { delay: 45 });
  await settle(preview, 'Sprouts appeared today.');
  await stayedAt(preview, placed, 'typing');
  await editor.locator('.cm-line', { hasText: 'Sprouts appeared today.' }).click({ position: { x: 4, y: 4 } });
  await expect.poll(() => inView('Sprouts appeared today.'), { timeout: 10_000, message: 'a click in the text brought the line in' }).toBe(true);

  // A key that only moves the caret.
  placed = await handScroll(page, preview, 1);
  await page.keyboard.press('ArrowUp');
  await expect.poll(() => inView('Row 8 of'), { timeout: 10_000, message: 'ArrowUp brought the line in' }).toBe(true);

  // A scroll of the editor.
  placed = await handScroll(page, preview, 1);
  await editor.locator('.cm-scroller').hover();
  await page.mouse.wheel(0, 120);
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'the wheel over the editor moved the preview' }).not.toBe(placed);

  // A jump to the end of the file.
  placed = await handScroll(page, preview, 1);
  await page.keyboard.press('ControlOrMeta+End');
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'Cmd+End moved the preview' }).toBeGreaterThan(placed);
});

test('a click on the same spot again, after the person scrolled the preview away from that line, brings the line back', async ({ page }) => {
  const { editor, preview } = await ready(page);
  const height = await preview.evaluate(() => window.innerHeight);
  const row = editor.locator('.cm-line', { hasText: 'Row 20 of' }).first();
  await row.click({ position: { x: 40, y: 8 } });
  await preview.waitForTimeout(2_500);
  await handScroll(page, preview, 1.2, 'Row 20 of');
  await row.click({ position: { x: 40, y: 8 } });
  await expect.poll(async () => { const top = await topOf(preview, 'Row 20 of'); return top !== null && top >= 0 && top < height; }, { timeout: 10_000, message: 'the second click brought the line in' }).toBe(true);
});

// A page whose own script runs is updated in place too: the new page loads in a hidden frame, the
// script runs there, and the result is merged, keeping what the reader did to the live page.

/** A click on the first element matching `selector` (holding `text`), made in the page: the frame sits under the editor's own pointer handling. */
const tap = (preview: Frame, selector: string, text = '') => preview.evaluate(([sel, t]) => { (([...document.querySelectorAll<HTMLElement>(sel)].find((e) => e.textContent!.includes(t)))!).click(); }, [selector, text]);
const kept = (preview: Frame) => preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept === true);
const win = <T>(preview: Frame, read: string) => preview.evaluate((r) => new Function(`return (${r})`)() as T, read);
const reloadedFor = (detail: RegExp) => LOG.filter((l) => /outcome=reload reason=author-script/.test(l) && detail.test(l));

/** Type at the end of the editor's line holding `line`, after the preview has followed the caret there. */
async function typeAt(page: Page, editor: Frame, preview: Frame, line: string, text: string, waitFor: string | null = text.trim()): Promise<void> {
  await moveCaret(page, editor, preview, line);
  await page.keyboard.type(text, { delay: 45 });
  await settle(preview, waitFor);
}

test('[jump] a scripted update leaves the preview where the reader scrolled', async ({ page }) => {
  const { preview } = await ready(page);
  const placed = await handScroll(page, preview, 1);
  const mark = preview.locator('reading-place');
  const length = await mark.getAttribute('data-length');
  await page.keyboard.type(' Edited.', { delay: 45 });
  await settle(preview, 'Edited.');
  expect(await mark.getAttribute('data-length')).not.toBe(length);
  expect(await kept(preview)).toBe(true);
  expect(await preview.evaluate(() => Math.round(scrollY))).toBe(placed);
  await stayedAt(preview, placed, 'scripted edit');
});

test('[counts] a script that counts its runs runs once in the live page, whatever the edits, and its listener answers once', async ({ page }) => {
  const { editor, preview } = await ready(page);
  expect(readFileSync(join(serve.buildDir, 'staging', 'index.html'), 'utf8')).not.toContain('moss-morph-watcher');
  await expect(preview.locator('#moss-morph-watcher')).toHaveCount(1);
  for (const word of [' one.', ' two.', ' three.']) { await page.keyboard.type(word, { delay: 45 }); await settle(preview, word.trim()); }
  await verdict(preview, 'three edits');
  expect(await win<number>(preview, 'window.__runs'), 'the script ran once in the live page').toBe(1);
  await tap(preview, '#toggle');
  expect(await win<number>(preview, 'window.__toggles'), 'one click toggled once').toBe(1);
  expect(await preview.locator('#toggle.on').count()).toBe(1);
});

test('[forever] a page that never settles reloads after the cap, says so, keeps the place, and stays ruled after the reload', async ({ page }) => {
  const { preview } = await ready(page);
  // Type only once the page is ruled: sooner, the edit is declined as not-settled. The ruling outlives reloads.
  await preview.waitForFunction(() => Object.keys(sessionStorage).some((key) => key.startsWith('moss-morph-ruled:')), null, { timeout: 40_000 });
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && !(window as unknown as { __kept?: boolean }).__kept, null, { timeout: 40_000 });
  await expect.poll(() => reloadedFor(/detail=never-settled/).length, { message: 'the log names the cause' }).toBeGreaterThanOrEqual(1);
  const first = reloadedFor(/detail=never-settled/).length;
  // Another change to the page (a picture's converted copy, a second save) reloads it again, at any moment: a read must survive that.
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)).catch(() => null), { message: 'the scroll was kept' }).toBe(SCROLL);
  await page.keyboard.type(' More.', { delay: 45 });
  await expect(preview.locator('body')).toContainText('The beds are dug. More.', { timeout: 40_000 });
  await expect.poll(() => reloadedFor(/detail=never-settled/).length, { timeout: 40_000 }).toBeGreaterThan(first);
});

test('[draws] ten seconds of typing leave at most one hidden frame, the history as it was, and the last words', async ({ page }) => {
  const { preview } = await ready(page);
  await preview.evaluate(() => {
    const w = window as unknown as { __most: number; __history: number };
    w.__most = 0; w.__history = history.length;
    const tick = () => { w.__most = Math.max(w.__most, document.querySelectorAll('iframe[data-moss-scripted-load]').length); requestAnimationFrame(tick); };
    requestAnimationFrame(tick);
  });
  for (let n = 0; n < 40; n++) await page.keyboard.type('word ', { delay: 45 });
  await page.keyboard.type('final.', { delay: 45 });
  await settle(preview, 'final.');
  expect(await win<number>(preview, 'window.__most'), 'hidden frames at once').toBeLessThanOrEqual(1);
  expect(await win<number>(preview, 'history.length === window.__history ? 1 : 0'), 'the history grew').toBe(1);
  await verdict(preview, 'rapid typing');
});

test('[cards] a card keeps what a click did, and a card added by an edit answers a click', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await tap(preview, 'main li', 'Card two');
  await typeAt(page, editor, preview, 'Card three', ' edited.');
  expect(await kept(preview), 'an edit of a card merged').toBe(true);
  expect(await preview.locator('main li.picked', { hasText: 'Card two' }).count(), 'the click was kept').toBe(1);
  await page.keyboard.press('Enter');
  await page.keyboard.type('Card four', { delay: 45 });
  await settle(preview, 'Card four');
  expect(reloadedFor(/detail=listener/).length, 'a new card with a handler reloads, saying why').toBe(1);
  await tap(preview, 'main li', 'Card four');
  expect(await preview.locator('main li.picked', { hasText: 'Card four' }).count(), 'the new card answers a click').toBe(1);
});

test('[filter] a card the script never saw reloads, and a plain paragraph merges', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await page.keyboard.type(' A plain word.', { delay: 45 });
  await settle(preview, 'A plain word.');
  expect(await kept(preview), 'a paragraph merged').toBe(true);
  await typeAt(page, editor, preview, 'Card three', '\nCard four', 'Card four');
  expect(reloadedFor(/detail=script-wrote/).length, 'a card of the stored list reloads').toBe(1);
  await tap(preview, 'main li', 'Card four');
  expect(await preview.locator('main li.picked', { hasText: 'Card four' }).count(), 'the new card answers a click').toBe(1);
});

test('[canvas] a canvas the script drew is never blank, and a new heading with one reloads', async ({ page }) => {
  const { preview } = await ready(page);
  const inked = () => preview.evaluate(() => [...document.querySelectorAll('canvas.mark')].map((c) => (c as HTMLCanvasElement).getContext('2d')!.getImageData(5, 5, 1, 1).data[3]));
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  expect(await kept(preview), 'an edit elsewhere merged').toBe(true);
  expect(await inked(), 'the canvas kept its drawing').toEqual([255]);
  await page.keyboard.type('\n\n## Seeds', { delay: 45 });
  await settle(preview, 'Seeds');
  expect(reloadedFor(/detail=canvas/).length, 'a heading with a canvas reloads').toBe(1);
  expect(await inked(), 'both canvases drawn').toEqual([255, 255]);
});

test('[focus] a script that takes the focus does not take it from the editor', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  await page.keyboard.type(' More.', { delay: 45 });
  await settle(preview, 'More.');
  await expect(editor.locator('.cm-content')).toContainText('The beds are dug. More.');
  expect(await page.evaluate(() => document.activeElement?.id), 'the editor kept the keyboard').toBe('moss-editor-frame');
});

test('[sound] the hidden frame plays no sound', async ({ page }) => {
  const { preview } = await ready(page);
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  expect(await win<number>(preview, 'window.__played || 0'), 'media played in the hidden frame').toBe(0);
  expect(await kept(preview)).toBe(true);
});

test('[disclosure] an answer the reader opened stays open while its text is edited', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await tap(preview, '.q');
  const open = () => preview.evaluate(() => ({ expanded: document.querySelector('.q')!.getAttribute('aria-expanded'), shown: !(document.querySelector('.a') as HTMLElement).hidden, answer: document.querySelector('.a')!.textContent }));
  await page.keyboard.type(' Elsewhere.', { delay: 45 });
  await settle(preview, 'Elsewhere.');
  expect(await open()).toMatchObject({ expanded: 'true', shown: true });
  await typeAt(page, editor, preview, 'Card one', ' edited.');
  expect(await open(), 'the edit landed in the answer and it stayed open').toMatchObject({ expanded: 'true', shown: true, answer: expect.stringContaining('Card one edited.') });
  expect(await kept(preview)).toBe(true);
  await tap(preview, '.q');
  expect((await open()).shown, 'the control still answers').toBe(false);
});

test('[carousel] a carousel stays on its slide through edits, answers its controls, and reloads for a new slide', async ({ page }) => {
  const { editor, preview } = await ready(page);
  const at = () => preview.evaluate(() => ({ idx: (window as unknown as { __idx: number }).__idx, dom: [...document.querySelectorAll('main ul > li')].findIndex((s) => s.classList.contains('active')) }));
  await tap(preview, '#next'); await tap(preview, '#next');
  await page.keyboard.type(' Elsewhere.', { delay: 45 });
  await settle(preview, 'Elsewhere.');
  expect(await at()).toEqual({ idx: 2, dom: 2 });
  await typeAt(page, editor, preview, 'Card three', ' edited.');
  expect(await at()).toEqual({ idx: 2, dom: 2 });
  await tap(preview, '#prev');
  expect(await at(), 'the control moves from the slide it was on').toEqual({ idx: 1, dom: 1 });
  expect(await kept(preview)).toBe(true);
  // A fresh carousel shows only its first slide. The fourth is present but hidden.
  await typeAt(page, editor, preview, 'Card three', '\nCard four', null);
  await expect(preview.locator('main ul > li')).toHaveCount(4, { timeout: 40_000 });
  expect(reloadedFor(/detail=script-wrote/).length, 'a new slide reloads').toBe(1);
  await tap(preview, '#prev');
  await expect(preview.locator('main ul > li.active')).toHaveText('Card four');
});

test('[timer] a carousel that advances by a timer keeps the slide it is on', async ({ page }) => {
  const { preview } = await ready(page);
  await preview.waitForFunction(() => (window as unknown as { __idx: number }).__idx >= 1, null, { timeout: 20_000 });
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  const now = await preview.evaluate(() => ({ idx: (window as unknown as { __idx: number }).__idx, dom: [...document.querySelectorAll('main ul > li')].findIndex((s) => s.classList.contains('active')) }));
  expect(now.idx, 'the script and the page agree').toBe(now.dom);
  expect(now.idx, 'it did not start again').toBeGreaterThanOrEqual(1);
  expect(await kept(preview)).toBe(true);
});

test('[reveal] what scrolling marked stays marked through an edit, and after a reload that restored the scroll', async ({ page }) => {
  const { preview } = await ready(page);
  const seen = () => preview.evaluate(() => [...document.querySelectorAll('main p')].flatMap((p, i) => (p.classList.contains('seen') ? [i] : [])));
  for (const round of ['before', 'after a reload']) {
    await handScroll(page, preview, 2);
    await preview.waitForTimeout(800);
    const marked = await seen();
    expect(marked.length, `${round}: scrolling marked paragraphs`).toBeGreaterThan(3);
    await page.keyboard.type(' x', { delay: 45 });
    await settle(preview, null);
    expect(await kept(preview), `${round}: merged`).toBe(true);
    const after = await seen();
    expect(marked.filter((i) => !after.includes(i)), `${round}: marks were lost`).toEqual([]);
    if (round === 'before') {
      await preview.evaluate(() => location.reload());
      await preview.waitForTimeout(4_000);
      await recordFrames(preview);
    }
  }
  expect(reloadedFor(/detail=observed-style/)).toHaveLength(0);
  const file = join(serve.site, 'index.md');
  await expect(preview.locator('#observed.before')).toHaveCount(1);
  writeFileSync(file, readFileSync(file, 'utf8').replace('class="before"', 'class="after"'));
  await expect(preview.locator('#observed.after')).toHaveCount(1, { timeout: 40_000 });
  expect(reloadedFor(/detail=observed-style/)).toHaveLength(1);
});

test('[field] what the reader typed into a field the script made stays', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await preview.locator('#note').fill('hello');
  await typeAt(page, editor, preview, 'Row 8 of', ' The beds are dug.');
  expect(await preview.locator('#note').inputValue()).toBe('hello');
  expect(await kept(preview)).toBe(true);
});

test('[details] a disclosure the reader closed stays closed', async ({ page }) => {
  const { preview } = await ready(page);
  await tap(preview, 'summary', 'More');
  expect(await preview.locator('details[open]').count()).toBe(0);
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  expect(await preview.locator('details[open]').count(), 'it stayed closed').toBe(0);
  expect(await kept(preview)).toBe(true);
});

test('[late] a block the script draws once scrolled to shows an edit of its source, or the page reloads', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await handScroll(page, preview, 3, 'Row 8 of');
  await preview.waitForFunction(() => !!document.querySelector('.late-block'), null, { timeout: 15_000 });
  // CodeMirror mounts only nearby lines. Wrapped rows take more than one ArrowDown.
  await moveCaret(page, editor, preview, 'Row 8 of');
  const row = editor.locator('.cm-line', { hasText: 'Row 30 of' });
  await expect.poll(async () => {
    if (await row.count()) return true;
    await page.keyboard.press('PageDown');
    return false;
  }).toBe(true);
  await moveCaret(page, editor, preview, 'Row 30 of');
  // The script only redraws after a reload if its source is still in view.
  const box = await previewBox(preview);
  const top = (await topOf(preview, 'Row 30 of'))!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, Math.round(top - box.height / 2));
  const distance = async (y: number) => Math.abs((await topOf(preview, 'Row 30 of') ?? Infinity) - y);
  await expect.poll(() => distance(box.height / 2)).toBeLessThan(A_FEW_LINES);
  const anchor = (await topOf(preview, 'Row 30 of'))!;
  LOG = [];
  await preview.evaluate(() => { (window as unknown as { __kept: boolean }).__kept = true; });
  await page.keyboard.type(' EDITED.', { delay: 45 });
  await expect(row).toContainText('EDITED.');
  const source = preview.locator('main p').filter({ hasText: 'Row 30 of' });
  const block = preview.locator('.late-block');
  const deadline = Date.now() + 20_000;
  const remaining = () => ({ timeout: Math.max(1, deadline - Date.now()) });
  await expect(source).toContainText('EDITED.', remaining());
  const merged = await kept(preview);
  console.log('[late]', { merged, anchor, top: await topOf(preview, 'Row 30 of'), blocks: await block.allTextContents(), refresh: LOG });
  if (!merged) {
    expect(reloadedFor(/detail=script-wrote/)).toHaveLength(1);
    await expect.poll(() => distance(anchor), remaining()).toBeLessThanOrEqual(A_FEW_LINES);
    await expect(source).toBeInViewport(remaining());
    // Scroll restoration can precede the new document's scroll listener.
    if (!await block.count()) {
      console.log('[late] restored without a block, revealing it with one wheel gesture');
      await page.mouse.wheel(0, 60);
    }
  }
  await expect(block).toHaveText(await source.innerText(), remaining());
});
