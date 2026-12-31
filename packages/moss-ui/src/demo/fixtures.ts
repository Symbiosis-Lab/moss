/** The sample projects the demo opens, one per language. Sources: fixtures/README.md. */
import { parseFlatFrontmatter, Vault, type Picture } from './vault';

import blakeHomeMd from "./fixtures/blake/William Blake.md";
import blakeHomeDeMd from "./fixtures/blake-de/William Blake.md";
import songsHomeMd from "./fixtures/blake/Songs of Experience/Songs of Experience.md";
import tygerMd from "./fixtures/blake/Songs of Experience/The Tyger.md";
import londonMd from "./fixtures/blake/Songs of Experience/London.md";
import sickRoseMd from "./fixtures/blake/Songs of Experience/The Sick Rose.md";
import poisonTreeMd from "./fixtures/blake/Songs of Experience/A Poison Tree.md";

import zhudaHomeMd from "./fixtures/zhuda/八大山人.md";
import huaHomeMd from "./fixtures/zhuda/畫/畫.md";
import geshanMd from "./fixtures/zhuda/畫/個山小像.md";
import guqinMd from "./fixtures/zhuda/畫/孤禽圖.md";
import pingjuMd from "./fixtures/zhuda/畫/瓶菊圖.md";
import yushiMd from "./fixtures/zhuda/畫/魚石圖.md";

// The same pages in simplified characters. The seal text 「刃菴」 keeps its own character.
import zhudaHansHomeMd from "./fixtures/zhuda-hans/八大山人.md";
import huaHansHomeMd from "./fixtures/zhuda-hans/画/画.md";
import geshanHansMd from "./fixtures/zhuda-hans/画/个山小像.md";
import guqinHansMd from "./fixtures/zhuda-hans/画/孤禽图.md";
import pingjuHansMd from "./fixtures/zhuda-hans/画/瓶菊图.md";
import yushiHansMd from "./fixtures/zhuda-hans/画/鱼石图.md";

interface Project {
  name: string;
  pages: Record<string, string>;
  /** Its pictures, and where the homepage serves them. */
  pictures: Picture[];
  pictureBase: string;
  /** The page that opens, which is also the one with versions. */
  open: string;
  label: string;
  /** Its text two versions back, the newer first, made from the page itself by undoing an edit. */
  older: (body: string) => [string, string];
}

/** The page without its first block, and the divider after it: how the sample page read before its top was written. */
const withoutFirstBlock = (body: string): string => {
  const blocks = body.split("\n\n").slice(1);
  if (blocks[0]?.trim() === "---") blocks.shift();
  return blocks.join("\n\n");
};
const earlier = (body: string): [string, string] => {
  const newer = withoutFirstBlock(body);
  return [newer, withoutFirstBlock(newer)];
};

/** The files of site/home/blake/pictures. */
const BLAKE_PICTURES: Picture[] = [
  { name: "Newton.jpg", width: 640, height: 490, size: 101284 },
  { name: "The Tyger.jpg", width: 475, height: 640, size: 64128 },
  { name: "The Ghost of a Flea.jpg", width: 468, height: 640, size: 72186 },
  { name: "Canterbury Pilgrims.jpg", width: 640, height: 237, size: 45033 },
];

/** The files of site/home/zhuda/pictures, named as the reader's script writes them. */
const zhudaPictures = (portrait: string, bird: string, lotus: string, fish: string): Picture[] => [
  { name: `${portrait}.jpg`, width: 426, height: 640, size: 74698 },
  { name: `${bird}.jpg`, width: 337, height: 640, size: 14217 },
  { name: `${lotus}.jpg`, width: 318, height: 640, size: 45906 },
  { name: `${fish}.jpg`, width: 280, height: 640, size: 23883 },
];

const BLAKE: Project = {
  pictures: BLAKE_PICTURES,
  pictureBase: '/home/blake/pictures',
  name: "William Blake",
  pages: {
    "William Blake.md": blakeHomeMd,
    "Songs of Experience/Songs of Experience.md": songsHomeMd,
    "Songs of Experience/The Tyger.md": tygerMd,
    "Songs of Experience/London.md": londonMd,
    "Songs of Experience/The Sick Rose.md": sickRoseMd,
    "Songs of Experience/A Poison Tree.md": poisonTreeMd,
  },
  open: "Songs of Experience/The Tyger.md",
  label: "Before the first verse",
  older: earlier,
};

