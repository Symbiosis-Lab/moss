/**
 * The browser editor `moss edit --serve` serves: the sign-in link opens the
 * shell, the preview frame shows the site, the editor opens on the page, a
 * keystroke reaches the file and the preview follows it, and the "Open on
 * another device" panel names `--public-url` when there is no HTTPS origin.
 *
 * Then a PDF opened from its embed card draws in the file viewer. The source
 * route serves every file sandboxed, so a file in the folder cannot run
 * script on the origin that shows it; this pins that the browser's PDF viewer
 * still draws under that policy (Chromium: its viewer frame loads; WebKit
 * draws in place and exposes no frame, so the response and the viewer's
 * element are what it can check), and that the viewer stays once the preview
 * has followed to the PDF's own address.
 *
 * Then the editor follows the preview back: a page opened from the file tree
 * enters the preview's back/forward history, and a click
 * from it to the home page must still bring the editor to the home page's file.
 * And a click in the page while the editor shows a file that is no page (the
 * footer) opens the page's own file at the place clicked. In a `:::grid` of the
 * built page, a double click on a column's second line puts the caret on that line, not the column's first.
 * A single click on text in a long page washes that line in the editor and
 * scrolls it into view; in a grid column it picks the click's own line.
 *
 * Then an event's `start` and `end` open the browser's own date and time
 * controls from the page properties, in the narrowest popover and in both
 * themes: leaving a value untouched keeps the file byte for byte however it
 * was written, and a chosen date and time reach the file in the form the
 * build draws.
 *
 * Then two new pages in a row in one folder, `Workshops`: the second is
 * `untitled 2.md`, its address (`workshops/untitled-2/`) spells neither name,
 * and no build has mapped it, so the editor opens it only if the address is
 * matched back to the file.
 *
 * Then a folder's own page that lists its folder by name carries no
 * missing-file mark, while an embed of a folder that does not exist does.
 *
 * Then the file tree lists the root's pages in the order the built nav does.
 *
 * Then a new page in a language folder, named with spaces and capitals: the
 * preview shows it at its address before it has any text, in no listing, and
 * after one typed word it is an ordinary page its folder lists.
 *
 * Then Alt with an arrow on a `:::` block's opening fence moves the whole
 * block, and on a line in its body stops at the closing fence.
 *
 * Then the `:::` fences of a paired block hang in the margin beside a rail, at
 * a phone width and past the reading measure, and an unpaired one stays in the
 * text; Backspace on a hung fence unwraps the block in one undo step, and a
 * fence marker opens no line-type menu where a heading's `#` does.
 *
 * Then the create menu offers a page's version in another language only when
 * it has none: a version linked by `translationKey` under another file name
 * counts.
 *
 * Then a page renamed in the folder while the preview shows it: the preview
 * follows it to the folder's address, never `index.html`, because the frame's
 * address is what Copy page address copies.
 *
 * Then an edit to a dated note changes the feed the page links as
 * `alternate`, and the preview still updates the page in place rather than
 * reloading it, since the page loads nothing from its feed.
 *
 * Then the address of a page just made, which the preview loads again with a
 * stamp on the frame's address once its first build ends: the right-click
 * hands that address to the menu the desktop opens, whose page entry copies it
 * without the stamp.
 *
 * Then pointing at the page, at a phone width and a desktop one: with Alt
 * held over the preview the element
 * under the pointer is outlined above the frame with a label naming it and its
 * line (a nav link names the page it comes from), an element no source owns
 * stays unoutlined, a click puts the editor's
 * caret on the line without following the link under it, and arrow keys walk
 * to the parent, the first child and the siblings. Without Alt the same click
 * follows the link, and the toggle in the title bar keeps pointing on and,
 * at a phone width, clear of the address pill.
 *
 * Then, at a phone and a desktop width, the widget under a theme stylesheet's
 * token line: a colour's swatch writes a pick, a font token offers the faces
 * the file declares, a spacing token offers the file's own steps and writes
 * one from the keyboard, one undo takes it back, and a value with no choices
 * gets a plain field. Each write leaves every other byte of the file as it was.
 *
 * Ports: playwright/gate-ports.ts, keys `browser-editor:ui` /
 * `browser-editor:preview`. Config: playwright/browser-editor.config.ts.
 */
import { test, expect, type Frame, type Locator, type Page } from '../../support/browser-test';
import { type Dirent, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { crc32, deflateSync } from 'node:zlib';
import { join } from 'node:path';
import { png } from '../../e2e/helpers/contents-ruler-site';
import { pngRows } from '../../../apps/desktop/tests/render-gates/editor/harness/png';
import { frameOf, openEditor as openEditorFrames, openShell, useEditServe } from '../../e2e/helpers/edit-serve';
import { buildPreviewCtxEntries, type PreviewCtxPayload } from '../../../packages/moss-ui/src/ui/preview/preview-context-menu';

// Event pages, each linking to the next: the forms a person writes by hand,
// one the build rejects, and the empty field an event template leaves.
const EVENTS: Record<string, string> = {
  'talk.md': '---\ntitle: Talk\nstart: 2026-12-01\nend: "2026-12-01 21:00"\n---\nA talk. [Next](walk.md)\n',
  'walk.md': '---\ntitle: Walk\nstart: 2026-12-1\nend: 2026-12-02T10:00\n---\nA walk. [Next](fair.md)\n',
  'fair.md': '---\ntitle: Fair\nstart:\n---\nA fair.\n',
};

const BLOCKS = '---\ntitle: Blocks\n---\nIntro paragraph.\n\n:::callout\nFirst inside.\n\nSecond inside.\n:::\n\nAfter the block.\n';

const FENCES = '---\ntitle: Fences\n---\n# Heading\n\n:::grid\nOne.\n\n::::buttons\n[Go](about.md)\n::::\n:::\n\nA paragraph.\n\n:::note\n';

// Three blocks deep, with the marks the margin holds: a heading, a quote, a run of three pictures, a PDF, a missing file.
const MARGIN = '---\ntitle: Margin\n---\nPlain line.\n\n:::grid\n## Inner heading\n\n> Inner quote\n\n![[s-1.png]]\n![[s-2.png]]\n![[s-3.png]]\n\n> [!tip]\n> Called out.\n\n::::buttons\n[Go](about.md)\n\n:::::callout\nDeep text.\n:::::\n::::\n:::\n\n![[doc.pdf]]\n\n![[nowhere.png]]\n';

// Six blocks deep (the first nameless), with the marks the margin holds at every depth: a `###`, a quote, a tile, a grid divider; a fence of five colons; and the same marks outside any block to measure against.
const LOOK = '---\ntitle: Look\n---\n### Outside heading\n\n> Outside quote\n\n![[s-1.png]]\n\n![[a-picture-with-a-very-long-name-that-has-no-break-and-so-wraps-at-every-width-we-measure-here.png]]\n\nOpening line.\n\n:::{.shelf}\nShelf words.\n### Shelf heading\n\n::::grid 2\nLeft cell.\n+++\n> Cell quote\n::::\n\n::::callout\n### Callout heading\n###### Tiny heading\n\n:::::buttons\n[Go](about.md)\n\n::::::callout\n![[s-2.png]]\n\n:::::::callout\n::::::::callout\n### Sixth heading\n#### Fourth marks\n##### Fifth marks\n###### Sixth marks\nSixth words.\n::::::::\n:::::::\n::::::\n:::::\n::::\n:::\n\nClosing line.\n';

const CELLS = '---\ntitle: Cells\n---\n:::grid 2\nOne.\n+++\nTwo.\n:::\n\n:::buttons\n[Go](about.md)\n+++\n[Back](/)\n:::\n';

const SECTIONS = '---\ntitle: Sections\n---\n## Alpha\n\nalpha text\n\n## Beta\n\nbeta text\n\n### Beta sub\n\nsub text\n\n:::callout\nBeta block.\n:::\n\n## Gamma\n\ngamma text\n';

const EMBEDS = '---\ntitle: Embeds\n---\n# Embeds\n\n![[meetings/|style:summary]]\n![[Workshops/]]\n![[nowhere/|style:summary]]\n\nAfter.\n';
const DRAG = '---\ntitle: Drag\n---\n# One\n\nIntro.\n\n:::callout\nInside.\n:::\n\nMiddle.\n\n## Sub\n\nsub text\n\n# Two\n\ntwo text\n';

const ONE_PAGE_PDF =
  '%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n' +
  '3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n';

const CASE_PAGE = '---\ntitle: Case\n---\nA case.\n\n' +
  [1, 2, 3, 4, 5, 6].map((n) => `![[slide-0${n}.jpg|800x450]]\n\n`).join('') + '![[chart.jpg]]\n\n![](here.png)\n\nThe end.\n';
// Every kind of picture the preview's menu tells apart, at known body lines:
// a hero (fence on 1), a body picture (5), two pictures on one line (7),
// a grid that crops its cells (10, 12, 14) and a listing card's cover (17).
const PICTURES = ['---', 'title: Pictures', '---',
  ':::hero {image=wide.png max-height=200px}', '# Pictures', ':::', '',
  '![A room](room.png)', '',
  '![Twin|](sq.png) ![Pair|](wide.png)', '',
  ':::grid 3', '![One|](room.png)', '+++', '![Two|](wide.png)', '+++', '![Three|](room.png)', ':::', '',
  '![[picnotes/|style:summary]]', ''].join('\n');
const PICTURE_MENU = 'a right-click on a picture in the preview';

const NO_DRAWN = 'a picture or player is never drawn under its line';
// Each source line below, in its own spelling, carries one picture or player; the gallery's three lines are one run.
const NO_DRAWN_PAGE = ['---', 'title: Nodrawn', '---', 'Plain line.', '',
  '![[f1.png]]', '', '![alt one](f2.png)', '', '![[f3.png|800x450]]', '', '![alt four|50%](f4.png)', '',
  '[![alt five](f5.png)](about.md)', '', '[![[f6.png|alt six]](about.md)', '',
  ':::gallery', '![[g1.png]]', '![[g2.png]]', '![[g3.png]]', ':::', '',
  '![[clip.mp4]]', '', '![[sound.mp3]]', '',
  ':::hero', '![[h1.png]]', '# Hero title', ':::', '',
  ':::hero {image=h2.png}', '# Second hero', ':::', '', 'Last line.', ''].join('\n');
const KEYBOARD_ONLY = ['f5', 'f6', 'h2'];
const NO_DRAWN_FILES = ['f1', 'f2', 'f3', 'f4', 'f5', 'f6', 'g1', 'g2', 'g3', 'h1', 'h2'];
const COLOUR_GATE = 'a colour in a theme stylesheet has a swatch, and a pick from it is written to the file';
// A heading, a paragraph with a link, and a grid of two columns, at known lines of the file.
const POINT_PAGE = '---\ntitle: Point\n---\n## Point here\n\nIntro words and [About](about.md).\n\n:::grid 2\nLeft words.\n+++\nRight words.\n:::\n\n> [!note]+ Open fold\n> Folded words.\n';
// A paragraph below an embedded five-line note: the click must land on its own line, not the line the inlined note pushed it to.
const BELOW_EMBED_PAGE = '---\ntitle: Below\n---\n![[below-note]]\n\nAfter the embed.\n';
const BELOW_EMBED_NOTE = '---\ntitle: Below note\n---\nn1\n\nn2\n\nn3\n';
const POINT = 'pointing at the page';
const POINT_THEME = ':root {\n  --moss-color-text: #222;\n}\nh2 {\n  color: var(--moss-color-text);\n}\n';

const STYLES_GATE = 'a widget under a theme token line edits only that value';
// Invented tokens of every kind: a colour, two faces and a token naming one, a spacing scale and a token on one of its steps, and a value with no choices.
const STYLES_THEME = [':root {',
  '  --ledger-ink: #2b6a4f;',
  '  --ledger-face-text: "Fieldwork Sans", system-ui, sans-serif;',
  "  --ledger-face-display: 'Orchard Serif', Georgia, serif;",
  '  --ledger-body-face: var(--ledger-face-text);',
  '  --ledger-space-1: 0.25rem;',
  '  --ledger-space-2: 0.5rem;',
  '  --ledger-space-3: 1rem;',
  '  --ledger-gap: var(--ledger-space-2);',
  '  --ledger-ease: cubic-bezier(0.2, 0, 0, 1);',
  '  --ledger-room: var(--moss-space-sm);',
  '}',
  'body { color: var(--ledger-ink); font-family: var(--ledger-body-face); }',
  'body { background-color: #f3e7d3; }',
  'main { gap: var(--ledger-gap); transition-timing-function: var(--ledger-ease); }', ''].join('\n');
// A theme with one colour token, redefined for the dark theme, a length token,
// a zero, a keyword and a token on a spacing scale's step, at known lines; and a page whose elements use them each
// a different way, long enough to scroll.
const REACH_THEME = [
  ':root {',
  '  --fixture-ink: #2a3b4c;',
  '  --fixture-gap: 1.5rem;',
  '}',
  ':root[data-theme="dark"] {',
  '  --fixture-ink: #c4d5e6;',
  '}',
  'h2 { color: var(--fixture-ink); }',
  'h3 { color: var(--fixture-ink); transition: color 2s; padding-block-start: var(--fixture-gap); }',
  'blockquote::before { content: "\\201C"; color: var(--fixture-ink); }',
  ':root {',
  '  --fixture-radius: 0;',
  '  --fixture-shadow: none;',
  '}',
  'blockquote { border-radius: var(--fixture-radius); }',
  'h2 { box-shadow: var(--fixture-shadow); }',
  ':root {',
  '  --fixture-step-1: 0.5rem;',
  '  --fixture-step-2: 1rem;',
  '  --fixture-step-3: 2rem;',
  '  --fixture-pad: var(--fixture-step-1);',
  '}',
  'blockquote { padding-inline-start: var(--fixture-pad); }',
  '',
].join('\n');
// Two headings (one with an inner word that only inherits the colour), a heading that fades, a quote with a mark before it.
const REACH_PAGE = '---\ntitle: Reach\n---\n## First heading\n\nPlain words.\n\n## Second *inner* heading\n\n### Fading heading\n\n> A quote.\n\n' + Array.from({ length: 40 }, (_, i) => `Filler ${i}.`).join('\n\n') + '\n';
const REACH = 'the reach of a theme token';

const PROVENANCE = 'content embedded from another file opens that file at its line, and leaves scroll sync on the page';
// One note embedded at the top level, one in a callout, one in a list item, with the page's own paragraphs on both
// sides: near either end of the page the preview reports that end, and the editor goes there whatever the line.
const ownParagraphs = (from: number) => Array.from({ length: 60 }, (_, i) => `Own paragraph ${from + i}.\n\n`).join('');
const PROVENANCE_PAGE = '---\ntitle: Provenance\n---\n' + ownParagraphs(1) +
  '![[prov-top]]\n\n> [!note] Box\n> Box words.\n>\n> ![[prov-box]]\n\n- own item\n- ![[prov-item]]\n\n' + ownParagraphs(61);

const PICTURE_GATE = 'a picture added, landed, replaced, renamed and moved shows in the preview each time';

/** A PNG of a diagonal gradient, large enough that its encode outlasts the build after it. */
function gradient(width: number, height: number, tint: number): Buffer {
  const rows = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0, at = 0; y < height; y++) {
    rows[at++] = 0;
    for (let x = 0; x < width; x++) {
      rows[at++] = (x + y) & 255;
      rows[at++] = tint;
      rows[at++] = (x ^ y) & 255;
    }
  }
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const frame = Buffer.alloc(body.length + 8);
    frame.writeUInt32BE(data.length, 0);
    body.copy(frame, 4);
    frame.writeUInt32BE(crc32(body), body.length + 4);
    return frame;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), chunk('IHDR', header), chunk('IDAT', deflateSync(rows, { level: 1 })), chunk('IEND', Buffer.alloc(0))]);
}

const ONE_PIXEL_PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==', 'base64');

const serve = useEditServe('browser-editor', (site, testInfo) => {
  writeFileSync(join(site, 'index.md'), '---\ntitle: Garden\n---\nHello garden.\n\n![[doc.pdf]]\n\n[Talk](talk.md)\n\n[To the workshops](/workshops/)\n\n[To the case](en/writing/case.md)\n\n[About](about.md)\n\n[To the Chinese pages](/zh-hans/)\n\n' +
    ':::grid 2\nBeds are dug in March.\n\nSeeds go in by April.\n+++\nWater comes from the well.\n\nThe well is closed in winter.\n:::\n');
  for (const [name, text] of Object.entries(EVENTS)) writeFileSync(join(site, name), text);
  writeFileSync(join(site, 'doc.pdf'), ONE_PAGE_PDF);
  writeFileSync(join(site, 'footer.md'), 'Tended by hand.\n');
  // Long enough that its last lines start outside both panes.
  writeFileSync(join(site, 'almanac.md'), '---\ntitle: Almanac\n---\n' +
    Array.from({ length: 80 }, (_, i) => `Entry ${i + 1} of the almanac.\n\n`).join('') +
    ':::grid 2\nFrost comes early.\n\nSnow stays late.\n+++\nCranes pass over.\n\nThe pond freezes last.\n:::\n\nThe shed holds a spade,\na rake\nand a hoe.\n');
  mkdirSync(join(site, 'events'));
  mkdirSync(join(site, 'Workshops'));
  writeFileSync(join(site, 'Workshops', 'index.md'), '---\ntitle: Workshops\n---\nAll workshops.\n');
  writeFileSync(join(site, 'events', 'reading-circle.md'), '---\ntitle: Reading circle\n---\nWe read together.\n\n[Back home](/)\n');
  mkdirSync(join(site, 'meetings'));
  writeFileSync(join(site, 'meetings', 'meetings.md'), '---\ntitle: Meetings\n---\nOurs:\n\n![[meetings/|style:summary]]\n\nGone:\n\n![[nowhere/|style:summary]]\n');
  writeFileSync(join(site, 'meetings', 'first.md'), '---\ntitle: First\n---\nThe first meeting.\n');
  // A page two folders down, seven of whose pictures are not in the folder,
  // and a second page with two.
  mkdirSync(join(site, 'en', 'writing'), { recursive: true });
  mkdirSync(join(site, 'drafts'));
  writeFileSync(join(site, 'en', 'writing', 'case.md'), CASE_PAGE);
  writeFileSync(join(site, 'en', 'writing', 'here.png'), ONE_PIXEL_PNG);
  writeFileSync(join(site, 'en', 'writing', 'other.md'), '---\ntitle: Other\n---\nNothing missing.\n');
  writeFileSync(join(site, 'drafts', 'd.md'), '---\ntitle: D\n---\n![](gone-a.png)\n\n![](pics/gone-b.png)\n');
  mkdirSync(join(site, 'zh-hans'));
  writeFileSync(join(site, 'zh-hans', 'index.md'), '---\ntitle: 花园\n---\n你好，花园。\n');
  // Only the picture menu's tests: their five rows make the open file tree
  // tall enough that the others' editor is too short to keep a revealed line in view.
  if (testInfo.titlePath.includes(PICTURE_MENU)) {
    writeFileSync(join(site, 'pictures.md'), PICTURES);
    writeFileSync(join(site, 'room.png'), png(60, 90, [150, 110, 90]));
    writeFileSync(join(site, 'wide.png'), png(120, 60, [90, 120, 150]));
    writeFileSync(join(site, 'sq.png'), png(60, 60, [120, 150, 90]));
    mkdirSync(join(site, 'picnotes'));
    writeFileSync(join(site, 'picnotes', 'first.md'), '---\ntitle: First\ncover: ../room.png\n---\nA first note.\n');
  }
  if (testInfo.title.startsWith(NO_DRAWN)) {
    writeFileSync(join(site, 'nodrawn.md'), NO_DRAWN_PAGE);
    for (const name of NO_DRAWN_FILES) writeFileSync(join(site, `${name}.png`), png(80, 60, [120, 140, 90]));
    writeFileSync(join(site, 'clip.mp4'), Buffer.alloc(2048));
    writeFileSync(join(site, 'sound.mp3'), Buffer.alloc(2048));
  }
  if (testInfo.title === COLOUR_GATE) {
    mkdirSync(join(site, '.moss', 'theme'), { recursive: true });
    writeFileSync(join(site, '.moss', 'theme', 'style.css'), ':root {\n  --ink: #f08;\n}\n');
  }
  if (testInfo.titlePath.includes(POINT)) {
    writeFileSync(join(site, 'point.md'), POINT_PAGE);
    writeFileSync(join(site, 'below-embed.md'), BELOW_EMBED_PAGE);
    writeFileSync(join(site, 'below-note.md'), BELOW_EMBED_NOTE);
    mkdirSync(join(site, '.moss', 'theme'), { recursive: true });
    writeFileSync(join(site, '.moss', 'theme', 'style.css'), POINT_THEME);
  }
  if (testInfo.title === TREE_ORDER) {
    writeFileSync(join(site, 'yarrow.zh.md'), '---\ntitle: Yarrow\n---\nA plant.\n');
    const home = readFileSync(join(site, 'index.md'), 'utf8');
    writeFileSync(join(site, 'index.md'), home.replace('title: Garden\n', 'title: Garden\nsort: [yarrow]\n'));
  }
  if (testInfo.title.startsWith(STYLES_GATE)) {
    mkdirSync(join(site, '.moss', 'theme'), { recursive: true });
    writeFileSync(join(site, '.moss', 'theme', 'style.css'), STYLES_THEME);
  }
  if (testInfo.title === PROVENANCE) {
    writeFileSync(join(site, 'provenance.md'), PROVENANCE_PAGE);
    for (const [name, line] of [['top', 'Top target.'], ['box', 'Box target.'], ['item', 'Item target.']]) {
      writeFileSync(join(site, `prov-${name}.md`), `---\npartial: true\n---\nOpening of ${name}.\n\n${line}\n`);
    }
  }
  if (testInfo.title === PICTURE_GATE) {
    mkdirSync(join(site, 'pictures'));
    writeFileSync(join(site, 'pictures', 'door.png'), gradient(800, 600, 40));
    writeFileSync(join(site, 'album.md'), '---\ntitle: Album\n---\nAn album.\n\n![Door](pictures/door.png)\n\n![Later](pictures/later.png)\n\nLast line.\n');
  }
  writeFileSync(join(site, 'blocks.md'), BLOCKS);
  writeFileSync(join(site, 'fences.md'), FENCES);
  writeFileSync(join(site, 'cells.md'), CELLS);
  writeFileSync(join(site, 'margin.md'), MARGIN);
  writeFileSync(join(site, 'look.md'), LOOK);
  for (const n of [1, 2, 3]) writeFileSync(join(site, `s-${n}.png`), png(60, 60, [90 + 20 * n, 120, 150]));
  writeFileSync(join(site, 'drag.md'), DRAG);
  writeFileSync(join(site, 'embeds.md'), EMBEDS);
  writeFileSync(join(site, 'sections.md'), SECTIONS);
  writeFileSync(join(site, 'about.md'), '---\ntitle: About\ntranslationKey: about\n---\nAbout the garden. [Talk](talk.md)\n');
  writeFileSync(join(site, 'zh-hans', '关于.md'), '---\ntitle: 关于\ntranslationKey: about\n---\n关于花园。\n');
  // A published address gives the site its feed, which every page links as
  // `alternate`, and a dated note is in that feed.
  mkdirSync(join(site, '.moss'), { recursive: true });
  writeFileSync(join(site, '.moss', 'config.toml'), '[site]\nurl = "https://garden.example.org"\n');
  mkdirSync(join(site, 'notes'));
  writeFileSync(join(site, 'notes', 'first-frost.md'), '---\ntitle: First frost\ndate: 2026-10-01\n---\nThe beds are covered.\n');
  // A page that owns a script, which draws into it as a theme's map does. In a folder, so the tree the drag test measures keeps its length.
  writeFileSync(join(site, 'notes', 'drawn.md'), '---\ntitle: Drawn\n---\n' + Array.from({ length: 80 }, (_, i) => `Row ${i} of the drawn page.`).join('\n\n') + '\n');
  writeFileSync(join(site, 'notes', 'drawn.js'), "document.querySelector('main').append(Object.assign(document.createElement('figure'), { className: 'drawn' }));\n");
  if (testInfo.titlePath.includes(REACH)) {
    writeFileSync(join(site, 'reach.md'), REACH_PAGE);
    mkdirSync(join(site, '.moss', 'theme'));
    writeFileSync(join(site, '.moss', 'theme', 'style.css'), REACH_THEME);
  }
}, {
  // The new-page test reads the rename's own request from the log.
  MOSS_LOG_LEVEL: 'info',
});

/**
 * Open the file tree's list from the root crumb, unless it is open, and wait
 * for the panel to finish growing. The crumb is a folder, with
 * `aria-expanded`, only once the file list has arrived; a click before that
 * opens nothing. Rows move while the panel grows, so a click made then can
 * press one row and release on another, which the tree takes as a click on no row.
 */
async function openTreeRoot(editor: Frame) {
  const root = editor.locator('.seg.bc[data-path=""][aria-expanded]');
  await expect(root).toBeVisible({ timeout: 30_000 });
  if ((await root.getAttribute('aria-expanded')) === 'false') await root.click();
  await expect(root).toHaveAttribute('aria-expanded', 'true');
  await editor.waitForFunction(() => document.querySelector('.nav-surface')?.getAnimations().length === 0);
}

/**
 * Whether a file under `dir` has a name matching `name`. The encoder removes its
 * scratch folders while a build runs, so a folder gone mid-walk holds nothing.
 */
function holds(dir: string, name: RegExp): boolean {
  let entries: Dirent[];
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === 'ENOENT') return false;
    throw e;
  }
  return entries.some((e) => (e.isDirectory() ? holds(join(dir, e.name), name) : name.test(e.name)));
}

/** Sign in, wait for the home page in the preview, and open the editor beside it. */
const openEditor = (page: Page) => openEditorFrames(page, serve, 'Hello garden');

/** Leaves for `path` once, as a site script does, and waits for that page to load and hold `shows`. */
async function visit(preview: Frame, path: string, shows = 'body') {
  // A build's reload can replace the page before the call runs or answers; waitForFunction then makes it again in the new page.
  await preview.waitForFunction((to) => { if (location.pathname !== to) location.assign(to); return true; }, path);
  await preview.waitForFunction(([at, sel]) => location.pathname === at && document.readyState === 'complete' && document.querySelector(sel) !== null, [path, shows], { timeout: 30_000 });
}

