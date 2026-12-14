/**
 * The scratch site the header-scroll render gate builds: `header_scroll =
 * "hide"` (and, in a twin, "sticky") over one long page with a heading to jump to and a link that jumps
 * there. A second page keeps a nav link in the header; a third opens with a hero the header is laid over. All text is invented.
 * Served by playwright/header-scroll.config.ts.
 */
import type { ScratchSiteSpec } from "./scratch-site";

const FILLER =
  "The harbour wall holds the morning for a while before it lets the light " +
  "through, and the nets hung along it dry slowly in the damp. Nothing here " +
  "is in a hurry. People cross the quay with buckets and say very little.";

const paragraphs = (n: number): string =>
  Array.from({ length: n }, (_, i) => `${FILLER} ${"Tide and rope. ".repeat(i + 3)}`).join("\n\n");

export const TARGET_ID = "salt";

export const COVER_PATH = "/cover/";

const gateSite = (name: string, mode: "hide" | "sticky"): ScratchSiteSpec => ({
  name,
  files: {
    "index.md": `---
title: Harbour Notes
uid: "hsg00001"
breadcrumb: true
---

[Jump to salt](#${TARGET_ID})

## Quays

${paragraphs(12)}

## Salt

${paragraphs(12)}

## Lamps

${paragraphs(12)}
`,
    "Cover.md": `---
title: Cover
uid: "hsg00003"
listed: false
---

:::hero {header=over}
Cover words
:::

## Nets

${paragraphs(7)}

## Tides

${paragraphs(7)}
`,
    "notes/long.md": `---
title: A long walk along the harbour wall at low tide
uid: "hsg00004"
---

## Morning

${paragraphs(10)}

## Evening

${paragraphs(10)}
`,
    "Ledger.md": `---
title: Ledger
uid: "hsg00002"
nav: true
---

${paragraphs(3)}
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
header_scroll = "${mode}"
floating_nav = true
search = true
`,
  },
});

export const HEADER_SCROLL_GATE = gateSite("header-scroll-gate", "hide");
export const HEADER_SCROLL_STICKY_GATE = gateSite("header-scroll-sticky-gate", "sticky");

export const PATH_PAGE = "/notes/long/";

/** A theme that fights the row: a tall, blurred, clipped header with its own
 *  flex rules, a large logo and white ink on a dark band set without the
 *  token, on a site with no menu words. */
export const HOSTILE_CSS = `
header { padding-block: 3rem; min-height: 160px; backdrop-filter: blur(6px); clip-path: inset(0); background: #1d2430; color: #fff; }
header .nav-content { display: grid; grid-template-columns: 1fr auto; gap: 2rem; padding: 1rem 0; }
header .site-name { font-size: 2.5rem; color: #fff; }
header .site-logo { height: 5rem; }
header .nav-icons button { color: #fff; }
`;

export const HEADER_SCROLL_HOSTILE_GATE: ScratchSiteSpec = {
  name: "header-scroll-hostile-gate",
  files: {
    "index.md": `---\ntitle: Harbour Notes\nuid: "hsh00001"\nlogo: mark.svg\n---\n\n## Quays\n\n${paragraphs(12)}\n\n## Salt\n\n${paragraphs(12)}\n\n## Lamps\n\n${paragraphs(12)}\n`,
    "mark.svg": `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><circle cx="20" cy="20" r="18" fill="#e8c26a"/></svg>`,
    ".moss/theme/style.css": HOSTILE_CSS,
    ".moss/config.toml": `schema_version = 5\n\n[site]\nlang = "en"\nname = "Alder Street Press"\nfloating_nav = true\nsearch = true\n`,
  },
};

/** A path that fits whole at rest on a phone, beside nothing, and folds into
 *  `…` in the row: names long enough that the controls take a line of their
 *  own at rest only when the path is whole. */
export const TRAIL_PAGE = "/guide/folder/import/";
export const HEADER_SCROLL_TRAIL_GATE: ScratchSiteSpec = {
  name: "header-scroll-trail-gate",
  files: {
    "index.md": `---\ntitle: Tern\nuid: "hst00000"\n---\n\n${paragraphs(6)}\n`,
    "guide/index.md": `---\ntitle: Guides and how-tos\nuid: "hst00001"\n---\n\n${paragraphs(6)}\n`,
    "guide/folder/index.md": `---\ntitle: Your own folder on disk\nuid: "hst00002"\n---\n\n${paragraphs(6)}\n`,
    "guide/folder/import.md": `---\ntitle: Bringing a site in\nuid: "hst00003"\n---\n\n${paragraphs(16)}\n`,
    ".moss/config.toml": `schema_version = 5\n\n[site]\nlang = "en"\nname = "Tern"\nfloating_nav = true\nsearch = true\n`,
  },
};

/** The row's three shapes in three languages: the home page has the menu
 *  words, `SHAPE_PAGE` has a path and the menu words; the spec strips the
 *  menu from it in the response for the path alone. */
export const SHAPE_PAGE = "/archive/volume/letters/";
/** A page of the English site with a translation, so its header has the
 *  language switch, which the row folds away with the theme button. */
export const TRANSLATED_PAGE = "/archive/volume/replies/";
const SHAPE_WORDS = {
  en: { name: "Alder Street Press", menu: ["Reading", "Contributors", "Submissions", "About", "Events", "Support"], archive: "Archive", volume: "The Second Volume", page: "Letters written in the rainy season" },
  de: { name: "Verlag an der Erlenstraße", menu: ["Lesungen", "Mitwirkende", "Einreichungen", "Über uns", "Veranstaltungen", "Unterstützung"], archive: "Archiv", volume: "Der zweite Jahrgang", page: "Briefe aus der Regenzeit an die Freunde" },
  "zh-hans": { name: "桤木街出版社", menu: ["阅读", "作者", "投稿", "关于", "活动", "支持"], archive: "档案", volume: "第二卷", page: "雨季里写给朋友们的一封长信" },
} as const;
export type ShapeLang = keyof typeof SHAPE_WORDS;
export const SHAPE_LANGS = Object.keys(SHAPE_WORDS) as ShapeLang[];

export const shapeSite = (lang: ShapeLang): ScratchSiteSpec => {
  const w = SHAPE_WORDS[lang];
  const page = (title: string, uid: string, extra = "") => `---\ntitle: ${title}\nuid: "${uid}"\n${extra}---\n\n## One\n\n${paragraphs(10)}\n\n## Two\n\n${paragraphs(10)}\n\n## Three\n\n${paragraphs(10)}\n`;
  const files: Record<string, string> = {
    "index.md": page(w.name, `hss${lang}00`, "breadcrumb: true\n"),
    "archive/index.md": page(w.archive, `hss${lang}01`),
    "archive/volume/index.md": page(w.volume, `hss${lang}02`),
    "archive/volume/letters.md": page(w.page, `hss${lang}03`),
    ".moss/config.toml": `schema_version = 5\n\n[site]\nlang = "${lang}"\nname = "${w.name}"\nfloating_nav = true\nsearch = true\n`,
  };
  if (lang === "en") {
    files["archive/volume/replies.md"] = page("Replies from the coast", "hssenr1");
    files["zh-hans/archive/volume/replies.md"] = page("海边的回信", "hssenr2");
  }
  w.menu.forEach((word, i) => (files[`m${i}.md`] = `---\ntitle: ${word}\nuid: "hss${lang}m${i}"\nnav: true\n---\n\n${paragraphs(1)}\n`));
  return { name: `header-scroll-shape-${lang}`, files };
};