// The German homepage types into this page; the poems stay in Blake's English.
const BLAKE_DE: Project = { ...BLAKE, pages: { ...BLAKE.pages, "William Blake.md": blakeHomeDeMd } };

const ZHUDA: Project = {
  pictures: zhudaPictures("個山小像", "孤禽圖", "荷花翠鳥圖", "魚"),
  pictureBase: '/home/zhuda/pictures',
  name: "八大山人",
  pages: {
    "八大山人.md": zhudaHomeMd,
    "畫/畫.md": huaHomeMd,
    "畫/個山小像.md": geshanMd,
    "畫/孤禽圖.md": guqinMd,
    "畫/瓶菊圖.md": pingjuMd,
    "畫/魚石圖.md": yushiMd,
  },
  open: "畫/個山小像.md",
  label: "寫第一段之前",
  older: earlier,
};

const ZHUDA_HANS: Project = {
  pictures: zhudaPictures("个山小像", "孤禽图", "荷花翠鸟图", "鱼"),
  pictureBase: '/home/zhuda/pictures',
  name: "八大山人",
  pages: {
    "八大山人.md": zhudaHansHomeMd,
    "画/画.md": huaHansHomeMd,
    "画/个山小像.md": geshanHansMd,
    "画/孤禽图.md": guqinHansMd,
    "画/瓶菊图.md": pingjuHansMd,
    "画/鱼石图.md": yushiHansMd,
  },
  open: "画/个山小像.md",
  label: "写第一段之前",
  older: earlier,
};

const PROJECTS: Record<string, Project> = { de: BLAKE_DE, "zh-hant": ZHUDA, "zh-hans": ZHUDA_HANS };

/** The project a page in `lang` opens, and the page that opens first, relative to its root. */
export function openProject(lang: string): { vault: Vault; defaultOpenRel: string; pictureBase?: string } {
  const { name, pages, pictures, pictureBase, open, label, older } = PROJECTS[lang] ?? BLAKE;
  const vault = folderOf(name, pages, lang);
  vault.seedPictures(pictures);
  const [newer, oldest] = older(parseFlatFrontmatter(pages[open]).body);
  vault.seedVersions(open, [
    { publishedAt: "2026-09-15T09:30:00Z", trigger: "manual", label, body: newer },
    { publishedAt: "2026-09-10T14:00:00Z", trigger: "publish", label: null, body: oldest },
  ]);
  return { vault, defaultOpenRel: open, pictureBase };
}

/** A row the framing page adds to the folder's own menu. */
interface MenuRow { id: string; label: string; run(): void }

/** A folder a framing page gives the editor: its name, its files' texts by path, the one to open, and its own menu rows.
 *  `urlOf` is the address the page's own build gave a file, or null while it has none; without it the demo works one out. */
export interface Seed { name: string; pages: Record<string, string>; open: string; menu?: MenuRow[]; urlOf?: (path: string) => string | null }

/** The folder the framing page holds in `__mossSeed`, or undefined when there is none the editor can open. */
export function seedFrom(parent: unknown): Seed | undefined {
  let seed: unknown;
  try { seed = (parent as { __mossSeed?: unknown }).__mossSeed; } catch { return undefined; } // another origin
  if (!seed || typeof seed !== 'object') return undefined;
  const { name, pages, open, menu, urlOf } = seed as Record<string, unknown>;
  if (typeof name !== 'string' || !/^[^/\\]+$/.test(name) || name === '..' || !pages || typeof pages !== 'object') return undefined;
  if (!Object.values(pages).every((text) => typeof text === 'string')) return undefined;
  if (typeof open !== 'string' || !Object.hasOwn(pages, open)) return undefined;
  if (menu !== undefined && (!Array.isArray(menu) || !menu.every((row) => typeof row?.id === 'string' && typeof row.label === 'string' && typeof row.run === 'function'))) return undefined;
  if (urlOf !== undefined && typeof urlOf !== 'function') return undefined;
  return { name, pages: pages as Record<string, string>, open, ...(menu && { menu }), ...(urlOf && { urlOf: urlOf as Seed['urlOf'] }) };
}

/** A folder of the given pages, each a file's text keyed by its path inside the folder. */
export function folderOf(name: string, pages: Record<string, string>, lang: string): Vault {
  const vault = new Vault(`/vault/${name}`, name, lang);
  for (const [path, raw] of Object.entries(pages)) {
    const { frontmatter, body } = parseFlatFrontmatter(raw);
    vault.seedFile(path, frontmatter, body);
  }
  return vault;
}