test('Back and Forward keep both panes together across a page link and an editor-opened image', async ({ page }) => {
  const { shell, editor, preview } = await openEditor(page);
  const about = async () => {
    await expect(preview.locator('body')).toContainText('About the garden.');
    await expect(editor.locator('.cm-content')).toContainText('About the garden.');
  };
  const image = async () => {
    await expect(preview.locator('img[src*="s-1."]')).toBeVisible();
    await expect(editor.locator('.moss-file-viewer img[alt="s-1.png"]')).toBeVisible();
  };
  await preview.click('a:has-text("About")');
  await about();
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="s-1.png"]');
  await image();
  await expect(shell.locator('#btn-nav-back')).toBeEnabled();
  await shell.click('#btn-nav-back');
  await about();
  await shell.click('#btn-nav-forward');
  await image();
});

test('the browser editor boots, saves, opens a sandboxed PDF in the file viewer, and follows the preview home', async ({ page, browserName }) => {
  const { shell, editor, preview } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await editor.click('.cm-line:has-text("Hello garden")');
  await page.keyboard.type(' Typed in a browser.');
  await expect.poll(() => readFileSync(join(serve.site, 'index.md'), 'utf8'), { timeout: 15_000 }).toContain('Typed in a browser.');
  await preview.waitForFunction(() => document.body?.innerText.includes('Typed in a browser'), null, { timeout: 30_000 });

  await shell.click('#moss-device-button');
  await shell.waitForFunction(() => document.querySelector('dialog')?.textContent?.includes('--public-url'), null, { timeout: 5_000 });
  await shell.press('dialog', 'Escape');

  const pdfResponse = page.waitForResponse((r) => r.url().includes('/__moss/source/doc.pdf'), { timeout: 15_000 });
  // The preview follows to the PDF's own address, and the shell asks what backs it.
  const backing = page.waitForResponse(
    (r) => r.url().endsWith('/resolve_page_source') && (r.request().postData() ?? '').includes('doc.pdf'),
    // Its clock starts before the click and the viewer's mount, which take up to 15 s of their own on a loaded machine.
    { timeout: 30_000 },
  );
  // Every PDF viewer the editor mounts or removes from here on, read as the test's last step.
  await editor.evaluate(() => {
    const seen = ((window as unknown as { pdfViewers: { mounted: number; removed: number } }).pdfViewers = { mounted: 0, removed: 0 });
    const viewers = (nodes: NodeList): number =>
      [...nodes].filter((n) => n instanceof Element && (n.matches('embed.moss-file-viewer__pdf') || n.querySelector('embed.moss-file-viewer__pdf'))).length;
    new MutationObserver((records) => {
      for (const r of records) {
        seen.mounted += viewers(r.addedNodes);
        seen.removed += viewers(r.removedNodes);
      }
    }).observe(document, { childList: true, subtree: true });
  });
  await editor.click('.cm-line:has-text("doc.pdf") .cm-lp-link-dest', { modifiers: ['ControlOrMeta'] });
  const viewer = await editor.waitForSelector('embed.moss-file-viewer__pdf', { timeout: 15_000 });
  const pdf = await pdfResponse;
  expect(pdf.status()).toBe(200);
  expect((await pdf.allHeaders())['content-security-policy']).toMatch(/^sandbox;/);
  // The answer is the PDF itself, so the editor stays on the viewer it opened:
  // the same element, neither replaced by a pane nor mounted again.
  expect((await (await backing).json()).source_path).toMatch(/doc\.pdf$/);
  // The editor records the answer in its own address as it applies it, and a
  // second load of a file already in its viewer would replace the viewer in
  // the same turn: once the address is there, so is the outcome.
  await expect.poll(() => editor.evaluate(() => location.search), { timeout: 10_000 }).toContain('doc.pdf');
  expect(await viewer.evaluate((el) => el.isConnected), 'the viewer the click opened is still on screen').toBe(true);
  if (browserName === 'chromium') {
    // The built page embeds the same PDF, so the preview has a viewer frame of
    // its own; only one under the editor's embed counts.
    const underTheEmbed = (f: Frame | null): boolean => !!f && (f.url().includes('/__moss/source/doc.pdf') || underTheEmbed(f.parentFrame()));
    await expect
      .poll(() => page.frames().some((f) => f.url().startsWith('chrome-extension://') && f.url().endsWith('/index.html') && underTheEmbed(f)), {
        timeout: 15_000,
        message: "the PDF viewer frame under the editor's embed",
      })
      .toBe(true);
  }
  expect(
    await editor.evaluate(() => (window as unknown as { pdfViewers: unknown }).pdfViewers),
    'the editor mounted one PDF viewer and never took it down',
  ).toEqual({ mounted: 1, removed: 0 });

  await test.step('the editor follows the preview home from a page opened in the file tree', async () => {
    const openFile = () => editor.evaluate(() => decodeURIComponent(location.search));
    await openTreeRoot(editor);
    await editor.click('.seg[data-path="events"]:not(.bc)');
    await editor.click('.seg[data-path="events/reading-circle.md"]');
    await expect.poll(openFile, { timeout: 15_000 }).toContain('reading-circle.md');
    await preview.waitForFunction(() => document.body?.innerText.includes('We read together'), null, { timeout: 30_000 });
    await preview.click('a:has-text("Back home")');
    await preview.waitForFunction(() => document.body?.innerText.includes('Hello garden'), null, { timeout: 30_000 });
    await expect.poll(openFile, { timeout: 15_000, message: 'the file the editor shows once the preview is home' }).toContain('index.md');
    await expect(editor.locator('.cm-content')).toContainText('Hello garden');
  });

  // A pick leaves the keyboard in the preview, so the caret is read from the editor's state, not the DOM selection.
  const caretLine = () => editor.evaluate(() => {
    const view = (document.querySelector('.cm-content') as unknown as { cmTile?: { root?: { view?: { state: { selection: { main: { head: number } }; doc: { lineAt(at: number): { text: string } } } } } } } | null)?.cmTile?.root?.view;
    return view ? view.state.doc.lineAt(view.state.selection.main.head).text : '';
  });

  await test.step('a click in the page brings the editor back from another file, and a double click puts the caret there', async () => {
    // The footer is no page of its own: the preview stays on the home page.
    // The footer asks before it opens; answered "don't ask again" here.
    await editor.evaluate(() => localStorage.setItem('moss.specialFile.skipConfirm.footer', '1'));
    const openFooter = async () => {
      // The root crumb toggles the list: open it only when it is closed.
      await openTreeRoot(editor);
      await editor.click('.seg[data-path="footer.md"]');
      // The editor's own address names a file only when the preview follows to it, so the text is read.
      await expect(editor.locator('.cm-content')).toContainText('Tended by hand', { timeout: 15_000 });
      await page.waitForTimeout(500); // the settle after the footer reveal
    };

    await openFooter();
    await preview.click('p:has-text("Hello garden")');
    await expect(editor.locator('.cm-content'), 'the file the editor shows after one click').toContainText('Hello garden', { timeout: 15_000 });

    await openFooter();
    await preview.dblclick('p:has-text("Hello garden")');
    await expect(editor.locator('.cm-content'), 'the file the editor shows after the double click').toContainText('Hello garden', { timeout: 15_000 });
    await expect.poll(caretLine, { timeout: 15_000, message: 'the line the caret is on' }).toContain('Hello garden');
  });

  await test.step("a double click on a grid column's second line puts the caret on that line", async () => {
    // The build marks a column with its range and each line in it with its own line.
    const secondLine = preview.locator('.moss-grid-card[data-source-range]').nth(1).locator('p[data-source-line]').nth(1);
    await expect(secondLine).toHaveText('The well is closed in winter.');
    await page.waitForTimeout(500); // page clicks wait while the editor settles on the file the last step loaded
    await secondLine.dblclick();
    await expect.poll(caretLine, { timeout: 15_000, message: "the line the caret is on in the grid's second column" }).toContain('The well is closed in winter');
  });

  await test.step('a second new page in a folder opens in the editor', async () => {
    const openFile = () => editor.evaluate(() => decodeURIComponent(location.search));
    // Reached as a visitor would: the editor follows the preview into the folder.
    await preview.click('a:has-text("To the workshops")');
    await expect.poll(openFile, { timeout: 15_000 }).toContain('Workshops/index.md');
    await editor.hover('#editor-create-btn');
    await expect(editor.locator('#editor-create-btn')).toHaveAttribute('data-tooltip', /Workshops/);
    await editor.click('#editor-create-btn');
    await expect.poll(openFile, { timeout: 15_000 }).toContain('Workshops/untitled.md');
    // The preview follows to the new page's address and the shell asks what backs it.
    const backing = page.waitForResponse(
      (r) => r.url().endsWith('/resolve_page_source') && (r.request().postData() ?? '').includes('workshops/untitled-2'),
      { timeout: 30_000 },
    );
    await editor.click('#editor-create-btn');
    await expect.poll(openFile, { timeout: 15_000 }).toContain('Workshops/untitled 2.md');
    expect((await (await backing).json()).source_path, 'the file behind the new address').toMatch(/Workshops\/untitled 2\.md$/);
    await expect(editor.locator('body')).not.toContainText('No page to edit');
    await editor.click('.cm-content');
    await page.keyboard.type('Second new page.');
    await expect.poll(() => readFileSync(join(serve.site, 'Workshops', 'untitled 2.md'), 'utf8'), { timeout: 15_000 }).toContain('Second new page.');
  });
});

test('a click on text in the page puts the caret on its line in the editor and brings it into view', async ({ page }) => {
  const { editor, preview } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="almanac.md"]');
  await preview.waitForFunction(() => document.body?.innerText.includes('Entry 1 of the almanac'), null, { timeout: 30_000 });
  await expect(editor.locator('.cm-content')).toContainText('Entry 1 of the almanac', { timeout: 15_000 });
  await page.waitForTimeout(700); // outlasts the longest hold in editor-link.ts SETTLE_MS, during which page clicks are ignored

  // The caret's line, and whether the editor's own scroll area shows it. A pick leaves the keyboard in the preview.
  const caret = () => editor.evaluate(() => {
    const view = (document.querySelector('.cm-content') as unknown as { cmTile?: { root?: { view?: { state: { selection: { main: { head: number } }; doc: { lineAt(at: number): { text: string } } } } } } } | null)?.cmTile?.root?.view;
    const text = view ? view.state.doc.lineAt(view.state.selection.main.head).text : '';
    const line = [...document.querySelectorAll('.cm-line')].find((l) => l.textContent === text);
    if (!line) return { text, shown: false };
    const at = line.getBoundingClientRect();
    const area = line.closest('.cm-scroller')!.getBoundingClientRect();
    return { text, shown: at.top >= area.top && at.bottom <= area.bottom };
  });

  // The editor draws only the lines near its scroll position.
  expect(await editor.locator('.cm-line:has-text("Entry 70 of the almanac.")').count(), 'the far line before the click').toBe(0);
  await preview.locator('p:has-text("Entry 70 of the almanac.")').click();
  await expect.poll(caret, { timeout: 10_000, message: 'the caret after a click on a far paragraph' })
    .toEqual({ text: 'Entry 70 of the almanac.', shown: true });

  await preview.locator('p:has-text("Entry 3 of the almanac.")').click();
  await expect.poll(caret, { timeout: 10_000, message: 'the caret after a click back near the top' })
    .toEqual({ text: 'Entry 3 of the almanac.', shown: true });

  // Inside a grid column the click picks its own line, not the column.
  await preview.locator('.moss-grid-card p:has-text("The pond freezes last.")').click();
  await expect.poll(caret, { timeout: 10_000, message: 'the caret after a click inside a grid column' })
    .toEqual({ text: 'The pond freezes last.', shown: true });

  // A paragraph written over several lines puts the caret on its first.
  await preview.locator('p:has-text("The shed holds")').click();
  await expect.poll(caret, { timeout: 10_000, intervals: [50], message: 'the caret after a click on a paragraph over three lines' })
    .toEqual({ text: 'The shed holds a spade,', shown: true });
});

/** Show the folder's internal files and open the theme stylesheet. */
async function openThemeCss(editor: Frame, text: string) {
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await editor.evaluate(() => {
    localStorage.setItem('moss-editor-show-internal', 'true');
    document.dispatchEvent(new CustomEvent('editor:internal-toggle-changed', { detail: true }));
  });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path=".moss"]:not(.bc)');
  await editor.click('.seg[data-path=".moss/theme"]:not(.bc)');
  await editor.click('.seg[data-path=".moss/theme/style.css"]');
  await expect(editor.locator('.cm-content')).toContainText(text, { timeout: 15_000 });
}

test(COLOUR_GATE, async ({ page }) => {
  const { editor } = await openEditor(page);
  await openThemeCss(editor, '#f08');

  const swatch = editor.locator('.cm-moss-swatch');
  await expect(swatch).toHaveCount(1);
  await swatch.click();
  await expect(editor.locator('input.cm-moss-colour-input')).toHaveCount(1);
  // The platform's own picker cannot be driven; its input is, as the picker sets it.
  await editor.evaluate(() => {
    const input = document.querySelector<HTMLInputElement>('input.cm-moss-colour-input')!;
    input.value = '#a1b2c3';
    input.dispatchEvent(new Event('input'));
    input.dispatchEvent(new Event('change'));
  });
  await expect.poll(() => readFileSync(join(serve.site, '.moss', 'theme', 'style.css'), 'utf8'), { timeout: 15_000 })
    .toBe(':root {\n  --ink: #a1b2c3;\n}\n');
});

for (const width of [420, 1280]) {
  test(`${STYLES_GATE} at ${width}px`, async ({ page }) => {
    // The editor opens beside the preview only at a desktop width; the width is set once it is open.
    const { editor, preview } = await openEditor(page);
    await page.setViewportSize({ width, height: 844 });
    await openThemeCss(editor, '--ledger-ink');
    const themeFile = () => readFileSync(join(serve.site, '.moss', 'theme', 'style.css'), 'utf8');
    const widget = editor.locator('.cm-moss-token');
    /** Put the caret on a token's line, past its text, and wait for the widget of that kind, whole in view and in the text column. */
    const onLine = async (token: string, kind: string) => {
      await editor.locator(`.cm-line:has-text("${token}:")`).click({ position: { x: 4, y: 4 } });
      await expect(widget).toHaveAttribute('data-kind', kind);
      await expect(widget).toHaveCount(1);
      await expect(widget).toBeInViewport({ ratio: 1 });
      await expect(async () => {
        const g = await editor.evaluate((name) => {
          const box = document.querySelector('.cm-moss-token')!.getBoundingClientRect();
          const scroller = document.querySelector<HTMLElement>('.cm-scroller')!;
          const area = scroller.getBoundingClientRect();
          const line = [...document.querySelectorAll<HTMLElement>('.cm-line')].find((l) => l.textContent!.includes(`${name}:`))!;
          const next = document.querySelector('.cm-moss-token-row')!.nextElementSibling!.getBoundingClientRect();
          return {
            left: box.left - (line.getBoundingClientRect().left + parseFloat(getComputedStyle(line).paddingLeft)),
            rightRoom: area.left + scroller.clientWidth - box.right,
            nextBelow: next.top - box.bottom,
            barRoom: area.bottom - box.bottom,
          };
        }, token);
        // The text column's left edge, inside the scroller, above the next line, and clear of the 64 px insert bar.
        expect(Math.abs(g.left), JSON.stringify(g)).toBeLessThanOrEqual(1);
        expect(g.rightRoom, JSON.stringify(g)).toBeGreaterThanOrEqual(0);
        expect(g.nextBelow, JSON.stringify(g)).toBeGreaterThanOrEqual(0);
        expect(g.barRoom, JSON.stringify(g)).toBeGreaterThanOrEqual(64);
      }).toPass({ timeout: 5_000 });
    };
    /** The theme file with one line replaced and every other byte as it was. */
    const withLine = (from: string, to: string) => {
      expect(STYLES_THEME.split(from).length, `${from} is one whole line of the fixture`).toBe(2);
      return STYLES_THEME.replace(from, to);
    };

    // A colour: the aid's swatch opens its picker, and the pick rewrites that one line.
    await onLine('--ledger-ink', 'colour');
    const swatch = widget.locator('button.cm-moss-token-swatch');
    await expect(swatch).toHaveAccessibleName('Pick a colour');
    await swatch.click();
    await expect(editor.locator('input.cm-moss-colour-input')).toHaveCount(1);
    // The platform's own picker cannot be driven; its input is, as the picker sets it.
    await editor.evaluate(() => {
      const input = document.querySelector<HTMLInputElement>('input.cm-moss-colour-input')!;
      input.value = '#a1b2c3';
      input.dispatchEvent(new Event('input'));
      input.dispatchEvent(new Event('change'));
    });
    const afterColour = withLine('  --ledger-ink: #2b6a4f;', '  --ledger-ink: #a1b2c3;');
    await expect.poll(themeFile, { timeout: 15_000 }).toBe(afterColour);

    // Faces: the two the theme declares, the token's own one pressed.
    await onLine('--ledger-body-face', 'font');
    await expect(widget.getByRole('group', { name: 'Face for --ledger-body-face' })).toBeVisible();
    await expect(widget.locator('button.cm-moss-token-face')).toHaveText(['Fieldwork Sans', 'Orchard Serif']);
    await expect(widget.locator('button[aria-pressed="true"]')).toHaveText('Fieldwork Sans');

    // Steps: the theme's own scale, reached from the keyboard, writes the next step in the line's own var() form.
    await onLine('--ledger-gap', 'steps');
    const steps = widget.getByRole('slider', { name: 'Step for --ledger-gap' });
    await expect(widget.locator('.cm-moss-token-ticks span')).toHaveText(['1', '2', '3']);
    await expect(steps).toHaveAttribute('aria-valuetext', '2 · 0.5rem');
    await page.keyboard.press('ControlOrMeta+k');
    await expect(steps).toBeFocused();
    await page.keyboard.press('ArrowRight');
    const afterStep = afterColour.replace('  --ledger-gap: var(--ledger-space-2);', '  --ledger-gap: var(--ledger-space-3);');
    await expect.poll(themeFile, { timeout: 15_000 }).toBe(afterStep);
    await expect(steps).toHaveAttribute('aria-valuetext', '3 · 1rem');

    // One undo takes back the step and nothing before it.
    await page.keyboard.press('Escape');
    await page.keyboard.press('ControlOrMeta+z');
    await expect.poll(themeFile, { timeout: 15_000 }).toBe(afterColour);

    // A value with nothing to choose from: a plain field holding it.
    await onLine('--ledger-ease', 'value');
    await expect(widget.getByRole('textbox', { name: 'Value of --ledger-ease' })).toHaveValue('cubic-bezier(0.2, 0, 0, 1)');

    // The build's own spacing scale, which the theme does not declare: steps in the build's order, one written line.
    await onLine('--ledger-room', 'steps');
    const room = widget.getByRole('slider', { name: 'Step for --ledger-room' });
    await expect(widget.locator('.cm-moss-token-ticks span')).toHaveText(['xs', 'sm', 'md', 'lg', 'xl', '2xl']);
    await expect(room).toHaveAttribute('aria-valuetext', 'sm · 1rem');
    await page.keyboard.press('ControlOrMeta+k');
    await expect(room).toBeFocused();
    await page.keyboard.press('ArrowRight');
    const afterRoom = afterColour.replace('  --ledger-room: var(--moss-space-sm);', '  --ledger-room: var(--moss-space-md);');
    await expect.poll(themeFile, { timeout: 15_000 }).toBe(afterRoom);

    // A colour on a rule line: its swatch opens the site's palette, not the picker, and the accent writes var() and restyles the page.
    const background = () => preview.evaluate(() => getComputedStyle(document.body).backgroundColor);
    expect(await background()).toBe('rgb(243, 231, 211)');
    // The picker's input stays in the page once made, so count the picker opening, not the input.
    await editor.evaluate(() => {
      const opened = window as unknown as { pickerOpens: number };
      opened.pickerOpens = 0;
      const proto = HTMLInputElement.prototype;
      const count = <A extends unknown[], R>(open: (this: HTMLInputElement, ...a: A) => R) => function (this: HTMLInputElement, ...a: A): R {
        if (this.type === 'color') opened.pickerOpens += 1;
        return open.apply(this, a);
      };
      if (proto.showPicker) proto.showPicker = count(proto.showPicker);
      proto.click = count(proto.click);
    });
    await editor.locator('.cm-line:has-text("body { background-color")').locator('.cm-moss-swatch').click();
    await expect(widget).toHaveAttribute('data-kind', 'palette');
    expect(await editor.evaluate(() => (window as unknown as { pickerOpens: number }).pickerOpens)).toBe(0);
    await widget.getByRole('button', { name: '--moss-color-accent', exact: true }).click();
    await expect.poll(themeFile, { timeout: 15_000 }).toBe(afterRoom.replace('background-color: #f3e7d3;', 'background-color: var(--moss-color-accent);'));
    await expect.poll(background, { timeout: 15_000 }).toBe('rgb(45, 90, 45)');
    await expect(widget.getByRole('button', { name: '--moss-color-accent', exact: true })).toHaveAttribute('aria-pressed', 'true');
  });
}

test('Alt with an arrow moves a ::: block whole from its fence, and keeps a body block inside it', async ({ page }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="blocks.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Second inside.', { timeout: 15_000 });
  const file = () => readFileSync(join(serve.site, 'blocks.md'), 'utf8');
  const caretLine = () => editor.evaluate(() => {
    const at = getSelection()?.focusNode;
    return (at instanceof Element ? at : at?.parentElement)?.closest('.cm-line')?.textContent ?? null;
  });

  await editor.locator('.cm-line', { hasText: ':::callout' }).click();
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(file, { timeout: 15_000, message: 'the file after Alt-Up on the opening fence' })
    .toBe('---\ntitle: Blocks\n---\n:::callout\nFirst inside.\n\nSecond inside.\n:::\n\nIntro paragraph.\n\nAfter the block.\n');
  expect(await caretLine(), 'the caret stays on the moved fence').toBe(':::callout');

  await editor.locator('.cm-line', { hasText: 'Second inside.' }).click();
  await page.keyboard.press('Alt+ArrowDown');
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(file, { timeout: 15_000, message: 'the file after Alt-Down then Alt-Up on a body line' })
    .toBe('---\ntitle: Blocks\n---\n:::callout\nSecond inside.\n\nFirst inside.\n:::\n\nIntro paragraph.\n\nAfter the block.\n');
  expect(await caretLine(), 'the caret moves with its block').toBe('Second inside.');
});

test('Alt with an arrow on a heading moves its whole section past its sibling, one undo step per move', async ({ page }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="sections.md"]');
  await expect(editor.locator('.cm-content')).toContainText('gamma text', { timeout: 15_000 });
  const file = () => readFileSync(join(serve.site, 'sections.md'), 'utf8');
  const undo = () => page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  const ALPHA = '## Alpha\n\nalpha text', BETA = '## Beta\n\nbeta text\n\n### Beta sub\n\nsub text\n\n:::callout\nBeta block.\n:::', GAMMA = '## Gamma\n\ngamma text';
  const doc = (...parts: string[]) => '---\ntitle: Sections\n---\n' + parts.join('\n\n') + '\n';
  const heading = editor.locator('.cm-line', { hasText: /^#*\s*Beta$/ });

  await heading.click();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(file, { timeout: 15_000, message: 'the file after Alt-Down on a section heading' }).toBe(doc(ALPHA, GAMMA, BETA));
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(file, { timeout: 15_000, message: 'the file after Alt-Up' }).toBe(doc(ALPHA, BETA, GAMMA));
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(file, { timeout: 15_000, message: 'the file after Alt-Up past the first sibling' }).toBe(doc(BETA, ALPHA, GAMMA));
  await undo();
  await expect.poll(file, { timeout: 15_000, message: 'one undo restores a single move' }).toBe(doc(ALPHA, BETA, GAMMA));
  await undo();
  await expect.poll(file, { timeout: 15_000, message: 'a second undo restores the move before it' }).toBe(doc(ALPHA, GAMMA, BETA));
});

test('paired ::: fences hang in the margin, no block indented, an unpaired one stays text, and Backspace unwraps the block', async ({ page }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="fences.md"]');
  await expect(editor.locator('.cm-content')).toContainText('A paragraph.', { timeout: 15_000 });
  const file = () => readFileSync(join(serve.site, 'fences.md'), 'utf8');
  const line = (text: string) => editor.locator('.cm-line', { hasText: text });
  // Where the line's marker ends and its text begins, and the rail's box.
  const geometry = (text: string) => line(text).evaluate((el) => {
    const hang = el.querySelector('.cm-hang')?.getBoundingClientRect();
    const own = el.getBoundingClientRect();
    const textLeft = own.left + parseFloat(getComputedStyle(el).paddingLeft);
    return {
      hung: !!hang, hangRight: hang?.right ?? null, hangLeft: hang?.left ?? null, textLeft,
      menuTarget: !!el.querySelector('.cm-hang[data-indicator]'),
    };
  });

  // The reading inset is spine + gutter in a pane up to about 797px wide and (pane - measure) / 2 beyond it: the panes run from the narrowest through both sides of that switch.
  const pane = () => editor.evaluate(() => document.querySelector('.cm-scroller')!.clientWidth);
  const inset = () => line('One.').evaluate((el) => parseFloat(getComputedStyle(el).paddingLeft));
  let narrowInset = 0;
  for (const [width, regime] of [[420, 'below'], [780, 'below'], [820, 'above'], [1600, 'above']] as const) {
    await page.setViewportSize({ width, height: 900 });
    await expect.poll(async () => (await pane() > 797) === (regime === 'above'), { message: `the editor pane at ${width}px` }).toBe(true);
    const paneWidth = await pane(), padding = await inset();
    console.log(`hung fences: viewport ${width}px, editor pane ${paneWidth}px, text inset ${padding}px`);
    if (regime === 'below') narrowInset = narrowInset || padding;
    else expect(padding, 'past the switch the inset grows with the pane').toBeGreaterThan(narrowInset);
    const rails = async (text: string) => (await paintOf(line(text))).rails;
    const open = { ...(await geometry(':::grid')), rails: await rails(':::grid') };
    expect(open.hung, `the opening fence hangs at ${width}px`).toBe(true);
    expect(open.hangRight!, 'the marker ends before the text column').toBeLessThanOrEqual(open.textLeft);
    expect(open.hangLeft!, 'the marker is not clipped off the left edge').toBeGreaterThanOrEqual(0);
    expect(open.rails.length, 'one rail beside the outer fence').toBe(1);
    expect(open.rails[0].right, "the outer block's rail ends before its fence's marker").toBeLessThanOrEqual(open.hangLeft! - 1);

    // No block indents: a nested fence, a body line and a nested block's body start where the outer fence's text does.
    const nested = { ...(await geometry('::::buttons')), rails: await rails('::::buttons') };
    expect(nested.hung).toBe(true);
    const body = { ...(await geometry('One.')), rails: await rails('One.') };
    expect(body.hung).toBe(false);
    for (const g of [nested, body, await geometry('[Go]')]) expect(Math.abs(g.textLeft - open.textLeft), 'text starts at the same x at every depth').toBeLessThanOrEqual(1);
    expect(Math.abs(nested.hangRight! - open.hangRight!), 'the marks share one column').toBeLessThanOrEqual(1);
    expect(nested.rails.length, 'a nested line draws one rail more').toBe(body.rails.length + 1);

    const close = await line(':::').evaluateAll((els) => els.map((el) => ({ text: el.textContent, hung: !!el.querySelector('.cm-hang') })));
    expect(close.filter((l) => l.hung).length, 'both closing fences hang and so does the outer opening one').toBeGreaterThanOrEqual(3);

    const lone = { ...(await geometry(':::note')), rails: await rails(':::note') };
    expect(lone.hung, 'an unpaired fence stays in the text column').toBe(false);
    expect(lone.rails).toHaveLength(0);
  }

  await editor.locator('.cm-line', { hasText: '# Heading' }).locator('.cm-hang').click();
  await expect(editor.locator('[role="menu"]')).toBeVisible();
  await page.keyboard.press('Escape');
  await line(':::grid').locator('.cm-hang').click();
  expect(await editor.evaluate(() => getSelection()?.toString().startsWith(':::grid')), "a press on a block's ::: selects the block").toBe(true);
  await page.waitForTimeout(300);
  expect(await editor.locator('[role="menu"], [role="dialog"], .moss-menu').count(), 'a fence marker opens no menu or panel').toBe(0);
  expect(file(), 'a press on a fence marker writes nothing').toBe(FENCES);

  // The press moved nothing; the caret goes to the start of the fence's text, where Backspace unwraps.
  await line(':::grid').click();
  await page.keyboard.press('Home');
  await page.keyboard.press('Backspace');
  await expect.poll(file, { timeout: 15_000, message: 'the file after Backspace on the hung opening fence' })
    .toBe('---\ntitle: Fences\n---\n# Heading\n\nOne.\n\n::::buttons\n[Go](about.md)\n::::\n\nA paragraph.\n\n:::note\n');
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  await expect.poll(file, { timeout: 15_000, message: 'one undo restores the block' }).toBe(FENCES);
});

for (const width of [420, 1280]) test(`a +++ is one object at ${width}px: centred on its dashed line, crossed by the arrows, selected by a click, joined by Backspace and Delete, never moved`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="cells.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Two.', { timeout: 15_000 });
  const file = () => readFileSync(join(serve.site, 'cells.md'), 'utf8');
  const line = (text: string) => editor.locator('.cm-line', { hasText: text });
  const caretLine = () => editor.evaluate(() => { const n = getSelection()?.anchorNode; return { text: (n instanceof Element ? n : n?.parentElement)?.closest('.cm-line')?.textContent ?? null, offset: getSelection()?.anchorOffset ?? -1 }; });
  const undo = () => page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  const grid = editor.locator('.cm-sc-line-divider').first();

  const centres = await grid.evaluate((el) => {
    const row = el.getBoundingClientRect(), mark = el.querySelector('.cm-hang')!.getBoundingClientRect();
    return { rowMid: row.top + row.height / 2, markMid: mark.top + mark.height / 2, markRight: mark.right, textLeft: row.left + parseFloat(getComputedStyle(el).paddingLeft), label: el.getAttribute('data-label') };
  });
  expect(Math.abs(centres.markMid - centres.rowMid), 'the mark is centred on the dashed line').toBeLessThanOrEqual(1.5);
  expect(centres.markRight, 'the mark hangs in the margin').toBeLessThanOrEqual(centres.textLeft);
  expect(centres.label).toBe('Cell 2');
  expect(await editor.locator('.cm-sc-line-divider').nth(1).getAttribute('data-label'), 'a buttons block labels no cell').toBeNull();

  // The arrows cross it, keeping the column.
  await line('One.').click();
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  expect(await caretLine(), '↓ lands on the next cell at the same column').toEqual({ text: 'Two.', offset: 1 });
  await page.keyboard.press('ArrowUp');
  expect(await caretLine(), '↑ comes back').toEqual({ text: 'One.', offset: 1 });
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowRight');
  expect(await caretLine(), '→ from the end of the cell crosses it').toEqual({ text: 'Two.', offset: 0 });
  await page.keyboard.press('ArrowLeft');
  expect(await caretLine(), '← from the next cell crosses it back').toEqual({ text: 'One.', offset: 4 });

  // A click anywhere on the row selects its line; Alt with an arrow moves nothing.
  await grid.click({ position: { x: 200, y: 4 } });
  expect(await editor.evaluate(() => getSelection()?.toString()), 'a click on the row selects the `+++`').toBe('+++');
  await grid.locator('.cm-hang').click();
  expect(await editor.evaluate(() => getSelection()?.toString()), 'so does a click on its mark').toBe('+++');
  await page.keyboard.press('Alt+ArrowUp');
  await page.keyboard.press('Alt+ArrowDown');
  await page.waitForTimeout(400);
  expect(file(), 'a `+++` is never moved').toBe(CELLS);

  // Backspace and Delete join the cells and leave a blank line, so two paragraphs never merge.
  const JOINED = CELLS.replace('One.\n+++\nTwo.', 'One.\n\nTwo.');
  await page.keyboard.press('Backspace');
  await expect.poll(file, { timeout: 15_000, message: 'a selected `+++` is joined by Backspace' }).toBe(JOINED);
  await undo();
  await expect.poll(file, { timeout: 15_000, message: 'one undo puts it back' }).toBe(CELLS);
  await line('Two.').click();
  await page.keyboard.press('Home');
  await page.keyboard.press('Backspace');
  await expect.poll(file, { timeout: 15_000, message: 'Backspace at the start of the next cell' }).toBe(JOINED);
  await undo();
  await expect.poll(file, { timeout: 15_000 }).toBe(CELLS);
  await line('One.').click();
  await page.keyboard.press('End');
  await page.keyboard.press('Delete');
  await expect.poll(file, { timeout: 15_000, message: 'Delete at the end of the cell before' }).toBe(JOINED);
});

/** A tile asks for its picture only once it is on screen, so scroll it into the scroller until it has one. */
const pictureOnScreen = (tile: Locator) => expect(async () => {
  await tile.evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await expect(tile).toHaveAttribute('data-tile-img', '', { timeout: 2_000 });
}).toPass({ timeout: 60_000 });

/** Resolves once `read` gives the same value twice, 300 ms apart: a layout still settling moves under a measure. */
async function untilStill(read: () => Promise<number>, message: string) {
  let last = NaN;
  await expect.poll(async () => last === (last = await read()), { intervals: [300], timeout: 15_000, message }).toBe(true);
}

/** The margin page, open in the editor, with the rows' measurements. */
async function openMargin(page: Page) {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="margin.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Deep text.', { timeout: 15_000 });
  const line = (text: string | RegExp) => editor.locator('.cm-line', { hasText: text });
  const left = (text: string | RegExp) => line(text).evaluate((el) => el.getBoundingClientRect().left + parseFloat(getComputedStyle(el).paddingLeft));
  return { editor, line, left };
}

/**
 * What a line paints, read from a screenshot of the line itself: its rails and its shade, as x in the frame. Rails and shade are layers of the line's own background, so pixels are the only honest reading. A rail is a run of pixels that differs from what the line shows under it (the shade, or the page); the shade is the run of tinted pixels that ends at the line's right edge. Rows 1 and h-2 are read: a rail is straight only if both rows agree. Pixels are whole, so positions are good to a pixel.
 */
async function paintOf(line: Locator, k = 1) {
  const geo = await line.evaluate((el) => {
    const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
    // A quote's bar stands in the indent past the reading inset; only what is left of the inset can be a block's rail.
    const quote = el.classList.contains('cm-lp-blockquote') ? parseFloat(cs.getPropertyValue('--moss-quote-indent')) || 0 : 0;
    return { left: r.left, inset: parseFloat(cs.paddingLeft) - quote, shaded: el.classList.contains('cm-sc-shaded') };
  });
  const { w, h, px } = pngRows(await line.screenshot({ scale: k === 1 ? 'css' : 'device', animations: 'disabled' }));
  const far = (a: number[], b: number[]) => Math.max(...a.map((c, i) => Math.abs(c - b[i])));
  // Two CSS px in from the line's edges: rows at the edge are antialiased where a line starts between pixels.
  const top = 2 * k - 1, bottom = h - 2 * k;
  // The reference is 8 CSS px in from the right edge: an overlay scrollbar thumb can cover the edge column itself.
  const ref = w - 8 * k;
  const bg = px(ref, top);
  let edge = ref + 1; while (edge > 0 && far(px(edge - 1, top), bg) <= 2) edge--;
  let shade: { alpha: number; left: number; right: number } | null = null;
  const fill = edge > 4 ? px(edge - 3, top) : bg;
  if (geo.shaded && edge > 4) {
    let left = edge; while (left > 0 && far(px(left - 1, top), bg) > 2) left--;
    shade = { alpha: (bg[0] - fill[0]) / (bg[0] - 120), left: geo.left + left / k, right: geo.left + edge / k };
  }
  const railsAt = (y: number) => {
    const out: { left: number; right: number }[] = [];
    for (let x = 0; x < Math.round(geo.inset * k); x++) {
      if (far(px(x, y), shade && geo.left + x / k >= shade.left ? fill : bg) <= 40) continue;
      const last = out.at(-1);
      if (last && last.right === geo.left + x / k) last.right += 1 / k; else out.push({ left: geo.left + x / k, right: geo.left + (x + 1) / k });
    }
    return out;
  };
  const rails = railsAt(top), lower = railsAt(bottom);
  return { rails, straight: rails.length === lower.length && rails.every((r, i) => r.left === lower[i].left && r.right === lower[i].right), shade, tinted: far(px(w >> 1, top), bg) > 2 };
}

/** The page `look.md` open in the editor, and what each of its lines measures: where its text starts, its marks, its rails and its shading. */
async function openLook(page: Page, width: number, full = false) {
  // Every line is measured, and CodeMirror keeps only the lines near the pane in the page: a window as tall as the page holds them all.
  await page.setViewportSize({ width, height: 2600 });
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="look.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Closing line.', { timeout: 15_000 });
  await expect(editor.locator('.cm-line', { hasText: 'Sixth words.' })).toBeVisible();
  // The browser's split holds the editor to 720px; the layout key gives it the whole window, as a person does.
  if (full) {
    await page.keyboard.press('Control+Shift+E');
    await expect(page.locator('#moss-frames')).toHaveAttribute('data-editor', 'full');
    await expect.poll(() => editor.evaluate(() => document.querySelector('.cm-scroller')!.clientWidth)).toBeGreaterThanOrEqual(width - 40);
    await expect(editor.locator('.cm-line', { hasText: 'Sixth words.' })).toBeVisible();
  }
  const read = () => editor.evaluate(() => {
    const px = (v: string) => parseFloat(v);
    const sc = document.querySelector('.cm-scroller')!.getBoundingClientRect();
    const lines = [...document.querySelectorAll<HTMLElement>('.cm-line')].map((el) => {
      const own = el.getBoundingClientRect(), cs = getComputedStyle(el);
      const gap = px(cs.getPropertyValue('--sc-gap'));
      const marks = [...el.querySelectorAll<HTMLElement>('.cm-hang')].map((h) => h.getBoundingClientRect());
      // The ink of a mark: its last text, less trailing spaces (a heading's `#` run carries one, in a nested span).
      const ink = [...el.querySelectorAll<HTMLElement>('.cm-hang')].map((h) => {
        const walk = document.createTreeWalker(h, NodeFilter.SHOW_TEXT);
        let t: Node | null = null, n: Node | null;
        while ((n = walk.nextNode())) if (n.textContent!.trim()) t = n;
        if (!t) return h.getBoundingClientRect();
        const r = document.createRange(); r.setStart(t, 0); r.setEnd(t, t.textContent!.trimEnd().length); return r.getBoundingClientRect();
      });
      return {
        text: el.textContent!.slice(0, 24),
        blockLine: el.classList.contains('cm-sc-line'),
        kind: [...el.classList].find((c) => /^cm-sc-line-(fence|body|divider|legacy-divider)$/.test(c))?.replace('cm-sc-line-', '') ?? 'plain',
        ownIndent: el.classList.contains('cm-callout-block') || el.classList.contains('cm-lp-blockquote'),
        depth: Number(el.style.getPropertyValue('--sc-depth') || 0), cap: Number(cs.getPropertyValue('--sc-cap') || 0), gap,
        textLeft: own.left + px(cs.paddingLeft), top: own.top, bottom: own.bottom, right: own.right,
        marks: marks.map((m) => ({ left: m.left, right: m.right, width: m.width, mid: (m.top + m.bottom) / 2 })), lineHeight: px(cs.lineHeight) || px(cs.fontSize) * 1.6, fontSize: px(cs.fontSize), ink: ink.map((m) => ({ left: m.left, right: m.right })),
        from: Number(el.style.getPropertyValue('--sc-from') || 0),
        shaded: el.classList.contains('cm-sc-shaded'),
        lineBg: cs.backgroundColor,
      };
    });
    const scroller = document.querySelector('.cm-scroller')!;
    return { lines, paneLeft: sc.left, paneRight: sc.right, overflow: scroller.scrollWidth - scroller.clientWidth };
  });
  // Every line is read from its pixels.
  const model = async () => {
    const base = await read();
    const all = editor.locator('.cm-line');
    const k = await editor.evaluate(() => devicePixelRatio);
    const lines = [];
    for (const [i, l] of base.lines.entries()) {
      lines.push({ ...l, ...await paintOf(all.nth(i), k) });
    }
    return { ...base, lines };
  };
  return { editor, model };
}

for (const width of [2400, 1280, 830, 800, 601, 390, 320]) test(`no block indents and every mark hangs in one column at ${width}px; rails run straight, distinct up to the cap and clear of every mark`, async ({ page }) => {
  const { model } = await openLook(page, width, width >= 1700);
  const { lines, paneLeft, paneRight, overflow } = await model();
  const blocks = lines.filter((l) => l.blockLine);
  console.log(`block look: viewport ${width}px, cap ${blocks[0].cap}, gap ${blocks[0].gap}px, ${blocks.length} block lines, deepest ${Math.max(...blocks.map((l) => l.depth))}`);
  expect(Math.max(...blocks.map((l) => l.depth)), 'six nested blocks').toBe(6);
  expect(blocks[0].cap, `the cap at ${width}px (pane ${paneRight - paneLeft}px)`).toBe(width >= 1700 ? 5 : 3);
  const plain = lines.find((l) => l.text === 'Opening line.')!;
  // How far a mark ends left of its text outside any block: a heading's, a quote's, a tile's. Inside a block it is the same, whatever the depth.
  const reach = (l: { text: string; textLeft: number; marks: { right: number }[]; ink: { right: number }[] }) => l.textLeft - (l.text.startsWith('![[') ? l.marks[0].right : l.ink[0].right);
  const outside = { heading: reach(lines.find((l) => l.text.startsWith('### Outside'))!), quote: reach(lines.find((l) => l.text.startsWith('> Outside'))!), tile: reach(lines.find((l) => !l.blockLine && l.text.startsWith('![[s-1'))!) };
  const rail = new Map<number, number>();
  for (const l of lines) {
    const name = `${JSON.stringify(l.text)} (${l.kind}, depth ${l.depth})`;
    if (!l.ownIndent) expect(Math.abs(l.textLeft - plain.textLeft), `${name}: text starts where text outside blocks does`).toBeLessThanOrEqual(1);
    if (l.marks.length) {
      const want = l.text.startsWith('![[') ? outside.tile : l.text.includes('quote') ? outside.quote : outside.heading;
      expect(Math.abs(reach(l) - want), `${name}: its mark hangs in the one column`).toBeLessThanOrEqual(1);
      for (const m of l.marks) expect(m.left, `${name}: the mark is whole in the pane`).toBeGreaterThanOrEqual(paneLeft);
    }
    if (!l.blockLine) { expect(l.rails, `${name}: no rails outside a block`).toHaveLength(0); continue; }
    expect(l.rails, `${name}: one rail per enclosing block, to the cap`).toHaveLength(Math.min(l.depth, l.cap));
    expect(l.straight, `${name}: the rails run the line's full height`).toBe(true);
    l.rails.forEach((r, k) => {
      expect(r.left, `${name}: rail ${k + 1} is whole in the pane`).toBeGreaterThanOrEqual(paneLeft);
      expect(Math.abs(r.left - (rail.get(k) ?? r.left)), `${name}: rail ${k + 1} is as straight as on every other line (pixels are whole)`).toBeLessThanOrEqual(1);
      rail.set(k, rail.get(k) ?? r.left);
      if (k > 0) expect(r.left - l.rails[k - 1].right, `${name}: rails ${k} and ${k + 1} are apart`).toBeGreaterThanOrEqual(1);
    });
    for (const m of l.marks) expect(l.rails.at(-1)!.right, `${name}: no rail touches a mark`).toBeLessThanOrEqual(m.left - 1);
    // The outermost rail and the one a line ends at: the rail of the last enclosing block clears every mark, widest included.
    expect(l.rails[0].right, `${name}: the outermost rail is left of the text`).toBeLessThan(l.textLeft);
  }
  const hash3 = lines.find((l) => l.text.startsWith('### Sixth'))!, five = lines.find((l) => l.text === ':::::buttons')!, tile = lines.find((l) => l.text.startsWith('![[s-2'))!;
  for (const l of [hash3, five, tile]) expect(l.marks.length, `${l.text} has its mark`).toBeGreaterThan(0);
  expect(overflow, 'no horizontal scroll').toBeLessThanOrEqual(1);
});

for (const width of [1700, 1280, 830, 601, 390, 320]) test(`the margin lines up at ${width}px: marks end at one x by their ink, rails are one group clear of the marks, every mark sits on its text's first line`, async ({ page }) => {
  const { model } = await openLook(page, width, width >= 1700);
  const { lines } = await model();
  const plain = lines.find((l) => l.text === 'Opening line.')!;
  const marked = lines.filter((l) => l.ink.length);
  const kinds = new Set(marked.map((l) => l.text.replace(/^(#+|>|:+|!\[\[).*/, '$1').slice(0, 6)));
  for (const k of [':::', '###', '####', '#####', '######', '![[']) expect([...kinds].some((x) => (k[0] === '#' ? x === k : x.startsWith(k.slice(0, 3)))), `the page has a ${k} mark`).toBe(true);
  const want = plain.textLeft - 0.35 * plain.fontSize;
  for (const l of marked.filter((x) => !x.text.startsWith('!['))) for (const m of l.ink) expect(Math.abs(m.right - want), `${JSON.stringify(l.text)}: the ink of its mark ends at the one column`).toBeLessThanOrEqual(1);
  // Every mark belongs to the first visual line of its text, whether or not the line wraps.
  for (const l of marked) for (const m of l.marks) expect(m.mid - l.top, `${JSON.stringify(l.text)}: its mark sits on the first line`).toBeLessThanOrEqual(l.lineHeight);
  expect(Math.max(...lines.filter((l) => l.text.startsWith('![[a-picture')).map((l) => l.bottom - l.top)), 'the long embed line wraps').toBeGreaterThan(1.5 * plain.lineHeight);
  // A clear gap between the last rail and the widest mark, wider than the gap between two rails.
  for (const l of lines.filter((x) => x.blockLine && x.marks.length && x.rails.length)) {
    const clear = Math.min(...l.marks.map((m) => m.left)) - l.rails.at(-1)!.right;
    const between = l.rails.length > 1 ? l.rails[1].left - l.rails[0].right : 0;
    expect(clear, `${JSON.stringify(l.text)}: marks read apart from the rails`).toBeGreaterThan(between);
  }
});

// At twice the pixels the 1 px gap between two rails has clean pixels of its own.
test.describe('at two device pixels', () => {
test.use({ deviceScaleFactor: 2 });
for (const width of [2400, 1280, 390, 320]) test(`a named block is shaded whole, fences and divider lines too, a named block inside it a step darker, a nameless one not at all, at ${width}px`, async ({ page }) => {
  const { model, editor } = await openLook(page, width);
  const { lines, paneLeft } = await model();
  const plain = lines.find((l) => l.text === 'Opening line.')!;
  const inset = plain.textLeft - paneLeft;
  const alpha = new Map<string, number>();
  // Which lines have a named block around them is read from the page's source: an opening fence is in its own block, a closing fence in the block it closes.
  const source = LOOK.slice(LOOK.indexOf('---\n', 4) + 4).split('\n').slice(0, -1);
  const open: boolean[] = [];
  const inNamed = source.map((line) => {
    if (/^:{3,}[^:\s]/.test(line)) open.push(/^:{3,}[A-Za-z]/.test(line));
    const named = open.some(Boolean);
    if (/^:{3,}$/.test(line)) open.pop();
    return named;
  });
  const first0 = lines.findIndex((l) => l.text.startsWith('### Outside'));
  const held = lines.slice(first0, first0 + source.length);
  expect(held.map((l) => l.text), 'the editor holds the page, line by line').toEqual(source.map((l) => l.slice(0, 24)));
  const shelfClose = source.lastIndexOf(':::'), shelfBlank = source.indexOf('', source.indexOf('### Shelf heading'));
  expect(inNamed.filter(Boolean).length, 'lines with a named block around them').toBeGreaterThan(0);
  expect([inNamed[shelfClose], inNamed[shelfBlank], held[shelfBlank].blockLine], 'the shelf is nameless: its closing fence and blank line are in a block and not in a named one').toEqual([false, false, true]);
  for (const [i, l] of held.entries()) {
    const name = `${JSON.stringify(l.text)} (${l.kind}, depth ${l.depth})`;
    if (!inNamed[i]) { expect(l.shaded || l.shade || l.tinted, `${name}: no named block around it, not shaded`).toBeFalsy(); continue; }
    expect(l.lineBg, `${name}: the line itself paints nothing, so nothing doubles`).toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
    const start = l.rails[Math.min(l.from, l.cap) - 1]?.left;
    expect(l.shade, `${name}: shaded`).not.toBeNull();
    expect(l.shade!.alpha, `${name}: visibly`).toBeGreaterThan(0);
    expect(Math.abs(l.shade!.left - start), `${name}: from its block's rail`).toBeLessThanOrEqual(1);
    expect(Math.abs(l.shade!.right - (l.right - inset + 8)), `${name}: 8px past the reading column's edge`).toBeLessThanOrEqual(1);
    alpha.set(l.text, l.shade!.alpha);
  }
  for (const h of lines.filter((l) => /^###? /.test(l.text))) expect(h.bottom - h.top, `${JSON.stringify(h.text)}: a heading line is as tall as a body line at its size`).toBeGreaterThanOrEqual(1.625 * h.fontSize - 0.5);
  expect(alpha.get('Left cell.')!, 'a named block inside a nameless one is the first shade').toBeGreaterThan(0);
  expect(alpha.get('Sixth words.')!, 'a named block inside a named block is darker').toBeGreaterThan(alpha.get('Left cell.')!);
  expect(alpha.get('Sixth words.')!, 'and the step stays legible').toBeLessThanOrEqual(0.3);
  expect(lines.find((l) => l.text.startsWith('::::grid'))!.shade, 'the opening fence is shaded').not.toBeNull();
  // One screenshot per outermost named block: down a column just inside the shade's right edge no row is lighter than the lighter of the lines it touches (less 2 levels), so a gap between two lines shows.
  const blocks: { from: number; to: number }[] = [];
  const stack: { named: boolean; from: number; outer: boolean }[] = [];
  source.forEach((line, i) => {
    if (/^:{3,}[^:\s]/.test(line)) { const named = /^:{3,}[A-Za-z]/.test(line); stack.push({ named, from: i, outer: named && !stack.some((b) => b.named) }); }
    else if (/^:{3,}$/.test(line)) { const b = stack.pop()!; if (b.outer) blocks.push({ from: b.from, to: i }); }
  });
  expect(blocks, 'the page has two outermost named blocks').toHaveLength(2);
  const dpr = await editor.evaluate(() => devicePixelRatio);
  for (const b of blocks) {
    const first = held[b.from], last = held[b.to];
    const at = await editor.locator('.cm-line').nth(first0 + b.from).boundingBox(), end = await editor.locator('.cm-line').nth(first0 + b.to).boundingBox();
    const clip = { x: at!.x, y: Math.ceil(at!.y), width: at!.width, height: Math.floor(end!.y + end!.height) - Math.ceil(at!.y) };
    const { w, h, px } = pngRows(await page.screenshot({ clip }));
    const bgRed = px(w - 8 * dpr, 1)[0], column = Math.round((last.right - inset + 8 - 2 - (last.right - at!.width)) * dpr);
    const frameTop = at!.y - first.top;
    for (let y = 0; y < h; y++) {
      const here = clip.y - frameTop + y / dpr;
      const touching = held.slice(b.from, b.to + 1).filter((l) => l.shade && l.top - 0.5 <= here && here < l.bottom + 0.5);
      const lightest = Math.min(...touching.map((l) => l.shade!.alpha * (bgRed - 120)));
      expect(bgRed - px(column, y)[0], `${JSON.stringify(first.text)} to ${JSON.stringify(last.text)}: row ${y} of the block is shaded`).toBeGreaterThanOrEqual(lightest - 2);
    }
  }
  await page.screenshot({ path: test.info().outputPath(`look-${width}.png`) });
});
});

/** With the tree open over the root, the editor's scroller keeps two fifths of the window. */
async function expectEditorRoomUnderOpenTree(page: Page) {
  const { editor } = await openMargin(page);
  await editor.waitForFunction(() => document.querySelector('.nav-surface')?.getAnimations().length === 0);
  const { tree, scroller, window } = await editor.evaluate(() => ({
    tree: document.querySelector('.nav-surface')!.getBoundingClientRect().height,
    scroller: document.querySelector('.cm-scroller')!.getBoundingClientRect().height,
    window: innerHeight,
  }));
  expect(tree, 'the tree shows rows under the breadcrumb').toBeGreaterThan(48 + 2 * 29);
  expect(scroller, `the scroller under a ${tree}px tree`).toBeGreaterThanOrEqual(Math.floor(window * 0.4) - 1);
}

test('beside the preview at 1280x844 the open tree leaves the editor room', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 844 });
  await expectEditorRoomUnderOpenTree(page);
});

for (const width of [420, 1280]) test(`the margin at ${width}px: nested blocks indent nothing, and the marks hang in the page's own column`, async ({ page }) => {
  await page.setViewportSize({ width, height: 844 });
  const { editor, line, left } = await openMargin(page);
  const edge = await left('Plain line.');
  for (const text of ['Inner heading', 'Go', 'Deep text.']) expect(Math.abs(await left(text) - edge), `${text} starts where the page text does`).toBeLessThanOrEqual(1);
  // A callout in a block keeps only its own indent past the bar.
  expect(await left('Called out.') - edge, 'a callout indents past its bar').toBeGreaterThan(8);
  // A line's height is the same with or without a mark.
  const h = (text: string) => line(text).evaluate((el) => el.getBoundingClientRect().height);
  expect(Math.abs((await h('Deep text.')) - (await h('Plain line.')))).toBeLessThanOrEqual(1);
  expect(await editor.locator('.cm-scroller').evaluate((el) => el.scrollWidth <= el.clientWidth + 1), 'no horizontal scroll').toBe(true);
});

// The rail cap follows the editor's own width, not the window's: a narrow editor in a wide window caps at three rails, and its fixed popover and insert menu still land on screen. No editor container existed to narrow, so the test narrows `.cm-editor` itself.
test('a narrow editor in a wide window: rails cap at three, the popover and the insert menu are on screen', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 844 });
  const { editor, line, left } = await openMargin(page);
  const tile = line('s-1.png').locator('.cm-hang.cm-tile');
  await pictureOnScreen(tile);
  await editor.evaluate(() => { document.querySelector<HTMLElement>('.cm-editor')!.style.width = '520px'; });
  await expect.poll(() => editor.evaluate(() => document.querySelector('.cm-scroller')!.clientWidth)).toBeLessThan(600);
  const frame = await editor.evaluate(() => innerWidth);
  expect(frame, 'the window is wide').toBeGreaterThan(600);
  expect(await editor.evaluate(() => getComputedStyle(document.querySelector('.cm-sc-rail')!).getPropertyValue('--sc-cap').trim()), 'a narrow editor holds three rails').toBe('3');
  const onScreen = (b: { x: number; y: number; width: number; height: number }) => b.x >= 0 && b.y >= 0 && b.x + b.width <= frame + 1;
  await tile.evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await tile.click();
  const popover = editor.locator('.moss-popover');
  await expect(popover).toHaveCount(1);
  expect(onScreen((await popover.boundingBox())!), 'the popover is on screen').toBe(true);
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
  await line('Plain line.').click();
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+j' : 'Control+j');
  const menu = editor.locator('.cm-slash-menu');
  await expect(menu).toHaveCount(1);
  expect(onScreen((await menu.boundingBox())!), 'the insert menu is on screen').toBe(true);
});

for (const width of [420, 1280]) test(`a tile at ${width}px: 24px in the margin, the line's own height, an icon where there is no thumbnail, a run of pictures stacked clear of each other`, async ({ page }) => {
  await page.setViewportSize({ width, height: 844 });
  const { editor, line } = await openMargin(page);
  const tile = (text: string) => line(text).locator('.cm-hang.cm-tile');
  await pictureOnScreen(tile('s-1.png'));
  await pictureOnScreen(tile('s-3.png'));
  expect(await tile('doc.pdf').getAttribute('data-tile'), 'a PDF shows its icon').toBe('pdf');
  await expect(tile('nowhere.png')).toHaveAttribute('data-tile', /missing|unreadable/, { timeout: 60_000 });
  const rows = await editor.locator('.cm-line:has(.cm-tile)').evaluateAll((els) => els.map((el) => {
    const t = el.querySelector('.cm-tile')!.getBoundingClientRect(), own = el.getBoundingClientRect();
    return { text: el.textContent, w: t.width, h: t.height, top: t.top, bottom: t.bottom, right: t.right, textLeft: own.left + parseFloat(getComputedStyle(el).paddingLeft), line: own.height, role: el.querySelector('.cm-tile')!.getAttribute('role'), label: el.querySelector('.cm-tile')!.getAttribute('aria-label') };
  }));
  expect(rows.length).toBe(5);
  const plain = await line('Plain line.').evaluate((el) => el.getBoundingClientRect().height);
  for (const r of rows) {
    expect([Math.round(r.w), Math.round(r.h)], `${r.text}: 24 px`).toEqual([24, 24]);
    expect(r.right, `${r.text}: in the margin`).toBeLessThanOrEqual(r.textLeft);
    expect(Math.abs(r.line - plain), `${r.text}: the tile does not raise its line`).toBeLessThanOrEqual(1);
    expect(r.role).toBe('button');
    expect(r.label).toBeTruthy();
  }
  for (let i = 0; i < 2; i++) expect(rows[i].bottom, 'tiles of a run do not overlap').toBeLessThanOrEqual(rows[i + 1].top);
  // The tile is the line's grip: a press with no travel moves nothing, opens no line-type menu, and opens the embed's popover.
  const before = readFileSync(join(serve.site, 'margin.md'), 'utf8');
  await tile('s-2.png').click();
  const popover = editor.locator('.moss-popover');
  await expect(popover.locator('.moss-popover-title'), 'it opens the embed').toHaveText('s-2.png');
  const pop = (await popover.boundingBox())!;
  expect(pop.x >= 0 && pop.y >= 0 && pop.x + pop.width <= width + 1, 'the popover is on screen').toBe(true);
  await tile('s-2.png').click();
  await expect(popover, 'the same press closes it').toHaveCount(0);
  expect(await editor.locator('[role="menu"]').count()).toBe(0);
  expect(readFileSync(join(serve.site, 'margin.md'), 'utf8')).toBe(before);
});

for (const width of [1280, 390]) test(`${NO_DRAWN} at ${width}px: a thumbnail in the margin, one line per source line, an unbroken rail through a gallery, and a popover with the picture or player`, async ({ page }) => {
  await page.setViewportSize({ width, height: 2600 });
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="nodrawn.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Last line.', { timeout: 15_000 });
  const line = (text: string) => editor.locator('.cm-line', { hasText: text });
  const source = NO_DRAWN_PAGE.split('\n').slice(3); // the properties above the text are not lines of it
  await expect(editor.locator('.cm-content .cm-line'), 'one line per source line').toHaveCount(source.length);
  // Pictures draw late: wait until the first has its thumbnail, so a drawing would be there to find.
  await pictureOnScreen(line('f1.png').first().locator('.cm-tile'));
  expect(await editor.locator('.cm-content').evaluate((el) => el.querySelectorAll('img, video, audio, iframe, canvas, svg').length), 'nothing is drawn in the text').toBe(0);
  const plain = await line('Plain line.').evaluate((el) => el.getBoundingClientRect().height);
  const tiled = await editor.locator('.cm-line:has(.cm-tile)').evaluateAll((els) => els.map((el) => ({ text: el.textContent!, h: el.getBoundingClientRect().height })));
  // A picture in a link, and the picture attribute of a hero fence, have no tile: their door is the keyboard.
  expect(tiled.length, 'every picture and player alone on its line has its tile').toBe(NO_DRAWN_FILES.length + 2 - KEYBOARD_ONLY.length);
  for (const r of tiled) expect(Math.abs(r.h - plain), `${r.text}: the line keeps its own height`).toBeLessThanOrEqual(1);
  // The gallery's rail runs unbroken: every line of it, fences included, draws it at one edge and the lines touch.
  const from = await editor.locator('.cm-line').evaluateAll((els) => els.findIndex((el) => el.textContent!.startsWith(':::gallery')));
  const run = [];
  for (let i = 0; i < 5; i++) {
    const row = editor.locator('.cm-line').nth(from + i);
    const r = await row.evaluate((el) => { const b = el.getBoundingClientRect(); return { top: b.top, bottom: b.bottom }; });
    run.push({ ...r, rails: (await paintOf(row)).rails });
  }
  run.forEach((r, i) => {
    expect(r.rails.length, `gallery line ${i} draws one rail`).toBe(1);
    expect(Math.abs(r.rails[0].left - run[0].rails[0].left), `gallery line ${i}: one rail edge`).toBeLessThanOrEqual(1);
    if (i) expect(Math.abs(r.top - run[i - 1].bottom), `no gap between gallery lines ${i - 1} and ${i}`).toBeLessThanOrEqual(1);
  });
  const before = readFileSync(join(serve.site, 'nodrawn.md'), 'utf8');
  const popover = editor.locator('.moss-popover');
  const players = ['clip.mp4', 'sound.mp3'];
  const caretIn = (name: string) => editor.evaluate((needle) => {
    const content = document.querySelector('.cm-content') as HTMLElement & { cmTile?: { view?: { state: { doc: { toString(): string } }; dispatch(spec: object): void; focus(): void } } };
    const view = content.cmTile?.view;
    if (!view) throw new Error('CodeMirror no longer keeps its view at .cm-content.cmTile.view');
    view.focus();
    view.dispatch({ selection: { anchor: view.state.doc.toString().indexOf(needle) + 1 }, scrollIntoView: true });
  }, name);
  for (const name of [...NO_DRAWN_FILES.map((n) => `${n}.png`), ...players]) {
    const row = line(name).first();
    await row.scrollIntoViewIfNeeded();
    if (KEYBOARD_ONLY.includes(name.replace('.png', ''))) {
      await caretIn(name);
      await page.keyboard.press('ControlOrMeta+Shift+Y');
    } else await row.locator('.cm-tile').first().click();
    await expect(popover, `${name}: the popover opens`).toBeVisible({ timeout: 15_000 });
    await expect(popover.locator(players.includes(name) ? (name.endsWith('mp4') ? 'video' : 'audio') : 'img').first(), `${name}: the popover holds it`).toBeAttached({ timeout: 30_000 });
    await page.keyboard.press('Escape');
    await expect(popover).toHaveCount(0);
  }
  expect(readFileSync(join(serve.site, 'nodrawn.md'), 'utf8'), 'opening popovers writes nothing').toBe(before);
});

test(`${NO_DRAWN}: a picture replaced on disk reaches its tile and its popover, open or opened later`, async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 2600 });
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="nodrawn.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Last line.', { timeout: 15_000 });
  const row = editor.locator('.cm-line', { hasText: 'f1.png' }).first();
  const tile = row.locator('.cm-tile');
  await pictureOnScreen(tile);
  const popover = editor.locator('.moss-popover');
  const shown = () => popover.locator('img').first().getAttribute('src');
  await tile.click();
  await expect(popover.locator('img').first()).toBeAttached({ timeout: 15_000 });
  const was = await shown();
  writeFileSync(join(serve.site, 'f1.png'), png(100, 70, [200, 40, 40]));
  await expect.poll(shown, { timeout: 60_000, message: 'the open popover loads the new file' }).not.toBe(was);
  expect(await shown()).toContain('_t=');
  await expect(tile).toHaveAttribute('style', /_t=/, { timeout: 60_000 });
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
  await tile.click();
  await expect(popover.locator('img').first()).toBeAttached({ timeout: 15_000 });
  expect(await shown(), 'a popover opened afterwards shows the new file').toContain('_t=');
});

for (const width of [420, 1280]) test(`a click on the ::: of a block selects it at ${width}px, with no menu; Backspace deletes the block, one undo returns it`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="fences.md"]');
  await expect(editor.locator('.cm-content')).toContainText('A paragraph.', { timeout: 15_000 });
  const file = () => readFileSync(join(serve.site, 'fences.md'), 'utf8');
  const line = (text: string | RegExp) => editor.locator('.cm-line', { hasText: text });
  const undo = () => page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  const selected = () => editor.evaluate(() => getSelection()?.toString().replace(/\n+/g, '\n'));
  const BLOCK = ':::grid\nOne.\n::::buttons\n[Go](about.md)\n::::\n:::';
  const NO_BLOCK = FENCES.replace(':::grid\nOne.\n\n::::buttons\n[Go](about.md)\n::::\n:::', '');

  await line(':::grid').locator('.cm-hang').click();
  expect(await selected(), 'the opening fence selects the whole block').toBe(BLOCK);
  await page.waitForTimeout(300);
  expect(await editor.locator('[role="menu"]').count(), 'no menu').toBe(0);
  expect(file(), 'a click writes nothing').toBe(FENCES);
  await line('A paragraph.').click();
  await line(/^:::$/).locator('.cm-hang').click();
  expect(await selected(), 'the closing fence selects the same block').toBe(BLOCK);
  await line('::::buttons').locator('.cm-hang').click();
  expect(await selected(), 'a nested fence selects its own block').toBe('::::buttons\n[Go](about.md)\n::::');
  await line(':::grid').locator('.cm-hang').click();
  await page.keyboard.press('Backspace');
  await expect.poll(file, { timeout: 15_000, message: 'Backspace on the selected block' }).toBe(NO_BLOCK);
  await undo();
  await expect.poll(file, { timeout: 15_000, message: 'one undo returns the block' }).toBe(FENCES);
  // An unpaired fence is plain text: a click puts a caret and selects nothing.
  await line(':::note').click();
  expect(await selected(), 'an unpaired fence selects nothing').toBe('');
});

test.describe('a phone', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } });
  test('the open tree leaves the editor room', async ({ page }) => expectEditorRoomUnderOpenTree(page));
  test('the touch margin: coarse pointer, tile 44 wide at its line height, a tap on a ::: or +++ selects, a tap on a tile opens its popover and writes nothing', async ({ page }) => {
    const { editor, line } = await openMargin(page);
    expect(await page.evaluate(() => matchMedia('(pointer: coarse)').matches), 'the run is a coarse pointer').toBe(true);
    const tile = line('s-1.png').locator('.cm-hang.cm-tile');
    await pictureOnScreen(tile);
    const target = await tile.evaluate((el) => { const b = getComputedStyle(el, '::before'); return { w: parseFloat(b.width), h: parseFloat(b.height) }; });
    expect(target.w, 'the touch target is 44 wide').toBeGreaterThanOrEqual(44);
    const before = readFileSync(join(serve.site, 'margin.md'), 'utf8');
    // Each tile of a run answers for its own line down to the lower edge of its touch area, also at the smallest text.
    const popover = editor.locator('.moss-popover');
    for (const scale of ['1', '0.846']) {
      await editor.evaluate((n) => document.documentElement.style.setProperty('--moss-editor-font-scale', n), scale);
      for (const name of ['s-1.png', 's-2.png', 's-3.png']) {
        const own = line(name).locator('.cm-hang.cm-tile');
        await own.evaluate((el) => el.scrollIntoView({ block: 'center' }));
        const area = await own.evaluate((el) => { const b = getComputedStyle(el, '::before'); return { w: parseFloat(b.width), h: parseFloat(b.height) }; });
        expect(area.h, `${name}: its touch area is never under 24 high`).toBeGreaterThanOrEqual(24);
        // The editor re-measures after a text-size change and restores its scroll anchor, moving the tile.
        await untilStill(async () => (await own.boundingBox())!.y, `${name}: the editor has stopped scrolling`);
        const box = (await own.boundingBox())!;
        await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2 + area.h / 2 - 2);
        await expect(popover.locator('.moss-popover-title'), `scale ${scale}: a tap near the lower edge of ${name}`).toHaveText(name);
        await expect(popover, 'a phone gets the sheet').toHaveAttribute('data-placement', 'sheet');
        const sheet = (await popover.boundingBox())!;
        expect([Math.round(sheet.x), Math.round(sheet.x + sheet.width)], 'the sheet is as wide as the screen').toEqual([0, 390]);
        await popover.locator('.moss-popover-done').tap();
        await expect(popover).toHaveCount(0);
      }
    }
    await editor.evaluate(() => document.documentElement.style.removeProperty('--moss-editor-font-scale'));
    expect(readFileSync(join(serve.site, 'margin.md'), 'utf8'), 'a tap on a tile writes nothing').toBe(before);
    expect(await editor.locator('[role="menu"]').count()).toBe(0);
    // A tap on a fence selects its block.
    await line('::::buttons').locator('.cm-hang').tap();
    expect(await editor.evaluate(() => getSelection()?.toString()), 'a tap on the opening fence selects the block').toContain('Deep text.');
    expect(await editor.evaluate(() => getSelection()?.toString().startsWith('::::buttons'))).toBe(true);
    expect(await editor.evaluate(() => document.querySelector('.cm-scroller')!.scrollWidth <= document.querySelector('.cm-scroller')!.clientWidth + 1), 'no horizontal scroll').toBe(true);
  });
  test('the insert menu is a sheet along the bottom, its line above it, and a tapped row writes its block', async ({ page }) => {
    const { editor, line } = await openMargin(page);
    await line('Plain line.').tap();
    await page.keyboard.press(process.platform === 'darwin' ? 'Meta+j' : 'Control+j');
    const menu = editor.locator('.cm-slash-menu');
    await expect(menu).toHaveAttribute('data-placement', 'sheet');
    await expect.poll(async () => {
      const m = (await menu.boundingBox())!, pending = (await line(/^\/$/).boundingBox())!;
      return [Math.round(m.x), Math.round(m.x + m.width), pending.y + pending.height <= m.y];
    }, { message: 'as wide as the screen, below the line' }).toEqual([0, 390, true]);
    expect(Math.min(...await menu.locator('.cm-slash-menu-item').evaluateAll((els) => els.map((e) => e.getBoundingClientRect().height))), 'rows a finger can hit').toBeGreaterThanOrEqual(44);
    await menu.locator('.cm-slash-menu-item[data-name="callout"]').tap();
    await expect(menu).toHaveCount(0);
    await expect(line('[!note]')).toHaveCount(1);
    await page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  });
  test('a tap on a +++ selects its line', async ({ page }) => {
    const { editor } = await openEditor(page);
    await editor.waitForSelector('.cm-content', { timeout: 30_000 });
    await openTreeRoot(editor);
    await editor.click('.seg[data-path="cells.md"]');
    await expect(editor.locator('.cm-content')).toContainText('Two.', { timeout: 15_000 });
    await editor.locator('.cm-sc-line-divider').first().tap({ position: { x: 100, y: 4 } });
    expect(await editor.evaluate(() => getSelection()?.toString())).toBe('+++');
  });

  test("a tap on a missing picture's tile opens its sheet: what was looked for, then Choose a file… and Remove", async ({ page }) => {
    const { editor, line } = await openMargin(page);
    const file = () => readFileSync(join(serve.site, 'margin.md'), 'utf8');
    const tile = line('nowhere.png').locator('.cm-hang.cm-tile');
    await expect(tile).toHaveAttribute('data-tile', /missing/, { timeout: 60_000 });
    await tile.evaluate((el) => el.scrollIntoView({ block: 'center' }));
    await tile.tap();
    const popover = editor.locator('.moss-popover');
    await expect(popover, 'a phone gets the sheet').toHaveAttribute('data-placement', 'sheet');
    await expect(popover.locator('.moss-popover-missing p')).toHaveText("No file named nowhere.png in your folder. The site can't be published without it.");
    expect(await popover.locator('.moss-popover-missing button').allTextContents()).toEqual(['Choose a file…', 'Remove']);
    await expect(popover.locator('.moss-popover-open'), 'nothing to open').toHaveCount(0);
    await popover.locator('.moss-popover-missing button', { hasText: 'Remove' }).tap();
    await expect.poll(file, { timeout: 15_000 }).not.toContain('nowhere.png');
    await editor.locator('.cm-content').focus();
    await page.keyboard.press(`${process.platform === 'darwin' ? 'Meta' : 'Control'}+z`);
    await expect.poll(file, { timeout: 15_000 }).toBe(MARGIN);
  });
});

for (const width of [420, 1280]) test(`a block is dragged by its margin grip at ${width}px: a ::: block among its siblings, a heading's section whole, Esc cancels`, async ({ page }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="drag.md"]');
  await expect(editor.locator('.cm-content')).toContainText('two text', { timeout: 15_000 });
  await page.setViewportSize({ width, height: 1600 }); // real mouse moves do not scroll: the whole page stays on screen
  const file = () => readFileSync(join(serve.site, 'drag.md'), 'utf8');
  const line = (text: string | RegExp) => editor.locator('.cm-line', { hasText: text });
  const box = async (text: string | RegExp) => (await line(text).first().boundingBox())!;
  const grip = async (text: string) => { const b = (await line(text).locator('.cm-hang').boundingBox())!; return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; };
  // The new width reaches the editor over a few frames, and the drop point is measured once.
  await untilStill(async () => (await box('Middle.')).y, 'the page has stopped moving');
  const undo = () => page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  const move = async (from: { x: number; y: number }, to: number, release = true) => {
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(from.x + 2, from.y + 2); // under the threshold: still a press
    await page.mouse.move(from.x, to, { steps: 8 });
    if (release) await page.mouse.up();
  };
  // The text a section's drag changes is only ever the file: the dim and the line are editor chrome.
  const chrome = () => editor.evaluate(() => ({ lifted: document.querySelectorAll('.cm-grip-lifted').length, line: document.querySelectorAll('.cm-grip-insertion').length }));

  // A :::  block's colons lift the block; the line shows below `Middle.`, between whole blocks of its section.
  const afterMiddle = (await box('Middle.')).y + (await box('Middle.')).height + 4;
  await move(await grip(':::callout'), afterMiddle, false);
  await expect.poll(chrome, { message: 'the block is dimmed (its three lines) and one insertion line shows' }).toEqual({ lifted: 3, line: 1 });
  await page.mouse.up();
  const DOWN = '---\ntitle: Drag\n---\n# One\n\nIntro.\n\nMiddle.\n\n:::callout\nInside.\n:::\n\n## Sub\n\nsub text\n\n# Two\n\ntwo text\n';
  await expect.poll(file, { timeout: 15_000, message: 'the file after dragging the block below Middle.' }).toBe(DOWN);
  expect(await chrome(), 'nothing is left dimmed or drawn').toEqual({ lifted: 0, line: 0 });
  await undo();
  await expect.poll(file, { timeout: 15_000, message: 'one undo restores the block' }).toBe(DRAG);

  // Dropped by its own gaps, the block stays put and no line was drawn there.
  await move(await grip(':::callout'), (await box('Inside.')).y, false);
  expect(await chrome(), 'the block is lifted but no line shows over its own gap').toEqual({ lifted: 3, line: 0 });
  await page.mouse.up();
  await page.waitForTimeout(300);
  expect(file(), 'a drop in its own gap changes nothing').toBe(DRAG);

  // Esc cancels with the button still down.
  await move(await grip(':::callout'), afterMiddle, false);
  await expect.poll(async () => (await chrome()).line).toBe(1);
  await page.keyboard.press('Escape');
  expect(await chrome()).toEqual({ lifted: 0, line: 0 });
  await page.mouse.up();
  await page.waitForTimeout(300);
  expect(file(), 'Esc leaves the file as it was').toBe(DRAG);
  expect(await editor.locator('[role="menu"]').count(), 'a cancelled drag opens no menu').toBe(0);

  // A heading's `#` lifts its whole section, sub-heading included, above the first one.
  await move(await grip('# One'), (await box('# One')).y + (await box('# One')).height * 4, false);
  expect((await chrome()).line, 'its own gap shows no line').toBe(0);
  await page.mouse.up();
  const two = await grip('# Two');
  await move(two, (await box('# One')).y - 4);
  const SWAPPED = '---\ntitle: Drag\n---\n# Two\n\ntwo text\n\n# One\n\nIntro.\n\n:::callout\nInside.\n:::\n\nMiddle.\n\n## Sub\n\nsub text\n';
  await expect.poll(file, { timeout: 15_000, message: 'the file after dragging # Two above # One' }).toBe(SWAPPED);
  await undo();
  await expect.poll(file, { timeout: 15_000, message: 'one undo restores the sections' }).toBe(DRAG);
});

// A build's results re-render the file tree. A browser drops a click whose pressed element leaves the document before the release, even when the same element comes back.
test('a click on a file-tree row still opens the file when a build lands between the press and the release', async ({ page }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);

  // Each build's results reach the tree through this read; it is answered only once the row is pressed,
  // and the row is pressed only once the read waits, so the press stays as short as a click.
  let press!: () => void;
  const pressed = new Promise<void>((resolve) => (press = resolve));
  let asked = 0;
  let answered = 0;
  await page.route((url) => url.pathname === '/__moss/read/get_publish_preflight', async (route) => {
    asked += 1;
    await pressed;
    await route.fulfill({ response: await route.fetch() });
    answered += 1;
  });
  await editor.evaluate(() => {
    const w = window as unknown as { treeRenders: number };
    w.treeRenders = 0;
    new MutationObserver(() => (w.treeRenders += 1)).observe(document.querySelector('.nav-body')!, { childList: true });
  });

  const row = (await editor.locator('.seg[data-path="drag.md"]').boundingBox())!;
  await page.mouse.move(row.x + row.width / 2, row.y + row.height / 2);
  writeFileSync(join(serve.site, 'index.md'), readFileSync(join(serve.site, 'index.md'), 'utf8') + '\nA line while a row is pressed.\n');
  await expect.poll(() => asked, { timeout: 30_000, message: 'the build asked for its results' }).toBeGreaterThan(0);
  await page.mouse.down();
  press();
  await expect.poll(() => answered, { timeout: 30_000, message: 'the build answered the tree' }).toBeGreaterThan(0);
  await editor.evaluate(() => new Promise((done) => setTimeout(done, 300)));
  await page.mouse.up();

  await expect(editor.locator('.cm-content')).toContainText('two text', { timeout: 15_000 });
  await expect.poll(() => editor.evaluate(() => (window as unknown as { treeRenders: number }).treeRenders), { message: "the build's results re-rendered the tree" }).toBeGreaterThan(0);
});

// The crumbs share the strip's width again when the panel resizes. A crumb that shrinks while the button is down leaves the press point, and the browser gives the click to the strip behind it.
test('a click on the root crumb still opens the tree when the panel narrows between the press and the release', async ({ page }) => {
  const { editor } = await openCasePage(page);
  const root = editor.locator('.seg.bc[data-path=""][aria-expanded]');
  await expect(root).toBeVisible({ timeout: 30_000 });
  await expect(root).toHaveAttribute('aria-expanded', 'false');
  const box = (await root.boundingBox())!;
  const grid = () => editor.evaluate(() => document.querySelector('.nav-grid')!.getBoundingClientRect().width);
  const wide = await grid();
  await editor.evaluate(() => {
    document.addEventListener('click', (e) => ((window as unknown as { clickedOn: string }).clickedOn = (e.target as Element).closest('.seg[data-path]')?.getAttribute('data-path') ?? 'no crumb'), true);
  });

  // The right end of the crumb, which the narrower panel no longer reaches.
  await page.mouse.move(box.x + box.width - 6, box.y + box.height / 2);
  await page.mouse.down();
  await page.setViewportSize({ width: 900, height: 844 });
  await expect.poll(grid, { message: 'the panel narrowed' }).toBeLessThan(wide);
  await editor.evaluate(() => new Promise((done) => setTimeout(done, 300)));
  await page.mouse.up();

  expect(await editor.evaluate(() => (window as unknown as { clickedOn: string }).clickedOn), 'the click landed on the root crumb').toBe('');
  await expect(root).toHaveAttribute('aria-expanded', 'true');
});

test('a folder embed is one line with its `!` in the margin, and dragging the `!` moves the line, one undo putting it back', async ({ page }) => {
  // Sized before it opens: a resize moves the lines for a frame or two, under a drag measured at once.
  await page.setViewportSize({ width: 1280, height: 1600 });
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="embeds.md"]');
  await expect(editor.locator('.cm-content')).toContainText('After.', { timeout: 15_000 });
  const file = () => readFileSync(join(serve.site, 'embeds.md'), 'utf8');
  // The resolver has answered for this page once the missing folder is marked.
  await expect(editor.locator('.cm-line:has-text("![[nowhere/") .cm-problem--blocks')).not.toHaveCount(0, { timeout: 30_000 });
  expect(await editor.locator('.cm-lp-image-row').count(), 'no widget under a folder embed').toBe(0);
  const body = EMBEDS.slice(EMBEDS.indexOf('# Embeds')); // the frontmatter is chips, not lines
  expect(await editor.locator('.cm-line').count(), "the editor shows the document's lines").toBe(body.split('\n').length);

  const line = editor.locator('.cm-line', { hasText: 'meetings/' });
  const grip = line.locator('.cm-hang[data-grip]');
  const margin = await line.evaluate((el) => parseFloat(getComputedStyle(el).paddingLeft)); // the line's box spans the margin
  const g = (await grip.boundingBox())!;
  expect(g.x + g.width, 'the `!` hangs left of the text column').toBeLessThanOrEqual((await line.boundingBox())!.x + margin + 1);
  const last = (await editor.locator('.cm-line', { hasText: 'nowhere/' }).boundingBox())!;
  await page.mouse.move(g.x + g.width / 2, g.y + g.height / 2);
  await page.mouse.down();
  await page.mouse.move(g.x + g.width / 2 + 2, g.y + g.height / 2 + 2);
  await page.mouse.move(g.x + g.width / 2, last.y + last.height - 1, { steps: 8 });
  await page.mouse.up();
  const MOVED = EMBEDS.replace('![[meetings/|style:summary]]\n![[Workshops/]]\n![[nowhere/|style:summary]]', '![[Workshops/]]\n![[nowhere/|style:summary]]\n![[meetings/|style:summary]]');
  await expect.poll(file, { timeout: 15_000, message: 'the file after dragging the first embed to the end' }).toBe(MOVED);
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  await expect.poll(file, { timeout: 15_000, message: 'one undo restores the line' }).toBe(EMBEDS);
});

test("an event's start and end open date and time controls that write what the build reads", async ({ page }, testInfo) => {
  const { editor, preview } = await openEditor(page);
  const pop = editor.locator('.pop');
  const date = pop.locator('input[type="date"]');
  const time = pop.locator('input[type="time"]');
  const chip = (key: string) => editor.locator(`.chip-bar .chip[data-key="${key}"]`);
  const shown = async () => [await date.inputValue(), await time.inputValue()];
  const goTo = async (link: string, body: string) => {
    await preview.click(`a:has-text("${link}")`);
    await editor.waitForSelector(`.cm-line:has-text("${body}")`, { timeout: 30_000 });
  };
  const open = async (key: string) => {
    await chip(key).click();
    await expect(date).toBeFocused();
    await expect(time).toHaveAttribute('aria-label', 'Time');
  };
  const leaves: Record<string, () => Promise<unknown>> = {
    Enter: () => page.keyboard.press('Enter'),
    Escape: () => page.keyboard.press('Escape'),
    'a click outside': () => editor.click('.cm-content'),
  };

  // Every written form opens as the build reads it, and leaving it alone, by
  // any door, leaves the file as it was.
  const untouched = async (name: string, values: Record<string, string[]>) => {
    for (const [key, value] of Object.entries(values)) {
      for (const [how, leave] of Object.entries(leaves)) {
        await open(key);
        expect(await shown(), `${name} ${key}`).toEqual(value);
        await leave();
        await expect(pop, `${name} ${key} closes by ${how}`).toHaveCount(0);
      }
    }
    // A save would have landed by now: the editor writes a changed field at once.
    await page.waitForTimeout(1_000);
    expect(readFileSync(join(serve.site, name), 'utf8')).toBe(EVENTS[name]);
  };
  await goTo('Talk', 'A talk.');
  await untouched('talk.md', { start: ['2026-12-01', ''], end: ['2026-12-01', '21:00'] });
  await goTo('Next', 'A walk.');
  await untouched('walk.md', { start: ['', ''], end: ['2026-12-02', '10:00'] });

  // The template's empty field: a date, then a time, then the date alone again.
  await goTo('Next', 'A fair.');
  const fair = (start: string) => `---\ntitle: Fair\n${start}---\nA fair.\n`;
  const file = () => readFileSync(join(serve.site, 'fair.md'), 'utf8');
  await open('start');
  expect(await shown()).toEqual(['', '']);
  await date.fill('2026-12-05');
  await expect.poll(file, { timeout: 15_000 }).toBe(fair('start: 2026-12-05\n'));
  await time.fill('19:30');
  await expect.poll(file, { timeout: 15_000 }).toBe(fair('start: 2026-12-05 19:30\n'));
  await preview.waitForSelector('time.moss-event-time[datetime="2026-12-05T19:30"]', { timeout: 30_000 });

  // Both controls sit inside the popover at its narrowest, uncut, in both themes.
  for (const theme of ['light', 'dark']) {
    await editor.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
    const box = await pop.evaluate((el) => {
      const inner = (e: Element) => e.getBoundingClientRect();
      const [d, t] = [...el.querySelectorAll('input')];
      return {
        width: Math.round(inner(el).width),
        inside: inner(d).left >= inner(el).left && inner(t).right <= inner(el).right && inner(d).right <= inner(t).left,
        cut: d.scrollWidth > d.clientWidth || t.scrollWidth > t.clientWidth,
      };
    });
    expect(box, theme).toEqual({ width: box.width, inside: true, cut: false });
    expect(box.width, 'the popover stays within its width limits').toBeLessThanOrEqual(320);
    await pop.screenshot({ path: testInfo.outputPath(`event-time-${theme}.png`) });
  }
  await editor.evaluate(() => delete document.documentElement.dataset.theme);

  // Deleting one part of the date leaves it half-typed, which is not a
  // cleared date: the field stays in the file.
  await date.focus();
  await page.keyboard.press('Backspace');
  await page.waitForTimeout(1_000);
  expect(file()).toBe(fair('start: 2026-12-05 19:30\n'));
  await date.fill('2026-12-05');

  await time.fill('');
  await expect.poll(file, { timeout: 15_000 }).toBe(fair('start: 2026-12-05\n'));

  // Clearing the date removes the field, and its chip goes with the popover.
  await date.fill('');
  await expect.poll(file, { timeout: 15_000 }).toBe(fair(''));
  await page.keyboard.press('Escape');
  await expect(pop).toHaveCount(0);
  await expect(chip('start')).toHaveCount(0);

  // Adding the field suggests today and writes nothing until it is accepted.
  await editor.click('.chip-unified-btn');
  await editor.click('.omenu .orow-add:has-text("Start")');
  await expect(date).toBeFocused();
  const today = await date.inputValue();
  expect(today).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  await page.waitForTimeout(1_000);
  expect(file()).toBe(fair(''));
  await page.keyboard.press('Enter');
  await expect.poll(file, { timeout: 15_000 }).toBe(fair(`start: ${today}\n`));
});

test("the shell follows the site's theme and page colour", async ({ page }) => {
  const { shell, preview } = await openShell(page, serve, 'Hello garden.');
  const pageColor = () => shell.evaluate(() => document.documentElement.style.getPropertyValue('--moss-page-color'));
  // The first build's reload can replace the page under an evaluate, which then throws; waitForFunction asks the new page.
  const siteColor = async () => (await preview.waitForFunction(() => getComputedStyle(document.documentElement).getPropertyValue('--moss-color-bg').trim())).jsonValue();
  await expect.poll(pageColor, { timeout: 10_000 }).toBe(await siteColor());
  const before = await pageColor();
  const flipped = (await shell.evaluate(() => document.documentElement.dataset.theme)) === 'dark' ? 'light' : 'dark';
  await preview.click('.nav-theme-btn');
  await expect.poll(() => shell.evaluate(() => document.documentElement.dataset.theme), { timeout: 10_000 }).toBe(flipped);
  await expect.poll(pageColor, { timeout: 10_000 }).not.toBe(before);
  expect(await pageColor()).toBe(await siteColor());
});

test("a folder's own page listing its folder by name is not marked missing", async ({ page }) => {
  const { editor } = await openEditor(page);
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="meetings"]:not(.bc)');
  await editor.click('.seg[data-path="meetings/meetings.md"]');
  const marked = (target: string) => editor.locator(`.cm-line:has-text("![[${target}/") .cm-problem--blocks`);
  // The missing folder's mark shows the resolver has answered for this page.
  await expect(marked('nowhere')).not.toHaveCount(0, { timeout: 30_000 });
  await expect(marked('meetings')).toHaveCount(0);
});

test('the margin + of the empty line at the caret stands in the column of the hung #, at rest, hovered and with its menu open; no other line has one', async ({ page, browserName }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="fences.md"]');
  await expect(editor.locator('.cm-content')).toContainText('A paragraph.', { timeout: 15_000 });
  const empty = editor.locator('.cm-line:has-text("# Heading") + .cm-line');
  await empty.click();
  const plus = empty.locator('.cm-plus');
  await expect(plus).toHaveCSS('opacity', '1');
  await expect(editor.locator('.cm-plus')).toHaveCount(1);
  await editor.locator('.cm-line:has-text("A paragraph.")').hover();
  await expect(editor.locator('.cm-plus')).toHaveCount(1);
  const centre = (loc: typeof plus) => loc.evaluate((el) => { const r = el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
  const hash = editor.locator('.cm-line:has-text("# Heading") .cm-hang');
  const [p, h] = [await centre(plus), await centre(hash)];
  expect(Math.abs(p.x - h.x), `the + and the # share a column (${p.x} vs ${h.x})`).toBeLessThanOrEqual(8);
  await shots(page, 'plus-rest', browserName);
  await plus.hover();
  await shots(page, 'plus-hover', browserName);
  await plus.click();
  await expect(editor.locator('.cm-slash-menu')).toBeVisible();
  // The + put the same pending `/` a typed one is: it is on the line, and the caret is after it.
  expect(await empty.innerText()).toContain('/');
  await shots(page, 'plus-menu', browserName);
});

/** The `/` door and the pending `:::`, in both engines: where focus and the caret are, what the file holds meanwhile, and a composition. */
async function emptyLineAfterHeading(page: Page) {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="fences.md"]');
  await expect(editor.locator('.cm-content')).toContainText('A paragraph.', { timeout: 15_000 });
  await editor.locator('.cm-line:has-text("# Heading") + .cm-line').click();
  return editor;
}
const fencesFile = () => readFileSync(join(serve.site, 'fences.md'), 'utf8');
/** A saved file checked in one read for a text it must hold and one it must lack, so an empty read cannot pass the negative check. */
const holding = (read: () => string, holds: string, lacks: string) => () => {
  const text = read();
  return { holds: text.includes(holds), lacks: !text.includes(lacks) };
};
const HELD = { holds: true, lacks: true };
/** The caret's offset in the current line and whether the editor holds focus. */
const caretInLine = (editor: Frame) => editor.evaluate(() => {
  const sel = window.getSelection();
  const line = sel?.anchorNode?.parentElement?.closest('.cm-line');
  return { focused: !!document.activeElement?.closest('.cm-content'), text: line?.textContent ?? '', offset: sel?.anchorOffset ?? -1 };
});

test('a typed / on an empty line opens the menu with focus and the caret after the /, and the file never holds it until a row is chosen', async ({ page }) => {
  const editor = await emptyLineAfterHeading(page);
  await page.keyboard.type('/');
  await expect(editor.locator('.cm-slash-menu')).toBeVisible();
  expect(await caretInLine(editor)).toEqual({ focused: true, text: '/', offset: 1 });
  await page.keyboard.type('gri');
  expect(await caretInLine(editor)).toEqual({ focused: true, text: '/gri', offset: 4 });
  await expect(editor.locator('.cm-slash-menu-item.is-active')).toHaveAttribute('data-name', 'grid');
  await page.waitForTimeout(1500);
  expect(holding(fencesFile, '# Heading', '/gri')()).toEqual(HELD);
  await page.keyboard.press('Enter');
  await expect(editor.locator('.cm-slash-menu')).toHaveCount(0);
  await expect.poll(holding(fencesFile, ':::grid', '/gri'), { timeout: 15_000 }).toEqual(HELD);
  expect((await caretInLine(editor)).focused).toBe(true);
});

test('Escape on a typed / keeps the slash and the words as text', async ({ page }) => {
  const editor = await emptyLineAfterHeading(page);
  await page.keyboard.type('/usr');
  await page.keyboard.press('Escape');
  await expect(editor.locator('.cm-slash-menu')).toHaveCount(0);
  await expect.poll(fencesFile, { timeout: 15_000 }).toContain('/usr');
  expect((await caretInLine(editor)).focused).toBe(true);
});

test('a callout picked from a / typed on the empty line right above a paragraph leaves that paragraph outside it', async ({ page }) => {
  const editor = await emptyLineAfterHeading(page);
  await editor.locator('.cm-line:has-text("A paragraph.")').click();
  await page.keyboard.press('Home');
  await page.keyboard.press('Enter');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.type('/callout');
  await expect(editor.locator('.cm-slash-menu-item.is-active')).toHaveAttribute('data-name', 'callout');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Mind the step.');
  await expect.poll(fencesFile, { timeout: 15_000 }).toContain('> [!note] Mind the step.\n\nA paragraph.');
});

test('a typed ::: is pending: the file never holds a lone fence, and Enter on a name writes the pair with the caret inside', async ({ page }) => {
  const editor = await emptyLineAfterHeading(page);
  const before = fencesFile();
  await page.keyboard.type(':::grid 2');
  await expect(editor.locator('.cm-pending-insert').first()).toBeVisible();
  await page.waitForTimeout(1500);
  expect(fencesFile()).toBe(before);
  await page.keyboard.press('Enter');
  await expect(editor.locator('.cm-pending-insert')).toHaveCount(0);
  await expect.poll(fencesFile, { timeout: 15_000 }).toContain(':::grid 2\n\n:::');
  await page.keyboard.type('x');
  await expect.poll(fencesFile, { timeout: 15_000 }).toContain(':::grid 2\nx\n:::');
});

test('a / typed while an input method composes is a character, not a door', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'the input-method protocol Playwright exposes is Chromium\'s; WebKit has no equivalent');
  const editor = await emptyLineAfterHeading(page);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Input.imeSetComposition', { text: '/', selectionStart: 1, selectionEnd: 1 });
  await expect(editor.locator('.cm-slash-menu')).toHaveCount(0);
  await cdp.send('Input.insertText', { text: '/' });
  await expect(editor.locator('.cm-slash-menu')).toHaveCount(0);
  expect((await caretInLine(editor)).focused).toBe(true);
});

const TREE_ORDER = "the file tree lists the root's pages in the order the built nav shows them";

test(TREE_ORDER, async ({ page }) => {
  const { editor, preview } = await openEditor(page);
  await openTreeRoot(editor);
  const topLevel = (files: (string | null)[]) => files.filter((f): f is string => !!f && !f.includes('/'));
  const nav = topLevel(await preview.locator('nav a[data-source-file]').evaluateAll((as) => as.map((a) => a.getAttribute('data-source-file'))));
  const tree = topLevel(await editor.locator('.seg[data-path]:not(.bc)').evaluateAll((rows) => rows.map((r) => r.getAttribute('data-path'))));
  const shared = nav.filter((f) => tree.includes(f));
  expect(shared.length).toBeGreaterThan(2);
  expect(tree.filter((f) => nav.includes(f))).toEqual(shared);
  // The root's `sort:` names the Chinese page by its clean stem, so the build lists it first.
  expect(tree.filter((f) => f !== 'index.md')[0]).toBe('yarrow.zh.md');
});

/** Follow the home page's link to the page two folders down, so the breadcrumb
 *  re-seats on it, and wait for the build's count to reach its row. */
async function openCasePage(page: Page) {
  const frames = await openEditor(page);
  const { editor, preview } = frames;
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await preview.click('a:has-text("To the case")');
  await expect(editor.locator('.seg.bc-current .tree-preflight-count')).toHaveText('7', { timeout: 30_000 });
  return frames;
}

/** A picture of the editor in each colour scheme, kept when `GATE_SHOTS` names a folder. */
async function shots(page: Page, name: string, browserName: string) {
  const dir = process.env.GATE_SHOTS;
  if (!dir) return;
  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.locator('#moss-editor-frame').screenshot({ path: join(dir, `${name}-${browserName}-${scheme}.png`) });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

test("a page's problem count shows once, and steps through its problems", async ({ page, browserName }) => {
  const { editor } = await openCasePage(page);
  const count = (path: string) => editor.locator(`.seg[data-path="${path}"] .tree-preflight-count`);
  // Read through the selector in one step: a build landing re-renders the breadcrumb's children, and a
  // style read off a node it has just replaced is empty.
  const colour = (selector: string) => editor.evaluate((s) => getComputedStyle(document.querySelector(s)!).color, selector);

  // The breadcrumb: the page's number, and no number on any folder above it;
  // each folder's chevron wears the number's colour instead.
  for (const folder of ['', 'en', 'en/writing']) {
    await expect(editor.locator(`.seg.bc[data-path="${folder}"]`)).toHaveCount(1);
    await expect(count(folder)).toHaveCount(0);
    expect(await colour(`.seg.bc[data-path="${folder}"] > .chev`)).toBe(await colour('.seg.bc-current .tree-preflight-count'));
  }
  await shots(page, 'count-breadcrumb', browserName);

  // The number is a button: a click, then the keyboard, each go one problem on.
  const caretLine = () => editor.evaluate(() => {
    const node = getSelection()?.anchorNode;
    return (node instanceof Element ? node : node?.parentElement)?.closest('.cm-line')?.textContent ?? '';
  });
  const button = editor.locator('.seg.bc-current button.tree-preflight-count');
  await expect(button).toHaveAccessibleName('7 unresolved references. Go to the next');
  await expect(button).toHaveCSS('cursor', 'pointer');
  await button.click();
  await expect.poll(caretLine).toContain('slide-01.jpg');
  // A key that is not a modifier: WebKit shows the focus ring only after one.
  await page.keyboard.press('ArrowRight');
  await button.focus();
  expect(await button.evaluate((el) => getComputedStyle(el).outlineStyle)).not.toBe('none');
  // A build landing between the focus and the key rebuilds the button; the key must still reach it.
  const focused = await button.elementHandle();
  writeFileSync(join(serve.site, 'en', 'writing', 'other.md'), '---\ntitle: Other\n---\nStill nothing missing.\n');
  await expect.poll(() => focused!.evaluate((el) => el.isConnected), { timeout: 15_000 }).toBe(false);
  await page.keyboard.press('Enter');
  await expect.poll(caretLine).toContain('slide-02.jpg');

  // The tree: a closed folder carries its total, an open one leaves it to its rows.
  await openTreeRoot(editor);
  await expect(count('drafts')).toHaveText('2');
  await editor.locator('.seg[data-path="drafts"]').scrollIntoViewIfNeeded();
  await shots(page, 'count-tree-closed', browserName);
  await editor.click('.seg[data-path="drafts"] > .chev');
  await expect(count('drafts/d.md')).toHaveText('2');
  await expect(count('drafts')).toHaveCount(0);
  await shots(page, 'count-tree-open', browserName);
});

test('a missing picture says what was looked for, and its card offers the ways out', async ({ page, browserName }) => {
  const { editor } = await openCasePage(page);
  const file = () => readFileSync(join(serve.site, 'en', 'writing', 'case.md'), 'utf8');
  const card = editor.locator('.cm-reference-card');
  const actions = () => card.locator('.cm-reference-card-actions button').allTextContents();
  const mark = (name: string) => editor.locator(`.cm-problem--blocks:has-text("${name}")`);

  // An embed has no hover card: the card opened from the keyboard says what was looked for, then offers choose a file or remove, and no widths.
  const mod = process.platform === 'darwin' ? 'Meta' : 'Control';
  await mark('slide-01.jpg').click();
  await page.keyboard.press(`${mod}+k`);
  await expect(card).toContainText("No file named slide-01.jpg in your folder. The site can't be published without it.", { timeout: 10_000 });
  await expect(card).toHaveClass(/cm-reference-card--editable/);
  expect(await actions()).toEqual(['Choose a file…', 'Remove']);
  // No preview frame for a file that is not there.
  await expect(card.locator('.cm-asset-hover')).toBeHidden();
  await shots(page, 'missing-card', browserName);
  // The buttons' words can be read on a dark card.
  await page.emulateMedia({ colorScheme: 'dark' });
  const contrast = await card.locator('.cm-reference-card-actions button').first().evaluate((el) => {
    const luminance = (rgb: string): number => {
      const [r, g, b] = rgb.match(/[\d.]+/g)!.slice(0, 3).map((v) => {
        const c = Number(v) / 255;
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    let backdrop = 'rgb(255, 255, 255)';
    for (let e: HTMLElement | null = el as HTMLElement; e; e = e.parentElement) {
      // The scheme has just changed: read where each colour is going, not where it is.
      e.style.transition = 'none';
      const bg = getComputedStyle(e).backgroundColor;
      if (bg !== 'rgba(0, 0, 0, 0)' && bg !== 'transparent') { backdrop = bg; break; }
    }
    const [hi, lo] = [luminance(getComputedStyle(el).color), luminance(backdrop)].sort((a, b) => b - a);
    return (hi + 0.05) / (lo + 0.05);
  });
  expect(contrast, 'a card button is too faint to read in dark').toBeGreaterThanOrEqual(4.5);
  await page.emulateMedia({ colorScheme: 'light' });

  // Remove takes the line; one undo brings it back.
  await card.locator('button:has-text("Remove")').click();
  await expect.poll(holding(file, 'The end.', 'slide-01.jpg'), { timeout: 15_000 }).toEqual(HELD);
  await editor.locator('.cm-content').focus();
  await page.keyboard.press(`${mod}+z`);
  await expect.poll(file, { timeout: 15_000 }).toBe(CASE_PAGE);

  // A click on the path starts the hover timer; the card opened right after
  // it keeps its buttons once that timer has run out. (This host cannot write
  // a reference form, so it offers no "Use <file>" row.)
  await mark('chart.jpg').click();
  await page.keyboard.press(`${mod}+k`);
  await page.waitForTimeout(400);
  await expect(card).toHaveClass(/cm-reference-card--editable/);
  expect(await actions()).toEqual(['Choose a file…', 'Remove']);
  await page.keyboard.press('Escape');

  // A picture that is there keeps its widths, and the row stays inside the card.
  await editor.locator('.cm-line', { hasText: 'here.png' }).click({ position: { x: 60, y: 10 } });
  await page.keyboard.press(`${mod}+k`);
  await expect(card).toHaveClass(/cm-reference-card--editable/);
  expect(await actions()).toEqual(['Replace…', '25%', '50%', '75%', '100%', 'Reset']);
  const row = await card.locator('.cm-reference-card-actions').evaluate((r) => ({ wide: r.scrollWidth, room: r.clientWidth }));
  expect(row.wide, 'the buttons run past the card').toBeLessThanOrEqual(row.room);
  await shots(page, 'found-picture-card', browserName);
});

test('a new page in a language folder shows in the preview before it has text, and is an ordinary page after one word', async ({ page }, testInfo) => {
  const { shell, editor, preview } = await openEditor(page);
  const openFile = () => editor.evaluate(() => decodeURIComponent(location.search));
  const file = join(serve.site, 'zh-hans', 'Quiet Harbour Notes.md');
  const address = '/zh-hans/quiet-harbour-notes/';
  const folderLists = () => preview.evaluate(async (at) => (await (await fetch('/zh-hans/')).text()).includes(at), address);

  await preview.click('a:has-text("To the Chinese pages")');
  await expect.poll(openFile, { timeout: 15_000 }).toContain('zh-hans/index.md');
  await editor.click('#editor-create-btn');
  await expect.poll(openFile, { timeout: 15_000 }).toContain('zh-hans/untitled.md');
  await editor.click('#editor-heading');
  await page.keyboard.type('Quiet Harbour Notes');
  await page.keyboard.press('Enter');
  await expect.poll(() => existsSync(file), { timeout: 15_000 }).toBe(true);
  expect(readFileSync(file, 'utf8').trim(), 'the new page has no text yet').toBe('');

  // Shown at its address with the site's design, the waiting screen gone, the editor still on it.
  // Under the sweep's 20 s: the rename asks for its own build, whatever the file watcher delivers.
  await expect.poll(() => new URL(preview.url()).pathname, { timeout: 10_000 }).toBe(address);
  expect(serve.output, 'the rename asked for its own build').toContain('Rebuild asked by move');
  await expect(preview.locator('h1')).toContainText('Quiet Harbour Notes', { timeout: 30_000 });
  await expect(shell.locator('#moss-preview-overlay')).not.toHaveClass(/visible/, { timeout: 30_000 });
  await expect(editor.locator('body')).not.toContainText('No page to edit');
  expect(await folderLists(), 'an empty page is in no listing').toBe(false);
  await page.screenshot({ path: testInfo.outputPath('new-page-before-text.png') });

  await editor.click('.cm-content');
  await page.keyboard.type('Word');
  await expect.poll(() => readFileSync(file, 'utf8'), { timeout: 15_000 }).toContain('Word');
  await expect(preview.locator('article, main').first()).toContainText('Word', { timeout: 30_000 });
  await expect.poll(folderLists, { timeout: 30_000, message: 'the folder lists the page once it has text' }).toBe(true);
  await page.screenshot({ path: testInfo.outputPath('new-page-after-one-word.png') });
});

test('the create menu offers another language only for a page with no version in it', async ({ page }) => {
  const { editor, preview } = await openEditor(page);
  const openFile = () => editor.evaluate(() => decodeURIComponent(location.search));
  const rows = async () => {
    await editor.click('#editor-create-caret');
    await editor.locator('.ctx-menu .ctx-label').first().waitFor({ timeout: 10_000 });
    const labels = await editor.locator('.ctx-menu .ctx-label').allTextContents();
    await page.keyboard.press('Escape');
    return labels;
  };

  // Its Chinese version is linked by key under another file name.
  await preview.click('a:has-text("About")');
  await expect.poll(openFile, { timeout: 15_000 }).toContain('about.md');
  expect(await rows()).not.toContain('简体中文 version of this page');

  await preview.click('a:has-text("Talk")');
  await expect.poll(openFile, { timeout: 15_000 }).toContain('talk.md');
  expect(await rows()).toContain('简体中文 version of this page');
});

test('a link clicked as a build reloads the page still opens the linked page', async ({ page }) => {
  const { editor, preview } = await openEditor(page);
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  await expect(preview.locator('a:has-text("About")').first()).toBeVisible();
  // A build's reload, sent before the shell heard the click, arrives as the page starts leaving.
  await preview.evaluate(() => document.addEventListener('click', () => {
    window.dispatchEvent(new MessageEvent('message', { data: { type: 'moss-rpc-call', id: 'late-reload', method: 'location.reload' } }));
  }));
  await preview.click('a:has-text("About")');
  await expect.poll(() => editor.evaluate(() => decodeURIComponent(location.search)), { timeout: 15_000 }).toContain('about.md');
  await expect(preview.locator('body')).toContainText('About the garden', { timeout: 15_000 });
});

// Red only in WebKit without the fix: there a reload already under way takes the load that follows it, and the shell
// has to ask for the page again. Chromium keeps the load.
test('one link followed while the editor opens is where the preview stays', async ({ page }) => {
  const { shell, preview } = await openShell(page, serve, 'Hello garden');
  await shell.click('#moss-edit-button');
  // The first build's reload is under way, and the busy page follows the link before the reload lands. A click in the
  // reload's own task would only replace it. Where the reload lands first, waitForFunction starts over in the new page;
  // the mark keeps it from following the link twice.
  await preview.waitForFunction(() => sessionStorage.getItem('followed') ?? new Promise((followed) => {
    const about = [...document.querySelectorAll('a')].find((a) => a.textContent!.includes('About'))!;
    window.dispatchEvent(new MessageEvent('message', { data: { type: 'moss-rpc-call', id: 'first-build', method: 'location.reload' } }));
    setTimeout(() => {
      const start = performance.now();
      while (performance.now() - start < 80);
      sessionStorage.setItem('followed', 'yes');
      about.click();
      followed(true);
    });
  }));
  const editor = await frameOf(page, 'moss-editor-frame');
  await expect(preview.locator('body')).toContainText('About the garden', { timeout: 15_000 });
  await expect(editor.locator('.cm-content')).toContainText('About the garden', { timeout: 15_000 });
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  await page.waitForTimeout(1_000); // a page sent back would have started loading
  expect(new URL(preview.url()).pathname).toBe('/about/');
});

test('a page renamed in the folder while it is shown is followed to its folder address', async ({ page }) => {
  const { preview } = await openEditor(page);
  // The first build's pictures rebuild the site until it is promoted.
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  await preview.click('a:has-text("About")');
  await expect(preview.locator('body')).toContainText('About the garden', { timeout: 30_000 });

  renameSync(join(serve.site, 'about.md'), join(serve.site, 'about-us.md'));
  // Past the sweep's 20 s, for a rename the file watcher delivers late.
  await expect.poll(() => new URL(preview.url()).pathname, { timeout: 40_000 }).toMatch(/^\/about-us\//);
  expect(new URL(preview.url()).pathname).toBe('/about-us/');
  await expect(preview.locator('body')).toContainText('About the garden', { timeout: 30_000 });
});

test('an edit to a page in the feed updates it in place, not by a reload', async ({ page }) => {
  const { preview } = await openEditor(page);
  // The first build is promoted about 20 s after the server starts, and the
  // preview refreshes for that too: the marker below is set after it.
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  await visit(preview, '/notes/first-frost/');
  await expect(preview.locator('link[rel="alternate"][href="/rss.xml"]')).toHaveCount(1);
  // A reload makes a new window; an update in place keeps this one.
  await preview.evaluate(() => ((window as unknown as { kept: boolean }).kept = true));

  writeFileSync(join(serve.site, 'notes', 'first-frost.md'), readFileSync(join(serve.site, 'notes', 'first-frost.md'), 'utf8') + '\nThe well is closed.\n');
  await preview.waitForFunction(() => document.body?.innerText.includes('The well is closed'), null, { timeout: 30_000 });
  expect(await preview.evaluate(async () => (await (await fetch('/rss.xml')).text()).includes('The well is closed')), 'the edit changed the feed').toBe(true);
  expect(await preview.evaluate(() => (window as unknown as { kept?: boolean }).kept), 'the page was reloaded').toBe(true);
});

test("an external edit keeps the scripted page, its drawing and its scroll in place", async ({ page }) => {
  const { preview } = await openEditor(page);
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  await visit(preview, '/notes/drawn/', 'figure.drawn');
  // The bridge takes its baseline after the page script has gone quiet.
  await preview.waitForTimeout(500);
  await preview.evaluate(() => { window.scrollTo(0, 900); Object.assign(window, { kept: true }); });
  const state = () => preview.evaluate(() => ({
    path: location.pathname,
    kept: (window as unknown as { kept?: boolean }).kept,
    drawings: document.querySelectorAll('figure.drawn').length,
    scroll: Math.round(window.scrollY),
  }));
  const expected = { path: '/notes/drawn/', kept: true, drawings: 1, scroll: 900 };
  await expect.poll(state).toEqual(expected);

  const note = join(serve.site, 'notes', 'drawn.md');
  writeFileSync(note, readFileSync(note, 'utf8') + '\nA line added.\n');
  await expect(preview.locator('body')).toContainText('A line added.', { timeout: 30_000 });
  await expect.poll(state).toEqual(expected);
});

// Red only in WebKit without the fix: Chromium's in-place refresh succeeds mid-navigation, WebKit's fails and falls back to a reload.
// A site script leaves the page with no click to read (search, the series keys, forms).
const LEAVINGS: [string, (preview: Frame) => Promise<unknown>][] = [
  ['a clicked page', (preview) => preview.click('a:has-text("To the Chinese pages")')],
  ['a page a site script opens', (preview) => preview.evaluate(() => location.assign('/zh-hans/'))],
];
for (const [what, leave] of LEAVINGS) test(`a build landing while ${what} loads does not send the preview back`, async ({ page }) => {
  const { preview } = await openEditor(page);
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  // Hold the clicked page's response so the build below always lands mid-navigation.
  let release!: () => void;
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route('**/zh-hans/**', async (route) => {
    await held;
    await route.continue().catch(() => {}); // a navigation the frame cancelled has nothing to continue
  });
  const refreshes: string[] = [];
  page.on('console', (m) => m.text().startsWith('[preview-refresh]') && refreshes.push(m.text()));

  await leave(preview);
  // Both the page being left and the page being loaded change, so the shell refreshes whichever it watches.
  for (const file of ['index.md', join('zh-hans', 'index.md')]) {
    writeFileSync(join(serve.site, file), readFileSync(join(serve.site, file), 'utf8') + '\nA held line.\n');
  }
  await expect.poll(() => refreshes.length, { timeout: 30_000, message: 'the build refreshed the preview' }).toBeGreaterThan(0);
  release();

  await expect.poll(() => new URL(preview.url()).pathname, { timeout: 15_000 }).toBe('/zh-hans/');
  await expect(preview.locator('body')).toContainText('你好，花园。', { timeout: 15_000 });
});

const soon = (p: Promise<void>) => Promise.race([p, new Promise((resolve) => setTimeout(resolve, 2_000))]);
// The editor opens the file of the page on screen; a request to show that page, were it sent, must not undo a load started since.
for (const [what, leave] of LEAVINGS) test(`the editor opening the page on screen as ${what} loads does not send the preview back`, async ({ page }) => {
  // The editor's request lands while the next page is in flight: its address is answered only once that load has begun, which waits for the answer.
  let left!: () => void;
  const leaving = new Promise<void>((resolve) => (left = resolve));
  let answered!: () => void;
  const answer = new Promise<void>((resolve) => (answered = resolve));
  await page.route((url) => url.pathname === '/__moss/read/resolve_url_for_file', async (route) => {
    await leaving;
    await route.fulfill({ response: await route.fetch() });
    answered();
  });
  await page.route('**/zh-hans/**', async (route) => {
    if (route.request().isNavigationRequest()) {
      left();
      await soon(answer);
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
    await route.continue().catch(() => {}); // a navigation the frame cancelled has nothing to continue
  });
  const { preview } = await openEditor(page);
  await leave(preview);
  await expect(preview.locator('body')).toContainText('你好，花园。', { timeout: 15_000 });
  expect(new URL(preview.url()).pathname).toBe('/zh-hans/');
});

test('the editor opening a page the preview has already left does not send the preview back', async ({ page }) => {
  // A request would be answered once the next page is on screen, before the shell can name that page's file.
  let arrive!: () => void;
  const arrived = new Promise<void>((resolve) => (arrive = resolve));
  let answered!: () => void;
  const answer = new Promise<void>((resolve) => (answered = resolve));
  let asked!: () => void;
  const asking = new Promise<void>((resolve) => (asked = resolve));
  let tell!: () => void;
  const told = new Promise<void>((resolve) => (tell = resolve));
  await page.route((url) => url.pathname === '/__moss/read/resolve_url_for_file', async (route) => {
    const response = await route.fetch();
    asked();
    await arrived;
    await route.fulfill({ response }).catch(() => {});
    answered();
  });
  await page.route((url) => url.pathname === '/__moss/read/resolve_page_source', async (route) => {
    if ((route.request().postData() ?? '').includes('zh-hans')) {
      arrive(); // the shell asks once the page has reported in
      await told;
    }
    await route.continue().catch(() => {});
  });
  const { preview } = await openEditor(page);
  await soon(asking);
  await preview.evaluate(() => location.assign('/zh-hans/'));
  await soon(answer);
  await page.waitForTimeout(1_000); // a page sent back would have started loading
  tell();
  await expect(preview.locator('body')).toContainText('你好，花园。');
  expect(new URL(preview.url()).pathname).toBe('/zh-hans/');
});

// The editor opens before the shell knows the page's file, and a build adds a file in the meantime: the shell's answer still decides what opens.
test('a file added while the editor waits on the page leaves the editor and the preview on that page', async ({ page }) => {
  const { shell, preview } = await openShell(page, serve, 'Hello garden');
  let holding = false;
  let release!: () => void;
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route((url) => url.pathname === '/__moss/read/resolve_page_source', async (route) => {
    if (holding && route.request().frame() === shell) await held;
    await route.continue().catch(() => {});
  });
  const created: string[] = [];
  page.on('console', (m) => m.text().includes('green-flash: +') && created.push(m.text()));

  holding = true;
  await preview.click('a:has-text("To the Chinese pages")');
  await expect.poll(() => new URL(preview.url()).pathname, { timeout: 15_000 }).toBe('/zh-hans/');
  const editor = await frameOf(page, 'moss-editor-frame');
  await shell.click('#moss-edit-button');
  await expect(page.locator('#moss-frames')).toHaveAttribute('data-editor', 'split', { timeout: 10_000 });
  writeFileSync(join(serve.site, 'arrived while waiting.md'), '# Arrived\n');
  await expect.poll(() => created.length, { timeout: 30_000, message: 'the editor heard of the new file' }).toBeGreaterThan(0);
  // Time for a wrong decision to show: the editor opening the home page and the preview following it.
  await page.waitForTimeout(2_000);
  release();

  await expect(editor.locator('.cm-content')).toContainText('你好，花园。', { timeout: 15_000 });
  await expect(preview.locator('body')).toContainText('你好，花园。');
  expect(new URL(preview.url()).pathname).toBe('/zh-hans/');
});

// The places explorer writes its view into the address at every pan's end; that loads nothing, so the next build still shows.
test('a set field the last build did not read is dimmed, and an unset one is not offered', async ({ page }) => {
  const { editor, preview } = await openEditor(page);
  const opened = (name: string) => expect.poll(() => editor.evaluate(() => decodeURIComponent(location.search)), { timeout: 15_000 }).toContain(name);
  const chip = (key: string) => editor.locator(`.chip-bar .chip[data-key="${key}"]`);
  await preview.click('a:has-text("About")');
  await opened('about.md');
  writeFileSync(join(serve.site, 'about.md'), '---\ntitle: About\ntranslationKey: about\nsort: date\n---\nAbout the garden. [Talk](talk.md)\n');
  await expect(chip('sort')).toHaveCSS('opacity', '0.5', { timeout: 30_000 });
  await expect(chip('title')).toHaveCSS('opacity', '1');

  // A folder that lists no cards: its order can matter, its card count cannot.
  await visit(preview, '/workshops/');
  await opened('Workshops/index.md');
  await editor.click('.chip-unified-btn');
  const labels = editor.locator('.omenu .orow-add-label');
  await expect(labels.filter({ hasText: /^Sort$/ })).toHaveCount(1);
  await expect(labels.filter({ hasText: /^Count line$/ })).toHaveCount(0);
});

test('a build after a site script rewrites the address in place still refreshes the page', async ({ page }) => {
  const { preview } = await openEditor(page);
  await expect.poll(() => serve.output, { timeout: 60_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  await expect(preview.locator('body')).toContainText('Hello garden', { timeout: 15_000 });
  await preview.evaluate(() => history.replaceState(null, '', '?z=4'));
  writeFileSync(join(serve.site, 'index.md'), readFileSync(join(serve.site, 'index.md'), 'utf8') + '\nA line after the pan.\n');
  // Under load macOS reports the save late or never; the sweep that catches a missed one walks every 20 s.
  await expect.poll(() => preview.evaluate(() => fetch(location.pathname).then((r) => r.text())).catch(() => ''), { timeout: 45_000, message: 'a build that holds the saved line' }).toContain('A line after the pan');
  await expect(preview.locator('body')).toContainText('A line after the pan', { timeout: 15_000 });
});

test('the address copied from a page just made carries no reload stamp', async ({ page }) => {
  const { shell, editor, preview } = await openEditor(page);
  await preview.click('a:has-text("To the Chinese pages")');
  await expect.poll(() => editor.evaluate(() => decodeURIComponent(location.search)), { timeout: 15_000 }).toContain('zh-hans/index.md');
  // A page built before the editor asks for its address is shown at once and never reloaded. So until the preview has
  // asked for the page, the server answers as it does while the first build runs: no address, and its not-found page.
  let asked = false;
  await page.route((url) => url.pathname === '/__moss/read/resolve_url_for_file', (route) =>
    asked || !route.request().postData()?.includes('untitled') ? route.fallback() : route.fulfill({ json: null }));
  await page.route((url) => url.pathname === '/zh-hans/untitled/', async (route) => {
    if (asked || route.request().resourceType() !== 'document') return route.fallback();
    asked = true;
    const missing = await route.fetch({ url: new URL('/zh-hans/no-such-page/', route.request().url()).href });
    await route.fulfill({ response: missing });
  });
  await editor.click('#editor-create-btn');
  // The preview waits at the new page's address and, once its first build ends, loads it again with the stamp.
  await expect.poll(() => preview.url(), { timeout: 40_000 }).toMatch(/\/zh-hans\/untitled\/\?.*_t=/);
  await expect(shell.locator('#moss-preview-overlay')).not.toHaveClass(/visible/, { timeout: 30_000 });

  // The browser editor opens no menu of its own, so the payload is read where the desktop reads it.
  const rightClick = shell.evaluate(() => new Promise<PreviewCtxPayload>((resolve) =>
    window.addEventListener('message', (e) => e.data?.type === 'moss-context-menu' && resolve(e.data))));
  await preview.click('body', { button: 'right', position: { x: 5, y: 5 } });

  const copied: string[] = [];
  const payload = await rightClick;
  expect(payload.page).toContain('_t=');
  const entries = buildPreviewCtxEntries(payload, {
    siteUrl: null, canEdit: false, pageFile: null, showInternal: false,
    openTarget: () => {}, openStyle: () => {}, openExternal: () => {},
    copy: (text) => copied.push(text),
  });
  const copyPage = entries.find((e) => 'action' in e && e.label === 'Copy page address') as { action(): void };
  copyPage.action();
  expect(copied).toEqual(['/zh-hans/untitled/']);
});

test(PICTURE_GATE, async ({ page }) => {
  test.setTimeout(240_000);
  const { editor, preview } = await openEditor(page);
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="album.md"]');
  await preview.waitForFunction(() => document.body?.innerText.includes('An album'), null, { timeout: 30_000 });
  await editor.waitForSelector('.cm-line:has-text("Last line.")', { timeout: 30_000 });

  /** A picture address's source, as a folder path without its extension: `/events/quay.w1200.webp` is `events/quay`. */
  const stemOf = (pathname: string) => decodeURIComponent(pathname).replace(/^\//, '').replace(/(\.w\d+)?\.(webp|avif)$/, '');
  const sourceStems = () => new Set(readdirSync(serve.site, { recursive: true, encoding: 'utf8' }).filter((f) => !f.startsWith('.moss')).map((f) => f.replace(/\.[^./]+$/, '')));
  // A 404 counts only while the picture is at that path in the folder: a page the preview still shows may name a
  // picture that has not landed yet, or has just been moved, until the build that replaces the page arrives.
  const notFound: string[] = [];
  let settled = false;
  const broken: string[] = [];
  page.on('response', (r) => {
    if (!/harbour|quay|later/.test(r.url())) return;
    const pathname = new URL(r.url()).pathname;
    if (r.status() === 404 && sourceStems().has(stemOf(pathname))) notFound.push(pathname);
    if (settled && (r.status() === 404 || r.status() === 503)) broken.push(`${r.status()} ${pathname}`);
  });
  /**
   * The preview's picture whose address holds `name`: its drawn size, its `<source>` count and what it loaded.
   * Null while the preview reloads for a build that just landed: the page a person sees is replaced whole, so the next read answers.
   */
  const picture = (name: string) =>
    preview.evaluate((name) => {
      const img = [...document.querySelectorAll('img')].find((i) => (i.getAttribute('src') ?? '').includes(name));
      if (!img) return null;
      if (!img.complete || !img.naturalWidth) img.scrollIntoView({ block: 'center' });
      return { width: img.naturalWidth, height: img.naturalHeight, sources: img.closest('picture')?.querySelectorAll('source').length ?? 0, loaded: img.currentSrc };
    }, name).catch((error: Error) => {
      if (/Execution context was destroyed/.test(error.message)) return null;
      throw error;
    });
  const shown = (name: string) => expect.poll(async () => (await picture(name))?.width ?? 0, { timeout: 60_000, message: `the preview draws ${name}` }).toBeGreaterThan(0);

  await test.step('a picture added to the page from the margin +', async () => {
    await editor.click('.cm-line:has-text("Last line.")');
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await expect.poll(() => readFileSync(join(serve.site, 'album.md'), 'utf8'), { timeout: 15_000 }).toMatch(/Last line\.\n\n/);
    const chooser = page.waitForEvent('filechooser', { timeout: 10_000 });
    await editor.click('.cm-plus');
    await editor.click('.cm-slash-menu-item[data-name="media"]');
    await (await chooser).setFiles({ name: 'harbour.png', mimeType: 'image/png', buffer: gradient(3600, 2400, 120) });
    await shown('harbour');
    // A build that seals while the picture still encodes is the one that dropped the
    // sizes, so they are read from the first paint until the encode has staged its files.
    const encoded = () => holds(serve.buildDir, /harbour[^/]*\.webp$/);
    for (const until = Date.now() + 120_000; ; ) {
      const [p, done] = [await picture('harbour'), encoded()];
      if (p) expect(p.sources, 'a build made while the picture encodes dropped its sizes').toBeGreaterThan(0);
      if (done) break;
      expect(Date.now(), 'the encode stages the picture').toBeLessThan(until);
      await page.waitForTimeout(250);
    }
    await expect
      .poll(async () => { const p = await picture('harbour'); return p !== null && p.sources > 0 && /\.webp/.test(p.loaded) && p.width > 0; }, { timeout: 120_000, message: 'the added picture ends with its responsive sizes' })
      .toBe(true);
  });

  await test.step('a picture the page already names lands in its folder', async () => {
    writeFileSync(join(serve.site, 'pictures', 'later.png'), gradient(900, 1200, 200));
    await shown('later');
  });

  await test.step('a picture is replaced under its own name', async () => {
    writeFileSync(join(serve.site, 'pictures', 'door.png'), gradient(600, 1200, 90));
    await expect.poll(async () => { const p = await picture('door'); return p && p.width ? p.height / p.width : 0; }, { timeout: 60_000, message: 'the preview draws the new door' }).toBe(2);
  });

  await test.step('a picture renamed, then moved, from the file list', async () => {
    const folder = readdirSync(serve.site, { recursive: true, encoding: 'utf8' }).find((f) => f.endsWith('harbour.png') && !f.startsWith('.moss'))!.replace(/\/?harbour\.png$/, '');
    const levels = folder ? folder.split('/') : [];
    for (let depth = 1; depth <= levels.length; depth++) await editor.click(`.seg[data-path="${levels.slice(0, depth).join('/')}"]:not(.bc)`);
    const inFolder = (name: string) => (folder ? `${folder}/${name}` : name);
    await editor.click(`.seg[data-path="${inFolder('harbour.png')}"]`, { button: 'right' });
    await editor.locator('[role="menuitem"]:has-text("Rename"), :text-is("Rename")').first().click();
    const name = editor.locator('input.moss-tree-rename-input');
    await name.fill('quay');
    await name.press('Enter');
    await shown('quay');

    await editor.locator(`.seg[data-path="${inFolder('quay.png')}"]`).dragTo(editor.locator('.seg[data-path="events"]:not(.bc)').first());
    await shown('events/quay');
    settled = true;
    await expect.poll(async () => (await picture('events/quay'))?.loaded ?? '', { message: 'the moved picture is loaded by the page that replaced the old one' }).toMatch(/events\/quay.*\.webp/);
    await page.waitForTimeout(1_000);
  });

  expect(notFound, 'the preview answered 404 for a picture that is in the folder').toEqual([]);
  expect(broken, 'the page shown after the move requested a picture that answered 404 or 503').toEqual([]);
});

test.describe(PICTURE_MENU, () => {
  /** The editor beside the pictures page, with the shell's clipboard and browser opener recorded. */
  async function onPictures(page: Page) {
    const frames = await openEditor(page);
    await frames.shell.evaluate(() => {
      const w = window as unknown as { __copied: string[]; __opened: string[] };
      w.__copied = [];
      w.__opened = [];
      Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (text: string) => void w.__copied.push(text) } });
      window.open = (url) => (w.__opened.push(String(url)), null);
    });
    await visit(frames.preview, '/pictures/', 'section.moss-hero img');
    await expect(frames.editor.locator('.cm-content')).toContainText('![A room](room.png)', { timeout: 15_000 });
    return frames;
  }

  /** Right-click at a point of `selector` in the preview; the menu's row labels, in order. */
  async function menuOn(f: { shell: Frame; preview: Frame }, selector: string, position = { x: 6, y: 6 }) {
    await f.preview.locator(selector).first().click({ button: 'right', position });
    const menu = f.shell.locator('.ctx-menu[role="menu"]');
    await expect(menu).toBeVisible();
    return menu.locator('.ctx-item .ctx-label').allTextContents();
  }
  const row = (shell: Frame, label: string) => shell.locator('.ctx-menu .ctx-item', { hasText: label }).first().click();
  const tail = ['Copy picture address', 'Copy page address', 'Open in browser'];
  const selectedText = (editor: Frame) => editor.evaluate(() => getSelection()?.toString() ?? '');
  const caretLine = (editor: Frame) => editor.evaluate(() => {
    const at = getSelection()?.anchorNode;
    return (at instanceof Element ? at : at?.parentElement)?.closest('.cm-line')?.textContent ?? '';
  });
  const revealed = (editor: Frame) => editor.evaluate(() =>
    [...document.querySelectorAll('.seg.bc, [aria-selected="true"]')].map((e) => e.getAttribute('data-path') ?? e.textContent ?? ''));

  test('a body picture: each row once, each doing what it says, by keyboard too', async ({ page }) => {
    const { shell, editor, preview } = await onPictures(page);
    const body = 'figure.moss-image img';
    expect(await menuOn({ shell, preview }, body)).toEqual(['Replace picture…', 'Edit description', 'Show in file list', 'Edit this page', ...tail]);

    // The menu has the keyboard: arrows move through it and Escape closes it.
    await expect(shell.locator('.ctx-menu .ctx-item').first()).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(shell.locator('.ctx-menu .ctx-item').nth(1)).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(shell.locator('.ctx-menu')).toHaveCount(0);

    await menuOn({ shell, preview }, body);
    await row(shell, 'Edit description');
    await expect.poll(() => selectedText(editor)).toBe('A room');

    await menuOn({ shell, preview }, body);
    await row(shell, 'Edit this page');
    await expect.poll(() => caretLine(editor)).toContain('![A room](room.png)');

    await menuOn({ shell, preview }, body);
    await row(shell, 'Show in file list');
    await expect.poll(() => revealed(editor)).toContain('room.png');

    await menuOn({ shell, preview }, body);
    await row(shell, 'Copy picture address');
    await menuOn({ shell, preview }, body);
    await row(shell, 'Copy page address');
    await menuOn({ shell, preview }, body);
    await row(shell, 'Open in browser');
    const recorded = await shell.evaluate(() => {
      const w = window as unknown as { __copied: string[]; __opened: string[] };
      return { __copied: w.__copied, __opened: w.__opened };
    });
    expect(recorded.__copied).toEqual([expect.stringMatching(/^\/room[^/]*\.(png|webp)$/), '/pictures/']);
    expect(recorded.__opened).toEqual([expect.stringMatching(/\/pictures\/$/)]);

    await menuOn({ shell, preview }, body);
    const chooser = page.waitForEvent('filechooser');
    await row(shell, 'Replace picture…');
    await (await chooser).setFiles({ name: 'door.png', mimeType: 'image/png', buffer: png(40, 40, [60, 60, 60]) });
    await expect(editor.locator('.cm-content')).toContainText('![A room](door.png)', { timeout: 15_000 });
  });

  test('a picture a grid crops offers Frame picture, and the row opens the picture popover', async ({ page }) => {
    const { shell, editor, preview } = await onPictures(page);
    expect(await menuOn({ shell, preview }, '.moss-grid-card img')).toEqual(['Replace picture…', 'Frame picture', 'Edit description', 'Show in file list', 'Edit this page', ...tail]);
    await row(shell, 'Frame picture');
    await expect(editor.locator('.moss-popover .moss-picture-stage')).toBeVisible({ timeout: 15_000 });
  });

  test("a hero's picture: no description row, and Frame picture opens the popover on its image attribute", async ({ page }) => {
    const { shell, editor, preview } = await onPictures(page);
    expect(await menuOn({ shell, preview }, 'section.moss-hero')).toEqual(['Replace picture…', 'Frame picture', 'Show in file list', 'Edit this page', ...tail]);
    await row(shell, 'Frame picture');
    await expect(editor.locator('.moss-popover .moss-picture-stage')).toBeVisible({ timeout: 15_000 });
  });

  test('of two pictures on one line, the row acts on the one clicked', async ({ page }) => {
    const { shell, editor, preview } = await onPictures(page);
    expect(await menuOn({ shell, preview }, '.moss-gallery-item >> nth=1')).toEqual(['Replace picture…', 'Edit description', 'Show in file list', 'Edit this page', ...tail]);
    await row(shell, 'Edit description');
    await expect.poll(() => selectedText(editor)).toBe('Pair');
    await menuOn({ shell, preview }, '.moss-gallery-item >> nth=0');
    await row(shell, 'Show in file list');
    await expect.poll(() => revealed(editor)).toContain('sq.png');
  });

  test("a listing card's cover is another page's: no picture rows, and its edit row opens that page", async ({ page }) => {
    const { shell, editor, preview } = await onPictures(page);
    expect(await menuOn({ shell, preview }, '.moss-card img')).toEqual(['Edit first page', 'Copy link address', ...tail]);
    await row(shell, 'Edit first page');
    await expect(editor.locator('.cm-content')).toContainText('A first note.', { timeout: 15_000 });
  });
});

test.describe(POINT, () => {
  /** The line the editor's selection is on, read from CodeMirror's state: a pick leaves the editor unfocused, so there is no DOM selection to read. */
  const caretLine = (editor: Frame) => editor.evaluate(() => {
    const view = (document.querySelector('.cm-content') as unknown as { cmTile?: { root?: { view?: { state: { selection: { main: { head: number } }; doc: { lineAt(at: number): { text: string } } } } } } } | null)?.cmTile?.root?.view;
    return view ? view.state.doc.lineAt(view.state.selection.main.head).text : '';
  });
  const center = async (preview: Frame, selector: string) => {
    const box = (await preview.locator(selector).first().boundingBox())!;
    return { x: box.x + box.width / 2, y: box.y + box.height / 2, box };
  };
  /** Move over `selector` in two steps, so the page sees the pointer move. */
  const moveTo = async (page: Page, preview: Frame, selector: string) => {
    const at = await center(preview, selector);
    await page.mouse.move(at.x - 3, at.y - 2);
    await page.mouse.move(at.x, at.y);
    return at.box;
  };
  // The nav has an About link too, which is another page's field.
  const BODY_LINK = 'p > a[href*="about"]';
  /** The classes pointing puts on the page's `<html>`, which must all go when it ends. */
  const pageMarks = (preview: Frame) => preview.evaluate(() => Array.from(document.documentElement.classList).filter((c) => c.startsWith('moss-point')).join(' '));
  const OUTSET = 4;
  /** The label's first part: what the thing is and its line. */
  const label = (shell: Frame) => shell.locator('.moss-point-label-name');
  const origin = (shell: Frame) => shell.locator('.moss-point-label-origin');
  const outline = (shell: Frame) => shell.locator('.moss-point-outline');

  async function onPoint(page: Page, width: number) {
    const viewport = { width, height: 900 };
    const frames = width > 760 ? await openEditorFrames(page, serve, 'Hello garden', viewport) : { ...(await openShell(page, serve, 'Hello garden', viewport)), editor: await frameOf(page, 'moss-editor-frame') };
    await visit(frames.preview, '/point/', '.moss-grid');
    if (width > 760) {
      // The editor follows the preview; when a loaded machine loses that race, open the page's file as a person would.
      const shows = () => frames.editor.locator('.cm-content').textContent().then((text) => text?.includes('Intro words') ?? false);
      if (!(await expect.poll(shows, { timeout: 8_000 }).toBe(true).then(() => true, () => false))) {
        await openTreeRoot(frames.editor);
        await frames.editor.click('.seg[data-path="point.md"]');
      }
      await expect(frames.editor.locator('.cm-content')).toContainText('Intro words', { timeout: 15_000 });
    }
    return frames;
  }

  const tell = (preview: Frame, on: boolean) => preview.evaluate((available) => {
    window.dispatchEvent(new MessageEvent('message', { source: window.parent, data: { type: 'moss-point-available', on: available } }));
  }, on);

  test('only Alt-hover labels a source, and releasing Alt in the editor clears it', async ({ page }) => {
    const { shell, preview, editor } = await onPoint(page, 1280);
    await editor.locator('.cm-content').first().focus();
    await moveTo(page, preview, 'h2');
    expect(await pageMarks(preview)).toBe('');
    await expect(label(shell)).toHaveCount(0);
    await expect(outline(shell)).toHaveCount(0);
    await page.keyboard.down('Alt');
    const heading = await moveTo(page, preview, 'h2');
    await expect(label(shell)).toHaveText('Heading · point.md:4');
    // Set off the heading's box by --moss-space-2xs on every side, clear of its glyphs.
    const drawn = (await outline(shell).boundingBox())!;
    const off = { x: -OUTSET, y: -OUTSET, width: 2 * OUTSET, height: 2 * OUTSET };
    for (const k of ['x', 'y', 'width', 'height'] as const) expect(Math.abs(drawn[k] - heading[k] - off[k]), `the outline's ${k}`).toBeLessThan(1);
    expect(await pageMarks(preview)).toContain('moss-pointing');

    await moveTo(page, preview, 'p:has(> a[href*="about"])');
    await expect(label(shell)).toHaveText('Paragraph · point.md:6');
    await page.keyboard.up('Alt');
    await expect(label(shell)).toHaveCount(0);
    await expect(outline(shell)).toHaveCount(0);

    // The colophon is template chrome: no outline, and with Alt held the cursor says so.
    await preview.evaluate(() => document.querySelector('.moss-colophon')!.scrollIntoView({ block: 'center' }));
    await moveTo(page, preview, '.moss-colophon');
    await expect(outline(shell)).toHaveCount(0);
    expect(await pageMarks(preview)).toBe('');
    await page.keyboard.down('Alt');
    await moveTo(page, preview, '.moss-colophon');
    await expect.poll(() => pageMarks(preview)).toContain('moss-point-inert');
    await page.keyboard.up('Alt');
  });

  test('a click below an embed puts the caret on the paragraph\'s own line', async ({ page }) => {
    const { editor, preview } = await onPoint(page, 1280);
    await visit(preview, '/below-embed/');
    await expect(editor.locator('.cm-content')).toContainText('After the embed', { timeout: 15_000 });
    await page.keyboard.down('Alt');
    const at = await center(preview, 'p:has-text("After the embed")');
    await page.mouse.move(at.x - 3, at.y - 2);
    await page.mouse.move(at.x, at.y);
    await page.mouse.click(at.x, at.y);
    await expect.poll(() => caretLine(editor), { timeout: 15_000 }).toBe('After the embed.');
    await page.keyboard.up('Alt');
  });

  test('with the editor closed nothing is drawn and a click is the page\'s', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 1280);
    await shell.click('#moss-edit-button');
    await expect(shell.locator('#moss-edit-button')).toHaveAttribute('aria-pressed', 'false');
    await page.keyboard.down('Alt');
    await moveTo(page, preview, 'h2');
    await expect(outline(shell)).toHaveCount(0);
    expect(await pageMarks(preview)).toBe('');
    await page.keyboard.up('Alt');
    await preview.click(BODY_LINK);
    await preview.waitForFunction(() => location.pathname === '/about/', null, { timeout: 15_000 });
  });

  test('opening the editor leaves the preview clear and closing it clears an active outline', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 1280);
    await shell.click('#moss-edit-button');
    await moveTo(page, preview, 'h2');
    await expect(outline(shell)).toHaveCount(0);
    await shell.click('#moss-edit-button');
    await expect(shell.locator('#moss-edit-button')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.down('Alt');
    await moveTo(page, preview, 'h2');
    await expect(outline(shell)).toHaveCount(1);
    await shell.click('#moss-edit-button');
    await expect(shell.locator('.moss-point-layer')).toHaveCount(0);
    await page.keyboard.up('Alt');
  });

  test('a plain click moves the caret without a preview label or outline', async ({ page }) => {
    const { shell, editor, preview } = await onPoint(page, 1280);
    const text = await preview.locator('p:has(> a[href*="about"])').first().boundingBox();
    await page.mouse.move(text!.x + 6, text!.y + text!.height / 2);
    await page.mouse.click(text!.x + 6, text!.y + text!.height / 2);
    await expect(editor.locator('.cm-reveal-flash')).toContainText('Intro words');
    await expect(preview.locator('.moss-fm-flash')).toHaveCount(0);
    await expect.poll(() => caretLine(editor), { timeout: 15_000 }).toBe('Intro words and [About](about.md).');
    expect(await preview.evaluate(() => location.pathname)).toBe('/point/');
    expect(await pageMarks(preview)).toBe('');
    await expect(outline(shell)).toHaveCount(0);
    await expect(label(shell)).toHaveCount(0);
    await expect(origin(shell)).toHaveCount(0);
  });

  test('a plain click on the text of an open folded callout picks it, though the callout is a details element', async ({ page }) => {
    const { editor, preview } = await onPoint(page, 1280);
    const text = await preview.locator('details.callout[open] .callout-content p').first().boundingBox();
    await page.mouse.move(text!.x + 6, text!.y + text!.height / 2);
    await page.mouse.click(text!.x + 6, text!.y + text!.height / 2);
    await expect.poll(() => caretLine(editor), { timeout: 15_000 }).toMatch(/Open fold|Folded words/);
    expect(await preview.locator('details.callout').first().getAttribute('open')).not.toBeNull();
  });

  test('a plain click on a link follows the link', async ({ page }) => {
    const { editor, preview } = await onPoint(page, 1280);
    const before = await caretLine(editor);
    await preview.click(BODY_LINK);
    await preview.waitForFunction(() => location.pathname === '/about/', null, { timeout: 15_000 });
    expect(await caretLine(editor)).not.toBe('Intro words and [About](about.md).');
    void before;
  });

  test('Alt-click on a link points at it and the page stays', async ({ page }) => {
    const { editor, preview } = await onPoint(page, 1280);
    const link = await center(preview, BODY_LINK);
    await page.mouse.move(link.x - 4, link.y);
    await page.keyboard.down('Alt');
    await page.mouse.move(link.x, link.y);
    await page.mouse.click(link.x, link.y);
    await page.keyboard.up('Alt');
    await expect.poll(() => caretLine(editor), { timeout: 15_000 }).toBe('Intro words and [About](about.md).');
    expect(await preview.evaluate(() => location.pathname)).toBe('/point/');
  });

  test('a drag that selects text points at nothing', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 1280);
    const h = (await preview.locator('h2').first().boundingBox())!;
    await page.mouse.move(h.x + 2, h.y + h.height / 2);
    await page.mouse.down();
    await page.mouse.move(h.x + h.width - 2, h.y + h.height / 2, { steps: 6 });
    await page.mouse.up();
    expect(await preview.evaluate(() => String(getSelection()))).not.toBe('');
    // Only an explicit inspection pins a label.
    await moveTo(page, preview, 'p:has(> a[href*="about"])');
    await page.mouse.move(5, 5);
    await expect(label(shell)).toHaveCount(0);
    const text = (await preview.locator('p:has(> a[href*="about"])').first().boundingBox())!;
    await page.mouse.click(text.x + 6, text.y + text.height / 2);
    await page.mouse.move(5, 5);
    await expect(label(shell)).toHaveCount(0);
    await page.keyboard.down('Alt');
    await page.mouse.click(text.x + 6, text.y + text.height / 2);
    await page.keyboard.up('Alt');
    await expect(label(shell)).toHaveCount(1);
  });

  test('blank lines move both ends of a paragraph jump and Edit paragraph selects the link text', async ({ page }) => {
    const { shell, editor, preview } = await onPoint(page, 1280);
    const source = editor.locator('.cm-line', { hasText: 'Intro words' });
    const paragraph = preview.locator('p:has(> a[href*="about"])').first();
    const before = Number(await paragraph.getAttribute('data-source-line'));
    expect(before).toBeGreaterThan(0);
    await editor.locator('.cm-line', { hasText: 'Point here' }).click();
    await page.keyboard.press('End');
    for (let i = 0; i < 5; i++) await page.keyboard.press('Enter');
    await expect(paragraph).toHaveAttribute('data-source-line', String(before + 5), { timeout: 30_000 });

    await source.click({ position: { x: 8, y: 8 } });
    await expect(paragraph).toHaveClass(/moss-fm-flash/);
    await expect(outline(shell)).toHaveCount(0);
    await expect(label(shell)).toHaveCount(0);

    await editor.locator('.cm-line', { hasText: 'Point here' }).click();
    await paragraph.click({ position: { x: 6, y: 8 } });
    await expect(editor.locator('.cm-reveal-flash')).toContainText('Intro words');
    await expect.poll(() => caretLine(editor)).toBe('Intro words and [About](about.md).');

    const link = preview.locator(BODY_LINK).first();
    await link.selectText();
    await expect.poll(() => preview.evaluate(() => getSelection()?.toString())).toBe('About');
    await link.click({ button: 'right' });
    const edit = shell.locator('.ctx-menu .ctx-item', { hasText: 'Edit paragraph' });
    await expect(edit).toBeVisible();
    await edit.click({ timeout: 5000 });
    await expect.poll(() => editor.evaluate(() => getSelection()?.toString())).toBe('About');

    // A menu opened before the preview refreshed carries the paragraph's old line.
    await editor.locator('.cm-line', { hasText: 'Point here' }).click();
    await paragraph.evaluate((p, line) => {
      getSelection()?.removeAllRanges();
      p.setAttribute('data-source-line', String(line));
    }, before);
    await paragraph.click({ button: 'right', position: { x: 6, y: 8 } });
    await edit.click({ timeout: 5000 });
    await expect.poll(() => caretLine(editor)).toBe('Intro words and [About](about.md).');
  });

  test('an editor click washes the matching preview block briefly without inspection marks', async ({ page }) => {
    const { shell, editor, preview } = await onPoint(page, 1280);
    const clickLine = (text: string) => editor.locator('.cm-line', { hasText: text }).first().click({ position: { x: 8, y: 8 } });
    await clickLine('Point here');
    await expect(preview.locator('h2.moss-fm-flash')).toBeVisible();
    await clickLine('Intro words');
    await expect(preview.locator('p.moss-fm-flash')).toContainText('Intro words');
    await expect(preview.locator('h2.moss-fm-flash')).toHaveCount(0);
    await expect(label(shell)).toHaveCount(0);
    await expect(outline(shell)).toHaveCount(0);
    await expect(preview.locator('.moss-fm-flash')).toHaveCount(0);
  });

  test('a held Alt does nothing while the shell says pointing is unavailable, and points once it says it is', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 1280);
    await tell(preview, false);
    await page.keyboard.down('Alt');
    await moveTo(page, preview, 'h2');
    await expect(outline(shell)).toHaveCount(0);
    expect(await pageMarks(preview)).toBe('');
    await tell(preview, true);
    await moveTo(page, preview, 'p:has(> a[href*="about"])');
    await expect(outline(shell)).toHaveCount(1);
    expect(await pageMarks(preview)).toContain('moss-pointing');
    await page.keyboard.up('Alt');
  });

  test('at 420px, with the editor closed, nothing is drawn', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 420);
    await page.keyboard.down('Alt');
    await moveTo(page, preview, 'h2');
    await expect(outline(shell)).toHaveCount(0);
    expect(await pageMarks(preview)).toBe('');
    await page.keyboard.up('Alt');
  });

  test('Alt keeps pointing across links: a pick on a link, the arrow walk, and a field', async ({ page }) => {
    const { shell, editor, preview } = await onPoint(page, 1280);
    await page.keyboard.down('Alt');
    const link = await center(preview, BODY_LINK);
    await page.mouse.move(link.x - 4, link.y);
    await page.mouse.move(link.x, link.y);
    await page.mouse.click(link.x, link.y);
    await expect.poll(() => caretLine(editor), { timeout: 15_000 }).toBe('Intro words and [About](about.md).');
    expect(await preview.evaluate(() => location.pathname)).toBe('/point/');

    // The keyboard stayed in the page: Alt with the arrows walks on from the pick.
    const steps: [string, string, string][] = [
      ['ArrowRight', ':::grid 2', 'Grid · point.md:8–12'],
      ['ArrowDown', 'Left words.', ''],
      ['ArrowRight', 'Right words.', ''],
      ['ArrowUp', ':::grid 2', 'Grid · point.md:8–12'],
      ['ArrowLeft', 'Intro words and [About](about.md).', 'Paragraph · point.md:6'],
      ['ArrowLeft', '## Point here', 'Heading · point.md:4'],
    ];
    for (const [key, line, named] of steps) {
      await page.keyboard.press(key);
      await expect.poll(() => caretLine(editor), { timeout: 5_000, message: `after ${key}` }).toBe(line);
      if (named) await expect(label(shell)).toHaveText(named);
    }

    // A field is picked like a line: its chip is shown, and the keyboard stays to walk on.
    const title = await center(preview, '[data-source-fm="title"]');
    await page.mouse.move(title.x, title.y);
    await page.mouse.click(title.x, title.y);
    await expect(label(shell)).toHaveText('Title · point.md');
    await expect(editor.locator('.chip[data-key="title"]')).toHaveClass(/moss-revealed/);
    await page.keyboard.press('ArrowRight');
    await expect(label(shell)).not.toHaveText('Title · point.md');

    // Alt let go past the frame's edge never reaches it: leaving ends the cursor marks.
    await moveTo(page, preview, 'h2');
    await expect.poll(() => pageMarks(preview)).toContain('moss-pointing');
    await page.mouse.move(2, 2);
    await expect.poll(() => pageMarks(preview)).toBe('');
    await page.keyboard.up('Alt');
  });

  for (const scheme of ['light', 'dark'] as const) {
    test(`in ${scheme}: the label's second part opens the token's line, or the page's row in the file tree`, async ({ page }, testInfo) => {
      await page.emulateMedia({ colorScheme: scheme });
      const { shell, editor, preview } = await onPoint(page, 1280);
      const shot = async (name: string) => {
        if (process.env.POINT_SHOTS) await page.screenshot({ path: join(process.env.POINT_SHOTS, `${testInfo.project.name}-${scheme}-${name}.png`) });
      };
      /** Pick what the pointer is over, which pins its label where the pointer can reach it. */
      const pick = async () => { await page.mouse.down(); await page.mouse.up(); };
      /** Cross from the element to the label's second part, with Alt still down. */
      const crossToOrigin = async () => {
        const at = (await origin(shell).boundingBox())!;
        await page.mouse.move(at.x + at.width / 2, at.y + at.height + 2, { steps: 4 });
        await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
      };

      await page.keyboard.down('Alt');
      await moveTo(page, preview, 'h2');
      // Only a pinned label has a second part: the hover label cannot be reached.
      await expect(origin(shell)).toHaveCount(0);
      await pick();
      await expect(origin(shell)).toHaveText('Style · --moss-color-text');
      await shot('heading');
      await crossToOrigin();
      await origin(shell).click();
      await expect.poll(() => caretLine(editor), { timeout: 15_000 }).toBe('  --moss-color-text: #222;');
      await page.keyboard.up('Alt');

      await page.keyboard.down('Alt');
      await moveTo(page, preview, 'nav a[data-source-file="about.md"]');
      await pick();
      await expect(origin(shell)).toHaveText('In the file tree');
      await shot('nav');
      await crossToOrigin();
      await expect(label(shell)).toHaveText('Nav item · about.md');
      await origin(shell).click();
      await page.keyboard.up('Alt');
      await expect.poll(() => editor.evaluate(() =>
        [...document.querySelectorAll('.seg.bc, [aria-selected="true"]')].map((e) => e.getAttribute('data-path') ?? e.textContent ?? '')), { timeout: 15_000 }).toContain('about.md');
    });
  }

  test('a nav link is named by the file it comes from', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 1280);
    await page.keyboard.down('Alt');
    await moveTo(page, preview, 'nav a[data-source-file="about.md"]');
    await expect(label(shell)).toHaveText('Nav item · about.md');
    await page.keyboard.up('Alt');
  });

  test('at 420px the edit button stays clear of the address pill', async ({ page }) => {
    const { shell } = await openShell(page, serve, 'Hello garden', { width: 420, height: 900 });
    const button = (await shell.locator('#moss-edit-button').boundingBox())!;
    const pill = (await shell.locator('.moss-pill-cluster').boundingBox())!;
    const apart = button.x + button.width <= pill.x || pill.x + pill.width <= button.x
      || button.y + button.height <= pill.y || pill.y + pill.height <= button.y;
    expect(apart, `button ${JSON.stringify(button)}, pill ${JSON.stringify(pill)}`).toBe(true);
  });

  test('after a reload Alt-hover still inspects and a plain click follows a link', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 1280);
    await preview.evaluate(() => { (window as { stale?: true }).stale = true; location.reload(); });
    await preview.waitForFunction(() => !(window as { stale?: true }).stale && document.querySelector('.moss-grid'), null, { timeout: 30_000 });
    await page.keyboard.down('Alt');
    await moveTo(page, preview, '.moss-grid-card p');
    await expect(label(shell)).toHaveText(/point\.md:9$/);
    await page.keyboard.up('Alt');
    await preview.click(BODY_LINK);
    await preview.waitForFunction(() => location.pathname === '/about/', null, { timeout: 15_000 });
  });

  test("the footer is outlined, named by the file that fills it, and a plain click goes to that file", async ({ page }) => {
    const { shell, editor, preview } = await onPoint(page, 1280);
    await preview.evaluate(() => document.querySelector('footer')!.scrollIntoView({ block: 'center' }));
    await page.keyboard.down('Alt');
    await moveTo(page, preview, 'footer p');
    await expect(outline(shell)).not.toHaveCount(0);
    await expect(label(shell)).toContainText('footer.md');
    await page.keyboard.up('Alt');
    const at = await center(preview, 'footer p');
    await page.mouse.click(at.x, at.y);
    await expect(editor.locator('.cm-content')).toContainText('Tended by hand', { timeout: 15_000 });
  });

  test('narrowing the frame moves the hover outline and the pin to their elements', async ({ page }) => {
    const { shell, preview } = await onPoint(page, 1280);
    // The pick also puts the caret on the pinned element, drawn again over its pin.
    const marks = shell.locator('.moss-point-outline');
    const PARA = 'p:has(> a[href*="about"])';
    await page.keyboard.down('Alt');
    await moveTo(page, preview, 'h2');
    await page.mouse.down();
    await page.mouse.up();
    await moveTo(page, preview, PARA);
    await expect(marks).toHaveCount(2);

    // The layer is placed from the frame's box: narrow the frame itself, as the editor opening does.
    const before = (await preview.evaluate(() => innerWidth));
    await shell.evaluate(() => { const f = document.getElementById('moss-preview-iframe')!; f.style.flex = 'none'; f.style.width = `${Math.round(f.getBoundingClientRect().width * 0.6)}px`; });
    await expect.poll(() => preview.evaluate(() => innerWidth)).toBeLessThan(before);

    const follows = async () => {
      const [pin, hover] = await Promise.all([marks.nth(0).boundingBox(), marks.nth(1).boundingBox()]);
      const [h2, para] = await Promise.all([center(preview, 'h2'), center(preview, PARA)]);
      for (const [drawn, box] of [[pin!, h2.box], [hover!, para.box]] as const) {
        expect(Math.abs(drawn.x - box.x + OUTSET), 'x').toBeLessThan(1);
        expect(Math.abs(drawn.y - box.y + OUTSET), 'y').toBeLessThan(1);
        expect(Math.abs(drawn.width - box.width - 2 * OUTSET), 'width').toBeLessThan(1);
        expect(Math.abs(drawn.height - box.height - 2 * OUTSET), 'height').toBeLessThan(1);
      }
    };
    await expect(follows).toPass({ timeout: 5_000 });

    // Leaving the page clears the page's marks.
    await page.mouse.move(2, 2);
    await expect.poll(() => pageMarks(preview)).toBe('');
    await page.keyboard.up('Alt');
  });
});

test.describe(REACH, () => {
  const layer = (shell: Frame) => shell.locator('.moss-reach-layer');
  const label = (shell: Frame) => shell.locator('.moss-reach-label');
  const OUTSET = 4;

  /** The reach page in the preview and the theme stylesheet in the editor, opened from the heading's style row. */
  async function onReach(page: Page, width: number) {
    const frames = await openEditorFrames(page, serve, 'Hello garden', { width, height: 900 });
    await visit(frames.preview, '/reach/', 'blockquote');
    // A build landing as the page settles can close the menu under the click: open it again until the stylesheet is in the editor.
    await expect(async () => {
      await frames.preview.locator('h2').first().click({ button: 'right', position: { x: 6, y: 6 } });
      await frames.shell.locator('.ctx-menu .ctx-item', { hasText: 'Text colour' }).first().click({ timeout: 5_000 });
      await expect(frames.editor.locator('.cm-content')).toContainText('--fixture-gap', { timeout: 5_000 });
    }).toPass({ timeout: 45_000 });
    // The closing menu gives the pointer back to the page: the heading it left fades its link mark out.
    await frames.preview.waitForFunction(() => !document.querySelector('h2:hover') && document.getAnimations().length === 0);
    return frames;
  }
  const caretOn = (editor: Frame, text: string) => editor.locator('.cm-line', { hasText: text }).first().click();

  /** What the page shows and holds: computed styles, the theme rules' text, extra sheets and style attributes, animations. */
  const pageState = (preview: Frame) => preview.evaluate(() => {
    const els = Array.from(document.querySelectorAll('*'));
    const styles = els.map((el) => ['', '::before'].map((p) => { const cs = getComputedStyle(el, p || null); return `${cs.color}|${cs.paddingBlockStart}|${cs.transitionProperty}`; }).join(';')).join('\n');
    const theme = Array.from(document.styleSheets).flatMap((s) => Array.from(s.cssRules, (r) => (r as CSSImportRule).styleSheet).filter((t) => t?.href?.includes('/_moss/theme/')) as CSSStyleSheet[]).flatMap((s) => Array.from(s.cssRules, (r) => r.cssText)).join('\n');
    return { styles, theme, adopted: document.adoptedStyleSheets.length, styleAttrs: document.querySelectorAll('[style]').length, html: document.documentElement.getAttribute('style'), animations: document.getAnimations().length };
  });

  /** The outlines' boxes in the shell, and the boxes of the elements they should be around, each set off by the outset. The shell redraws the outlines whole, so a read across two draws is taken again. */
  async function outlinedMatch(shell: Frame, preview: Frame, selectors: string[]) {
    await expect(async () => {
      const outlines = shell.locator('.moss-reach-outline');
      const drawn = await Promise.all(Array.from({ length: await outlines.count() }, async (_, i) => (await outlines.nth(i).boundingBox())!));
      const want = await Promise.all(selectors.map(async (sel) => {
        const b = (await preview.locator(sel).boundingBox())!;
        return { x: b.x - OUTSET, y: b.y - OUTSET, width: b.width + 2 * OUTSET, height: b.height + 2 * OUTSET };
      }));
      const byTop = (a: { y: number }, b: { y: number }) => a.y - b.y;
      drawn.sort(byTop);
      want.sort(byTop);
      expect(drawn.length, 'one outline per element reached').toBe(want.length);
      // A full-width element's outline stays inside the frame, so only the tops and heights are compared.
      drawn.forEach((d, i) => {
        expect(Math.abs(d.y - want[i].y), `outline ${i}'s top`).toBeLessThan(1.5);
        expect(Math.abs(d.height - want[i].height), `outline ${i}'s height`).toBeLessThan(1.5);
      });
    }).toPass({ timeout: 10_000 });
  }

  for (const width of [840, 1280]) {
    test(`at ${width}px: the caret on a token's line outlines what it styles, counted where it is set, and leaves the page as it was`, async ({ page }) => {
      const { shell, editor, preview } = await onReach(page, width);
      const before = await pageState(preview);

      await caretOn(editor, '--fixture-ink: #2a3b4c;');
      // Both headings, the heading that fades in its colour, and the quote by its mark; not the inner word that inherits.
      await expect(label(shell)).toHaveText('--fixture-ink · style.css:2 · 4 here');
      await outlinedMatch(shell, preview, ['h2 >> nth=0', 'h2 >> nth=1', 'h3', 'blockquote']);
      expect(await pageState(preview), 'the page right after the probe').toEqual(before);

      // A length token reaches the box it sizes, not what moves below it.
      await caretOn(editor, '--fixture-gap: 1.5rem;');
      await expect(label(shell)).toHaveText('--fixture-gap · style.css:3 · 1 here');
      await outlinedMatch(shell, preview, ['h3']);

      // A zero is probed as a length, so the quote it rounds counts.
      await caretOn(editor, '--fixture-radius: 0;');
      await expect(label(shell)).toHaveText('--fixture-radius · style.css:12 · 1 here');
      await outlinedMatch(shell, preview, ['blockquote']);

      // A keyword has no other value of its kind, so it gets no count.
      await caretOn(editor, '--fixture-shadow: none;');
      await expect(label(shell)).toHaveText('--fixture-shadow · style.css:13');
      await expect(shell.locator('.moss-reach-outline')).toHaveCount(0);

      // Off a token's line, nothing is drawn.
      await caretOn(editor, 'h2 { color');
      await expect(layer(shell)).toHaveCount(0);
      expect(await pageState(preview), 'the page after the caret left').toEqual(before);
    });
  }

  for (const width of [840, 1280]) {
    test(`at ${width}px: a token's widget restyles the page while it moves, under the outlines, and only its release is written`, async ({ page, browserName }) => {
      const logged: string[] = [];
      page.on('console', (m) => logged.push(m.text()));
      const { shell, editor, preview } = await onReach(page, width);
      const file = join(serve.site, '.moss', 'theme', 'style.css');
      const source = readFileSync(file, 'utf8');
      const onDisk = () => readFileSync(file, 'utf8');
      const pad = () => preview.locator('blockquote').evaluate((el) => getComputedStyle(el).paddingInlineStart);

      await caretOn(editor, '--fixture-pad: var(--fixture-step-1);');
      await expect(label(shell)).toHaveText('--fixture-pad · style.css:21 · 1 here');
      const range = editor.locator('.cm-moss-token-steps');
      const track = (await range.boundingBox())!;
      const y = track.y + track.height / 2;
      const at = (step: number) => track.x + 4 + (track.width - 8) * step / 2;
      expect(await pad()).toBe('8px');

      // A drag across the steps restyles the quote before release; the file waits, and the outline stays, around the quote as it is now.
      await page.mouse.move(at(0), y);
      await page.mouse.down();
      await page.mouse.move(at(1), y, { steps: 4 });
      await expect.poll(pad, { timeout: 5_000 }).toBe('16px');
      expect(onDisk(), 'the file mid-drag').toBe(source);
      await expect(label(shell)).toHaveText('--fixture-pad · style.css:21 · 1 here');
      await outlinedMatch(shell, preview, ['blockquote']);

      // Escape mid-drag puts the page's own value back, and the rest of the drag writes nothing.
      await page.keyboard.press('Escape');
      await expect.poll(pad, { timeout: 5_000 }).toBe('8px');
      await page.mouse.move(at(2), y, { steps: 4 });
      await page.mouse.up();
      expect(await pad()).toBe('8px');
      expect(onDisk(), 'the file after a cancelled drag').toBe(source);

      // A drag to the last step and its release: one line written, the page shows it after the rebuild with nothing laid over it.
      const sheetMark = () => preview.evaluate(() => { for (const s of Array.from(document.styleSheets).flatMap((s) => Array.from(s.cssRules, (r) => (r as CSSImportRule).styleSheet).filter((t) => t?.href?.includes('/_moss/theme/')) as CSSStyleSheet[])) (s as { marked?: true }).marked = true; });
      const rebuiltWith = (value: string, token = '--fixture-pad') => preview.evaluate(([t, v]) => Array.from(document.styleSheets).flatMap((s) => Array.from(s.cssRules, (r) => (r as CSSImportRule).styleSheet).filter((t) => t?.href?.includes('/_moss/theme/')) as CSSStyleSheet[]).some((s) => !(s as { marked?: true }).marked
        && Array.from(s.cssRules).some((r) => (r as CSSStyleRule).style?.getPropertyValue(t).trim() === v)), [token, value]).catch(() => false);
      await sheetMark();
      await page.mouse.move(at(0), y);
      await page.mouse.down();
      await page.mouse.move(at(2), y, { steps: 6 });
      await expect.poll(pad, { timeout: 5_000 }).toBe('32px');
      expect(onDisk(), 'the file mid-drag').toBe(source);
      await page.mouse.up();
      const written = source.replace('--fixture-pad: var(--fixture-step-1);', '--fixture-pad: var(--fixture-step-3);');
      await expect.poll(onDisk, { timeout: 10_000 }).toBe(written);
      await expect.poll(() => rebuiltWith('var(--fixture-step-3)'), { timeout: 30_000, message: 'the rebuilt stylesheet' }).toBe(true);
      expect(await pad()).toBe('32px');
      // One undo restores the line, and its rebuild shows on the page: the value the release wrote was let go once the rebuild showed it.
      await sheetMark();
      await page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
      await expect.poll(onDisk, { timeout: 10_000 }).toBe(source);
      await expect.poll(() => rebuiltWith('var(--fixture-step-1)'), { timeout: 30_000, message: 'the stylesheet rebuilt after the undo' }).toBe(true);
      await expect.poll(pad, { timeout: 5_000 }).toBe('8px');

      // The colour picker: each value it moves through recolours the light rule's elements, the dark rule's value stays its own, and the file waits until the pick ends.
      await caretOn(editor, '--fixture-ink: #2a3b4c;');
      await expect(label(shell)).toHaveText('--fixture-ink · style.css:2 · 4 here');
      await editor.locator('button.cm-moss-token-swatch').click();
      const picker = editor.locator('input.cm-moss-colour-input');
      // Moved again within the settle time, as a picker being dragged is, so the file is read while the pick is still open.
      await picker.evaluate((input: HTMLInputElement) => {
        input.value = '#aa3311';
        const move = () => input.dispatchEvent(new Event('input'));
        move();
        (window as { moving?: ReturnType<typeof setInterval> }).moving = setInterval(move, 150);
      });
      const inks = () => preview.evaluate(() => {
        const h2 = document.querySelector('h2')!;
        const light = getComputedStyle(h2).color;
        const html = document.documentElement;
        const was = html.getAttribute('data-theme');
        html.setAttribute('data-theme', 'dark');
        const dark = getComputedStyle(h2).color;
        if (was === null) html.removeAttribute('data-theme'); else html.setAttribute('data-theme', was);
        return [light, dark];
      });
      await expect.poll(inks, { timeout: 5_000 }).toEqual(['rgb(170, 51, 17)', 'rgb(196, 213, 230)']);
      expect(onDisk(), 'the file mid-pick').toBe(source);
      await outlinedMatch(shell, preview, ['h2 >> nth=0', 'h2 >> nth=1', 'h3', 'blockquote']);

      if (browserName === 'chromium' && width === 1280) {
        // From a value moving to the frame that paints it, across the editor's frame and the preview's, on one clock.
        const ms: number[] = [];
        for (let i = 0; i < 20; i++) {
          const hex = i % 2 ? '#aa3311' : '#1133aa';
          const want = i % 2 ? 'rgb(170, 51, 17)' : 'rgb(17, 51, 170)';
          await preview.evaluate((w) => {
            const h2 = document.querySelector('h2')!;
            (window as { painted?: Promise<number> }).painted = new Promise((resolve) => {
              const tick = () => (getComputedStyle(h2).color === w ? resolve(performance.timeOrigin + performance.now()) : requestAnimationFrame(tick));
              requestAnimationFrame(tick);
            });
          }, want);
          const sent = await picker.evaluate((input: HTMLInputElement, h) => {
            input.value = h;
            const t = performance.timeOrigin + performance.now();
            input.dispatchEvent(new Event('input'));
            return t;
          }, hex);
          ms.push((await preview.evaluate(() => (window as { painted?: Promise<number> }).painted!)) - sent);
        }
        console.log(`scrub to restyled frame: mean ${(ms.reduce((a, b) => a + b, 0) / ms.length).toFixed(1)} ms over ${ms.length}, max ${Math.max(...ms).toFixed(1)} ms`);
      }
      await sheetMark();
      await picker.evaluate((input: HTMLInputElement) => { clearInterval((window as { moving?: ReturnType<typeof setInterval> }).moving); input.value = '#aa3311'; input.dispatchEvent(new Event('change')); });
      const picked = source.replace('--fixture-ink: #2a3b4c;', '--fixture-ink: #aa3311;');
      await expect.poll(onDisk, { timeout: 10_000 }).toBe(picked);
      // The rebuilt page carries the value as written, so its one comparison with the pick finds no difference.
      await expect.poll(() => rebuiltWith('#aa3311', '--fixture-ink'), { timeout: 30_000, message: 'the stylesheet rebuilt after the pick' }).toBe(true);
      await page.waitForTimeout(500);
      expect(await inks()).toEqual(['rgb(170, 51, 17)', 'rgb(196, 213, 230)']);
      expect(logged.filter((l) => l.includes('[reach]')), 'a rebuilt page that differs from the written value').toEqual([]);
    });
  }

  test('the outlines follow a scroll, and a rebuild and a reload are measured again', async ({ page }) => {
    const { shell, editor, preview } = await onReach(page, 1280);
    const four = ['h2 >> nth=0', 'h2 >> nth=1', 'h3', 'blockquote'];
    await caretOn(editor, '--fixture-ink: #2a3b4c;');
    await expect(label(shell)).toHaveText('--fixture-ink · style.css:2 · 4 here');
    await expect(() => outlinedMatch(shell, preview, four)).toPass({ timeout: 5_000 });

    await preview.evaluate(() => window.scrollTo(0, 200));
    expect(await preview.evaluate(() => window.scrollY)).toBe(200);
    await outlinedMatch(shell, preview, four);

    // A saved value is measured again once the rebuild lands: the heading it pads grows, and its outline with it.
    const padding = () => preview.locator('h3').evaluate((el) => getComputedStyle(el).paddingBlockStart);
    const save = async (from: string, to: string) => {
      await caretOn(editor, `--fixture-gap: ${from};`);
      await expect(label(shell)).toHaveText('--fixture-gap · style.css:3 · 1 here');
      const was = await padding();
      await page.keyboard.press('End');
      for (let i = 0; i <= from.length; i++) await page.keyboard.press('Backspace');
      await page.keyboard.type(`${to};`);
      await expect.poll(padding, { timeout: 30_000 }).not.toBe(was);
      await expect(label(shell)).toHaveText('--fixture-gap · style.css:3 · 1 here');
      await outlinedMatch(shell, preview, ['h3']);
    };
    const kept = () => preview.evaluate(() => (window as { kept?: true }).kept === true);
    await preview.evaluate(() => { (window as { kept?: true }).kept = true; });
    await save('1.5rem', '6rem');
    expect(await kept(), 'the first rebuild updates the page in place').toBe(true);
    // The editor follows the preview to another page's source, so a new document under the stylesheet is a reload, measured once it has loaded.
    await preview.evaluate(() => location.reload());
    await expect.poll(() => preview.evaluate(() => !(window as { kept?: true }).kept && document.readyState === 'complete').catch(() => false), { timeout: 30_000 }).toBe(true);
    await expect(label(shell)).toHaveText('--fixture-gap · style.css:3 · 1 here');
    await outlinedMatch(shell, preview, ['h3']);
  });

  test('a rebuilt stylesheet that loads after the page is updated is measured once it has loaded', async ({ page }) => {
    const { shell, editor, preview } = await onReach(page, 1280);
    await caretOn(editor, '--fixture-gap: 1.5rem;');
    await expect(label(shell)).toHaveText('--fixture-gap · style.css:3 · 1 here');
    const wrong: string[] = [];
    await page.exposeFunction('reachLabelled', (text: string) => { if (!text.endsWith('1 here')) wrong.push(text); });
    await shell.evaluate(() => new MutationObserver(() => {
      const text = document.querySelector('.moss-reach-label')?.textContent;
      if (text) void (window as unknown as { reachLabelled(t: string): void }).reachLabelled(text);
    }).observe(document, { subtree: true, childList: true, characterData: true }));
    let held = 0;
    await page.route(/\/_moss\/theme\/style\.[0-9a-f]+\.css/, async (route) => {
      held++;
      await new Promise((resolve) => setTimeout(resolve, 2_000));
      await route.continue().catch(() => {});
    });
    await page.keyboard.press('End');
    for (let i = 0; i <= '1.5rem'.length; i++) await page.keyboard.press('Backspace');
    await page.keyboard.type('6rem;');
    await expect.poll(() => preview.locator('h3').evaluate((el) => getComputedStyle(el).paddingBlockStart), { timeout: 30_000 }).toBe('96px');
    expect(held, 'the rebuilt stylesheet was held').toBeGreaterThan(0);
    await expect(label(shell)).toHaveText('--fixture-gap · style.css:3 · 1 here');
    await expect(() => outlinedMatch(shell, preview, ['h3'])).toPass({ timeout: 10_000 });
    expect(wrong, 'a label measured without the stylesheet').toEqual([]);
  });

  test("under the dark theme, the light line reaches nothing and the dark line's rule is the one probed", async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    const { shell, editor, preview } = await onReach(page, 1280);
    expect(await preview.evaluate(() => document.documentElement.dataset.theme)).toBe('dark');
    const before = await pageState(preview);

    // Probed through its own rule, the light definition is outranked by the dark one: set on the root, it would reach all four.
    await caretOn(editor, '--fixture-ink: #2a3b4c;');
    await expect(label(shell)).toHaveText('--fixture-ink · style.css:2 · 0 here');
    await expect(shell.locator('.moss-reach-outline')).toHaveCount(0);

    await caretOn(editor, '--fixture-ink: #c4d5e6;');
    await expect(label(shell)).toHaveText('--fixture-ink · style.css:6 · 4 here');
    await outlinedMatch(shell, preview, ['h2 >> nth=0', 'h2 >> nth=1', 'h3', 'blockquote']);
    expect(await pageState(preview)).toEqual(before);
  });
});

/** Open blocks.md with the caret at the end of its last line, typed past with `lead`, and `[[` and `words` after it: an insert pending. */
async function startPendingInsert(page: Page, lead: string, words: string) {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="blocks.md"]');
  await expect(editor.locator('.cm-content')).toContainText('After the block.', { timeout: 15_000 });
  await editor.locator('.cm-line', { hasText: 'After the block.' }).click();
  await page.keyboard.press('End');
  await page.keyboard.type(lead);
  await page.keyboard.type('[[');
  await expect(editor.locator('.cm-pending-insert').first()).toBeVisible();
  await page.keyboard.type(words);
  return editor;
}

test('cancelling a pending [[ keeps its words as text, and one undo takes only them', async ({ page }) => {
  const file = () => readFileSync(join(serve.site, 'blocks.md'), 'utf8');
  const editor = await startPendingInsert(page, ' More ', 'Quill');
  await page.keyboard.press('Escape');
  await expect(editor.locator('.cm-pending-insert')).toHaveCount(0);
  await expect.poll(holding(file, 'After the block. More Quill', '[['), { timeout: 15_000 }).toEqual(HELD);
  await page.keyboard.press('ControlOrMeta+z');
  await expect.poll(holding(file, 'After the block. More', 'Quill'), { timeout: 15_000 }).toEqual(HELD);
});

test('a disk change during a pending [[ lands in its place and leaves the insert open', async ({ page }) => {
  const file = () => readFileSync(join(serve.site, 'blocks.md'), 'utf8');
  const editor = await startPendingInsert(page, ' More ', 'Qu');
  writeFileSync(join(serve.site, 'blocks.md'), BLOCKS.replace('---\nIntro', '---\nAdded elsewhere.\n\nIntro'));
  await expect(editor.locator('.cm-content')).toContainText('Added elsewhere.', { timeout: 15_000 });
  // One pending range; the editor draws it as several spans where the link syntax is highlighted.
  const pendingText = () => editor.locator('.cm-pending-insert').allTextContents().then((parts) => parts.join(''));
  await expect.poll(pendingText, { timeout: 15_000 }).toBe('[[Qu]]');
  await page.keyboard.press('Escape');
  await expect.poll(holding(file, 'After the block. More Qu', '[['), { timeout: 15_000 }).toEqual(HELD);
  expect(file()).toContain('Added elsewhere.');
});

test('the Create row of a pending [[ makes the page in the tree and writes the link', async ({ page }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="meetings"]:not(.bc)');
  await editor.click('.seg[data-path="meetings/meetings.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Gone:', { timeout: 15_000 });
  await editor.locator('.cm-line', { hasText: 'Gone:' }).click();
  await page.keyboard.press('End');
  await page.keyboard.type(' See [[');
  await expect(editor.locator('.cm-pending-insert').first()).toBeVisible();
  await page.keyboard.type('meetings/Teaching');
  await editor.locator('.moss-menu-row', { hasText: 'Create page "Teaching" in meetings/' }).click();
  await expect.poll(() => existsSync(join(serve.site, 'meetings', 'Teaching.md')), { timeout: 15_000 }).toBe(true);
  await expect.poll(() => readFileSync(join(serve.site, 'meetings', 'meetings.md'), 'utf8'), { timeout: 15_000 }).toContain('Gone: See [[Teaching]]');
  await expect(editor.locator('.cm-pending-insert')).toHaveCount(0);
  await expect(editor.locator('.seg[data-path="meetings/Teaching.md"]')).toBeVisible({ timeout: 15_000 });
});

test('the Create row on a page that is not its folder\'s own page makes it a folder and writes the link in the moved page', async ({ page }) => {
  const { editor } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await openTreeRoot(editor);
  await editor.click('.seg[data-path="blocks.md"]');
  await expect(editor.locator('.cm-content')).toContainText('After the block.', { timeout: 15_000 });
  await editor.locator('.cm-line', { hasText: 'After the block.' }).click();
  await page.keyboard.press('End');
  await page.keyboard.type(' See [[Teaching');
  await editor.locator('.moss-menu-row', { hasText: 'Create page "Teaching"' }).click();
  const moved = join(serve.site, 'blocks', 'blocks.md');
  await expect.poll(() => existsSync(join(serve.site, 'blocks', 'Teaching.md')), { timeout: 20_000 }).toBe(true);
  expect(existsSync(join(serve.site, 'blocks.md'))).toBe(false);
  await expect.poll(() => readFileSync(moved, 'utf8'), { timeout: 15_000 }).toContain('After the block. See [[Teaching]]');
  await expect(editor.locator('.cm-pending-insert')).toHaveCount(0);
});

test(PROVENANCE, async ({ page }) => {
  const { editor, preview } = await openEditor(page);
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await visit(preview, '/provenance/', '[data-source-file="prov-top.md"]');
  await expect(editor.locator('.cm-content')).toContainText('Own paragraph', { timeout: 15_000 });
  await page.waitForTimeout(700);

  // The footer asks before it opens; answered "don't ask again" here.
  await editor.evaluate(() => localStorage.setItem('moss.specialFile.skipConfirm.footer', '1'));
  const scrolled = () => editor.evaluate(() => document.querySelector('.cm-scroller')!.scrollTop);
  const caretLine = () => editor.evaluate(() => {
    const view = (document.querySelector('.cm-content') as unknown as { cmTile?: { root?: { view?: { state: { selection: { main: { head: number } }; doc: { lineAt(at: number): { text: string } } } } } } } | null)?.cmTile?.root?.view;
    return view ? view.state.doc.lineAt(view.state.selection.main.head).text : '';
  });

  // The page's own lines drive scroll sync: the embedded notes' lines (1 to 6) must not pull the editor to its top.
  // A paragraph of the note, not its list item: centred, the taller item starts below the line scroll sync reads.
  await preview.getByText('Item target.', { exact: true }).evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await expect.poll(scrolled, { timeout: 10_000, message: 'the editor follows the preview to the embed' }).toBeGreaterThan(400);
  await page.waitForTimeout(1_000);
  expect(await scrolled(), 'the editor stays at the page line').toBeGreaterThan(400);

  const cases: [string, string, string, string][] = [
    ['at the top level', 'prov-top.md', 'Top target.', 'Opening of top.'],
    ['in a callout', 'prov-box.md', 'Box target.', 'Opening of box.'],
    ['in a list item', 'prov-item.md', 'Item target.', 'Opening of item.'],
    ['in the footer', 'footer.md', 'Tended by hand.', 'Tended by hand.'],
  ];
  for (const [where, file, line, opening] of cases) {
    await preview.locator(`[data-source-file="${file}"]`).getByText(line, { exact: true }).first().dblclick();
    // The editor's address names a file only when the preview follows to it, so the text is read: each file has its own opening line.
    await expect(editor.locator('.cm-content'), `the file a double click opens ${where}`).toContainText(opening, { timeout: 15_000 });
    await expect.poll(caretLine, { timeout: 15_000, message: `the line a double click puts the caret on ${where}` }).toBe(line);
    await page.waitForTimeout(700);
  }
});


