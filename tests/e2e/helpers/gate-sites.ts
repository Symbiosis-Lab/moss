/**
 * The scratch sites every cascade / theme render gate builds.
 *
 * These are fixtures — markdown, config, and a few lines of user CSS — and
 * nothing else; `scratch-site.ts` owns scaffolding, building, and resolving the
 * output directory. Each `playwright/*.config.ts` imports one spec from here
 * and calls `buildScratchSite` at parse time.
 *
 * They live together because the interesting content of each is three lines of
 * CSS, and reading them side by side is how you see what each gate isolates.
 * Previously each sat in its own ~150-line `*-global-setup.ts` under 130 lines
 * of identical scaffolding; the `ui-accent-seam` fixture had additionally been
 * pasted a second time into its config, and the two copies had already drifted.
 *
 * Only for gates wired into `scripts/render-gates.sh`.
 */
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as path from "node:path";
import { crc32, deflateSync } from "node:zlib";
import {
  ScratchSiteSpec,
  WORKTREE,
  findLinkHref,
  requireLinkHref,
  syntheticBusyImage,
  syntheticTestClip,
} from "./scratch-site";

const CONFIG_TOML = `schema_version = 5

[site]
lang = "en"
`;

/**
 * The same config plus the floating nav island, for the one gate that measures
 * it. The island has been opt-in since a 2026-08-30 amendment, so a
 * site that says nothing gets none — and the footnote gate's forward-jump case
 * is specifically about landing clear of the island.
 */
const CONFIG_TOML_WITH_ISLAND = `${CONFIG_TOML}floating_nav = true
`;

// Eighty invented words: two sections of this much give a page a contents list.
export const EIGHTY_WORDS = Array.from({ length: 80 }, (_, i) => `word${i}`).join(" ");

const MOSS_CSS = /\/_moss\/style\.[a-f0-9]+\.css/;
const THEME_CSS = /\/_moss\/theme\/style\.[a-f0-9]+\.css/;

// ── Task 2.1: @layer cascade contract ────────────────────────────────────────
// A token override and a plain selector override, both in the user's theme
// sheet, which moss imports into layer(themes). Both must beat moss's own
// layers. Served by playwright/customization-cascade.config.ts.
export const CASCADE_GATE: ScratchSiteSpec = {
  name: "cascade-gate",
  files: {
    "index.md": `---
title: Cascade Test Site
uid: "c8a5de01"
---

# Cascade Contract Test

This page verifies the @layer cascade contract.
`,
    // A second page, so the site has a real .main-nav link to probe.
    "About.md": `---
title: About
uid: "c8a5de02"
---

# About

About page.
`,
    // A page's own <style> and a theme's own @layer block, each against the theme.
    "layers.md": `---
title: Layers
uid: "c8a5de03"
---

<style>.probe-page-style { color: rgb(0, 128, 0); }</style>

<p class="probe-page-style">Page style.</p>

<p class="probe-theme-layer">Theme layer under the theme.</p>

<p class="probe-theme-layer-only">Theme layer over moss.</p>
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `:root {
  --moss-color-bg: #abcdef;
  --moss-color-accent: #183058;
}

.main-nav a {
  color: rgb(255, 0, 0);
}

/* More specific than the page's own <style>, which still wins. */
body .probe-page-style {
  color: rgb(255, 0, 0);
}

/* A theme's own layer sits inside its layer: under its plain rules, over moss's. */
@layer probe {
  .probe-theme-layer,
  .probe-theme-layer-only {
    color: rgb(255, 0, 0);
  }
}

.probe-theme-layer {
  color: rgb(0, 0, 255);
}

/* Outranks moss's hide of a not-yet-wired form on specificity alone. */
body .probe-wrap .probe-pending.probe-pending {
  display: block;
}
`,
  },
};

// ── Native feature CSS in @layer plugins ─────────────────────────────────────
// Comments on, so the build emits the comments feature sheet in
// `@layer plugins`; the user's `.comment-author` rule is in `@layer themes` and
// must win. Served by playwright/comments-cascade.config.ts.
//
// One installed plugin, with a block and a listing style, covers the other case:
// its sheet is in no layer.
export const COMMENTS_CASCADE_GATE: ScratchSiteSpec = {
  name: "comments-cascade-gate",
  files: {
    "index.md": `---
title: Comments Cascade Test
---

# Comments Cascade Test

This page verifies the native feature CSS @layer contract.
`,
    // moss needs an article with a uid to generate the comment section —
    // without one no per-page comment form is injected, and there is nothing
    // for the gate to probe.
    "hello.md": `---
title: Hello
uid: "casc0001"
date: 2026-01-01
---

Hello world.
`,
    "panel.md": `---
title: Panel
---

:::panel
# Panel
:::
`,
    "board/index.md": `---
title: Board
children_style: board
---
`,
    "board/entry.md": `---
title: Entry
---

An entry.
`,
    ".moss/plugins/demo/manifest.json": JSON.stringify({
      name: "demo",
      version: "1.0.0",
      entry: "main.js",
      contributes: {
        blocks: { panel: { element: "demo-panel", stylesheet: "view.css" } },
        listing_styles: { board: { label: "Board", description: "Cards" } },
      },
    }),
    ".moss/plugins/demo/main.js": `var DemoPlugin = (() => ({ async listing() { return {
  html: '<div class="demo-board"><h1>Board</h1></div>',
  head: [{ stylesheet: "demo/board.css" }],
  files: [{ path: "demo/board.css", text: ".demo-board h1 { font-size: 60px; letter-spacing: 1px; }" }],
}; } }))();`,
    ".moss/plugins/demo/view.css": "demo-panel h1 { font-size: 60px; letter-spacing: 1px; }",
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"

[services.comments]
enabled = true
`,
    // Domain required so resolved_server_url returns the moss-operated
    // endpoint rather than an empty string (which skips comment injection).
    ".moss/state.toml": `[deployment]
domain = "example.com"
deploy_method = "moss"
`,
    ".moss/theme/style.css": `.comment-author {
  color: rgb(0, 128, 0);
}

h1 {
  font-size: 85px;
}

demo-panel h1,
.demo-board h1 {
  letter-spacing: 3px !important;
}
`,
  },
};

// ── Task 2.4: dark tokens win by layer order, not specificity ────────────────
// The override below uses `[data-theme="dark"]` WITHOUT a `:root` prefix — and
// so does the tokens-layer dark block moss emits. That equality is the whole
// point: with identical specificity only layer order can decide, so an author
// win proves `themes` > `tokens`. Adding `:root` here would let specificity
// mask layer order and the gate would stop testing anything.
// Served by playwright/dark-layer-order.config.ts.
export const DARK_LAYER_ORDER_GATE: ScratchSiteSpec = {
  name: "dark-layer-order-gate",
  files: {
    "index.md": `---
title: Dark Layer Order Gate
uid: "dlo24a01"
---

# Dark Layer Order Test

Scratch site for Task 2.4 render gate.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `[data-theme="dark"] {
  --moss-color-bg: #111111;
}
`,
  },
};

// ── Heading weight token ─────────────────────────────────────────────────────
// 440 cannot be confused with any hardcoded default (480/500/600), so a
// matching computed weight proves the token actually controls the property.
// Served by playwright/heading-weight.config.ts.
export const HEADING_WEIGHT_GATE: ScratchSiteSpec = {
  name: "heading-weight-gate",
  files: {
    "index.md": `---
title: Heading Weight Test
uid: "hw001a"
---

Welcome to the heading weight test site.
`,
    // A standalone article (non-index) gets an auto-injected
    // .moss-article-title. No body `# heading`, so the pipeline injects one
    // from the YAML title.
    "token-heading.md": `---
title: Token Heading
uid: "hw002a"
---

## An In-Content H2

Body text beneath the auto-injected article title.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `:root {
  --moss-font-heading-weight: 440;
}
`,
  },
};

// ── Bold in a hosted two-weight family ───────────────────────────────────────
// The theme hosts a Regular and a Bold for its text and for its titles and sets
// no weight. The four files are one small font: the gate reads which face each
// engine loaded, not how it looks. The faces sit in an imported stylesheet,
// where a theme with many of them keeps them.
// Served by playwright/hosted-bold.config.ts.
const HOSTED_FACE = fs.readFileSync(
  path.join(WORKTREE, "crates/moss-build/src/assets/fonts/LongCang-colophon.woff2"),
);
export const HOSTED_BOLD_GATE: ScratchSiteSpec = {
  name: "hosted-bold-gate",
  files: {
    "index.md": `---
title: Hosted Bold Test
uid: "hb001a"
---

Welcome.
`,
    "hosted.md": `---
title: 青苔
uid: "hb002a"
---

青苔 and **青苔**.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/text-400.woff2": HOSTED_FACE,
    ".moss/theme/text-700.woff2": HOSTED_FACE,
    ".moss/theme/title-400.woff2": HOSTED_FACE,
    ".moss/theme/title-700.woff2": HOSTED_FACE,
    ".moss/theme/fonts.css": `@font-face { font-family: "Hosted Text"; font-weight: 400; src: url("text-400.woff2") format("woff2"); }
@font-face { font-family: "Hosted Text"; font-weight: 700; src: url("text-700.woff2") format("woff2"); }
@font-face { font-family: "Hosted Title"; font-weight: 400; src: url("title-400.woff2") format("woff2"); }
@font-face { font-family: "Hosted Title"; font-weight: 700; src: url("title-700.woff2") format("woff2"); }
`,
    ".moss/theme/style.css": `@import "fonts.css";
:root {
  --moss-font-body: "Hosted Text", sans-serif;
  --moss-font-heading: "Hosted Title", serif;
}
`,
  },
};

// ── Task 2.3: pre-paint data-theme ───────────────────────────────────────────
// The user CSS carries ONLY a `[data-theme="dark"]` selector and NO
// `@media (prefers-color-scheme: dark)` block. That absence is the assertion:
// with colorScheme:"dark" and empty localStorage, the dark background can only
// appear if the pre-paint inline <script> set `data-theme` on <html> before the
// stylesheet was parsed. Remove the script and the gate goes red.
// Served by playwright/pre-paint-dark.config.ts.
export const PRE_PAINT_DARK_GATE: ScratchSiteSpec = {
  name: "pre-paint-dark-gate",
  files: {
    "index.md": `---
title: Pre-paint Dark Gate
uid: "ppd23a01"
---

# Pre-paint Dark Theme Test

Scratch site for Task 2.3 render gate.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `:root[data-theme="dark"] {
  --moss-color-bg: #111111;
}
`,
  },
};

// ── Task 2.2: minimize !important ────────────────────────────────────────────
// Both user rules below used to need `!important` to win. They now sit in
// `@layer themes`, which beats `@layer shortcodes` on layer order alone — so
// the gate is that they still win with no `!important` anywhere.
//
// The probe page exists because the assertions need markup moss would not emit
// on its own. Served by playwright/no-important-cascade.config.ts.
export const NO_IMPORTANT_GATE: ScratchSiteSpec = {
  name: "no-important-gate",
  files: {
    "index.md": `---
title: No-Important Gate Site
uid: "nigate01"
---

# No-Important Gate

Scratch site for Task 2.2 render gate.
`,
    "About.md": `---
title: About
uid: "nigate02"
---

# About

About page.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `article footer .moss-grid {
  grid-template-columns: 1fr 1fr;
}

.read-more {
  color: rgb(0, 0, 255);
}
`,
  },
  probe: (indexHtml) => ({
    fileName: "gate-test.html",
    html: `<!DOCTYPE html>
<html>
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <!-- moss site CSS — inside @layer shortcodes -->
  <link rel="stylesheet" href="${requireLinkHref(indexHtml, MOSS_CSS, "the moss stylesheet")}">
  <!-- user theme CSS, in layer(themes) (themes > shortcodes) -->
  <style>@import url("${requireLinkHref(indexHtml, THEME_CSS, "the theme stylesheet")}") layer(themes);</style>
</head>
<body>
  <article>
    <footer>
      <!-- At 390px the moss mobile rule collapses this to 1fr (no !important).
           The user rule in @layer themes must still win with 2 tracks. -->
      <div class="moss-grid" data-columns="3" id="test-grid">
        <div class="moss-grid-card">Card A</div>
        <div class="moss-grid-card">Card B</div>
        <div class="moss-grid-card">Card C</div>
      </div>
    </footer>
    <!-- Previously needed !important to beat \`article a { color }\`. -->
    <a class="read-more" id="test-read-more" href="#">Read more &rarr;</a>
  </article>
</body>
</html>`,
  }),
};

// ── Task 2.5: the --moss-color-ui-accent seam ────────────────────────────────
// Two sites, because the seam is only visible as a difference between them:
//
//   default   no theme CSS → --moss-color-ui-accent falls back to
//             var(--moss-color-accent); both probes read rgb(45, 90, 45).
//   override  theme CSS points ui-accent at var(--moss-color-text); the chrome
//             probe moves to rgb(44, 40, 37) while the content probe stays
//             rgb(45, 90, 45).
//
// The override site's *unchanged* content probe is the actual assertion: chrome
// and content accents are independently overridable, and only chrome follows
// ui-accent. Served by playwright/ui-accent-seam.config.ts.
//
// Inline styles in the probe, so it does not depend on any class name in the
// built CSS — we read back the resolved value of the custom properties
// themselves. The theme is imported into layer(themes) as moss does.
const uiAccentProbe = (indexHtml: string) => {
  const themeCss = findLinkHref(indexHtml, THEME_CSS); // absent on the default site by design
  return {
    fileName: "ui-accent-seam-probe.html",
    html: `<!DOCTYPE html>
<html>
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <link rel="stylesheet" href="${requireLinkHref(indexHtml, MOSS_CSS, "the moss stylesheet")}">${
    themeCss ? `\n  <style>@import url("${themeCss}") layer(themes);</style>` : ""
  }
  <style>
    #chrome-probe { color: var(--moss-color-ui-accent); }
    #content-probe { color: var(--moss-color-accent); }
  </style>
</head>
<body>
  <!-- Chrome probe: nav/buttons/controls use --moss-color-ui-accent -->
  <div id="chrome-probe">chrome accent probe</div>
  <!-- Content probe: article links use --moss-color-accent directly -->
  <div id="content-probe">content accent probe</div>
</body>
</html>`,
  };
};

const uiAccentIndex = (label: string, uid: string): string => `---
title: UI Accent Seam ${label} Gate
uid: "${uid}"
---

# UI Accent Seam — ${label}

Scratch site for Task 2.5 render gate.
`;

export const UI_ACCENT_SEAM_DEFAULT: ScratchSiteSpec = {
  name: "ui-accent-seam-default",
  files: {
    "index.md": uiAccentIndex("Default", "uas25d01"),
    ".moss/config.toml": CONFIG_TOML,
    // null, not absent: target/test-tmp/ survives between runs, so an earlier
    // edit of this fixture that DID write theme CSS would otherwise leave the
    // "no override" site quietly overridden.
    ".moss/theme/style.css": null,
  },
  probe: uiAccentProbe,
};

export const UI_ACCENT_SEAM_OVERRIDE: ScratchSiteSpec = {
  name: "ui-accent-seam-override",
  files: {
    "index.md": uiAccentIndex("Override", "uas25o01"),
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `:root {
  --moss-color-ui-accent: var(--moss-color-text);
}
`,
  },
  probe: uiAccentProbe,
};

// ── Nav toggle cluster: one optical family ───────────────────────────────────
// A site with search on AND a translation, so `.nav-icons` carries all three
// toggles (search button, language toggle, theme button) plus a couple of nav
// links to sit beside.
// Served by playwright/nav-toggle-cluster.config.ts.
export const NAV_TOGGLE_CLUSTER_GATE: ScratchSiteSpec = {
  name: "nav-toggle-cluster-gate",
  files: {
    // `breadcrumb: true` on the homepage is the site-wide enable; the deep page
    // below is what turns it into a trail long enough to wrap nav-right.
    "index.md": `---
title: Nav Toggle Cluster
uid: "ntc00101"
breadcrumb: true
---

# Nav Toggle Cluster

Scratch site for the nav toggle-cluster render gate.
`,
    // The translation is what makes .nav-lang-toggle appear.
    "index.zh-hans.md": `---
title: 导航切换组
uid: "ntc00102"
---

# 导航切换组

导航切换组渲染门测试站点。
`,
    // Two more pages so .nav-links is non-empty and the cluster has a
    // neighbouring group to be separated from.
    "About.md": `---
title: About
uid: "ntc00103"
---

# About
`,
    "Notes.md": `---
title: Notes
uid: "ntc00104"
---

# Notes
`,
    // A page deep enough, with names long enough, that the breadcrumb fills
    // row 1 and pushes .nav-right onto row 2 at a DESKTOP width. That is the
    // case the wrapped-row assertion needs: the wrap has to be content-driven
    // (long trail), not breakpoint-driven, because the rules under test —
    // `.nav-right { flex: 1 1 auto }` + `.nav-icons { margin-inline-start: auto }`
    // — are unconditional defaults whose behaviour keys off whether nav-right
    // actually wrapped. They used to be inside `@media (max-width: 32rem)`,
    // which is exactly why a wide-screen overflow got the wrong treatment.
    // The folder index: middle breadcrumb segments link to it.
    "Programmes and Long Form Reporting/index.md": `---
title: Programmes and Long Form Reporting
uid: "ntc00105"
---

# Programmes and Long Form Reporting
`,
    "Programmes and Long Form Reporting/Field Notes From a Very Long Section Title.md": `---
title: Field Notes From a Very Long Section Title
uid: "ntc00106"
---

# Field Notes From a Very Long Section Title
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
search = true
`,
    ".moss/theme/style.css": null,
  },
};

// ── Header hit areas + font-trigger focus ring ───────────────────────────────
// Five under-44px header icon buttons (`.nav-theme-btn`, `.nav-search-btn`,
// `.moss-nav-island-sections`, `.font-trigger`, `.mobile-menu-button`) each
// need an invisible hit area reaching 44px without moving the visible pill,
// and `.font-trigger`/`.font-pill button` need the same `:focus-visible` ring
// every other header control gets. This fixture turns all five on at once:
// `search = true` for the search button, `floating_nav = true` plus a
// breadcrumb trail plus two `##` sections for the island and its sections
// button, `nav: true` pages for the hamburger, and a `date:` on the deep
// article for the reading-size control (`.font-trigger` only renders on an
// article page with a date — see `article_date_line_html` in
// build/render/html.rs).
export const HEADER_HIT_AREAS_GATE: ScratchSiteSpec = {
  name: "header-hit-areas-gate",
  files: {
    // `breadcrumb: true` here is the site-wide enable (see the comment on
    // NAV_TOGGLE_CLUSTER_GATE above); the deep article below is what gives
    // it an actual trail to fold.
    "index.md": `---
title: Header Hit Areas
uid: "hha00101"
breadcrumb: true
---

# Header Hit Areas

Scratch site for the header hit-area and focus-ring render gate.
`,
    // Second language: without it, a single-language site puts
    // .nav-search-btn and .nav-theme-btn directly adjacent in .nav-icons —
    // which the gate also has to cover (the worst case for their shared
    // hit-area split), so this fixture is read with .nav-lang-toggle
    // PRESENT and the direct-adjacency case is reasoned about from the fixed
    // 4px .nav-icons gap instead of re-fixturing it.
    "index.zh-hans.md": `---
title: 头部命中区域
uid: "hha00102"
---

# 头部命中区域

用于头部命中区域与焦点环渲染门测试的测试站点。
`,
    // `nav: true` pages populate .nav-links, which is what makes
    // build/components/nav.rs emit .mobile-menu-button at all (has_nav_items).
    "About.md": `---
title: About
uid: "hha00103"
nav: true
---

# About
`,
    "Notes.md": `---
title: Notes
uid: "hha00104"
nav: true
---

# Notes
`,
    // Nested under a nav: true-free folder so the breadcrumb trail has a
    // middle segment, with a date (font-trigger) and two `##` sections (the
    // island only ever shows on a page with a real contents table).
    "Field Reports/index.md": `---
title: Field Reports
uid: "hha00105"
---

# Field Reports
`,
    "Field Reports/Long Form Dispatch.md": `---
title: Long Form Dispatch
uid: "hha00106"
date: 2026-01-15
---

# Long Form Dispatch

Enough text that the page's total scrollHeight clears a 900px viewport by
well over the 400px the gate scrolls down before scrolling back up — nav-
island.ts only reveals the island on a genuine upward scroll, so a page short
enough that scrollTo(400) is a no-op never triggers it.

Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.

Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.

Sed ut perspiciatis unde omnis iste natus error sit voluptatem accusantium doloremque laudantium, totam rem aperiam, eaque ipsa quae ab illo inventore veritatis et quasi architecto beatae vitae dicta sunt explicabo.

## Section Two

More text, so the sections popover has a second entry worth opening.

Nemo enim ipsam voluptatem quia voluptas sit aspernatur aut odit aut fugit, sed quia consequuntur magni dolores eos qui ratione voluptatem sequi nesciunt. Neque porro quisquam est, qui dolorem ipsum quia dolor sit amet, consectetur, adipisci velit.

Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Quis autem vel eum iure reprehenderit qui in ea voluptate velit esse quam nihil molestiae consequatur.

## Section Three

nav-island.ts (\`It()\`) only builds the sections list from the first heading
LEVEL that has two or more IDs, and the page's own \`# Long Form Dispatch\`
title is not one of them — a single \`##\` here reads as a one-entry contents
table and the island suppresses itself (\`r.length < 2\`, removing
\`data-shown\` outright rather than ever setting it \`false\`). A third section
is what makes this fixture's island show at all.

Sed ut perspiciatis unde omnis iste natus error sit voluptatem accusantium doloremque laudantium, totam rem aperiam, eaque ipsa quae ab illo inventore veritatis et quasi architecto beatae vitae dicta sunt explicabo.
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
search = true
floating_nav = true
`,
    ".moss/theme/style.css": null,
  },
};

// The same site in four languages, so the toggle holds three links side by
// side: each link's hit area has a neighbour that is also a link.
export const HEADER_HIT_AREAS_MULTILINGUAL_GATE: ScratchSiteSpec = {
  name: "header-hit-areas-multilingual-gate",
  files: {
    ...HEADER_HIT_AREAS_GATE.files,
    "index.zh-hant.md": `---
title: 頭部命中區域
uid: "hha00107"
---

# 頭部命中區域

用於頭部命中區域渲染門測試的測試站點。
`,
    "index.de.md": `---
title: Klickflächen der Kopfzeile
uid: "hha00108"
---

# Klickflächen der Kopfzeile

Eine Testseite für die Klickflächen der Kopfzeile.
`,
  },
};

// ── Grid mobile collapse + grid-cell image parity ────────────────────────────
// Three grids on one page, each answering a question only a laid-out engine
// can answer:
//
//   1. a plain `:::grid 3` — collapses to ONE track below 768px;
//   2. a ratio `:::grid 2 1:2` — collapses too. The ratio rides as
//      `--moss-grid-ratio` (an inline `grid-template-columns` would outrank
//      every stylesheet rule and block the collapse), and the desktop
//      assertion (2:1 track widths) proves the variable still drives the
//      layout;
//   3. a two-cell grid whose cells hold the SAME image written two ways — a
//      wikilink embed and a markdown image. One authorial intent, so the two
//      cells must present the same box.
//
// `implicit_figure = false`: the setting must apply to both `![alt](tile.svg)`
// and `![[tile.svg]]`, or one cell keeps a `<figure class="moss-image">` the
// other lacks and every theme rule keyed on `.moss-image` reaches only one
// cell of the pair.
//
// `{.no-cards}` on the third grid: without it a cell that is a single internal
// link is replaced wholesale by a rendered collection card, and the image the
// gate measures is gone.
//
// A fourth question lives in the same fixture for the same reason the first
// three do — only a laid-out engine can answer it: `rows/` is an ordinary
// `children_style: grid` folder (three children, each with a cover, reusing
// `tile.svg`) whose listing must become phone ROWS — thumbnail left, title
// right — below `36rem`, and stay the normal cover-on-top column above it.
//
// A fifth, for the same reason: the `Shelf` section is a `:::grid 3` of
// wikilinks to covered pages — the cards a directive makes are a different
// component from a listing's — and it must become the same rows below `36rem`
// and stay columns above.
//
// An SVG, not a PNG: `ScratchSiteSpec.files` is text, and an SVG is text.
// Served by playwright/grid-mobile-collapse.config.ts.
const GRID_TILE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400" viewBox="0 0 600 400"><rect width="600" height="400" fill="#4a7"/></svg>
`;

export const GRID_MOBILE_COLLAPSE_GATE: ScratchSiteSpec = {
  name: "grid-mobile-collapse-gate",
  files: {
    "tile.svg": GRID_TILE_SVG,
    "index.md": `---
title: Grid Collapse
uid: "gmc00101"
---

# Grid Collapse

## Plain

:::grid 3
One
+++
Two
+++
Three
:::

## Ratio

:::grid 2 1:2
Narrow cell
+++
Wide cell
:::

## Image parity

:::grid 2 {.parity .no-cards}
[![[tile.svg]]](/about/)
+++
[![Tile](tile.svg)](/about/)
:::

## Shelf

:::grid 3
[[Shelf Alpha]]
+++
[[Shelf Beta]]
+++
[[Shelf Gamma]]
:::
`,
    "vertical/index.md": `---
title: Vertical Grid
uid: "gmc00110"
typesetting: vertical
---

:::grid 3
One
+++
Two
+++
Three
:::

:::grid 2 1:2
Narrow cell
+++
Wide cell
:::
`,
    "About.md": `---
title: About
uid: "gmc00102"
---

# About
`,
    "rows/index.md": `---
title: Rows
uid: "gmc00103"
children_style: grid
---
`,
    "rows/one.md": `---
title: One
uid: "gmc00104"
cover: ../tile.svg
---
`,
    "rows/two.md": `---
title: Two
uid: "gmc00105"
cover: ../tile.svg
---
`,
    "rows/three.md": `---
title: Three
uid: "gmc00106"
cover: ../tile.svg
---
`,
    // Lone-wikilink :::grid cells resolving to covered pages — the "shelf"
    // cards a home page builds with `:::grid 3` + `[[wikilinks]]`. grid_cells.rs
    // substitutes the SAME `<a class="moss-card">` markup `rows/` gets (see
    // the shared `.moss-cards[data-layout="grid"] .moss-card, .moss-grid
    // .moss-card` selector in site.css), so these three exist to prove the
    // phone-row treatment reaches that second component too.
    //
    // Filenames match the `[[wikilinks]]` above verbatim — wikilink
    // resolution is Obsidian-style fuzzy filename matching (content_graph.rs),
    // not a lookup against `title:` frontmatter.
    "Shelf Alpha.md": `---
title: Shelf Alpha
uid: "gmc00107"
cover: tile.svg
---
`,
    "Shelf Beta.md": `---
title: Shelf Beta
uid: "gmc00108"
cover: tile.svg
---
`,
    "Shelf Gamma.md": `---
title: Shelf Gamma
uid: "gmc00109"
cover: tile.svg
---
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
implicit_figure = false
link_preview = false
`,
    // No user theme: this gate is about moss's own defaults.
    ".moss/theme/style.css": null,
  },
};

// ── `--moss-card-cover-ratio: auto` keeps each cover's own shape ─────────────
// Covers of two shapes (3:2 and 2:3) in a folder's grid listing, in hand-picked
// `:::grid {rows=equal}` cards and in a summary list. The spec sets the token
// itself, so the same pages also show the default fixed ratio. A captioned
// listing sits in a figure, whose `img` rule must not shorten a cropped cover.
// Served by playwright/card-cover-auto.config.ts.
const WIDE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" viewBox="0 0 300 200"><rect width="300" height="200" fill="#a47"/></svg>`;
const TALL_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="200" height="300" viewBox="0 0 200 300"><rect width="200" height="300" fill="#47a"/></svg>`;
const coverPage = (title: string, uid: string, cover: string) => `---
title: ${title}
uid: "${uid}"
date: 2024-01-0${uid.slice(-1)}
cover: ${cover}
---

A few words about ${title.toLowerCase()}.
`;

export const CARD_COVER_AUTO_GATE: ScratchSiteSpec = {
  name: "card-cover-auto-gate",
  files: {
    "wide.svg": WIDE_SVG,
    "tall.svg": TALL_SVG,
    "index.md": `---
title: Covers
uid: "cca00001"
---

## Grid

![[/prints/|style:grid]]

## Shelf

:::grid 2 {rows=equal}
[[Wide print]]
+++
[[Tall print]]
:::

## Summary

![[/prints/|style:summary]]

## Captioned

![[/prints/|style:grid|The prints, cropped]]
`,
    "prints/index.md": `---
title: Prints
uid: "cca00002"
---
`,
    "prints/Wide print.md": coverPage("Wide print", "cca00003", "../wide.svg"),
    "prints/Tall print.md": coverPage("Tall print", "cca00004", "../tall.svg"),
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
link_preview = false
`,
    ".moss/theme/style.css": null,
  },
};

// ── `chrome: none`: one page without the site's frame ───────────────────────
// A landing page whose title is long enough to reach the controls, beside an
// ordinary page. Served by playwright/page-chrome-none.config.ts.
export const PAGE_CHROME_NONE_GATE: ScratchSiteSpec = {
  name: "page-chrome-none-gate",
  files: {
    "index.md": `---
title: Harbour
uid: "pcn00001"
---

Home text.
`,
    "landing.md": `---
title: An open day at the harbour for everyone who lives along the estuary
uid: "pcn00002"
chrome: none
---

Come along on Saturday.
`,
    "about.md": `---
title: About
uid: "pcn00003"
nav: true
---

Who we are.
`,
    "footer.md": "Write to us.\n",
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
link_preview = false
`,
    ".moss/theme/style.css": null,
  },
};

// ── A grid-card image fills the card's inline size ───────────────────────────
// An internal whole-cell image link renders as `a.moss-grid-card[data-kind=
// "link"]` wrapping a `<figure class="moss-image">`; nothing stretches that
// figure on its own, so a lazy image's `sizes="auto, …"` sizes the source
// from the figure's own shrunk-to-content width unless
// `.moss-grid-card :is(.moss-image, picture, img) { inline-size: 100% }`
// (site.css) holds. That needs a real `<figure class="moss-image">` around
// the image, which only exists with moss's default `implicit_figure` (unset
// — true here), unlike GRID_MOBILE_COLLAPSE_GATE above, which turns it off to
// test the plain-`<p>` shape instead — this gate cannot reuse that site. An
// external whole-cell image link takes a different path entirely: it renders as `a.moss-card[data-external]`, and its cover fills
// via `.moss-card-cover`'s flex-stretch + `aspect-ratio` box instead of the
// `.moss-grid-card` rule — both shapes are exercised by this gate's fixture.
// Both writing modes matter: under vertical typesetting the inline axis is
// the box's physical HEIGHT, and the base rule the internal shape has to
// outrank sets a PHYSICAL `height: auto`, which is the inline axis there.
// Served by playwright/grid-card-image-inline-size.config.ts.
//
// Deliberately tiny intrinsic size (40×30, an order of magnitude below any
// card): `article figure:not(.video-figure) img { max-width: 100% }` already
// caps an OVERSIZED image down to the card, masking this exact regression —
// the bug this gate guards is an image that never gets STRETCHED UP to fill
// a card bigger than it, which only a real `sizes="auto"` lazy fetch or (as
// here) a genuinely small source can exercise without depending on a lazy
// network fetch resolving inside the test.
const CARD_IMAGE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30" viewBox="0 0 40 30"><rect width="40" height="30" fill="#a47"/></svg>
`;

// Ten cells over three visible columns: enough that the row genuinely
// scrolls, and — before `.moss-grid[data-scroll]` gained `position:
// relative` — enough that a visually-hidden figcaption (see
// SCROLL_OVERFLOW_THEME_CSS below) landing at its static position against
// the initial containing block could reach far past the viewport, dragging
// the whole document wide with it.
const SCROLL_OVERFLOW_CELLS = Array.from(
  { length: 10 },
  (_, i) => `[![Card ${i + 1}](tile.svg)](https://example.org/card-${i + 1}/)`,
).join("\n+++\n");

// The standard visually-hidden pattern a site theme uses to keep a caption
// readable to assistive tech while removing it from view — scoped to scroll
// rows because that is where a card caption is common, not because the bug
// is scroll-row-specific. Without the fix below this escapes the row's
// `overflow-x: auto` (its containing block is outside the row), which is
// exactly what scroll-row-overflow.spec-level assertions below catch.
const SCROLL_OVERFLOW_THEME_CSS = `.moss-grid[data-scroll] figcaption {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
}
`;

export const GRID_CARD_IMAGE_INLINE_SIZE_GATE: ScratchSiteSpec = {
  name: "grid-card-image-inline-size-gate",
  files: {
    "tile.svg": CARD_IMAGE_SVG,
    "index.md": `---
title: Card Image Inline Size
uid: "gcis0101"
---

:::grid 2 {.no-cards}
[![第一篇文章](tile.svg)](https://example.org/)
+++
[![第二篇文章：占位標題](tile.svg)](/about/)
:::
`,
    // CJK alt text on both cells, plus a standalone (non-grid) captioned
    // figure: the grid-card figcaption gate (below) needs real card
    // captions to assert `writing-mode` on, and the standalone figure is
    // the control — an ordinary article figure whose caption the vertical
    // exception in site/vertical.css still governs, unlike the grid-card
    // ones the fix carves out.
    "vertical/index.md": `---
title: Card Image Inline Size Vertical
uid: "gcis0102"
typesetting: vertical
---

:::grid 2 {.no-cards}
[![第一篇文章](tile.svg)](https://example.org/)
+++
[![第二篇文章：占位標題](tile.svg)](/about/)
:::

![紙船燈籠載浮載沉](tile.svg)
`,
    "About.md": `---
title: About
uid: "gcis0103"
---

# About
`,
    // A scroll row mixing every direct-child card shape `.moss-grid[data-scroll]`
    // has to size: an internal whole-cell image link (`a.moss-grid-card
    // [data-kind="link"]`), an external whole-cell image link (`a.moss-card
    // [data-external]`, bbb3c0a5's unified shell), a bare link to a page in
    // this build (converted to `a.moss-card` by `apply_collection_cards` — no
    // `.moss-grid-card` wrapper at all, see grid_cells.rs), and a bare
    // external link (also `a.moss-card[data-external]` since bbb3c0a5 —
    // `render_external_card` overrides even a non-whole-cell external link
    // with the unified shell). Four cells over three columns so the row
    // actually scrolls (`GridShortcode::scrolls`) rather than rendering as a
    // plain grid.
    "scroll-row.md": `---
title: Scroll Row Mixed Cards
uid: "gcis0104"
---

:::grid 3 {scroll label="Related"}
[![第一篇文章](tile.svg)](https://example.org/)
+++
[![第二篇文章：占位標題](tile.svg)](/about/)
+++
[About](/about/)
+++
[Elsewhere](https://example.org/elsewhere/)
:::
`,
    // A scroll row long enough to overflow, on a page with nothing else on
    // it: SCROLL_OVERFLOW_THEME_CSS visually hides every card caption, so
    // this page's own document width should never depend on how many cards
    // scroll past.
    "scroll-overflow.md": `---
title: Scroll Row Overflow
uid: "gcis0105"
---

# Scroll Row Overflow

:::grid 3 {scroll}
${SCROLL_OVERFLOW_CELLS}
:::
`,
    // Same row, vertical typesetting: the row's own scroll axis transposes
    // to the block axis (site/vertical.css), but a caption escaping to the
    // initial containing block still lands in physical page coordinates, so
    // the page's own scroll axis (still physically horizontal — see
    // site/vertical.css's scroll-row comment) is the one at risk here too.
    "scroll-overflow-vertical.md": `---
title: Scroll Row Overflow Vertical
uid: "gcis0106"
typesetting: vertical
---

# Scroll Row Overflow Vertical

:::grid 3 {scroll}
${SCROLL_OVERFLOW_CELLS}
:::
`,
    // Owner's rule: a `{scroll}` row whose cells already fit its column
    // count (3 cells over 3 columns here) renders like the plain grid on a
    // wide screen and only becomes a slideshow once the viewport narrows —
    // it must not be pinned to one or the other. Three plain-text cells
    // (no images) keep the geometry the render-gate assertions read off
    // (equal card widths, row scroll metrics) independent of image decode.
    // More cells than scroll-row.ts's MAX_DOT_COUNT (7), so the row gets
    // the count and buttons (data-indicator="count"). The paragraph after it
    // is what moves if mounting the indicator shifts the page.
    "scroll-row-count.md": `---
title: Scroll Row Count
uid: "gcis0110"
---

:::grid 3 {scroll label="Many"}
${Array.from({ length: 14 }, (_, i) => `[![Card ${i + 1}](tile.svg)](https://example.org/many-${i + 1}/)`).join("\n+++\n")}
:::

After the row.
`,
    // A plain grid, a fitting row and an overflowing row of one N on one
    // page: all three draw the same card width, and the overflowing row's
    // peek sits past the column edge rather than inside it.
    "scroll-row-widths.md": `---
title: Scroll Row Widths
uid: "gcis0111"
---

:::grid 3
Card 1
+++
Card 2
+++
Card 3
:::

:::grid 3 {scroll label="Fits"}
Card 1
+++
Card 2
+++
Card 3
:::

:::grid 3 {scroll label="Overflows"}
Card 1
+++
Card 2
+++
Card 3
+++
Card 4
+++
Card 5
:::

After the rows.
`,
    "scroll-row-fits.md": `---
title: Scroll Row Fits
uid: "gcis0107"
---

:::grid 3 {scroll label="Related"}
One
+++
Two
+++
Three
:::
`,
    // Same row, vertical typesetting: the fits/doesn't-fit switch has to
    // hold on the transposed (block) axis too, at the SAME viewport-width
    // breakpoint site/vertical.css restates rather than a height-based one
    // (see that file's own comment on why it borrows site.css's breakpoint
    // number here).
    "scroll-row-fits-vertical.md": `---
title: Scroll Row Fits Vertical
uid: "gcis0108"
typesetting: vertical
---

:::grid 3 {scroll label="Related"}
One
+++
Two
+++
Three
:::
`,
    ".moss/config.toml": CONFIG_TOML,
    // A theme is what actually surfaces this bug (see
    // SCROLL_OVERFLOW_THEME_CSS above): a real caption-hiding rule, not
    // moss's own defaults, is what leaves a scroll row's captions positioned
    // against the page instead of the row.
    ".moss/theme/style.css": SCROLL_OVERFLOW_THEME_CSS,
  },
};

// ── A hero that carries a caption ────────────────────────────────────────────
// Two claims no text assertion can settle. The caption must be READABLE — below
// the photograph, not printed across it and not swallowed by the section's
// `overflow: hidden`. And a hero whose caption names a subject must show the
// whole image, because `object-fit: cover` crops to fill and can cut the named
// subject out of the frame. Both are questions about what an engine paints.
//
// The image is deliberately portrait against a wide viewport: that is the shape
// where cover and contain disagree most, so a regression is a large measurable
// difference rather than a rounding error.
// Served by playwright/hero-caption.config.ts.
const HERO_PORTRAIT_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="800" viewBox="0 0 400 800"><rect width="400" height="800" fill="#357"/><circle cx="200" cy="740" r="40" fill="#fc3"/></svg>
`;
// A landscape plate for the vertical pages: under vertical-rl the plate's
// physical width is its block size, so a wide image is the shape a squeezed
// section cuts into.
const HERO_LANDSCAPE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="2400" height="1771" viewBox="0 0 2400 1771"><rect width="2400" height="1771" fill="#357"/><circle cx="120" cy="885" r="80" fill="#fc3"/></svg>
`;
// Enough columns that body's flex row overflows the viewport — the condition
// under which a shrinkable hero gives up its width (a real vertical-writing site, 2026-09-23).
const VERTICAL_BODY = Array.from({ length: 12 }, () =>
  "這是一段用來填滿版面的測試文字。每一段的長度大致相同，足以讓直排的欄位向左延伸好幾列。",
).join("\n\n");

// A hero's words with a link inside a sentence and a paragraph that is only a
// link, on a page and on the closing picture. Served by
// playwright/hero-links.config.ts.
const HERO_LINK_WORDS = `[A text link](/notes/) runs on into the rest of a sentence.

[Plan a visit](/visit/)`;
// The closing picture's last line is a small logo inside a link: an image in
// the words, which must stay inline text-sized, not become the picture.
const HERO_MARK_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="#c33"/></svg>`;
export const HERO_LINKS_GATE: ScratchSiteSpec = {
  name: "hero-links-gate",
  files: {
    "cover.svg": HERO_PORTRAIT_SVG,
    "mark.svg": HERO_MARK_SVG,
    "index.md": `---
title: Hero links
uid: "hlg00101"
---

:::hero {image=cover.svg}
# Example title

${HERO_LINK_WORDS}
:::

Body text.
`,
    // A picture alone in its paragraph of the words (a title set as a logo)
    // on a hero that keeps its words over the picture on a phone.
    "logo.md": `---
title: Hero logo
uid: "hlg00102"
---

:::hero {image=cover.svg mobile=overlay}
![Example logo|](mark.svg)

## Example words
:::

Body text.
`,
    "footer.md": `:::hero {image=cover.svg align=top}
${HERO_LINK_WORDS}

[![Example mark](mark.svg) Example mark](https://example.org)
:::
`,
  },
};

export const HERO_CAPTION_GATE: ScratchSiteSpec = {
  name: "hero-caption-gate",
  files: {
    "cover.svg": HERO_PORTRAIT_SVG,
    "captioned.md": `---
title: With a credit
uid: "hcg00101"
---

:::hero {image=cover.svg caption="Cover: the memorial wall at the monastery gate (photo: A. Photographer)"}
:::

Body text.
`,
    "overlay.md": `---
title: Phone overlay with a credit
uid: "hcg00105"
---

:::hero {mobile=overlay align=end caption="Photograph credit line long enough to wrap on a phone."}
![[cover.svg]]
# Example title

A second line
:::

Body text.
`,
    "plain.md": `---
title: Without one
uid: "hcg00102"
---

:::hero {image=cover.svg}
:::

Body text.
`,
    "scroll.svg": HERO_LANDSCAPE_SVG,
    "vertical-plate.md": `---
title: 直排圖版
uid: "hcg00103"
typesetting: vertical
---

:::hero {.plate}
![[scroll.svg]]
:::

${VERTICAL_BODY}
`,
    "vertical-plate-captioned.md": `---
title: 直排圖說
uid: "hcg00104"
typesetting: vertical
---

:::hero {.plate caption="圖版說明文字，直排於圖旁"}
![[scroll.svg]]
:::

${VERTICAL_BODY}
`,
    ".moss/config.toml": CONFIG_TOML,
    // No user theme: this gate is about moss's own defaults.
    ".moss/theme/style.css": null,
  },
};

// ── A rotating hero can be paused ────────────────────────────────────────────
// A multi-image hero crossfades by itself, so WCAG 2.2.2 wants a pause control.
// Whether it pauses the slides, resumes while it still holds focus, and can be
// tapped on a phone (the overlay panel is full width at the block end there and
// once covered it) are all questions about painted layout and the cascade.
// Served by playwright/hero-pause.config.ts.
export const HERO_PAUSE_GATE: ScratchSiteSpec = {
  name: "hero-pause-gate",
  files: {
    "a.svg": HERO_LANDSCAPE_SVG,
    "b.svg": HERO_PORTRAIT_SVG,
    "index.md": `---
title: Rotating hero
uid: "hpg00101"
---

:::hero {mobile=overlay}
![[a.svg]]
![[b.svg]]
# Two pictures

Some words over the pictures, with [a link](https://example.com/a).
:::

Body text.
`,
    "align-end.md": `---
title: Rotating hero, panel at the end
uid: "hpg00102"
---

:::hero {align=end}
![[a.svg]]
![[b.svg]]
# Two pictures

Short.
:::

Body text.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── A pale hero flips its text instead of darkening its picture ──────────────
// moss reacts to a pale cover by setting `data-hero-tone="light"`. That used to
// mean "lay the scrim on thicker so white type survives" — 0.78 black at the
// bottom of the frame — which on a designed pastel artwork reads as a dirty
// band across the very thing the author chose. It now means the opposite: no
// scrim, dark type.
//
// Nothing about that is provable from emitted text. `content: none` versus
// `content: ""` on a `::before`, and which of four same-specificity rules wins
// a tie decided by source order, exist only once an engine has resolved the
// cascade — and jsdom implements no `@layer` precedence at all.
//
// A probe page rather than a built hero, because the tone attribute comes from
// decoding the cover's pixels and this gate is not about that half: the Rust
// test `hero_with_light_cover_gets_light_tone_attribute` already pins when the
// attribute is emitted. Here the attribute is a given and the question is what
// the browser paints under it. The three cases are the three layouts the rules
// have to tell apart — overlaid on desktop, overlaid on mobile, and stacked
// below the image on mobile, where the text is NOT on the picture and must
// keep its white-on-band treatment.
// Served by playwright/hero-tone.config.ts.
export const HERO_TONE_GATE: ScratchSiteSpec = {
  name: "hero-tone-gate",
  files: {
    "index.md": `---
title: Hero tone gate
uid: "htg00101"
---

Scratch site; the assertions run against the probe page.
`,
    ".moss/config.toml": CONFIG_TOML,
    // No user theme: this gate is about moss's own defaults.
    ".moss/theme/style.css": null,
  },
  probe: (indexHtml) => ({
    fileName: "hero-tone.html",
    html: `<!DOCTYPE html>
<html>
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <link rel="stylesheet" href="${requireLinkHref(indexHtml, MOSS_CSS, "the moss stylesheet")}">
</head>
<body>
  <!-- Pale cover, overlaid. No scrim; dark type. -->
  <section class="moss-hero" data-overlay data-hero-tone="light" id="light-hero">
    <img src="data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==" alt="">
    <div class="moss-hero-content">
      <h2 id="light-heading">Pale cover heading</h2>
      <p id="light-para">Pale cover paragraph.</p>
    </div>
  </section>

  <!-- No tone attribute: moss's default. Scrim on, white type. -->
  <section class="moss-hero" data-overlay id="dark-hero">
    <img src="data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==" alt="">
    <div class="moss-hero-content">
      <h2 id="dark-heading">Default heading</h2>
    </div>
  </section>

  <!-- Pale cover in mobile overlay mode: still on the picture, so still dark. -->
  <section class="moss-hero" data-overlay data-hero-tone="light" data-mobile="overlay" id="light-overlay-hero">
    <img src="data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==" alt="">
    <div class="moss-hero-content">
      <h2 id="light-overlay-heading">Overlay heading</h2>
    </div>
  </section>

  <!-- Pale cover, stacked on mobile with a cover tint: text is BELOW the image
       on the darkened band, so it must stay white. -->
  <section class="moss-hero" data-overlay data-hero-tone="light" data-cover-color
           style="--item-cover-color: hsla(203, 73%, 14%, 1)" id="light-stacked-hero">
    <img src="data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==" alt="">
    <div class="moss-hero-content">
      <h2 id="light-stacked-heading">Stacked heading</h2>
    </div>
  </section>
</body>
</html>`,
  }),
};

// ── A heading's `#` is drawn, not written ────────────────────────────────────
// Selecting a heading and copying it must yield the heading, not "Heading#".
// That was the intent of a one-line `user-select: none` added 2026-05-31, and
// it half-worked for two months: Blink honours it when building the clipboard
// string, WebKit does not. Since moss's own preview is WebKit and Safari is
// WebKit, the people most likely to notice were the ones it never worked for.
//
// The fix moves the glyph out of the document into `::after`. Whether that is
// true is a question ONLY an engine can answer — `getSelection().toString()`
// is the engine's own serializer, and jsdom has no layout, no `::after`
// content, and no selection model to ask. Both engines run here because the
// bug was a disagreement BETWEEN engines; one of them would have passed all
// along.
//
// A built site rather than a probe page, because the second half of this gate
// is about what the emitter emits: a `:::grid` cell's heading is a card title
// and must carry no permalink at all. Served by
// playwright/heading-anchor.config.ts.
export const HEADING_ANCHOR_GATE: ScratchSiteSpec = {
  name: "heading-anchor-gate",
  files: {
    "index.md": `---
title: Heading anchor gate
uid: "hag00101"
---

## Introduction

${EIGHTY_WORDS}

## Background

${EIGHTY_WORDS}

:::grid 2
### Card title one

The cell's own text.
+++
### Card title two

The other cell's text.
:::
`,
    "page/index.md": `---
title: A non-home page
uid: "hag00102"
---

## Introduction

${EIGHTY_WORDS}

## Background

${EIGHTY_WORDS}
`,
    "short/index.md": `---
title: A short page
uid: "hag00104"
---

## Introduction

Only a few words here.

## Background

Only a few more.

:::grid 2
### Plain card

The cell's own text.
+++
### Named card {#named-card}

The other cell's text.
:::
`,
    "footer.md": `## Contact

The harbour office.
`,
    "named/index.md": `---
title: A short page with named ids
uid: "hag00105"
---

## Opening hours {#hours}

Only a few words here.

:::grid 2
### The reading room on the upper floor {#reading-room}

The cell's own text.
+++
### The archive

The other cell's text.
:::
`,
    // What a heading can end in: text, a link, a link under a heading with an
    // old id, and emphasis.
    "ends/index.md": `---
title: What headings end in
uid: "hag00109"
---

${EIGHTY_WORDS}

## A plain title about the harbour and the boats

${EIGHTY_WORDS}

## [A linked title about the harbour and the boats](/page/)

${EIGHTY_WORDS}

## [The harbour, the boats and the evening tide](/page/)

${EIGHTY_WORDS}

## Harbour, boats and **the long evening tide**

${EIGHTY_WORDS}
`,
    "wide-end/index.md": `---
title: Headings that end in a wide closing mark
uid: "hag00110"
---

## 【新书讯】海港纪实摄影《远航旧事》

${EIGHTY_WORDS}

## 一场关于灯塔与潮汐的摄影展在旧码头开幕《远航旧事》

${EIGHTY_WORDS}

## 港と灯台についての物語「さらば」

${EIGHTY_WORDS}
`,
    "edge/index.md": `---
title: Headings that fill their lines
uid: "hag00103"
---

## Moorings and tolls, 1626–1705

${EIGHTY_WORDS}

## The harbour committee met, 1558–1603

${EIGHTY_WORDS}

## Small boats and long arguments, 1757–1827

${EIGHTY_WORDS}

## Notes on the lighthouse keepers, 1801–1869

${EIGHTY_WORDS}

## Ledgers kept by the pilots of the, 1710–1790

${EIGHTY_WORDS}

## Almanacs of the northern channel pilots, 1844–1921

${EIGHTY_WORDS}

## A winter of boats and bitter arguments, 1900–1950

${EIGHTY_WORDS}

## Lamps, tides and the evening committee, 1688–1750

${EIGHTY_WORDS}

## Crash reports, log streaming and support logs

${EIGHTY_WORDS}

## What leaves your computer

${EIGHTY_WORDS}

## 港口停泊费用与过路税的历史记录以及相关的各种争议和裁决

${EIGHTY_WORDS}
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

/** The heading-anchor site with `heading_anchors = false`. */
export const HEADING_ANCHOR_OFF_GATE: ScratchSiteSpec = {
  name: "heading-anchor-off-gate",
  files: { ...HEADING_ANCHOR_GATE.files, ".moss/config.toml": `${CONFIG_TOML}heading_anchors = false\n` },
};

// The clipboard, hover, focus and hit areas are the engine's. Served by
// playwright/code-copy.config.ts.
export const CODE_COPY_GATE: ScratchSiteSpec = {
  name: "code-copy-gate",
  files: {
    "index.md": `---
title: Code to copy
uid: "ccg00101"
---

Run \`inline --code\` inside a sentence.

\`\`\`sh
first --line "<a> & b"

  third --line that is long enough to scroll sideways on every window this gate opens, however wide the column is drawn, and on
\`\`\`

\`Build a site: example.com/start.md, then read every word it says before you begin\`

- \`term\`

  What the term means.

- \`other\`

  What the other means.
`,
    "zh.md": `---
title: 代码
lang: zh-Hans
uid: "ccg00102"
---

\`npm i\`
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── The quote card actually paints the page's cover ──────────────────────────
// A reader selects a sentence, taps Share, and gets a PNG whose top 140pt is
// the article's own photograph. A jsdom test that builds the cover element
// itself asserts the author's belief about moss's markup rather than moss's
// markup, and jsdom can neither fetch, decode nor paint.
//
// So the gate has to go all the way to pixels: select text, click Share, read
// the image the browser produced back through a canvas, and sample it. Only an
// engine can do any of that — a `<canvas>` with a real 2D context, a real image
// decode, and a real `drawImage`. jsdom's canvas is a stub that returns
// nothing, and a Rust test can only see the attribute, which is already pinned
// by `share_cover_attr_test.rs`.
//
// Three pages, one per rung of `share_cover_url`, with the SAME body text so
// their cards differ only by the strip:
//   /hero/    — a `:::hero` image           → strip is magenta
//   /covered/ — `cover:` frontmatter, no hero → strip is cyan
//   /plain/   — neither                     → NO strip, even though this page
//               still has an `og:image` (the generated 1200×630 title card).
// The two fill colours are different so a cross-wired lookup — drawing the
// other page's cover, or the og card — reads as the wrong colour rather than
// as a pass. Both are fully saturated and nothing like the card's warm paper
// background (#f5f0e6), so a painted strip is an unmistakable signal.
// Served by playwright/share-card.config.ts.
const HERO_MAGENTA_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="800" height="600" viewBox="0 0 800 600"><rect width="800" height="600" fill="#ff00ff"/></svg>
`;
const COVER_CYAN_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="800" height="600" viewBox="0 0 800 600"><rect width="800" height="600" fill="#00ffff"/></svg>
`;

// Identical on all three pages: the card's height is one of the assertions, so
// everything except the cover strip has to be the same. The middle paragraph is
// the one the gate selects; it is longer than 40 characters, which is the card's
// short/long mode switch, so all three take the same layout path.
const SHARE_CARD_BODY = `The first paragraph gives the card something to fade in above the quote.

A reader highlights this sentence and expects the card to carry the picture.

The last paragraph gives the card something to fade out below the quote.
`;

// A poem and the same words as prose. The card must set the poem on four
// lines and the prose on however many the width dictates — the difference is
// the only thing the height comparison measures.
const POEM_LINES = [
  "Cherry stones",
  "Winter morning",
  "Salt and paper",
  "Nobody answers",
  "The gate is open",
  "Rain on the roof",
  "One lamp burning",
  "Somebody sleeps",
];
const POEM = POEM_LINES.join("\n");
const POEM_AS_PROSE = POEM_LINES.join(" ");

export const SHARE_CARD_GATE: ScratchSiteSpec = {
  name: "share-card-gate",
  // The QR is only emitted for a site that has somewhere to point.
  siteUrl: "https://gate.test",
  files: {
    "hero-cover.svg": HERO_MAGENTA_SVG,
    "fm-cover.svg": COVER_CYAN_SVG,
    "hero.md": `---
title: Hero page
uid: "scg00101"
---

:::hero {image=hero-cover.svg}
:::

${SHARE_CARD_BODY}`,
    "covered.md": `---
title: Covered page
uid: "scg00102"
cover: fm-cover.svg
---

${SHARE_CARD_BODY}`,
    "plain.md": `---
title: Plain page
uid: "scg00103"
---

${SHARE_CARD_BODY}`,
    "poem.md": `---
title: Poem page
uid: "scg00104"
---

${POEM}
`,
    "prose.md": `---
title: Prose page
uid: "scg00105"
---

${POEM_AS_PROSE}
`,
    // A vertical page: the gate reads its card for the vertical layout —
    // portrait, the cover as a landscape band across the top, columns at the
    // right, a reading-end meta block, and a corner QR. Its own body, not
    // SHARE_CARD_BODY: the samples need Han and 「」 in the quote
    // (paragraph 1) and a run short enough for short mode (paragraph 2).
    // Paragraph 3 is orientation bait: 一 is a single horizontal stroke, so
    // its ink is wide-and-short when upright and narrow-and-tall the moment
    // something rotates the glyph — the shape the vertical-card render gate
    // samples for, rather than trusting column geometry alone to notice.
    // Paragraph 4 carries one of each vertical-punctuation treatment in a
    // single 8-character short quote: 「」 rotate, 印/字/曰/年 draw upright
    // and centred, ： must draw upright and centred too (no corner shift —
    // the bug that read as the colon overlapping 印), and 。 corner-shifts.
    "vertical.md": `---
title: 直書頁
uid: "scg00106"
cover: hero-cover.svg
typesetting: vertical
---

第一段落只是引語之前的鋪墊，測試不會選取它。

範例畫家畫魚，魚無水；畫鳥，鳥無枝。題曰「筆墨無多情意多，紙上仍是舊山河」。一八二〇年，畫家六十有五，居範例城墨石山房，以畫易米，人稱之曰石叟。

「石痕，墨跡也。」

一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一一

印：「字曰年」。
`,
    ".moss/config.toml": `${CONFIG_TOML}selection_tools = true
`,
    // No user theme: this gate is about moss's own defaults.
    ".moss/theme/style.css": null,
  },
};

const POSTER_PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAIAAABLbSncAAAAEUlEQVR4nGMwSFiAFTEMLQkAlntMAXEm5KkAAAAASUVORK5CYII=",
  "base64",
);

// ── The narrow-viewport hamburger menu ───────────────────────────────────────
// Six nav pages, which is the point: the menu used to open to a fixed
// `max-height: 200px`, and because `.nav-links` inherits `flex-wrap: wrap` from
// the desktop rule, bounding a COLUMN flex container's height wraps it into
// extra COLUMNS rather than clipping it. Six links rendered as two columns of
// three in both engines. Three pages would not have shown it. Served by
// playwright/nav-mobile.config.ts.
//
// `cover` is the one page that is not a nav item: a `header=over` hero, for the
// menu's link colours over a photo.
export const NAV_MOBILE_GATE: ScratchSiteSpec = {
  name: "nav-mobile-gate",
  files: {
    "poster.png": POSTER_PNG,
    "cover.md": `---
title: Cover
uid: "nmg00108"
listed: false
---

:::hero {header=over}
![](/poster.png)

Cover words
:::

Body text.
`,
    "index.md": `---
title: Nav Mobile
uid: "nmg00101"
---

# Nav Mobile

Scratch site for the narrow-viewport nav render gate.
`,
    "About.md": `---
title: About
uid: "nmg00102"
nav: true
---

# About
`,
    "Writing.md": `---
title: Writing
uid: "nmg00103"
nav: true
---

# Writing
`,
    "Projects.md": `---
title: Projects
uid: "nmg00104"
nav: true
---

# Projects
`,
    "Photography.md": `---
title: Photography and Film Archive
uid: "nmg00105"
nav: true
---

# Photography
`,
    "Notes.md": `---
title: Notes
uid: "nmg00106"
nav: true
---

# Notes
`,
    "Contact.md": `---
title: Contact
uid: "nmg00107"
nav: true
nav_cta: true
---

# Contact
`,
    ".moss/config.toml": CONFIG_TOML,
    // No user theme: this gate is about moss's own defaults.
    ".moss/theme/style.css": null,
  },
};

/** The nav-mobile site with a theme that wants the phone menu up to its own
 *  48rem breakpoint: one line in its own media query, no sheet rules. */
export const NAV_MENU_SHEET_GATE: ScratchSiteSpec = {
  name: "nav-menu-sheet-gate",
  files: {
    ...NAV_MOBILE_GATE.files,
    ".moss/theme/style.css": `@media (max-width: 48rem) {
  :root { --moss-nav-menu: sheet; }
}
`,
  },
};

// ── Header submenu ──
// `Services` is the last header entry, so its toggle sits at the end edge of
// the row, where an open panel is most likely to overflow. Its label is CJK
// and its first child's label is long, so the panel is wide at a 321px
// viewport. `Harbour` is a header folder whose child is not in the header:
// it gets a plain link and no toggle.
export const NAV_SUBMENU_GATE: ScratchSiteSpec = {
  name: "nav-submenu-gate",
  files: {
    "index.md": `---
title: Harbour Watch
uid: "nsg00101"
---

# Harbour Watch
`,
    "poster.png": POSTER_PNG,
    "cover.md": `---
title: Cover
uid: "nsg00108"
listed: false
---

:::hero {header=over}
![](/poster.png)

Cover words
:::

Body text.
`,
    "About.md": `---
title: About
uid: "nsg00102"
nav: true
weight: 1
---

# About
`,
    "Harbour/index.md": `---
title: Harbour
uid: "nsg00103"
nav: true
weight: 2
---

# Harbour
`,
    "Harbour/Tides.md": `---
title: Tides
uid: "nsg00104"
---

# Tides
`,
    "Services/index.md": `---
title: 社區保護
uid: "nsg00105"
nav: true
weight: 3
---

# 社區保護
`,
    "Services/Patrol.md": `---
title: Evening patrol rounds and incident reports
uid: "nsg00106"
nav: true
weight: 1
---

# Patrol
`,
    "Services/Gate.md": `---
title: Gate
uid: "nsg00107"
nav: true
weight: 2
---

# Gate
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── Footnote `:target` landing ──
// Two footnotes are enough to prove both directions of the fix without the
// 152-note stress case (that belongs to the sidenote feature's own gates):
//   - forward, `#fn-1`: a reader following the superscript marker down to the
//     endnote list must land on a line the floating nav island does not cover.
//   - backward, `#fnref-1`: a reader following the endnote's return arrow (or
//     opening the page straight at that fragment, which the gate uses to
//     avoid depending on the island's own scroll-direction heuristic) must see
//     a visible highlight wash telling them which of several numbered lines
//     they returned to.
//
// Two pages, not one: `generate_nav_island` emits nothing at all for a page
// with no breadcrumb trail (island.rs), and a homepage never gets one
// (compute_breadcrumb_segments rule 3) even with `breadcrumb: true` set on
// it — that flag is the site-wide ENABLE, not a per-page trail. So the
// footnotes live on `/notes/`, one level under a `breadcrumb: true` home.
//
// Three things have to hold at once for the forward-jump test to have an
// island to observe, and all three are load-bearing here: the site opts in
// (`CONFIG_TOML_WITH_ISLAND`), the page has a trail, and the page carries two
// `##` sections — the island shows only where
// there is a contents table to build. Do not thin the Notes page down to one
// section.
//
// A wide, flat banner for the home page: the hero question here is only where
// its right edge lands, so the art is one rectangle at a banner's aspect.
const FOOTNOTE_HERO_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="500" viewBox="0 0 1600 500"><rect width="1600" height="500" fill="#357"/></svg>
`;

// Served by playwright/footnote-target.config.ts.
export const FOOTNOTE_TARGET_GATE: ScratchSiteSpec = {
  name: "footnote-target-gate",
  files: {
    // The gutter is a SITE-wide stylesheet gate (`SiteAssets::has_footnotes`),
    // so a page with no notes of its own still gets whatever the reserve does
    // to the page box. The home page is that page, and it carries a hero
    // because that IS the reported shape: a front page of hero plus card grids
    // on a site whose articles happen to cite sources. The front page is
    // now scoped out of the reserve, so the escape itself is proven on
    // /banner/ below, which keeps one.
    "cover.svg": FOOTNOTE_HERO_SVG,
    "index.md": `---
title: Footnote Target Gate
uid: "ftg00101"
breadcrumb: true
---

:::hero {image=cover.svg}
:::

# Footnote Target Gate

Home page for the footnote \`:target\` landing render gate. It carries no
notes of its own — the composition page against which the gutter's sitewide
reach is measured.
`,
    "Notes.md": `---
title: Notes
uid: "ftg00102"
---

# Notes

The first claim carries a note[^1].

Two more sit a few words apart[^3], close enough[^4] that their margin
sidenotes would overlap if \`clear\` were not doing the stacking.

## Filler section

Enough body copy that the endnotes sit well below the fold, so a forward
jump to either one is a real scroll rather than a no-op.

Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod
tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim
veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea
commodo consequat.

Duis aute irure dolor in reprehenderit in voluptate velit esse cillum
dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non
proident, sunt in culpa qui officia deserunt mollit anim id est laborum.

## Another section

More filler, same purpose: push the endnotes list far enough from the top
of the document that landing on one is an observable scroll.

Sed ut perspiciatis unde omnis iste natus error sit voluptatem
accusantium doloremque laudantium, totam rem aperiam, eaque ipsa quae ab
illo inventore veritatis et quasi architecto beatae vitae dicta sunt
explicabo.

A late claim near the foot of the document carries the second note[^2] —
far enough down that tapping its marker happens at real scroll depth, and
the backref jump home from note one is a genuinely upward travel.

[^1]: The first note's own text, a couple of lines: short enough that its
    margin copy sits beside the line that cites it and fits on one screen,
    so a marker click at wide width is genuinely travel-free.
[^3]: A short third note, cited close to the fourth.
[^4]: A fourth note, deliberately long enough to be more than one line in the
    margin so the stack it forces with the third is unambiguous: quis autem
    vel eum iure reprehenderit qui in ea voluptate velit esse quam nihil
    molestiae consequatur.
[^2]: The second note's own text, padded the same way so the document stays
    tall past the first note: at vero eos et accusamus et iusto odio
    dignissimos ducimus qui blanditiis praesentium voluptatum deleniti
    atque corrupti quos dolores et quas molestias excepturi sint
    occaecati cupiditate non provident similique sunt in culpa qui
    officia deserunt mollitia animi id est laborum et dolorum fuga et
    harum quidem rerum facilis est et expedita distinctio.
`,
    // The hero-escape page. It carries no notes and is not the home page, so
    // it is the one page of this site that has BOTH a full-bleed banner and a
    // reserved gutter — which is exactly the combination the escape has to
    // survive. The home page cannot stand in: it is scoped out of the reserve,
    // so its banner reaches the viewport edge whether the escape works or not.
    //
    // Its own page rather than a hero added to Notes.md, because a banner
    // there pushes every marker ~700px down the document and two tests above
    // depend on the first marker being on screen (a marker click at wide width
    // must cause no travel) and on the sheet's drag geometry at 1100px.
    "Banner.md": `---
title: Banner
uid: "ftg00103"
---

:::hero {image=cover.svg}
:::

# Banner

A page whose banner must reach the viewport's right edge even though the
sidenote gutter is reserved on it.
`,
    // The ordinary-page case. An ordinary reading page with no notes and no hero, on
    // a site whose stylesheet gate is on because some OTHER page cites a
    // source — which is what nearly every page of a footnoted site actually is,
    // and what no page of this fixture could stand for before this gate was
    // registered. The home page cannot: it is scoped out of the reserve
    // entirely, so it proves nothing about a page that keeps one. /banner/
    // cannot: its hero is the subject. Without this page a real site sat
    // 140px off-centre on nearly every one of its pages through two rounds of
    // gates that were green every time.
    "Plain.md": `---
title: Plain
uid: "ftg00104"
---

# Plain

A page that cites nothing. It must centre exactly as it would on a site with
no footnotes anywhere — the gutter is reserved for notes it does not have, and
a reserved gutter is not by itself a reason to move the page.
`,
    // A note cited in a paragraph the theme ends short of the column, just
    // above a grid that fills it. A theme does this without meaning to by
    // setting `--moss-content-width` in `ch` and a paragraph in smaller type:
    // the measure is counted in the paragraph's own font. A note pulled from
    // the paragraph's edge lands over the grid's last column.
    "Fine.md": `---
title: Fine print
uid: "ftg00105"
---

# Fine print

:::{.fine}
Also for another system.[^w]
:::

:::grid 4
### One

A cell.

+++

### Two

A cell.

+++

### Three

A cell.

+++

### Four

A cell that fills the column's last quarter, where the note must not sit.
:::

[^w]: A note long enough to run over several lines of the margin, as a step
    for one system does.
`,
    // A note cited just above an overflowing scroll row: the row's peek must
    // stop short of the note in the gutter.
    "Scroll.md": `---
title: Scroll beside a note
uid: "ftg00106"
---

# Scroll beside a note

One line.[^s]

:::grid 3 {scroll label="Overflows"}
Card 1
+++
Card 2
+++
Card 3
+++
Card 4
+++
Card 5
:::

[^s]: A note long enough to run over several lines of the margin, down beside
    the row of cards below it.
`,
    ".moss/config.toml": CONFIG_TOML_WITH_ISLAND,
    ".moss/theme/style.css": `.fine p { font-size: 0.8rem; max-inline-size: 36rem; }
`,
  },
};

// ── Notebook contents actually load ──────────────────────────────────────────
// A site with one .ipynb, so the build downloads the pinned JupyterLite
// bundle, copies it to /jupyter/, patches jupyter-lite.json, and writes the
// api/contents/ index. The gate then boots the real JupyterLite app and
// asserts the notebook's cells render — the one place moss's config patch,
// moss's /jupyter/ serving layout, and the bundle exist together. A unit test
// over `patch_jupyterlite_config` cannot see this class of failure: the
// 0.7→0.8 breakage was that the patch was correct about every key it set and
// silent about one it did not (`contentsAllJsonFile`), and the bundle ships
// no contents at all, so a smoke test in jupyterlite-dist has nothing to
// open. Served by playwright/notebook-loads.config.ts.
export const NOTEBOOK_GATE: ScratchSiteSpec = {
  name: "notebook-gate",
  files: {
    "index.md": `---
title: Notebook Gate Site
uid: "ab5de901"
---

# Notebook Gate
`,
    "analysis.ipynb": `${JSON.stringify(
      {
        cells: [
          {
            cell_type: "markdown",
            metadata: {},
            source: [
              "# Notebook Gate\n",
              "\n",
              "moss-notebook-gate-sentinel: the contents index served this cell.\n",
            ],
          },
          {
            cell_type: "code",
            execution_count: null,
            metadata: {},
            outputs: [],
            source: ["print('unexecuted is fine — rendering is the claim')\n"],
          },
        ],
        metadata: {},
        nbformat: 4,
        nbformat_minor: 5,
      },
      null,
      1,
    )}\n`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── The reading scale is monotonic ───────────────────────────────────────────
// One article page carrying every level of the scale at once. The auto-injected
// `<h1 class="moss-article-title">` sits above the body's own `# H1` — moss
// injects it from the frontmatter title whether or not the body has one — so
// the masthead and the `#`..`####` ladder are measurable in a single render,
// and the spec's `article h1:not(.moss-article-title)` is what separates them.
//
// The site is built `lang = "en"`; the spec sets `documentElement.lang` to
// `zh-Hant` for the CJK half. The only thing that attribute drives is the
// `html[lang^="zh"]` rules in site.css, so toggling it at runtime exercises the
// real selector without a second site and a second server.
// Served by playwright/reading-scale-order.config.ts.
export const READING_SCALE_ORDER_GATE: ScratchSiteSpec = {
  name: "reading-scale-order-gate",
  files: {
    "index.md": `---
title: Reading Scale Order
uid: "rs0001aa"
---

Home page for the reading-scale ordering gate.
`,
    "ladder.md": `---
title: 標題 Masthead Level
uid: "rs0002aa"
---

# 大標 Level One

Body copy 內文 sets the baseline every heading level is measured against.

![圖說 Caption level](swatch.svg)

## 次標 Level Two

### 小標 Level Three

#### 更小標 Level Four

##### 再小標 Level Five

###### 最小標 Level Six

More body copy 內文.
`,
    // A real file, so the figure survives the asset pipeline.
    "swatch.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="#6a9a5a"/></svg>
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── Content-width escape: `data-width` bands in both writing modes ──────────
// A width token breaks a block out of the reading measure. Where the band
// lands, and whether the text after it clears it, is only visible once an
// engine lays the page out — horizontally, right-to-left, and under
// vertical-rl, where the inline axis runs down the page.
//
// The plate is portrait so its figcaption (horizontal-tb even in a vertical
// page) sits beside it rather than after it. `doc.pdf` is only a box to size:
// the percent case needs an embed kind whose placement carries a size. A
// float shrinks to fit rather than stretching to its margins, so `float-*.md`
// are the cases where the band's own size, not its margins, sets the width.
// `raw.md` is hand-written HTML, the one way a token and a percent still meet
// on one element now that the renderer drops the token for a size.
// Served by playwright/content-width-escape.config.ts.
const ESCAPE_PLATE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="800" viewBox="0 0 400 800"><rect width="400" height="800" fill="#357"/></svg>
`;
const ESCAPE_PDF = `%PDF-1.1
1 0 obj<<>>endobj
trailer<<>>
%%EOF
`;
const escapePage = (token: string, vertical: boolean) =>
  vertical
    ? `---
title: 縱 ${token}
typesetting: vertical
---

![縱排圖說|${token}](plate.svg)

第一段。

第二段。
`
    : `---
title: Band ${token}
---

![A caption|${token}](plate.svg)

The first paragraph after the figure.

The second paragraph.
`;

export const CONTENT_WIDTH_ESCAPE_GATE: ScratchSiteSpec = {
  name: "content-width-escape-gate",
  files: {
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
    "plate.svg": ESCAPE_PLATE_SVG,
    "doc.pdf": ESCAPE_PDF,
    "index.md": `---
title: Home
---

Home.
`,
    ...Object.fromEntries(
      ["body", "wide", "page", "screen"].flatMap((t) => [
        [`h-${t}.md`, escapePage(t, false)],
        [`v-${t}.md`, escapePage(t, true)],
      ]),
    ),
    "band.md": `---
title: Band
---

Before the band.

:::{.band screen}
A paragraph inside the band that is long enough to run past the reading width when nothing holds it back. ${"It keeps going with more words so the line wraps. ".repeat(12)}
:::

After the band.
`,
    "bands.md": `---
title: Bands
---

Before the bands.

::: {screen}
Text in a fenced screen band.
:::

:::grid 2 {screen}
Text in the first cell of a screen grid.

---

Text in the second cell.
:::

After the bands.
`,
    "center.md": `---
title: Center
---

::: {.plain-fence}
## Sponsors

A plain fence, for its measure.
:::

::: {center}
## Sponsors

This event is made possible by our sponsors.
:::
`,
    "screen-page.md": `---
title: Screen page
content_width: screen
---

Before the bands.

:::grid 2 5:7
Text in the first cell of a default grid.

---

Text in the second cell.
:::

:::{.band}
Text in a band with no width word.
:::

:::grid 2 {body}
Text in a grid kept at the text width.

---

Text in the second cell.
:::

After the bands.
`,
    "sized.md": `---
title: Sized
---

![[doc.pdf|A caption|wide|40%]]

The first paragraph after the embed.
`,
    ...Object.fromEntries(
      ["left", "right"].map((side) => [
        `float-${side}.md`,
        `---
title: Floated ${side}
---

![A caption|wide|align-${side}](plate.svg)

The first paragraph after the figure.
`,
      ]),
    ),
    "raw.md": `---
title: Hand-written
---

<figure class="moss-image" data-width="wide" style="width:40%"><img src="/plate.svg" alt=""><figcaption>Hand-written</figcaption></figure>

The first paragraph after the figure.
`,
  },
};

// ── Bare inline video takes its own shape, not a forced 16:9 box ────────────
// `clip.mp4` is 640x540 (DAR 32:27, not 16:9) — a landscape-but-not-widescreen
// shape close to the 1280x1080 clip that motivated this gate, scaled down so
// the fixture stays a few KB. Embedded as a bare `![[clip.mp4]]` wikilink on
// its own line, which moss emits as a direct `<video>` child of `<article>`
// (site.css's `article video` selector, not the `.video-figure` or `article
// figure` paths, which already leave a video's natural size alone). Served
// by playwright/video-embed-shape.config.ts.
//
// A function, not a plain `export const` like every other gate above: every
// gate's config imports from this one module, so a top-level
// `syntheticTestClip()` call here would shell out to ffmpeg — and require it
// on PATH — just from importing gate-sites.ts, even for a config that has
// nothing to do with video. Calling it only inside the one config that needs
// it keeps that cost (and that prerequisite) scoped to this gate alone.
export function videoEmbedShapeGate(): ScratchSiteSpec {
  return {
    name: "video-embed-shape-gate",
    files: {
      "clip.mp4": syntheticTestClip(640, 540),
      "index.md": `---
title: Video Embed Shape Gate
uid: "vsh001a"
---

# Video Embed Shape Test

![[clip.mp4]]
`,
      ".moss/config.toml": CONFIG_TOML,
    },
  };
}

// ── Place-map palette reaches the built page ─────────────────────────────────
// The Rust snapshot suite proves the SVG's `var(--moss-place-*, #fallback)`
// call sites exist; it cannot prove the browser resolves them to the
// *approved* colour rather than silently riding the fallback because
// site.css never defined the token — that needs a real cascade. `location:`
// on a coastal city plus the site-level `locator = "align-right"` default
// (the same key the terms/places design record uses) is enough to make moss
// emit a locator automatically, no embed syntax needed. Served by
// playwright/place-map-tokens.config.ts.
export const PLACE_MAP_TOKENS_GATE: ScratchSiteSpec = {
  name: "place-map-tokens-gate",
  files: {
    "index.md": `---
title: Place Map Tokens Gate
uid: "pmt001a"
location: "Lisbon"
---

# Place Map Tokens Test

A coastal locator, for reading the water layer's resolved colour.
`,
    "taveuni.md": `---
title: Taveuni
uid: "pmt002b"
location: "Taveuni"
---

A place on the antimeridian, where the world map's edge falls.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
locator = "align-right"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Lisbon"]
lat = 38.722
lng = -9.139
precision = "city"

["Taveuni"]
lat = -16.85
lng = 179.95
precision = "exact"
`,
  },
};

// ── route: true draws a line and badges ─────────────────────────────
// Four stops in travel order: Harbor and Harbor Overlook share one
// coordinate, so badge 2 would overlap badge 1 and is not numbered; Inland Reach is region precision, for the hollow badge; Far
// Point is a plain fourth stop. The Rust snapshot suite pins the exact SVG
// bytes this produces; this gate asks what a real browser does with
// them — DOM order (line under markers), badge contrast in both themes, and
// which numbers are drawn — which no byte comparison can see. Served by
// playwright/place-map-route.config.ts.
export const PLACE_MAP_ROUTE_GATE: ScratchSiteSpec = {
  name: "place-map-route-gate",
  files: {
    "index.md": `---
title: Place Map Route Gate
uid: "pmr001a"
location: [Harbor, Harbor Overlook, Inland Reach, Far Point]
route: true
---

# Place Map Route Test

Four stops, two of them coincident, for reading the drawn route in a real browser.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
locator = "align-right"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Harbor"]
lat = 35.0
lng = 135.0
precision = "city"

["Harbor Overlook"]
lat = 35.0
lng = 135.0
precision = "exact"

["Inland Reach"]
lat = 36.0
lng = 136.0
precision = "region"

["Far Point"]
lat = 34.0
lng = 134.5
precision = "city"
`,
  },
};

// Two located pages and their place pages, for the dots of a static place map
// being links: Tab reaches one, it is named for its place, shows a focus ring,
// and Enter opens the place page, whose own dot is not a link. Served by
// playwright/place-dot-links.config.ts.
export const PLACE_DOT_LINKS_GATE: ScratchSiteSpec = {
  name: "place-dot-links-gate",
  files: {
    "index.md": `---
title: Place Dot Links Gate
uid: "pdl001a"
location: Harbor
---

# Place Dot Links

A page with one located place and a locator map beside it.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
locator = "align-right"

[terms.places]
type = "place"
fields = ["location"]
line = false
explorer = false
`,
    ".moss/places.toml": `["Harbor"]
lat = 35.0
lng = 135.0
precision = "city"

["Harbor Annex"]
lat = 35.4
lng = 135.4
precision = "city"

["Inland"]
lat = 38.0
lng = 138.0
precision = "city"
`,
    "nearby.md": `---
title: Nearby
location: [Harbor, Harbor Annex, Inland]
---

Nearby places.
`,
    "maps.md": `---
title: Maps
---

![[places/|style:map]]
`,
  },
};

/**
 * The locator's position relative to the article body's first TEXT block (a
 * paragraph, list or blockquote) — never a heading or media. `heading-first.md`
 * opens with a `##` the locator must skip, staying full column width, with
 * the map's top instead tracking the paragraph that follows it.
 * `media-first.md` does the same with a figure. `paragraph-first.md`,
 * `list-first.md` and `quote-first.md` have no leading block to skip — the
 * map aligns with the body's very first element, as it always has, whatever
 * shape that element is. `no-text.md` has no paragraph, list or blockquote
 * anywhere in its body, so the locator has nothing to sit before and takes
 * the end of the body, unfloated, below the full-width heading.
 * Served by playwright/place-map-align.config.ts.
 */
export const PLACE_MAP_ALIGN_GATE: ScratchSiteSpec = {
  name: "place-map-align-gate",
  files: {
    "authored-heading.md": `---
title: Authored map
location: "Lisbon"
map: true
---

## Where the story begins

![[#|style:map|align-right 50%]]

Opening prose beside an explicitly placed map.
`,
    "authored-quote.md": `---
title: Authored quote
location: "Lisbon"
map: true
---

## Where the story begins

![[#|style:map|align-right 50%]]

> Opening quotation beside an explicitly placed map.
`,
    "heading-first.md": `---
title: Heading First
uid: "pma001a"
location: "Lisbon"
---

## Where the story begins

Prose that should flow beside the locator, on its left, once the heading above it has cleared out of the way entirely.
`,
    "paragraph-first.md": `---
title: Paragraph First
uid: "pma002b"
location: "Lisbon"
---

Opening prose, directly after the masthead, with no heading before it.
`,
    "media-first.md": `---
title: Media First
uid: "pma003c"
location: "Lisbon"
---

![A photograph](photo.svg)

Prose that should flow beside the locator, once the photograph above it has cleared out of the way entirely.
`,
    "photo.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="800" height="600"><rect width="800" height="600" fill="#6a7a9a"/></svg>
`,
    "no-text.md": `---
title: No Text
uid: "pma004d"
location: "Lisbon"
---

## Only a heading

***
`,
    "list-first.md": `---
title: List First
uid: "pma005e"
location: "Lisbon"
---

- Opening item, directly after the masthead, with no heading before it.
- A second item.
`,
    "quote-first.md": `---
title: Quote First
uid: "pma006f"
location: "Lisbon"
---

> Opening quote, directly after the masthead, with no heading before it.
`,
    // Vertical typesetting (page-level `typesetting:`): the locator is a
    // column-block in the flow, not a float. `vertical-article` has a title
    // and meta columns before the text; `vertical-front/` is a front page —
    // a short body, then folder cards and a listing.
    "vertical-article.md": `---
title: Quiet Harbours
uid: "pma007g"
author: Ines Moreau
date: 2026-03-14
location: "Lisbon"
typesetting: vertical
---

The ferry leaves before the light is fully up, and the first hour is only water and the sound of the engine.

A second paragraph keeps the column going, so the page has more than one block of text after the opening.
`,
    // The locator inside a themed wrapper that centres its children along the
    // column (a flex column with `align-items: center`): it must still start
    // at the columns' top.
    "vertical-plate.md": `---
title: Plate Page
uid: "pma013m"
location: "Lisbon"
typesetting: vertical
---

::: {.plate}
![A photograph](photo.svg)

Caption line under the photograph.
:::

Prose after the plate.
`,
    ".moss/theme/style.css": `body[data-typesetting="vertical"] .plate {
  display: flex;
  flex-direction: column;
  align-items: center;
}
`,
    "vertical-front/index.md": `---
title: Harbour Notes
uid: "pma008h"
location: "Lisbon"
typesetting: vertical
---

A short opening for the front page.
`,
    "vertical-front/north/index.md": `---
title: North Quay
uid: "pma009i"
---

Quay notes.
`,
    "vertical-front/south/index.md": `---
title: South Quay
uid: "pma010j"
---

More quay notes.
`,
    "vertical-front/tide-tables.md": `---
title: Tide Tables
uid: "pma011k"
---

Tables.
`,
    "vertical-front/lighthouse-log.md": `---
title: Lighthouse Log
uid: "pma012l"
---

A log.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
locator = "align-right"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Lisbon"]
lat = 38.722
lng = -9.139
precision = "city"
`,
  },
};

// ── Preview server ↔ static build layout parity ──────────────────────────────
// One page combining the shapes that have made the preview server's own
// injections (`inject_preview_assets` in iframe_bridge.rs) measure differently
// from the static build: a scroll row
// with enough cards that most start outside the row's own visible area, a
// wrapping (non-scroll) grid of images, standalone figures well below the
// fold, a tabular embed, a hero, and enough filler prose between them that
// the later media are genuinely off-screen at first paint. None of the
// existing gates combine all of these on one page — GRID_CARD_IMAGE_INLINE_
// SIZE_GATE's scroll rows are the closest relative, but its cards are a
// 40×30 probe size chosen to catch a different (inline-size) regression, and
// its pages carry no hero, wrapping grid, or embed alongside the row.
//
// 22 cards: the exact count the be18a723 regression measured (a 669px
// preview row against a 269px published one) — enough over 4 visible
// columns that most cards have never been laid out at first paint.
const PARITY_SQUARE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="300" viewBox="0 0 300 300"><rect width="300" height="300" fill="#6a8caf"/></svg>
`;
const PARITY_FIGURE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="800" height="450" viewBox="0 0 800 450"><rect width="800" height="450" fill="#8a6a4f"/><circle cx="640" cy="360" r="60" fill="#e8d9a0"/></svg>
`;
const PARITY_HERO_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900"><rect width="1600" height="900" fill="#3a5a6a"/><circle cx="1360" cy="180" r="90" fill="#f2e4a0"/></svg>
`;

// Placeholder CJK prose (invented for this fixture, no real source) padding
// the page so later media start below the fold: lazy loading and scripts act
// on off-screen media, which a short page would never exercise.
const PARITY_FILLER_LINE =
  "第一段。這是為了撐開版面高度而寫的占位文字，讓下面的圖片在頁面剛載入時還在畫面之外。";

function parityFiller(paragraphs: number): string {
  return Array.from({ length: paragraphs }, (_, i) => `${PARITY_FILLER_LINE}（第 ${i + 1} 段）`).join(
    "\n\n",
  );
}

const PARITY_SCROLL_ROW_CELLS = Array.from(
  { length: 22 },
  (_, i) => `![Card ${i + 1}](tile.svg)`,
).join("\n+++\n");

const PARITY_WRAP_GRID_CELLS = Array.from({ length: 6 }, (_, i) => `![Wrap cell ${i + 1}](tile.svg)`).join(
  "\n+++\n",
);

export const PREVIEW_PARITY_GATE: ScratchSiteSpec = {
  name: "preview-parity-gate",
  files: {
    "tile.svg": PARITY_SQUARE_SVG,
    "figure.svg": PARITY_FIGURE_SVG,
    "hero.svg": PARITY_HERO_SVG,
    // A tabular embed (`![[data.csv]]` → `.moss-embed.moss-embed-table`,
    // resolved by moss-core's csv_table renderer) — a block embed
    // beside the figures and images.
    "data.csv": `label,value\nAlpha,12\nBeta,7\nGamma,19\nDelta,3\nEpsilon,25\n`,
    "index.md": `---
title: Preview Parity Gate
uid: "ppg001aa"
---

:::hero {image=hero.svg caption="Placeholder hero plate for the preview-parity gate"}
:::

${parityFiller(3)}

![A standalone figure near the top of the article](figure.svg)

${parityFiller(3)}

:::grid 3 {.no-cards}
${PARITY_WRAP_GRID_CELLS}
:::

${parityFiller(3)}

![[data.csv]]

${parityFiller(3)}

:::grid 4 {scroll label="Related"}
${PARITY_SCROLL_ROW_CELLS}
:::

${parityFiller(3)}

![A second standalone figure, well below the fold on first paint](figure.svg)

${parityFiller(3)}
`,
    ".moss/config.toml": CONFIG_TOML,
    // No user theme: this gate is about the preview server's own injected
    // CSS against moss's own defaults, not a cascade contract.
    ".moss/theme/style.css": null,
  },
};

const posterCard = (title: string, year: number, cover: string) => `---
title: ${title}
discipline: Performing
date: ${year}-01-01
cover: ${cover}
description: Touring, ${year}
---
`;

/**
 * A home page whose work cards wait for posters. The author names a file that
 * does not exist yet, and the theme draws a title tile for every cover whose
 * address carries that name.
 */
export const PREVIEW_POSTER_CARDS: ScratchSiteSpec = {
  name: "preview-poster-cards",
  files: {
    "index.md": `---
title: Mira Vale
uid: "ppc001aa"
children: false
---

## Work

### Performing

![[/disciplines/Performing/|style:grid,sort:date]]
`,
    "work/lantern.svg": PARITY_FIGURE_SVG,
    "work/The Lantern Road.md": posterCard("The Lantern Road", 2024, "lantern.svg"),
    "work/Paper Harbor.md": posterCard("Paper Harbor", 2022, "poster-to-come.png"),
    "work/Night Ferry.md": posterCard("Night Ferry", 2020, "poster-to-come.png"),
    ".moss/config.toml": `${CONFIG_TOML}
[terms.disciplines]
fields = ["discipline"]
title = "Disciplines"
`,
    ".moss/theme/style.css": `
article > .moss-cards-container .moss-cards { display: flex; gap: 28px; overflow-x: auto; }
article > .moss-cards-container .moss-card { flex: 0 0 auto; display: block; position: relative; }
article > .moss-cards-container .moss-card-cover { height: 334px; aspect-ratio: auto; width: fit-content; }
article > .moss-cards-container .moss-card-cover :is(picture, img) { display: block; height: 100%; width: auto; max-width: none; }
article > .moss-cards-container .moss-card-cover:has(img[src*="poster-to-come"]) { width: 223px; position: relative; background: #123; }
article > .moss-cards-container .moss-card-cover:has(img[src*="poster-to-come"]) img { opacity: 0; }
.moss-card-cover:has(img[src*="poster-to-come"])::after { content: "Poster to come"; position: absolute; left: 18px; bottom: 14px; }
.moss-card:has(img[src*="poster-to-come"]) .moss-card-title { position: absolute; top: 18px; left: 18px; right: 18px; }
`,
  },
};

// ── Lightbox close/nav ring, GitHub link shape ───────────────────────────────
// Two controls the first chrome-state audit's fixture never exercised:
//
//   - `.lightbox-close`/`.lightbox-nav` had no `:focus-visible` rule of
//     their own and fell back to the browser default — a bulky
//     rounded-rectangle box (measured in Chrome) around a bare glyph with no
//     background or radius of its own, nothing else in the lightbox's own
//     chrome language. Reaching it needs the real keyboard path: a media
//     item is a `tabindex="0"` `<figure>`, Enter opens it, and Tab from
//     there reaches the close button — a mouse click anywhere first (the
//     obvious shortcut) flips the page's input-modality heuristic and makes
//     every focus after it, even a programmatic one, resolve `:focus-visible`
//     false, which is a false negative about the control, not a finding
//     about it.
//   - `.github-link` carried no `border-radius`, so its hover fill painted a
//     hard-cornered square card behind a mark that reads as a circle (the
//     octocat glyph a real site supplies, mirrored here with a plain
//     placeholder circle so the fixture carries no third-party mark) — the
//     state-region-does-not-match-the-control-shape bug this whole audit
//     was written to catch, on the one header control moss ships as CSS
//     only (grep confirms no Rust call site emits `.github-link`; a real
//     site opts in with its own raw HTML, which is what this fixture does).
//
// Video-collection marker: an `<video>` embed immediately followed by
// `<!-- video-meta -->` becomes a media-collection page's own lightbox
// (media_collection.rs) — `videos/index.html`, served by
// playwright/lightbox-github-shapes.config.ts.
//
// `logos.md`: a row of three linked logos each sized `|120`, which must stay
// one row at that width rather than becoming a gallery; a lone linked logo,
// which keeps a lone picture's margin; a lone sized picture, which must not
// open the viewer; and a named picture that does, so the
// viewer is known to be live on the page.
const LOGO_MARK_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="100" viewBox="0 0 300 100"><rect width="300" height="100" fill="#357"/></svg>`;
export function lightboxGithubShapesGate(): ScratchSiteSpec {
  return {
    name: "lightbox-github-shapes-gate",
    files: {
      "mark.svg": LOGO_MARK_SVG,
      "logos.md": `---
title: Partners
uid: "lgs002a"
---

[![Harbour Trust|120](mark.svg)](https://example.org/harbour)
[![Quay Books|120](mark.svg)](https://example.org/quay)
[![North Press|120](mark.svg)](https://example.org/north)

[![Quay Books|120](mark.svg)](https://example.org/quay)

![Harbour Trust|120](mark.svg)

![A band of colour](mark.svg)
`,
      "clip.mp4": syntheticTestClip(640, 360),
      "clip-two.mp4": syntheticTestClip(640, 360),
      "index.md": `---
title: Lightbox GitHub Shapes Gate
uid: "lgs001a"
---

# Lightbox / GitHub Link Shapes

Two clips for the media-collection lightbox: with one there is nothing to step to, so previous and next stay hidden.

![[clip.mp4]]
<!-- video-meta: dispatch -->

![[clip-two.mp4]]
<!-- video-meta: dispatch -->

A placeholder mark standing in for a real site's own GitHub logo — round,
so a square hover fill or focus ring behind it is the bug this gate exists
to catch.

<a class="github-link" href="https://example.org/repo" aria-label="Project repository"><svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="9" fill="currentColor"/></svg></a>
`,
      ".moss/config.toml": CONFIG_TOML,
      ".moss/theme/style.css": null,
    },
  };
}

// ── :::grid coverless-card quote treatment ───────────────────────────────────
// A hand-picked `:::grid` cell for a page with no cover, sitting beside
// siblings that DO have one, must read as a card rather than the bare
// `.moss-card-cover.moss-card-no-cover` placeholder box — the same upgrade
// `render_list_with_typesetting` already gives a coverless card in a mixed
// AUTO-generated listing (see `grid_card.rs::render_item`'s `list_has_covers`
// doc: the placeholder becomes a `data-cover="quote"` slot carrying the
// page's description, or its title with none). `apply_collection_cards`
// (grid_cells.rs) used to render every `:::grid` cell in isolation and never
// computed that flag, so the mixed-row upgrade never reached a hand-picked
// grid at all. Three wikilink cells, two covered, one not: the minimal mixed
// row. Served by playwright/grid-card-no-cover.config.ts.
const GRID_NO_COVER_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300"><rect width="400" height="300" fill="#5577aa"/></svg>
`;

export const GRID_CARD_NO_COVER_GATE: ScratchSiteSpec = {
  name: "grid-card-no-cover-gate",
  files: {
    "cover.svg": GRID_NO_COVER_SVG,
    "index.md": `---
title: Grid No Cover
uid: "gnc00101"
---

:::grid 3
[[Card One]]
+++
[[Card Two]]
+++
[[Card Three]]
:::
`,
    "Card One.md": `---
title: Card One
uid: "gnc00102"
cover: cover.svg
---

Body one.
`,
    // The one cell with no cover of its own — filename matches the
    // `[[wikilink]]` above verbatim (Obsidian-style fuzzy matching,
    // content_graph.rs), not a lookup against `title:` frontmatter.
    "Card Two.md": `---
title: Card Two
uid: "gnc00103"
---

Body two, no cover.
`,
    "Card Three.md": `---
title: Card Three
uid: "gnc00104"
cover: cover.svg
---

Body three.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── A link card's picture slot: closed only when there is no picture ────────
// Three external cards, by what the site folder knows of them: no entry yet,
// an entry whose page names no picture, and an entry whose picture did not
// download. The entries are written where a fetch keeps them; the `.invalid`
// hosts never answer, so the build fetches nothing. Each card stands alone in
// a grid, then all three share a plain grid and an equal-rows grid.
// Served by playwright/link-card-cover-slot.config.ts.
function linkCardEntry(url: string, title: string, ogImage: string | null): [string, string] {
  const key = createHash("sha256").update(url).digest("hex");
  const entry = { cover: null, favicon: null, og_image: ogImage, title, url };
  return [`.moss/data/social/links/${key}.json`, JSON.stringify(entry, null, 2) + "\n"];
}

const NOT_FETCHED = "https://not-fetched.invalid/";
const NO_PICTURE = "https://no-picture.invalid/";
const NOT_DOWNLOADED = "https://not-downloaded.invalid/";
const COVER_SLOT_CELLS = `<${NOT_FETCHED}>\n+++\n<${NO_PICTURE}>\n+++\n<${NOT_DOWNLOADED}>`;

export const LINK_CARD_COVER_SLOT_GATE: ScratchSiteSpec = {
  name: "link-card-cover-slot-gate",
  files: {
    "index.md": `---
title: Cover Slots
uid: "lcs00101"
---

:::grid 1
<${NOT_FETCHED}>
:::

:::grid 1
<${NO_PICTURE}>
:::

:::grid 1
<${NOT_DOWNLOADED}>
:::

:::grid 3
${COVER_SLOT_CELLS}
:::

:::grid 3 {rows=equal}
${COVER_SLOT_CELLS}
:::
`,
    ...Object.fromEntries([
      linkCardEntry(NO_PICTURE, "No Picture", null),
      linkCardEntry(NOT_DOWNLOADED, "Not Downloaded", `${NOT_DOWNLOADED}cover.jpg`),
    ]),
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── A listing embedded in a :::grid cell keeps its own look ─────────────────
// Grid tile chrome (rounded clip, surface fill) belongs to the grid's own
// cells. A folder listing embedded INSIDE a cell is not a tile, so its rows
// must compute the same corners and overflow as the same listing on a page
// outside any grid. `/` holds the listing in a grid cell beside a real tile
// (a wikilink cell); `/plain/` holds the same listing outside a grid.
// Served by playwright/grid-tile-scope.config.ts.
const EMBED_TILE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300"><rect width="400" height="300" fill="#5577aa"/></svg>
`;

export const GRID_TILE_SCOPE_GATE: ScratchSiteSpec = {
  name: "grid-tile-scope-gate",
  files: {
    "cover.svg": EMBED_TILE_SVG,
    "index.md": `---
title: Grid Tile Scope
uid: "gts00101"
---

:::grid 2
## Our room
+++
## Next
![[Events/|limit:4,style:summary]]

![[Events/|limit:4,style:cards]]
:::

:::grid 2
[[Tile Page]]
+++
Plain words.
:::
`,
    "plain.md": `---
title: Plain Listing
uid: "gts00102"
---

![[Events/|limit:4,style:summary]]

![[Events/|limit:4,style:cards]]
`,
    "Tile Page.md": `---
title: Tile Page
uid: "gts00103"
cover: cover.svg
---

Tile body.
`,
    "Events/Opening Night.md": `---
title: Opening Night
uid: "gts00104"
date: 2030-01-10
---

First event.
`,
    "Events/Second Show.md": `---
title: Second Show
uid: "gts00105"
date: 2030-02-10
cover: ../cover.svg
---

Second event.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// ── Footer touch targets: real footer.md vs. the generated fallback ──
//
// The default footer link list (`.footer-link`, generated when no footer.md
// exists) is not what a real site with an authored footer renders. footer.md
// goes through the ordinary markdown pipeline into plain, classless anchors —
// a markdown list becomes `<ul><li><a>…</a></li></ul>`, and a sentence
// becomes an inline `<a>` in running text — so a touch-target rule scoped to
// `.footer-link` alone reaches the fallback and misses exactly the reported
// case. Both shapes are exercised here, in one footer.md: a list (the "links
// inside a list item" case) and a sentence (the "links inside a sentence"
// case, where the fix must not turn the anchor into a block or force a line
// break).
export const TOUCH_TARGETS_FOOTER_MD_GATE: ScratchSiteSpec = {
  name: "touch-targets-footer-md-gate",
  files: {
    "index.md": `---
title: Footer Touch Targets (footer.md)
uid: "ttf00101"
---

# Footer Touch Targets

Scratch site for the footer render gate, with an authored footer.md.
`,
    "footer.md": `- [About](/about)
- [Contact](/contact)

Written by [an editor](/editor) for this scratch site.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// A footer whose rows come from a listing embed, not a markdown list: each
// row is a `.moss-card` holding one link, with none of the list's spacing.
export const TOUCH_TARGETS_FOOTER_LISTING_GATE: ScratchSiteSpec = {
  name: "touch-targets-footer-listing-gate",
  files: {
    "index.md": `---
title: Footer Touch Targets (listing)
uid: "ttf00301"
---

# Footer Touch Targets
`,
    "footer.md": `![[nodes/|style:list,sort:title]]
`,
    "nodes/alpha.md": `---\ntitle: Alpha\n---\n\nText.\n`,
    "nodes/beta.md": `---\ntitle: Beta\n---\n\nText.\n`,
    "nodes/gamma.md": `---\ntitle: Gamma\n---\n\nText.\n`,
    "nodes/delta.md": `---\ntitle: Delta\n---\n\nText.\n`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// The generated fallback: no footer.md, one page opts into the default
// footer link list via \`footer: true\` frontmatter (nav.rs's own condition
// for populating it). Kept as its own site rather than a second case in the
// footer.md site above, since footer.md's presence — not a toggle — is what
// selects between the two renderers (footer.rs: an explicit \`slot:
// footer-left\` file always wins over footer.md, and footer.md is the only
// reserved name; there is no config flag that picks the fallback on a site
// that also has a footer.md).
export const TOUCH_TARGETS_FOOTER_FALLBACK_GATE: ScratchSiteSpec = {
  name: "touch-targets-footer-fallback-gate",
  files: {
    "index.md": `---
title: Footer Touch Targets (fallback)
uid: "ttf00201"
---

# Footer Touch Targets

Scratch site for the footer render gate, with no footer.md — the generated
default footer link list.
`,
    "About.md": `---
title: About
uid: "ttf00202"
footer: true
---

# About
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": null,
  },
};

// A theme that takes two nav links out of moss's positioning, the way a booking
// bar does: one is pinned to the foot of the window, the last is put back into
// the flow.
export const TOUCH_TARGETS_NAV_THEME_GATE: ScratchSiteSpec = {
  name: "touch-targets-nav-theme-gate",
  files: {
    "index.md": `---
title: Nav Theme Touch Targets
uid: "ttn00300"
---

# Nav Theme Touch Targets
`,
    "Neighbourhood-Programmes.md": `---
title: Neighbourhood Programmes
uid: "ttn00301"
nav: true
order: 1
---

# Neighbourhood Programmes
`,
    "Community-Workshops.md": `---
title: Community Workshops
uid: "ttn00302"
nav: true
order: 2
---

# Community Workshops
`,
    "Volunteer-Opportunities.md": `---
title: Volunteer Opportunities
uid: "ttn00303"
nav: true
order: 3
---

# Volunteer Opportunities
`,
    "Annual-Reports-Archive.md": `---
title: Annual Reports Archive
uid: "ttn00304"
nav: true
order: 4
---

# Annual Reports Archive
`,
    "Visit-the-Garden.md": `---
title: Visit the Garden
uid: "ttn00305"
nav: true
order: 5
---

# Visit the Garden
`,
    "Book-a-Tour.md": `---
title: Book a Tour
uid: "ttn00306"
nav: true
order: 6
---

# Book a Tour
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `.nav-links a:nth-last-child(2) {
  position: fixed;
  inset: auto 12px 12px;
}

.nav-links a:last-child {
  position: static;
}
`,
  },
};

// ── Places explorer ───────────────────────────────────────────────────────
// Twelve located works spread across three countries, including one
// coincident pair (two real points in the same small area, ~1km apart) that
// can never separate by zooming — the ring gate's own subject. Dates are
// strictly descending so the cards gate can assert row order without a tie.
// Served by playwright/places-explorer-{boot,camera,ring,cards}.config.ts.
const PLACES_EXPLORER_COVER_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="200" height="140" viewBox="0 0 200 140"><rect width="200" height="140" fill="#6a8caf"/></svg>
`;

// Covers of other shapes, so a card row whose images keep their natural
// heights shows up: one tall, one wide.
const PLACES_EXPLORER_TALL_COVER_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="60" height="240" viewBox="0 0 60 240"><rect width="60" height="240" fill="#af8c6a"/></svg>
`;
const PLACES_EXPLORER_WIDE_COVER_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="60" viewBox="0 0 400 60"><rect width="400" height="60" fill="#8caf6a"/></svg>
`;

function placesExplorerWork(uid: string, title: string, location: string, date: string, cover = "cover.svg", byline = "Field notes", author?: string): string {
  const authorLine = author ? `\nauthor: "${author}"` : "";
  return `---
title: ${title}
uid: "${uid}"
location: "${location}"
date: ${date}${authorLine}
byline: "${byline}"
description: "A short note from ${title}."
cover: ${cover}
---

# ${title}

A short note from ${title}.
`;
}

/**
 * A located work with NO byline, cover, date or description — the sparse
 * shape `places_data.rs` omits those four keys from the wire for
 * (`#[serde(skip_serializing_if = ...)]`), which once crashed the
 * explorer's first render (`work.byline.length` on an `undefined` byline)
 * before any card painted. Exists so the boot gate below has a real work
 * this bug would have failed on, not a fixture only exercising the
 * fully-authored path every other `placesExplorerWork` entry takes.
 */
function placesExplorerSparseWork(uid: string, title: string, location: string): string {
  return `---
title: ${title}
uid: "${uid}"
location: "${location}"
---

# ${title}
`;
}

export const PLACES_EXPLORER_GATE: ScratchSiteSpec = {
  name: "places-explorer-gate",
  files: {
    "cover.svg": PLACES_EXPLORER_COVER_SVG,
    "cover-tall.svg": PLACES_EXPLORER_TALL_COVER_SVG,
    "cover-wide.svg": PLACES_EXPLORER_WIDE_COVER_SVG,
    "places/index.md": `---
title: Places
---

Every work this site locates, gathered on one map.
`,
    // A style:map embed (task 6, "the embed's own build side"): a non-root
    // place, so this figure gets the embed-hydration handshake rather than
    // the root's own in-place explorer upgrade.
    "lisbon-overview.md": `---
title: Lisbon overview
---

![[/places/lisbon/|style:map]]
`,
    // The hero (task 6, step 10): style:map with the existing \`screen\`
    // placement, as the page's first block — a dedicated page, not
    // places/index.md itself, so this gate never depends on whatever that
    // page's own heading does. Targets a sub-place (Lisbon), not the bare
    // namespace root: a root-targeted \`style:map\` embed resolves its
    // listing through the SAME folder-children selector an ordinary
    // folder embed uses (\`select_children_by_slug\`), which finds no
    // direct children for the bare root in this fixture (every located
    // work claims its OWN place key via \`also_in\`, never the namespace
    // root itself) — a pre-existing gap outside this task's scope, noted
    // in the report rather than fixed here.
    "hero.md": `---
title: World
---

![[/places/lisbon/|style:map|screen]]

The hero above is Lisbon's own map, full-bleed.
`,
    // One footnote anywhere makes the side-note stylesheet ship site-wide, and
    // with it body's `padding-right: var(--moss-sidenote-inset)` between 1216
    // and 1316px: the full-width map must still reach the window's right edge.
    "notes.md": `---
title: Notes
---

A claim with a source.[^1]

[^1]: The source.
`,
    "lisbon-walk.md": placesExplorerWork("pex001aa", "Lisbon Walk", "Lisbon", "2024-06-10", "cover.svg", "Photographs: Cy", "Ana"),
    "lisbon-harbor-light.md": placesExplorerWork("pex002bb", "Lisbon Harbor Light", "Lisbon Harbor", "2024-06-05", "cover-tall.svg"),
    "porto-steps.md": placesExplorerWork("pex003cc", "Porto Steps", "Porto", "2024-05-20", "cover-wide.svg"),
    "coimbra-library.md": placesExplorerWork("pex004dd", "Coimbra Library", "Coimbra", "2024-05-01"),
    "portugal-overview.md": placesExplorerWork("pex013mm", "Portugal Overview", "Portugal", "2024-07-01", "cover.svg", "Field notes", "Alexandria Papadopoulos Konstantinou"),
    "kyoto-garden.md": placesExplorerWork("pex005ee", "Kyoto Garden", "Kyoto", "2024-04-15"),
    "osaka-market.md": placesExplorerWork("pex006ff", "Osaka Market", "Osaka", "2024-04-01"),
    "tokyo-crossing.md": placesExplorerWork("pex007gg", "Tokyo Crossing", "Tokyo", "2024-03-10"),
    "nara-deer-park.md": placesExplorerWork("pex008hh", "Nara Deer Park", "Nara", "2024-02-20"),
    "lima-coastline.md": placesExplorerWork("pex009ii", "Lima Coastline", "Lima", "2024-01-15"),
    "cusco-terraces.md": placesExplorerWork("pex010jj", "Cusco Terraces", "Cusco", "2023-12-01"),
    "arequipa-volcano.md": placesExplorerWork("pex011kk", "Arequipa Volcano", "Arequipa", "2023-11-10"),
    "iquitos-river.md": placesExplorerWork("pex012ll", "Iquitos River", "Iquitos", "2023-10-01"),
    // Its own location, not a reuse of another work's: `places-explorer-ring.spec.ts`
    // relies on Lisbon's pair being the fixture's ONE coincident 2-count
    // cluster — reusing a located work's exact coordinates here would quietly
    // mint a second one.
    "faro-notes.md": placesExplorerSparseWork("pex014nn", "Faro Notes", "Faro"),
    // Two places far from every other work and a few tens of km apart: at the
    // article's own framing they sit closer than the cluster distance, and
    // still get one marker each.
    "fjord-crossing.md": `---
title: Fjord Crossing
uid: "pex015oo"
location:
  - "Bergen"
  - "Os"
date: 2023-09-01
description: "A short note from the fjords."
---

# Fjord Crossing

A short note from the fjords.
`,
    "tile-boundary-story.md": `---
title: Tile boundary story
uid: "pex016pp"
location:
  - "West Reach"
  - "East Reach"
date: 2023-08-01
---

# Tile boundary story

A short note with its two places on opposite sides of a regional-map tile boundary.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
locator = "align-right"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Bergen"]
lat = 60.3913
lng = 5.3221
precision = "city"

["Os"]
lat = 60.19
lng = 5.47
precision = "region"

["West Reach"]
lat = 25.0
lng = 119.5
precision = "city"

["East Reach"]
lat = 24.8
lng = 120.5
precision = "city"

["Lisbon"]
lat = 38.722
lng = -9.139
precision = "exact"

["Lisbon Harbor"]
lat = 38.715
lng = -9.145
precision = "exact"

["Portugal"]
lat = 37.0139
lng = -7.9303
precision = "country"

["Porto"]
lat = 41.1579
lng = -8.6291
precision = "city"
parent = "Portugal"

["Coimbra"]
lat = 40.2033
lng = -8.4103
precision = "city"
parent = "Portugal"

["Kyoto"]
lat = 35.0116
lng = 135.7681
precision = "city"

["Osaka"]
lat = 34.6937
lng = 135.5023
precision = "city"

["Tokyo"]
lat = 35.6762
lng = 139.6503
precision = "city"

["Nara"]
lat = 34.6851
lng = 135.8048
precision = "city"

["Lima"]
lat = -12.0464
lng = -77.0428
precision = "city"

["Cusco"]
lat = -13.5319
lng = -71.9675
precision = "city"

["Arequipa"]
lat = -16.4090
lng = -71.5375
precision = "city"

["Iquitos"]
lat = -3.7437
lng = -73.2516
precision = "city"

# Reykjavik's real coordinate under the "Faro" key, not Faro's own — a
# gazetteer edit elsewhere (the "Portugal" country entry above) landed
# almost exactly on Faro's real-world point, quietly minting a second
# coincident 2-count cluster the ring gate's own "ONE coincident pair"
# assumption did not expect. Keeping the real coordinate under this key
# again would only reintroduce that risk the moment some other entry
# nearby moves; a continent away is immune to it by construction.
["Faro"]
lat = 64.1466
lng = -21.9426
precision = "city"
`,
    ".moss/theme/style.css": null,
  },
};

// ── Places explorer labels ────────────────────────────────────────────────
// Two works, each placed at a REAL Natural Earth populated-place coordinate
// (confirmed against the embedded pack: Tokyo 35.687N 139.749E rank 0, Osaka
// 34.752N 135.458E rank 1) under its OWN gazetteer name. "Tokyo Shibuya"
// names the same city Natural Earth's own "Tokyo" label does (own-place
// rule: a sub-area name still counts as its city) — the positive case.
// "Namba District" sits at Osaka's own coordinate but names an unrelated
// place — the negative case the design calls out by name (a marker merely
// covering a label's point must drop it, never wear its name). The two
// points are ~400km apart, far enough that a camera centred on either one
// alone never has the other's marker anywhere near its own label's
// coincidence radius. Served by playwright/places-explorer-labels.config.ts.
export const PLACES_EXPLORER_LABELS_GATE: ScratchSiteSpec = {
  name: "places-explorer-labels-gate",
  files: {
    "cover.svg": PLACES_EXPLORER_COVER_SVG,
    "places/index.md": `---
title: Places
---

Every work this site locates, gathered on one map.
`,
    "tokyo-crossing.md": placesExplorerWork("pel001aa", "Tokyo Crossing", "Tokyo Shibuya", "2024-06-10"),
    "kawasaki-waterfront.md": placesExplorerWork("pel002bb", "Kawasaki Waterfront", "Namba District", "2024-05-01"),
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Tokyo Shibuya"]
lat = 35.687
lng = 139.749
precision = "exact"

["Namba District"]
lat = 34.752
lng = 135.458
precision = "exact"
`,
    ".moss/theme/style.css": null,
  },
};

// ── Places explorer: a realistic root ─────────────────────────────────────
// Four shapes a short, English, authored-root fixture (PLACES_EXPLORER_GATE
// above) never exercises, one richer site rather than four narrow ones (the
// standing "keep the number of fixture sites small" rule):
//   1. A SYNTHETIC root — no "places/index.md" anywhere, the places
//      namespace declared only in `.moss/config.toml` and reached only
//      through works' own `location:` fields.
//   2. Long, multi-link markdown bylines — several contributors, each a
//      `[Name](url)` link, the shape a real credits line is actually
//      authored in, not a bare string.
//   3. A three-level hierarchy (Japan -> Kansai -> Kyoto) whose MIDDLE rung
//      (Kansai, a region) has no work of its own — only Kyoto, a city
//      under it, does — and whose TOP rung (Japan) has no gazetteer row at
//      all, a name-only grouping level reachable solely by Kansai's own
//      `parent =` reference.
//   4. The whole site in zh-Hant, the language bucket the label layer's
//      CJK rung draws from. Tokyo and Osaka sit at their REAL Natural
//      Earth coordinates (confirmed against the embedded pack, same as
//      PLACES_EXPLORER_LABELS_GATE above) so the labels assertion exercises
//      the real pack, not a stub.
// Served by playwright/places-explorer-real.config.ts.
function placesExplorerRealWork(uid: string, title: string, location: string, date: string, bylineBlock: string, cover?: string): string {
  const coverLine = cover ? `\ncover: ${cover}` : "";
  return `---
title: ${title}
uid: "${uid}"
location: "${location}"
date: ${date}
byline: |
${bylineBlock}${coverLine}
---

# ${title}

A short note from ${title}.
`;
}

export const PLACES_EXPLORER_REAL_GATE: ScratchSiteSpec = {
  name: "places-explorer-real-gate",
  files: {
    "cover.svg": PLACES_EXPLORER_COVER_SVG,
    // A raster cover — `syntheticBusyImage` produces a real PNG, not an
    // SVG. Every other covered fixture in this file (PLACES_EXPLORER_GATE
    // included) uses an SVG cover, which `resolve_cover` always resolved
    // correctly: the raster `.webp`-guessing bug this fixture pins never
    // had a PNG/JPEG cover anywhere in the suite to fail on.
    "cover.png": syntheticBusyImage(200, 140),
    // No "places/index.md" — defect 1's own shape: the root is synthesized
    // from the term index alone.
    //
    // The title is long CJK text, not "Kyoto Garden" — the collapsed card's
    // two-line clamp needs a title that actually overflows it to pin the
    // clamp/unclamp split; a short English title never would have.
    "kyoto-garden.md": placesExplorerRealWork(
      "per001aa",
      "京都一座隱藏在竹林深處的古老庭園與其悠長的歷史故事",
      "Kyoto",
      "2024-04-15",
      "  作者　[阿潮](/people/a-chao/)\n  編輯　[蘇映川](/people/su-yingchuan/)\n  首發媒體　[遠聲媒體](https://example.org/a)\n",
      "cover.png",
    ),
    "tokyo-crossing.md": placesExplorerRealWork(
      "per002bb",
      "Tokyo Crossing",
      "Tokyo",
      "2024-04-01",
      "  作者　[周一](/people/zhou-yi/)\n",
    ),
    "osaka-market.md": placesExplorerRealWork(
      "per003cc",
      "Osaka Market",
      "Osaka",
      "2024-03-10",
      "  作者　[林二](/people/lin-er/)\n",
    ),
    // `footer: true` is this fixture's only footer-worthy content (no
    // footer.md, no RSS) — without it `strip_empty_footer` removes the
    // `<footer>` element outright, and the synthetic root's own "the map's
    // bottom edge meets the footer's top with no gap" gate (fix 1, design
    // decision 7) would have nothing to measure against. `nav: false`
    // keeps it out of the main nav — a bare top-level page there flips
    // `has_content_folders`, which changed `places/kyoto/`'s own breadcrumb
    // mode and broke an unrelated, pre-existing assertion the first time
    // this page was added without it.
    "about.md": `---
title: About
uid: "per004dd"
footer: true
nav: false
---

# About
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "zh-hant"

[terms.places]
type = "place"
fields = ["location"]
title = "地點"
`,
    ".moss/places.toml": `["Kyoto"]
lat = 35.0116
lng = 135.7681
precision = "city"
parent = "Kansai"

["Kansai"]
lat = 34.75
lng = 135.5
precision = "region"
parent = "Japan"

# Japan itself has NO row here — only Kansai's "parent = Japan" link names
# it. This is fix 2's own shape: a grouping level with no gazetteer entry
# at all, reachable solely by reference, which used to leave Kyoto/Kansai
# stuck at the top level instead of nested under it.

# Real Natural Earth populated-place coordinates (confirmed against the
# embedded pack — see PLACES_EXPLORER_LABELS_GATE above), own gazetteer
# names, no parent: the labels assertion needs real pack entries at these
# exact points to exist, not a fixture-only name.
["Tokyo"]
lat = 35.687
lng = 139.749
precision = "exact"

["Osaka"]
lat = 34.752
lng = 135.458
precision = "exact"
`,
    ".moss/theme/style.css": null,
  },
};

// ── Overlay text needs a panel, and a hero grows to fit it ───────────────────
// A real decoded image this time, not a hand-set `data-hero-tone` — the panel
// colour comes from `color_extract::panel_background`, which reads the
// image's own scan-cached dominant colour, so a probe page (a given
// attribute, no real pixels) would test nothing about the thing that can
// actually go wrong: a tint computed from the wrong image, or a panel too
// transparent to carry the text it sits on. `busy.png` is a black grid on
// yellow spanning every corner, so no crop finds calm ground for the text —
// the exact failure the panel exists to survive. The paragraph is long
// enough, and `mobile=overlay` narrow enough, to overflow the old fixed-height
// clipped frame; that overflow is the second defect this gate pins.
// Served by playwright/hero-overlay-legibility.config.ts.
export const HERO_OVERLAY_LEGIBILITY_GATE: ScratchSiteSpec = {
  name: "hero-overlay-legibility-gate",
  files: {
    "busy.png": syntheticBusyImage(1600, 900),
    "index.md": `---
title: Hero overlay legibility gate
uid: "hol00101"
---

:::hero {image=busy.png mobile=overlay}
# Overlay on a busy backdrop

This hero demonstrates why overlay text needs its own backing panel rather
than sitting directly on a photograph. A busy image carries drawn lines in
every corner, so no amount of careful cropping finds calm ground for the
words to rest on. The panel behind this paragraph is tinted from the image
itself, so it reads as part of the picture rather than a grey box dropped on
top of it, and it stays readable in both light and dark mode whatever the
photo beneath happens to be. The box beneath this text grows tall enough to
hold every line of it without clipping any of them off, however long the
paragraph runs or however narrow the column gets on a phone. Read more
about [the fix](https://example.com/hero-fix).
:::

Body text below the hero.
`,
    // A short overlay on an align=end hero: covers two things the long
    // overlay above can't. (1) The panel hugs its own content rather than
    // the hero's full height -- a long overlay's panel could still cover
    // most of the frame by genuinely NEEDING that much height for its
    // words, so only a short one proves the panel isn't stretching to fill
    // space it doesn't need. (2) align=end moves the panel to the
    // inline-end edge, for a subject the crop can't move out from under it.
    "align-end.md": `---
title: Hero align end gate
uid: "hol00102"
---

:::hero {image=busy.png align=end}
# Short heading

One line of overlay text.
:::

Body text below the hero.
`,
    // A centred overlay over an image with a free focus point: the panel
    // sits in the middle of the frame, and the crop keeps the named point.
    "align-center.md": `---
title: Hero align center gate
uid: "hol00104"
---

:::hero {align=center}
![[busy.png|focus:20%,62%]]
# Short heading

One line of overlay text.
:::

Body text below the hero.
`,
    // Image-only: no overlay text, so the scrim never paints at all (search
    // data-page="home" -- no, search ":has()" above) -- the ground truth
    // for "undarkened pixel" the align=end scrim-direction test compares
    // against, same image and same crop so only the scrim differs.
    "plain.md": `---
title: Hero plain gate
uid: "hol00103"
---

:::hero {image=busy.png}
:::

Body text below the hero.
`,
    ".moss/config.toml": CONFIG_TOML,
    // A full-bleed, opaque, body-level layer -- the shape a real theme's
    // background treatment takes. .moss-hero's grow-to-fit media sits at
    // z-index: -1 so it paints behind the hero's own (in-flow) overlay
    // text; without isolation: isolate on .moss-hero containing that,
    // -1 is relative to the WHOLE page, not just the hero, and this layer
    // (at the default stacking level, effectively 0) would paint over it.
    ".moss/theme/style.css": `body::before { content: ""; position: fixed; inset: 0; background: #fff; z-index: 0; }`,
  },
};

/**
 * A horizontal site whose places root holds exactly one work: a located home
 * page with a chapter and no cover. The initial frame has nothing to compare
 * the lone marker against, so it must still keep it clear of the card row and
 * the chip, and no card may open before a click. Served by
 * playwright/places-explorer-single.config.ts.
 */
export const PLACES_EXPLORER_SINGLE_GATE: ScratchSiteSpec = {
  name: "places-explorer-single-gate",
  files: {
    "places/index.md": `---
title: Places
---

Every work this site locates, gathered on one map.
`,
    "voyage/voyage.md": `---
title: The Long Voyage
uid: "pes001aa"
location: "Cambridge"
date: 2024-06-10
---

A work with chapters and no description of its own.
`,
    "voyage/first-chapter.md": `---
title: First Chapter
uid: "pes002bb"
---

The first chapter.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
locator = "align-right"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Cambridge"]
lat = 52.205
lng = 0.119
precision = "city"
`,
    ".moss/theme/style.css": null,
  },
};

/**
 * A vertical-typesetting site with a places explorer and one located page.
 * The map is a horizontal widget: under `[site] typesetting = "vertical"` the
 * explorer page's figure and the locator's hydrated embed page must still be
 * as wide as the window, and the embed's map must paint its whole box.
 * Served by playwright/places-explorer-vertical.config.ts.
 */
export const PLACES_EXPLORER_VERTICAL_GATE: ScratchSiteSpec = {
  name: "places-explorer-vertical-gate",
  files: {
    "places/index.md": `---
title: Places
---

Every work this site locates, gathered on one map.
`,
    "harbour.md": `---
title: Harbour Morning
uid: "pev001aa"
location: "Lisbon"
date: 2024-06-10
author: Ines Moreau
---

The ferry leaves before the light is fully up.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
locator = "align-right"
typesetting = "vertical"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Lisbon"]
lat = 38.722
lng = -9.139
precision = "exact"
`,
    ".moss/theme/style.css": null,
  },
};

/**
 * Site for the split-masthead row gate. Seven nav items make the link set
 * wider than a phone row, so at narrow widths the split's second row must
 * hold the links and the toggles together. The long site name forces the
 * split at the middle widths. `places/index.md` with a located place gives the
 * explorer root, whose header must match the other pages.
 */
export const NAV_SPLIT_ORDER_GATE: ScratchSiteSpec = {
  name: "nav-split-order-gate",
  files: {
    // `breadcrumb: true` is the site-wide enable; the archive pages below give
    // a three-crumb trail, long enough for the fold to engage at phone widths.
    "index.md": `---
title: Nav Split Order Gate Site With A Long Name
uid: "nso00101"
breadcrumb: true
---

# Nav Split Order Gate Site

Scratch site for the split-masthead row render gate.
`,
    "Essays.md": `---
title: Essays
uid: "nso00102"
nav: true
---

# Essays
`,
    "FieldNotes.md": `---
title: Field Notes
uid: "nso00103"
nav: true
---

# Field Notes
`,
    "Photographs.md": `---
title: Photographs
uid: "nso00104"
nav: true
---

# Photographs
`,
    "ReadingList.md": `---
title: Reading List
uid: "nso00105"
nav: true
---

# Reading List
`,
    "Archive.md": `---
title: Archive
uid: "nso00106"
nav: true
---

# Archive
`,
    "Contact.md": `---
title: Contact
uid: "nso00107"
nav: true
---

# Contact
`,
    "Colophon.md": `---
title: Colophon
uid: "nso00108"
nav: true
---

# Colophon
`,
    "archive/index.md": `---
title: An Archive Of Field Recordings
uid: "nso00301"
---

# An Archive Of Field Recordings
`,
    "archive/autumn/index.md": `---
title: Autumn Recordings From The Coast
uid: "nso00302"
---

# Autumn Recordings From The Coast
`,
    "archive/autumn/rain.md": `---
title: Rain On The Harbour Wall
uid: "nso00303"
---

# Rain On The Harbour Wall
`,
    "places/index.md": `---
title: Places
uid: "nso00201"
---

Every place this site names.
`,
    "kyoto.md": `---
title: Kyoto
uid: "nso00202"
location: Kyoto
---

# Kyoto

A located page, so the places root has a place to list.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"

[terms.places]
type = "place"
fields = ["location"]
title = "Places"
`,
    ".moss/places.toml": `["Kyoto"]
lat = 35.0116
lng = 135.7681
precision = "city"
`,
  },
};

/** The same site under `[site].header = "nav"`: no name in the masthead, the Home link first. */
export const NAV_SPLIT_ORDER_NAV_GATE: ScratchSiteSpec = {
  name: "nav-split-order-nav-gate",
  files: {
    ...NAV_SPLIT_ORDER_GATE.files,
    ".moss/config.toml": (NAV_SPLIT_ORDER_GATE.files[".moss/config.toml"] as string).replace('[site]\nlang = "en"\n', '[site]\nlang = "en"\nheader = "nav"\n'),
  },
};

/** A short plain name with three links: one row, the links ending a group gap before the toggles. */
export const NAV_SPLIT_ORDER_SHORT_GATE: ScratchSiteSpec = {
  name: "nav-split-order-short-gate",
  files: {
    "index.md": `---
title: Garden
uid: "nss00101"
---

# Garden
`,
    "Essays.md": `---
title: Essays
uid: "nss00102"
nav: true
---

# Essays
`,
    "Notes.md": `---
title: Notes
uid: "nss00103"
nav: true
---

# Notes
`,
    "About.md": `---
title: About
uid: "nss00104"
nav: true
---

# About
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
`,
  },
};

export const NAV_ONE_ROW_GATE: ScratchSiteSpec = {
  name: "nav-one-row-gate",
  files: {
    "index.md": `---
title: Hall
uid: "nor00101"
logo: assets/lockup.svg
---

# Hall

Scratch site for the one-row masthead render gate.
`,
    "assets/lockup.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="45" height="44" viewBox="0 0 45 44"><rect width="45" height="44" fill="#a11d1d"/></svg>`,
    "Work.md": `---
title: Work
uid: "nor00102"
nav: true
---

# Work
`,
    "About.md": `---
title: About
uid: "nor00103"
nav: true
---

# About
`,
    "Visit.md": `---
title: Visit
uid: "nor00104"
nav: true
---

# Visit
`,
    "Scroll.md": `---
title: Scroll
uid: "nor00105"
typesetting: vertical
---

# Scroll
`,
    "index.zh-hans.md": `---
title: 示例
uid: "nor00201"
---

# 示例
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
`,
  },
};

export const NAV_CURRENT_MARK_GATE: ScratchSiteSpec = {
  name: "nav-current-mark-gate",
  files: {
    "index.md": `---
title: Orchard
uid: "ncm00101"
---

# Orchard

Scratch site for the current-page nav mark render gate.
`,
    "Pears.md": `---
title: Pears
uid: "ncm00102"
nav: true
---

# Pears
`,
    "Plums.md": `---
title: Plums
uid: "ncm00103"
nav: true
---

# Plums
`,
    "Quinces.md": `---
title: Quinces
uid: "ncm00104"
nav: true
---

# Quinces
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
`,
  },
};

/** A short name and one link, so a short trail fits the 412px row and a long one does not. */
export const NAV_FIRST_PAINT_GATE: ScratchSiteSpec = {
  name: "nav-first-paint-gate",
  files: {
    "index.md": `---
title: Atlas
uid: "nfp00101"
breadcrumb: true
---

# Atlas
`,
    "About.md": `---
title: About
uid: "nfp00102"
nav: true
---

# About
`,
    "survey/index.md": `---
title: Harbours And Tides
uid: "nfp00201"
---

# Harbours And Tides
`,
    "survey/river/index.md": `---
title: The River Survey Field Notes
uid: "nfp00202"
---

# The River Survey Field Notes
`,
    "survey/river/fourth-volume.md": `---
title: The Fourth Volume Of The Survey
uid: "nfp00203"
---

# The Fourth Volume Of The Survey
`,
    "notes/index.md": `---
title: Notes
uid: "nfp00301"
---

# Notes
`,
    "notes/rain.md": `---
title: Rain
uid: "nfp00302"
---

# Rain
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
`,
  },
};

export const NAV_SPLIT_PACK_GATE: ScratchSiteSpec = {
  name: "nav-split-pack-gate",
  files: {
    "index.md": `---
title: Nav Split Pack Gate Site With An Exceptionally Long Name That Must Wrap Rather Than Clip
uid: "nso00101"
---

# Nav Split Order Gate Site

Scratch site for the split-masthead row render gate.
`,
    "Essays.md": `---
title: Essays
uid: "nso00102"
nav: true
---

# Essays
`,
    "FieldNotes.md": `---
title: Field Notes
uid: "nso00103"
nav: true
---

# Field Notes
`,
    "Photographs.md": `---
title: Photographs
uid: "nso00104"
nav: true
---

# Photographs
`,
    "places/index.md": `---
title: Places
uid: "nso00201"
---

Every place this site names.
`,
    "kyoto.md": `---
title: Kyoto
uid: "nso00202"
location: Kyoto
---

# Kyoto

A located page, so the places root has a place to list.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"

[terms.places]
type = "place"
fields = ["location"]
title = "Places"
`,
    ".moss/places.toml": `["Kyoto"]
lat = 35.0116
lng = 135.7681
precision = "city"
`,
  },
};

// A site name of long words beside a toggle of four languages: on a phone the
// room the toggles leave is narrower than the name's longest word.
const LONG_WORD_NAME_FILES = {
    "index.md": `---
title: Klang Buchsenhausen-Anrode
uid: "nso00401"
---

# Klang Buchsenhausen-Anrode

Scratch page for a long site name beside four languages.
`,
    "index.de.md": `---
title: Klang Buchsenhausen-Anrode
uid: "nso00402"
---

# Klang Buchsenhausen-Anrode

Scratch page for a long site name beside four languages.
`,
    "index.zh-hans.md": `---
title: Klang Buchsenhausen-Anrode
uid: "nso00403"
---

# Klang Buchsenhausen-Anrode

Scratch page for a long site name beside four languages.
`,
    "index.zh-hant.md": `---
title: Klang Buchsenhausen-Anrode
uid: "nso00404"
---

# Klang Buchsenhausen-Anrode

Scratch page for a long site name beside four languages.
`,
    "Essays.md": `---
title: Essays
uid: "nso00405"
nav: true
---

# Essays
`,
    "Photographs.md": `---
title: Photographs
uid: "nso00406"
nav: true
---

# Photographs
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
search = true
`,
};

export const LONG_WORD_NAME_GATE: ScratchSiteSpec = {
  name: "long-word-name-gate",
  files: { ...LONG_WORD_NAME_FILES, ".moss/theme/style.css": null },
};

// A stylesheet of its own takes the masthead off the float and onto the measured split.
export const LONG_WORD_NAME_THEMED_GATE: ScratchSiteSpec = {
  name: "long-word-name-themed-gate",
  files: {
    ...LONG_WORD_NAME_FILES,
    ".moss/theme/style.css": `.site-name { font: 800 22px/1.1 Helvetica, Arial, sans-serif; }
`,
  },
};

// ── Hero captions stack with the hero content ────────────────────────────────
// A multi-slide hero's captions and its overlay content (a link) used to be
// two absolutely-placed boxes at the same bottom corner, drawn on top of each
// other unless `align=end` pushed the content aside. Whether they overlap is a
// painted-layout question. A function for the same reason as videoEmbedShapeGate:
// ffmpeg is only needed by the config that builds this site.
// Served by playwright/hero-caption-stack.config.ts.
export function heroCaptionStackGate(): ScratchSiteSpec {
  const hero = (opts: string) => `---
title: Stack
uid: "hcs00001"
---

:::hero {${opts}}
![[a.mp4|*Title one* · Venue · 2018]]
![[b.mp4|*Title two* · Venue · 2025]]
[See the work →](/work/)
:::

Body text.
`;
  return {
    name: "hero-caption-stack-gate",
    files: {
      "a.mp4": syntheticTestClip(640, 360),
      "b.mp4": syntheticTestClip(640, 360),
      "end.md": hero("header=over align=end mobile=overlay"),
      "start.md": hero("header=over mobile=overlay"),
      "stacked.md": hero("header=over"),
      "c.mp4": syntheticTestClip(640, 360),
      "three.md": `---
title: Three
uid: "hcs00004"
---

:::hero {header=over mobile=overlay}
![[a.mp4|*Title one* · Venue · 2018]]
![[b.mp4|*Title two* · Venue · 2025]]
![[c.mp4|*Title three* · Venue · 2026]]
[See the work →](/work/)
:::

Body text.
`,
      "s1.svg": HERO_LANDSCAPE_SVG,
      "s2.svg": HERO_LANDSCAPE_SVG,
      "images.md": `---
title: Images
uid: "hcs00003"
---

:::hero {header=over align=end mobile=overlay}
![[s1.svg|One]]
![[s2.svg|Two]]
[See the work →](/work/)
:::

Body text.
`,
      "work.md": `---\ntitle: Work\nuid: "hcs00002"\n---\n\nWork.\n`,
      ".moss/config.toml": CONFIG_TOML,
      ".moss/theme/style.css": null,
    },
  };
}

// ── Theme floor hooks ────────────────────────────────────────────────────────
// A theme that states its design with tokens alone: a coloured header band with
// its own link colour, and plain cards on the page. Nothing here is a class
// selector, so the pages show what moss does with the tokens. The home page is
// only its opening hero (nothing listed under it: the other pages are
// `listed: false`), and `about` joins the footer so there is a footer to
// measure the gap to. Served by playwright/theme-floor-hooks.config.ts.
export const THEME_FLOOR_HOOKS_GATE: ScratchSiteSpec = {
  name: "theme-floor-hooks-gate",
  files: {
    "poster.png": POSTER_PNG,
    "index.md": `---
title: Home
uid: "tfh00001"
---

:::hero
![](/poster.png)

Overlay words
:::
`,
    "about.md": `---
title: About
uid: "tfh00002"
listed: false
footer: true
---

## First

${EIGHTY_WORDS}

## Second

${EIGHTY_WORDS}
`,
    "over.md": `---
title: Over
uid: "tfh00003"
listed: false
---

:::hero {header=over}
![](/poster.png)

Overlay words
:::

Body text.
`,
    "one.md": `---
title: One
uid: "tfh00004"
listed: false
cover: /poster.png
description: A short line.
---

Body.
`,
    "cards.md": `---
title: Cards
uid: "tfh00005"
listed: false
---

:::grid 1
[[one]]
:::
`,
    "footer.md": `## Contact

[Write to us](https://example.com/hello)

---

Small print.

---

More small print.
`,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": `:root {
  --moss-footer-bg: rgb(20, 20, 20);
  --moss-footer-ink: rgb(240, 240, 240);
  --moss-footer-rule: rgb(90, 90, 90);
  --moss-header-bg: rgb(200, 0, 0);
  --moss-header-ink: rgb(0, 0, 255);
  --moss-header-rule: transparent;
  --moss-cover-color: transparent;
  --moss-cover-ink: var(--moss-color-text);
}
`,
  },
};

// ── Short hero clips sharpen, and idle ones do not load ──────────────────────
// Two 12 s 1280x720 clips in an all-video hero. Whether the playing clip climbs
// the ladder, and whether the second clip's media requests wait for its turn,
// are facts about a real hls.js player on a real network stack. Served by
// playwright/hls-short-clip.config.ts. A function for the same reason as
// `videoEmbedShapeGate`: it shells out to ffmpeg.
// At 12 s both clips stay above VIDEO_LADDER_MIN_BYTES after conversion, which
// shrinks a clip further the more threads the encoder gets.
export function hlsShortClipGate(): ScratchSiteSpec {
  return {
    name: "hls-short-clip-gate",
    files: {
      "a.mp4": syntheticTestClip(1280, 720, { seconds: 12, source: "testsrc2", rich: true }),
      "b.mp4": syntheticTestClip(1280, 720, { seconds: 12, source: "testsrc", rich: true }),
      "index.md": `---
title: Short clips
uid: "hsc00101"
---

:::hero
![[a.mp4]]
![[b.mp4]]
# Two clips
:::

Body text.
`,
      ".moss/config.toml": CONFIG_TOML,
      ".moss/theme/style.css": null,
    },
  };
}

// ── The footer's end space: a hidden colophon keeps it, a visible one closes the footer ──
// Two sites that differ only in the theme rule `.moss-colophon { display: none }`,
// and one whose colophon carries a credit.
// Served by playwright/footer-end-space.config.ts.
const footerEndSpaceFiles = {
  "index.md": `---
title: Footer end space
uid: "fes00101"
---

# Footer end space

Body text.
`,
  "footer.md": `Written by [an editor](/editor) for this scratch site.
`,
  ".moss/config.toml": CONFIG_TOML,
};

export const FOOTER_END_SPACE_HIDDEN: ScratchSiteSpec = {
  name: "footer-end-space-hidden-gate",
  files: {
    ...footerEndSpaceFiles,
    ".moss/theme/style.css": `.moss-colophon { display: none; }
`,
  },
};

export const FOOTER_END_SPACE_DEFAULT: ScratchSiteSpec = {
  name: "footer-end-space-default-gate",
  files: { ...footerEndSpaceFiles, ".moss/theme/style.css": null },
};

// A credit keeps the colophon on a row of its own, where it closes the footer.
export const FOOTER_END_SPACE_CREDIT: ScratchSiteSpec = {
  name: "footer-end-space-credit-gate",
  files: {
    ...footerEndSpaceFiles,
    ".moss/config.toml": `${CONFIG_TOML}credit = "Designed by [Example Studio](https://example.org)"\n`,
    ".moss/theme/style.css": null,
  },
};

// ── The mark on the footer's line: moss's mark sits on the row of the footer's words ──
// Four footers: links on one side, links at both ends (a theme sets the
// paragraph's two halves in the row's outer columns, as the guide shows), a
// last line long enough to reach the middle, and a vertical page. Served by
// playwright/footer-mark-row.config.ts.
const footerMarkRowPage = `---
title: Footer mark row
uid: "fmr00101"
---

# Footer mark row

Body text.
`;

const footerMarkRowSite = (name: string, footer: string, theme: string | null = null): ScratchSiteSpec => ({
  name: `footer-mark-row-${name}-gate`,
  files: {
    "index.md": footerMarkRowPage,
    ".moss/config.toml": CONFIG_TOML,
    ".moss/theme/style.css": theme,
    "footer.md": footer,
  },
});

export const FOOTER_MARK_ROW_ONE_SIDE = footerMarkRowSite("one-side", "[Help](/help) · [Privacy](/privacy)\n");
export const FOOTER_MARK_ROW_BOTH_SIDES = footerMarkRowSite(
  "both-sides",
  '<p><span><a href="/help">Help</a> <a href="/privacy">Privacy</a></span> <span><a href="/studio">Studio</a> 2026</span></p>\n',
  `footer.container > p { display: contents; }
footer.container > p > span:first-child { grid-column: 1; }
footer.container > p > span:last-child { grid-column: 3; justify-self: end; }
`,
);
export const FOOTER_MARK_ROW_LONG = footerMarkRowSite("long", "Written and edited by the people of a small press, set in their own type, printed on their own paper, and published from their own folder.\n");
const footerMarkRowVertical = footerMarkRowSite("vertical", "本刊由編輯部製作\n");
export const FOOTER_MARK_ROW_VERTICAL: ScratchSiteSpec = {
  ...footerMarkRowVertical,
  files: {
    ...footerMarkRowVertical.files,
    "index.md": footerMarkRowPage.replace("---\n\n", "typesetting: vertical\n---\n\n"),
  },
};

// ── The colophon's credit line: it wraps, never overflows, and the mark sits on the text's baseline ──
// Two sites that differ only in `[site].credit`: a short one that fits the mark's
// line on a phone, and 40 capital Ws with no break in them. Served by
// playwright/colophon-credit.config.ts.
const colophonCreditFiles = {
  "index.md": `---
title: Colophon credit
uid: "ccr00101"
---

# Colophon credit

Body text.
`,
  "footer.md": `Written by [an editor](/editor) for this scratch site.
`,
};

export const COLOPHON_CREDIT_SHORT: ScratchSiteSpec = {
  name: "colophon-credit-short-gate",
  files: {
    ...colophonCreditFiles,
    ".moss/config.toml": `${CONFIG_TOML}credit = "Designed by [Example Studio](https://example.org)"\n`,
  },
};

export const COLOPHON_CREDIT_LONG: ScratchSiteSpec = {
  name: "colophon-credit-long-gate",
  files: {
    ...colophonCreditFiles,
    ".moss/config.toml": `${CONFIG_TOML}credit = "${"W".repeat(40)}"\n`,
  },
};

// A theme that paints the footer as a night band: the mark, reached for, takes
// the footer's ink rather than the light page's black.
export const COLOPHON_CREDIT_BAND: ScratchSiteSpec = {
  name: "colophon-credit-band-gate",
  files: {
    ...colophonCreditFiles,
    ".moss/config.toml": `${CONFIG_TOML}credit = "Designed by [Example Studio](https://example.org)"\n`,
    ".moss/theme/style.css": `:root { --moss-footer-bg: #0b1026; --moss-footer-ink: #e8ecf8; }\n`,
  },
};

// ── Facts list: hangs in the right margin only where it fits ──
// Two sites that differ only in the theme rule that widens the content
// column. Served by playwright/facts-margin.config.ts.
const factsMarginFiles = {
  "court.md": `---
title: Example Court
architect: Anna Weber
scope: Nine floors of flats above a covered market hall
photographer: Lena Marsh
reference: REF-2026-NINE-FLOORS-0000000000000000000000000000000000000000-ABCDEFGHIJKLMNOPQRSTUVWXYZ
---

# Example Court

Body text.
`,
  ".moss/config.toml": `${CONFIG_TOML}
[fields.architect]
type = "text"
place = "facts"
label = "Principal architect of record for the whole scheme"

[fields.scope]
type = "text"
place = "facts"
label = "Scope"

[fields.photographer]
type = "text"
place = "facts"
label = "Photographer"

[fields.reference]
type = "text"
place = "facts"
label = "Reference"
`,
};

export const FACTS_MARGIN_WIDENED: ScratchSiteSpec = {
  name: "facts-margin-widened-gate",
  files: {
    ...factsMarginFiles,
    ".moss/theme/style.css": `:root { --moss-content-width: 72rem; }
`,
  },
};

export const FACTS_MARGIN_DEFAULT: ScratchSiteSpec = {
  name: "facts-margin-default-gate",
  files: { ...factsMarginFiles, ".moss/theme/style.css": null },
};

// A hero drawn from the first upcoming event of a folder, with its own picture,
// caption and words as the fallback once the event has ended. The event is far
// in the future so the build always draws it; the spec moves the browser's
// clock to test what a visitor sees after the end. Served by
// playwright/hero-from.config.ts.
export const HERO_FROM_GATE: ScratchSiteSpec = {
  name: "hero-from-gate",
  files: {
    "cover.svg": HERO_PORTRAIT_SVG,
    "index.md": `---
title: Example Company
uid: "hfg00101"
---

:::hero {from="shows/|when:upcoming" image=cover.svg caption="Cover: Example Hall (photo: A. Photographer)"}
# Between seasons
:::

Text below.
`,
    "over.md": `---
title: Over Company
uid: "hfg00104"
---

:::hero {from="shows/|when:upcoming" image=cover.svg header=over}
# Between seasons
:::

Text below.
`,
    "shows/index.md": `---
title: Shows
uid: "hfg00102"
children: false
---
`,
    "shows/example-show.md": `---
title: Example Show
uid: "hfg00103"
start: 2099-03-01 19:30
end: 2099-03-01 21:30
location: Example Hall
description: A play about bridges.
---

Body.
`,
    "shows/late-show.md": `---
title: Late Show
uid: "hfg00105"
start: 2099-04-01 19:30
end: 2099-04-01 21:30
tickets: https://example.test/tickets
---

Body.
`,
    "listing.md": `---
title: Listing
uid: "hfg00106"
---

![[shows/|style:summary]]
`,
  },
  siteUrl: "https://example.test",
};

/** Three collages (4, 7 with one passage tile, 9 tiles) of pictures with mixed proportions. */
const COLLAGE_PASSAGE = `A passage set as type fills its tile. It carries on past what one small tile can show at its least height, so its row grows to fit it rather than cutting it off.`;

const COLLAGE_LONG_CREDIT = `A long credit line that names the photographer, the archive, the year and the licence, so it runs to three lines in a narrow tile.`;

const COLLAGE_SHORT_QUOTE = "Communication is health; communication is truth; communication is happiness, the uncharacteristically humane kind.";
const COLLAGE_LONG_QUOTE =
  "There is no desire more natural than the desire for knowledge. We try every means that can bring us to it; when reason fails us, we make use of experience, which is a weaker and less worthy means, but truth is so great a thing that we ought not to disdain any channel that leads us to it.";

function collageBody(count: number, passageAt?: number): string {
  return Array.from({ length: count }, (_, i) =>
    i === passageAt
      ? `::: {.passage}\n${COLLAGE_PASSAGE}\n:::`
      : `![Picture ${i + 1}](t${i + 1}.svg)\n*Credit for picture ${i + 1}.*`,
  ).join("\n+++\n");
}

// Pictures and quotes together; the third tile is a short quote with long words in a narrow tile.
const COLLAGE_MIXED = `:::grid {collage}
[![The harbour at dawn|focus:20%,70%](../t1.svg)](/upright/)
*__Harbour at dawn__ 1890 · City Museum · Public domain*
+++
![Title page of the first edition|contain](../poster.png)
*__Title page__ 1855 · Public domain*
+++
> ${COLLAGE_SHORT_QUOTE}

*[Montaigne, 1924](https://example.org/essays/)*
+++
![Picture 4](../t4.svg)
*__A long title for a small tile__ 1902 · Harbour Archive · [Public domain](https://example.org/pd)*
+++
![Picture 5](../t5.svg)
*__A lighthouse keeper's long winter correspondence with the harbour board__ 1910 · Harbour Archive*
+++
![Picture 6](../t6.svg)
*__Anticonstitutional__ 1911 · Example Archive · Public domain*
+++
![Picture 7](../t7.svg)
*__Tall again__ 1912*
+++
> ${COLLAGE_LONG_QUOTE}

*Essays, book three*
+++
![Picture 9](../t9.svg)
*__Nine__ 1913*
:::
`;

export const COLLAGE_GATE: ScratchSiteSpec = {
  name: "collage-gate",
  files: {
    "white.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400" viewBox="0 0 600 400"><rect width="600" height="400" fill="#fff"/></svg>
`,
    "vertical/index.md": `---
title: Vertical Collage
uid: "clg00110"
typesetting: vertical
---

:::grid {collage}
${collageBody(5, 2).replace("![Picture 4](t4.svg)\n*Credit for picture 4.*", `> ${COLLAGE_LONG_QUOTE}\n\n*Essays, book three*`)}
:::
`,
    "t1.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400" viewBox="0 0 600 400"><rect width="600" height="400" fill="#4a7"/></svg>
`,
    "t2.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="600" viewBox="0 0 400 600"><rect width="400" height="600" fill="#a47"/></svg>
`,
    "t3.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="500" height="500" viewBox="0 0 500 500"><rect width="500" height="500" fill="#47a"/></svg>
`,
    "t4.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="800" height="300" viewBox="0 0 800 300"><rect width="800" height="300" fill="#a74"/></svg>
`,
    "t5.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="500" viewBox="0 0 300 500"><rect width="300" height="500" fill="#7a4"/></svg>
`,
    "t6.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400" viewBox="0 0 600 400"><rect width="600" height="400" fill="#74a"/></svg>
`,
    "t7.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="600" viewBox="0 0 400 600"><rect width="400" height="600" fill="#aa4"/></svg>
`,
    "t8.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="500" height="500" viewBox="0 0 500 500"><rect width="500" height="500" fill="#4aa"/></svg>
`,
    "t9.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="800" height="300" viewBox="0 0 800 300"><rect width="800" height="300" fill="#a4a"/></svg>
`,
    "index.md": `---
title: Collage
uid: "clg00101"
---

# Collage

${[3, 4, 5, 6, 7, 8, 9]
  .map(
    (n) => `## ${n} tiles

:::grid {collage}
${n === 5 ? collageBody(5).replace("![Picture 3](t3.svg)\n*Credit for picture 3.*", "![White](white.svg)\n*" + COLLAGE_LONG_CREDIT + "*") : collageBody(n)}
:::`,
  )
  .join("\n\n")}
`,
    "mixed/index.md": `---
title: Mixed Collage
uid: "clg00120"
---

# Mixed

${COLLAGE_MIXED}
A quote in a plain grid:

:::grid 2
> ${COLLAGE_SHORT_QUOTE}

*Montaigne, 1924*
+++
A cell of plain text beside it.
:::
`,
    // The same collage on a full-width page, where a span-2 tile is as wide as on a real index page.
    "full/index.md": `---
title: Full-width Collage
uid: "clg00140"
content_width: full
---

# Full width

${COLLAGE_MIXED}`,
    // Two quotes among pictures, on a default-width page: the tablet widths where a tile is narrow.
    "pair/index.md": `---
title: Two Quotes
uid: "clg00180"
---

# Two quotes

:::grid {collage}
![Picture 1](../t1.svg)
*Credit for picture 1.*
+++
![Picture 2](../t2.svg)
*Credit for picture 2.*
+++
> ${COLLAGE_SHORT_QUOTE}

*Montaigne, 1924*
+++
![Picture 4](../t4.svg)
*Credit for picture 4.*
+++
![Picture 5](../t5.svg)
*Credit for picture 5.*
+++
> ${COLLAGE_LONG_QUOTE}

*Essays, book three*
+++
![Picture 7](../t7.svg)
*Credit for picture 7.*
:::
`,
    // Cards holding a word with no break point, and a link in a list: nothing may widen the page.
    "cards/index.md": `---
title: Cards
uid: "clg00150"
---

# Cards

:::grid 2
[https://example.org/a/very/long/address/with/no/break/points/at/all/that/runs/past/any/phone/screen/width/1234567890](https://example.org/a/very/long/address/with/no/break/points/at/all/that/runs/past/any/phone/screen/widt)
+++
A short card.
:::

:::grid 2
## Card title
https://example.org/a/very/long/address/with/no/break/points/at/all/that/runs/past/any/phone/screen/width/1234567890
+++
Other
:::

:::grid 1
https://example.org/a/very/long/address/with/no/break/points/at/all/that/runs/past/any/phone/screen/width/1234567890
:::

- [![](../t1.svg) An item with a picture in a link](/mixed/)
`,
    // A theme that sets only the phone gutter, gives the section headings a face
    // and gives one page's running text a reading face apart from the body's.
    ".moss/theme/style.css": `:root:has(body[data-path="/narrow-note/"]) { --moss-container-padding-narrow: 1rem; }
body[data-path="/narrow-note/"] { --moss-font-section: ui-monospace, monospace; }
body[data-path="/reading-face/"] { --moss-font-reading: ui-monospace, monospace; }
body[data-path="/body-face/"] { font-family: "Body Probe", fantasy; }
body[data-path="/reading-stream/"] { --moss-font-reading: ui-monospace, monospace; }
body[data-path="/body-stream/"] { font-family: "Body Probe", fantasy; }
`,
    // A stream of one page drawn whole and one row (a page that lists a folder).
    "reading-stream.md": `---
title: Reading Stream
uid: "clg00167"
---

![[stream-face/|style:stream]]
`,
    "body-stream.md": `---
title: Body Stream
uid: "clg00168"
---

![[stream-face/|style:stream]]
`,
    "stream-face/2026-01-02 0910.md": `The tide turns at noon.
`,
    "stream-face/2026-01-03 0910.md": `Lists the mixed notes.

![[mixed/]]
`,
    // A theme that sets the body's face directly rather than through a token.
    "body-face.md": `---
title: Body Face
uid: "clg00166"
date: 2026-01-02
---

The river bends twice.

:::grid 2
[[narrow-note]]
+++
[[mixed/index]]
:::
`,
    "reading-face.md": `---
title: Reading Face
uid: "clg00165"
date: 2026-01-02
byline: "Field notes"
---

The path climbs through birch.

:::grid 2
[[narrow-note]]
+++
[[mixed/index]]
:::

:::buttons
[Read the notes](/narrow-note/)
:::
`,
    "narrow-note.md": `---
title: Narrow
uid: "clg00160"
---

## A section

Text.
`,
    // A full-width page that keeps a lane for its contents list: the page column is
    // `min(1200px, 100cqi - 2 * lane)`, which a tile must not read against itself.
    "contents-full/index.md": `---
title: Full-width Collage With Contents
uid: "clg00170"
content_width: full
contents: pictures
---

# Quotes

## One

:::grid {collage}
![Picture 1](t1.svg)
*Credit for picture 1.*
+++
> ${COLLAGE_SHORT_QUOTE}

*Montaigne, 1924*
+++
> ${COLLAGE_LONG_QUOTE}

*Essays, book three*
:::
`,
    // A raster poster: the build reads a picture's pixel size from raster files only.
    "poster.png": Buffer.from("iVBORw0KGgoAAAANSUhEUgAAACgAAAA8CAIAAACb22+3AAAAOElEQVR42u3NQQkAAAgEsEtnEtOZ0hgiDPZfpvpExGKxWCwWi8VisVgsFovFYrFYLBaLxWLxp3gBxqJ0NeApenkAAAAASUVORK5CYII=", "base64"),
    // A quote of two paragraphs, to measure the blockquote's outer margins and the gap between its paragraphs.
    "paras/index.md": `---
title: Two-paragraph Quote
uid: "clg00150"
content_width: full
---

# Paragraphs

:::grid {collage}
![Picture 1](../t1.svg)
*Credit 1.*
+++
> The first paragraph of a quote that runs on for a little while.
>
> The second paragraph, which closes it.

*Essays, book one*
+++
![Picture 3](../t3.svg)
*Credit 3.*
:::
`,
    // An ordinary grid whose last part is a fenced div wrapping one paragraph.
    "parts/index.md": `---
title: Card Parts
uid: "clg00160"
---

# Parts

:::grid 2
### First

::: {.note}
A wrapped paragraph.
:::
+++
### Second

::: {.note}
Another wrapped paragraph.
:::
:::
`,
    "upright/index.md": `---
title: Upright Collage
uid: "clg00130"
---

# Upright

:::grid {collage}
![A poster](../poster.png)
*__Poster__ 1920*
+++
![Picture 4](../t4.svg)
*Credit 4.*
+++
![Picture 6](../t6.svg)
*Credit 6.*
+++
![Picture 9](../t9.svg)
*Credit 9.*
:::
`,
  },
};

// ── WCAG 2.1 AA over built output ──
// One page of every surface whose accessibility only shows in a real engine:
// each callout type's tinted band, a code block wider than a phone, a framed
// page, a 3D model, a language switch, a latest-items sidebar, covered cards,
// a link inside a footer sentence, and a note with comments and text to
// select. Served by playwright/wcag-output.config.ts.
const CALLOUT_TYPES = ["note", "info", "tip", "warning", "caution", "important", "danger", "success", "question", "failure", "bug", "abstract", "todo", "example", "quote", "pending"];
export const WCAG_OUTPUT: ScratchSiteSpec = {
  name: "wcag-output-gate",
  files: {
    // Comments with a server address, so the form renders live; the spec
    // stands in for the server.
    // Selection tools on, so the popover's Share, Comment and Copy are audited.
    ".moss/config.toml": `${CONFIG_TOML}selection_tools = true

[services.comments]
enabled = true
server_url = "https://comments.example.test"
`,
    ".moss/data/social/comment.json": JSON.stringify({
      schemaVersion: "1",
      articles: {
        wcag0004: {
          comments: [
            { id: "7", source: "artalk", content: "<p>A first comment.</p>", createdAt: "2026-01-04T10:00:00Z", author: { displayName: "Ana" } },
            { id: "8", source: "artalk", content: "<p>A reply to it.</p>", createdAt: "2026-01-05T10:00:00Z", author: { displayName: "Ben" }, replyToId: "7" },
          ],
        },
      },
    }),
    "index.md": `---
title: Field Notes
uid: "wcag0001"
sidebar: "[[Notes]]"
---

# Field Notes

A scratch site for the accessibility gate.

${CALLOUT_TYPES.map((t) => `> [!${t}]\n> A ${t} callout.`).join("\n\n")}

\`\`\`python
print("a line long enough that a phone has to scroll it sideways to read the whole of it")
\`\`\`

![[widget.html]]

![[model.glb]]
`,
    // The element lays itself out at 300px whatever the file holds.
    "model.glb": "placeholder 3D model",
    "index.zh-hans.md": `---
title: 田野笔记
uid: "wcag0002"
---

# 田野笔记

无障碍检查的测试站点。
`,
    "widget.html": `<!doctype html><html lang="en"><head><title>Widget</title></head><body><p>A framed page.</p></body></html>`,
    // Covered cards: their meta and description lines sit on the cover's
    // colour. A pale one is darkened only until white reaches 4.5:1 — the
    // band where any fade of that white falls short.
    "cover.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="200" height="140"><rect width="200" height="140" fill="#e2c48a"/></svg>`,
    "Notes/index.md": `---
title: Notes
uid: "wcag0003"
children_style: grid
---

# Notes
`,
    "Notes/first.md": `---
title: The first note
date: 2026-01-02
uid: "wcag0004"
cover: "../cover.svg|color=#e2c48a"
description: What the first note is about.
---

# The first note

A sentence long enough to select a phrase from with the keyboard.
`,
    "Notes/second.md": `---
title: The second note
date: 2026-01-03
uid: "wcag0005"
cover: "../cover.svg|color=#e2c48a"
description: What the second note is about.
---

# The second note

Body.
`,
    "footer.md": `Written by [an editor](/notes/) for this scratch site.
`,
    // The reorder-invariance gate moves the sections of these two pages; the
    // audit above does not read them. One page holds every core block kind;
    // the other opens with a band that the page title hides above.
    "blocks.md": `---
title: Blocks
uid: "wcag0006"
---

An opening line that leads the page.

A second line of the preamble, long enough to wrap on a phone screen at least once.

## Lists and quotes

- One
- Two

1. First
2. Second

> A quoted line.

### A smaller heading

Text under it.

## Table and code

| Name | Count |
|------|-------|
| Alpha | 1 |

\`\`\`js
const x = 1;
\`\`\`

## Pictures and grids

![A cover](cover.svg)

:::grid 2
Left cell text.
+++
Right cell text.
:::

---

## Callouts and buttons

> [!note]
> A note callout.

:::buttons
[Read the notes](/notes/)
[Write to us](/notes/first/)
:::

[First note](/notes/first/)
[Second note](/notes/second/)

A closing line with a footnote.[^1]

[^1]: The footnote.
`,
    "band.md": `---
title: Band
uid: "wcag0007"
---

::: {screen header=over}
![A cover](cover.svg)
:::

The line under the band.

## After the band

Text of the section.
`,
  },
};

const LEAD_TILE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400" viewBox="0 0 600 400"><rect width="600" height="400" fill="#4a7"/></svg>
`;

// Short posts drawn whole by `style:stream`, on a home (one post, then the More
// link) and on their folder's own page. Served by playwright/stream-listing.config.ts.
export const STREAM_LISTING_GATE: ScratchSiteSpec = {
  name: "stream-listing-gate",
  files: {
    "index.md": `---
title: Stream Listing
uid: "strm0001"
children: false
---

## Notes

![[notes/|style:stream,limit:1]]
`,
    "notes/index.md": `---
title: Notes
uid: "strm0010"
children_style: stream
content_width: wide
---
`,
    "notes/2026-01-02 0910.md": "A first short post, a sentence or two long.\n",
    "notes/2026-01-03 1200.md": "A second short post.\n\nWith a second paragraph.\n",
    "notes/2026-01-04 0800.md": "The newest short post.\n",
    // Five parts, so the listing folds the middle two; each page draws the rest above and below it.
    "threads/index.md": `---
title: Threads
uid: "strm0020"
children_style: stream
---
`,
    "threads/2026-02-01 0800.md": "The tide came in early, and the ferry waited at the north quay for a crew that was still asleep.\n",
    "threads/2026-02-02 0800.md": `---
in_reply_to: "[[2026-02-01 0800]]"
---

By nine the quay was full of bicycles.
`,
    "threads/2026-02-03 0800.md": `---
title: The third crossing
in_reply_to: "[[2026-02-02 0800]]"
---

The third crossing ran half empty, and the gulls followed it all the way over.
`,
    "threads/2026-02-04 0800.md": `---
in_reply_to: "[[2026-02-03 0800]]"
---

The kettle on board boiled dry somewhere past the buoy.
`,
    "threads/2026-02-05 0800.md": `---
in_reply_to: "[[2026-02-04 0800]]"
---

Last boat back. Nobody waited for it.
`,
    "threads/2026-02-10 0800.md": "A note in no thread.\n",
  },
};

// A folder drawn with `children_style: lead`: a first item with a picture and
// three more. Served by playwright/lead-listing.config.ts.
export const LEAD_LISTING_GATE: ScratchSiteSpec = {
  name: "lead-listing-gate",
  files: {
    "tile.svg": LEAD_TILE_SVG,
    "index.md": `---
title: Lead Listing
uid: "lead0001"
---

Welcome.
`,
    "notes/index.md": `---
title: Notes
uid: "lead0010"
children_style: lead
children_group: none
children_limit: 4
content_width: wide
---

Notes.
`,
    "notes/one.md": `---
title: The harbour in winter
uid: "lead0011"
date: 2026-04-01
cover: tile.svg
description: "The ferries stopped running before the first snow, and the pier went quiet. The fishermen moved their boats to the inner basin, the café by the ticket office put its chairs away, and for three months the only sound at the end of the breakwater was the wind turning the weather vane on the harbour master's roof, back and forth, all night."
---

The ferries stopped running before the first snow, and the pier went quiet.
`,
    "notes/two.md": `---
title: Second note
uid: "lead0012"
date: 2026-03-01
---

The opening line of the second note.
`,
    "notes/three.md": `---
title: Third note
uid: "lead0013"
date: 2026-02-01
---

The opening line of the third note.
`,
    "notes/four.md": `---
title: Fourth note
uid: "lead0014"
date: 2026-01-01
---

The opening line of the fourth note.
`,
  },
};

// A theme rule with no layer, the way real themes ship one: a boxed field must not draw it as a second box.
const THEME_FOCUS_RING = `:focus-visible { outline: 2px solid rgb(255, 0, 0); outline-offset: 2px; }\n`;

// A work feed: `pictures:5` rows, each a project page that is only its pictures.
// Served by playwright/listing-picture-strip.config.ts.
const STRIP_PROJECT = (title: string) => `---
title: ${title}
---

${[1, 2, 3, 4, 5].map((n) => `![${title}, picture ${n}|](../pics/${n}.png)`).join("\n\n")}
`;

export const LISTING_PICTURE_STRIP_GATE: ScratchSiteSpec = {
  name: "listing-picture-strip-gate",
  files: {
    "pics/1.png": syntheticBusyImage(600, 400),
    "pics/2.png": syntheticBusyImage(400, 600),
    "pics/3.png": syntheticBusyImage(500, 500),
    "pics/4.png": syntheticBusyImage(640, 360),
    "pics/5.png": syntheticBusyImage(300, 450),
    "index.md": `---
title: Work feed
uid: "strip0001"
children: false
---

![[work/|style:summary,pictures:5]]
`,
    "work/index.md": `---
title: Work
uid: "strip0010"
children: false
---
`,
    "work/alpha.md": STRIP_PROJECT("Alpha Ventures"),
    "work/beta.md": STRIP_PROJECT("Beta Ventures"),
    // A linkblog row (external address and publisher) wraps its strip in its own link.
    "work/gamma.md": STRIP_PROJECT("Gamma Ventures").replace("---\n\n", "external_url: https://example.com/gamma\npublisher: Example Press\n---\n\n"),
  },
};

// A case study that ends on a hand-picked next project: `place = "end"` on a page field.
// Served by playwright/field-place-end.config.ts.
export const FIELD_PLACE_END_GATE: ScratchSiteSpec = {
  name: "field-place-end-gate",
  files: {
    "pics/1.png": syntheticBusyImage(600, 400),
    "pics/2.png": syntheticBusyImage(400, 600),
    "pics/3.png": syntheticBusyImage(500, 500),
    ".moss/config.toml": `[fields.next]
type = "page"
place = "end"
label = "next project"
pictures = 2
`,
    "index.md": `---
title: Studio
uid: "end00001"
children: false
---

Two case studies.
`,
    "work/mill-house.md": `---
title: Mill House
uid: "end00010"
next: "[[harbour-pavilion]]"
---

The mill opens onto the weir.

## Method

${Array.from({ length: 12 }, (_, i) => `Paragraph ${i + 1} of the long body, so the end of the page is well below the fold.`).join("\n\n")}
`,
    "work/harbour-pavilion.md": `---
title: Harbour Pavilion
uid: "end00020"
---

# Can a pier be a room?

![Quay, one](../pics/1.png)

![Quay, two](../pics/2.png)

![Quay, three](../pics/3.png)
`,
  },
};

// A request form with one of each kind of field, for tests/render-gates/site/request-form.spec.ts
// and playwright/request-form.config.ts.
export const REQUEST_FORM: ScratchSiteSpec = {
  name: "request-form-gate",
  files: {
    "index.md": `---
title: Request form
uid: "rfm00101"
---

# Request form

:::form {#booking next=/received/ button="Ask for a date"}
- Your name * {autocomplete=name}
- Email * {type=email}
- Phone {type=tel}
- Session * {type=radio}
  - Portrait
  - Family
  - Headshots
- Preferred day {type=date}
- Colour {type=select}
  - Red
  - Blue
- Where did you hear about us {type=checkbox}
  - [ ] A friend
  - [ ] A talk
  - [ ] A newsletter
  - [ ] A search
  - [ ] An article
  - [ ] Other
    - Where else
- Anything we should know {type=textarea}
  Who is coming, and any ideas for the session.
- Send me the newsletter {type=checkbox}
:::
`,
    "received.md": `---
title: Received
uid: "rfm00102"
---

Thanks.
`,
    ".moss/config.toml": `${CONFIG_TOML}\n[services.forms]\nendpoint = "http://127.0.0.1:9/f"\n`,
    ".moss/theme/style.css": THEME_FOCUS_RING,
  },
};

// A country map and a page that embeds it, for reading how the map paints and
// opens its panel. Its borders are the site's own, the test files moss's unit
// tests read. Served by playwright/country-map.config.ts.
const SHAPES = (name: string) => fs.readFileSync(path.join(WORKTREE, "crates/moss-build/tests/fixtures/shapes", name), "utf8");

/** One work in a town of a region the site's shapes outline. Served by playwright/places-explorer-region.config.ts. */
export const PLACES_EXPLORER_REGION_GATE: ScratchSiteSpec = {
  name: "places-explorer-region-gate",
  files: {
    "places/index.md": `---
title: Places
---

Every work this site locates, gathered on one map.
`,
    "concert.md": `---
title: Concert
uid: "per001aa"
location: "Leipzig"
date: 2024-06-10
---

A concert.
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"

[terms.places]
type = "place"
fields = ["location"]
shapes = "maps/germany-states.geojson"
`,
    ".moss/places.toml": `["Germany"]
precision = "country"

["Sachsen"]
precision = "region"
parent = "Germany"

["Leipzig"]
lat = 51.34
lng = 12.37
precision = "city"
parent = "Sachsen"
`,
    ".moss/theme/style.css": null,
    "maps/germany-states.geojson": SHAPES("germany-states.geojson"),
  },
};

export const COUNTRY_MAP_GATE: ScratchSiteSpec = {
  name: "country-map-gate",
  files: {
    "index.md": `---
title: Country Map Gate
---

Before the map.

![[risk-levels|style:map]]
`,
    "apart.md": `---
title: List apart
---

![[risk-levels|style:map]]

Between the map and its list.

![[risk-levels|style:levels]]
`,
    "risk-levels.md": `---
title: Risk levels
date: 2026-11-03
country_map:
  by: Level
  levels:
    - {name: Low, text: "Take normal precautions."}
    - Guarded
    - Elevated
    - High
  unrated: "No assessment yet."
  action: { label: "Plan a trip", link: "/ask/?to={country}" }
  shapes: maps/world.geojson
---
| Country | Level | Note |
|---|---|---|
| Mexico | Low | |
| Japan | Guarded | Calm. |
| Brazil | Elevated | |
| Chile | High | |
| Russia | Elevated | |
| Singapore | Low | |
`,
    "living.md": `---
title: Open now
date: 2026-11-03
country_map:
  by: Level
  levels: [Closed, Open]
  as_of: today
  shapes: maps/world.geojson
---
| Country | Level |
|---|---|
| Japan | Open |
| Chile | Closed |
`,
    "laender.md": `---
title: Länder
country_map:
  by: Count
  binned: [1, 5, 10, 20]
  within: Germany
  shapes: maps/germany-states.geojson
---
| Land | Count | Note |
|---|---|---|
| DE-BY | 12 | Most offices. |
| Hessen | 3 | |
| Baden-Württemberg | 25 | |
| Bremen | 0 | |
| Berlin | | |
`,
    "maps/world.geojson": SHAPES("world.geojson"),
    "maps/germany-states.geojson": SHAPES("germany-states.geojson"),
    "maps/NOTICE": SHAPES("NOTICE"),
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
`,
    ".moss/theme/style.css": THEME_FOCUS_RING,
  },
};

// Sliding picture strips: three `motion:marquee` rows of a work feed, then a
// `:::gallery marquee`, then a one-picture gallery too short to fill its box.
// Served by playwright/marquee.config.ts.
export const MARQUEE_GATE: ScratchSiteSpec = {
  name: "marquee-gate",
  files: {
    "pics/1.png": syntheticBusyImage(600, 400),
    "pics/2.png": syntheticBusyImage(400, 600),
    "pics/3.png": syntheticBusyImage(500, 500),
    "pics/4.png": syntheticBusyImage(640, 360),
    "pics/5.png": syntheticBusyImage(300, 450),
    "index.md": `---
title: Work feed
uid: "marq0001"
children: false
---

![[work/|style:summary,pictures:5,motion:marquee]]

:::gallery marquee
![One](pics/1.png)
*First caption*
![Two](pics/2.png)
*Second caption*
![Three](pics/3.png)
![Four](pics/4.png)
:::

:::gallery marquee
![Alone](pics/5.png)
:::
`,
    "work/index.md": `---
title: Work
uid: "marq0010"
children: false
---
`,
    "work/alpha.md": STRIP_PROJECT("Alpha Ventures"),
    "work/beta.md": STRIP_PROJECT("Beta Ventures"),
    "work/gamma.md": STRIP_PROJECT("Gamma Ventures"),
  },
};

/** An ordered series of three pages, the middle one with a title long enough
 * to wrap in a phone's half-width link. */
export const SERIES_NAV_GATE: ScratchSiteSpec = {
  name: "series-nav-gate",
  files: {
    "index.md": `---
title: Field Course
uid: "srn00101"
---

# Field Course
`,
    "course/index.md": `---
title: Course
uid: "srn00102"
series: true
sort: weight
---
`,
    "course/one.md": `---
title: Reading the ground
uid: "srn00103"
weight: 1
---

The first lesson.
`,
    "course/two.md": `---
title: Measuring a slope by eye, with a pole and a length of string
uid: "srn00104"
weight: 2
---

The second lesson.
`,
    "course/three.md": `---
title: Mapping
uid: "srn00105"
weight: 3
---

The third lesson.
`,
    "ke/index.md": `---
title: 野外课
uid: "srn00106"
lang: zh-hans
series: true
sort: weight
---
`,
    "ke/one.md": `---
title: 读地形
uid: "srn00107"
weight: 1
---

第一课。
`,
    "ke/two.md": `---
title: 用一根杆子和一段绳子目测坡度
uid: "srn00108"
weight: 2
---

第二课。
`,
    "ke/three.md": `---
title: 测绘
uid: "srn00109"
weight: 3
---

第三课。
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
`,
  },
};

const CARD_MIN_ENTRY = (title: string, uid: string, weight: number, description = "") => `---
title: ${title}
uid: "${uid}"
weight: ${weight}
${description ? `description: ${description}\n` : ""}---

${title}.
`;

/** A theme that asks for small cards (\`--moss-card-min\`), over a grid
 * listing with descriptions and a bare-label roster (the index state). */
export const CARD_MIN_TOKEN_GATE: ScratchSiteSpec = {
  name: "card-min-token-gate",
  files: {
    "index.md": `---
title: Shelves
uid: "cmt00101"
---

# Shelves

## Shelf

![[shelf/|style:grid,sort:weight]]

## Roster

![[roster/|style:grid,sort:weight]]
`,
    "shelf/index.md": `---\ntitle: Shelf\nuid: "cmt00102"\n---\n`,
    "shelf/a.md": CARD_MIN_ENTRY("Alder", "cmt00103", 1, "A short note."),
    "shelf/b.md": CARD_MIN_ENTRY("Birch", "cmt00104", 2, "A short note."),
    "shelf/c.md": CARD_MIN_ENTRY("Cedar", "cmt00105", 3, "A short note."),
    "shelf/d.md": CARD_MIN_ENTRY("Damson", "cmt00106", 4, "A short note."),
    "roster/index.md": `---\ntitle: Roster\nuid: "cmt00107"\n---\n`,
    "roster/a.md": CARD_MIN_ENTRY("Ash", "cmt00108", 1),
    "roster/b.md": CARD_MIN_ENTRY("Beech", "cmt00109", 2),
    "roster/c.md": CARD_MIN_ENTRY("Cherry", "cmt00110", 3),
    "roster/d.md": CARD_MIN_ENTRY("Dogwood", "cmt00111", 4),
    ".moss/theme/style.css": `:root {
  --moss-card-min: 7rem;
}
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
`,
  },
};

/** A page the plain-tab-reload gate edits while `build --serve --watch` serves it. */
export const PLAIN_TAB_RELOAD: ScratchSiteSpec = {
  name: "plain-tab-reload",
  files: {
    "index.md": `---
title: Plain Tab Reload
---

First text.

[Another site](https://example.com/)

[Another page](other.md)

![A picture](picture.png)
`,
    "picture.png": syntheticBusyImage(400, 300),
    "other.md": `---
title: Another Page
---

Second page.
`,
  },
};

/** A page naming four files that are not in the folder: a sized picture on a
 *  line of its own, a markdown picture on a line of its own, a picture within
 *  a sentence, and a video. */
export const MISSING_FILE_BOX_GATE: ScratchSiteSpec = {
  name: "missing-file-box-gate",
  files: {
    "index.md": `---
title: Missing
---

Before.

![[slide-06.jpg|800x450]]

![A chart](charts/gone.png)

A sentence with ![[mark.png]] inside it.

![[talk.mp4]]

After.
`,
  },
};

// A masthead held to one 64px row by its theme, the way a theme may do it: one row, no wrap, with
// the theme's own menu button below 48rem. From 48rem until about 900px the links do not fit.
export const NAV_NOWRAP_GATE: ScratchSiteSpec = {
  name: "nav-nowrap-gate",
  files: {
    "index.md": `---
title: Harbour Watch
uid: "nnw00101"
---

# Harbour Watch
`,
    ...Object.fromEntries(
      ["Lanterns", "Visitors", "Observatory", "Contact", "Request A Night Passage"].map((title, i) => [
        `${title.replace(/ /g, "")}.md`,
        `---\ntitle: ${title}\nuid: "nnw0020${i}"\nnav: true\nweight: ${i + 2}\n---\n\n# ${title}\n`,
      ]),
    ),
    "Services/index.md": `---\ntitle: Services\nuid: "nnw00301"\nnav: true\nweight: 9\n---\n\n# Services\n`,
    "Services/Patrol.md": `---\ntitle: Evening patrol\nuid: "nnw00302"\nnav: true\n---\n\n# Evening patrol\n`,
    "Services/Gate.md": `---\ntitle: Gate watch\nuid: "nnw00303"\nnav: true\n---\n\n# Gate watch\n`,
    ".moss/theme/style.css": `header { padding: 0; }
.main-nav { max-inline-size: none; padding: 0; margin: 0; }
.nav-content { inline-size: min(100% - 48px, 1264px); max-inline-size: none; margin-inline: auto; block-size: 64px; min-block-size: 64px; flex-wrap: nowrap; align-items: center; padding: 0; border: 0; }
.nav-left { flex: none; }
.nav-right { flex: 1; justify-content: flex-end; align-items: center; gap: 16px; flex-wrap: nowrap; }
.site-name { font: 800 23px/1 sans-serif; text-transform: uppercase; white-space: nowrap; }
.nav-links { gap: 8px; flex-wrap: nowrap; margin-inline-start: auto; }
.nav-icons { display: none; }
.nav-links a { font: 500 12px monospace; text-transform: uppercase; letter-spacing: .09em; padding: 12px; white-space: nowrap; }
@media (max-width: 48rem) {
  .mobile-menu-button { display: inline-flex; min-inline-size: 44px; min-block-size: 44px; order: 3; }
  .nav-right { gap: 4px; min-inline-size: 0; }
  .nav-links > :not(:last-child) { display: none; }
}
`,
  },
};

// The same masthead with a logo beside the name, which the float layout sizes through its own strut.
export const NAV_NOWRAP_LOGO_GATE: ScratchSiteSpec = {
  name: "nav-nowrap-logo-gate",
  files: {
    ...NAV_NOWRAP_GATE.files,
    "index.md": `---
title: Harbour Watch
uid: "nnw00101"
logo: assets/mark.svg
---

# Harbour Watch
`,
    "assets/mark.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40"><rect width="40" height="40" fill="#1d3aa1"/></svg>`,
    ".moss/theme/style.css": `${NAV_NOWRAP_GATE.files[".moss/theme/style.css"]}.site-logo { height: 40px; }\n`,
  },
};

// A theme written against the flex masthead: it hides the toggles and shows moss's menu button, drawn as two
// bars, up to 760px. The page links its own stylesheet, so the build marks the masthead themed and the
// button stays on the name's row. Served by playwright/nav-themed.config.ts.
export const NAV_THEMED_MENU_GATE: ScratchSiteSpec = {
  name: "nav-themed-menu-gate",
  files: {
    "index.md": `---\ntitle: Linden Studio\nuid: "nth0m101"\n---\n\n# Linden Studio\n`,
    ...Object.fromEntries(
      ["About", "Work", "Talks", "Contact"].map((title, i) => [
        `${title}.md`,
        `---\ntitle: ${title}\nuid: "nth0m20${i}"\nnav: true\nweight: ${i + 2}\n---\n\n# ${title}\n`,
      ]),
    ),
    ".moss/theme/style.css": `header .nav-links { gap: 6px 24px; }
header .nav-icons { display: none; }
@media (max-width: 760px) {
  header .mobile-menu-button svg { display: none; }
  header .mobile-menu-button { display: block; margin-inline-start: auto; inline-size: 34px; block-size: 24px; border: 0; background: none; }
  header .nav-links:not(.mobile-open) { display: none; }
}
`,
  },
};

// A theme that styles the flex row itself (a minimum height, its gap, and the split's columns) under a plain
// name too long to share a row with its links: nav-split splits it, as the theme expects.
export const NAV_THEMED_SPLIT_GATE: ScratchSiteSpec = {
  name: "nav-themed-split-gate",
  files: {
    "index.md": `---\ntitle: The Laboratory for Coastal Air and Water Resources\nuid: "nth0s101"\n---\n\n# Home\n`,
    ...Object.fromEntries(
      ["Research", "Publications", "People", "Teaching", "Contact"].map((title, i) => [
        `${title}.md`,
        `---\ntitle: ${title}\nuid: "nth0s20${i}"\nnav: true\nweight: ${i + 2}\n---\n\n# ${title}\n`,
      ]),
    ),
    ".moss/theme/style.css": `.nav-content { min-block-size: 76px; padding-block-end: 0; gap: 24px; }
.site-name { font: 500 1.375rem/1 serif; padding-block: 11px; }
.nav-content[data-nav-split] .nav-links { gap: 0 20px; }
`,
  },
};

// A themed breadcrumb masthead with one link: on a phone, the trail, the link and the toggles share a row once both
// gaps tighten, the one before the links and the one before the toggles. Served by playwright/nav-themed.config.ts.
export const NAV_THEMED_COMPACT_GATE: ScratchSiteSpec = {
  name: "nav-themed-compact-gate",
  files: {
    "index.md": `---\ntitle: Field Notes from the Northern Coast\nuid: "nth0c101"\nbreadcrumb: true\n---\n\n# Field Notes from the Northern Coast\n`,
    "Blog.md": `---\ntitle: Blog\nuid: "nth0c102"\nnav: true\n---\n\n# Blog\n`,
    "Annals/index.md": `---\ntitle: Annals\nuid: "nth0c103"\n---\n\n# Annals\n`,
    "Annals/Writing.md": `---\ntitle: Writing\nuid: "nth0c104"\n---\n\n# Writing\n`,
    ".moss/theme/style.css": `.site-name { font-weight: 500; }\n`,
  },
};

// A long site name over a trail two ancestors deep: at a phone width the row runs out of room even after the
// middle crumb has collapsed to its "…", and something must give before the parent crumb is clipped.
// Served by playwright/nav-trail-clip.config.ts.
export const NAV_TRAIL_CLIP_GATE: ScratchSiteSpec = {
  name: "nav-trail-clip-gate",
  files: {
    "index.md": `---\ntitle: Field Notes from the Northern Ridge\nuid: "ntc0c101"\nbreadcrumb: true\n---\n\n# Field Notes from the Northern Ridge\n`,
    "Journal/index.md": `---\ntitle: Journal\nuid: "ntc0c102"\n---\n\n# Journal\n`,
    "Journal/Expeditions/index.md": `---\ntitle: Expeditions\nuid: "ntc0c103"\n---\n\n# Expeditions\n`,
    "Journal/Expeditions/Winter Camp Records/index.md": `---\ntitle: Winter Camp Records\nuid: "ntc0c104"\n---\n\n# Winter Camp Records\n`,
    "Journal/Expeditions/Winter Camp Records/Day Twelve on the Ice.md": `---\ntitle: Day Twelve on the Ice\nuid: "ntc0c105"\n---\n\n# Day Twelve on the Ice\n`,
    ".moss/theme/style.css": null,
  },
};

// A theme that lays a breadcrumb masthead out itself: `.nav-right` flattened, the trail alone on row 1 at a
// full-row basis, the links at the start of row 2 and the toggles at its end, through `order`. The one-row sum
// overflows at every width, so the split would otherwise take over everywhere.
export const NAV_FLATTENED_GATE: ScratchSiteSpec = {
  name: "nav-flattened-gate",
  files: {
    "index.md": `---
title: Fifty-three Stations of the Coast Road at Dawn
uid: "nfl00101"
breadcrumb: true
---

# Fifty-three Stations of the Coast Road at Dawn
`,
    ...Object.fromEntries(
      ["Prints", "Browse", "Map", "Weather", "Essays", "About"].map((title, i) => [
        `${title}.md`,
        `---\ntitle: ${title}\nuid: "nfl0020${i}"\nnav: true\nweight: ${i + 2}\n---\n\n# ${title}\n`,
      ]),
    ),
    "Stations/index.md": `---\ntitle: Stations\nuid: "nfl00301"\n---\n\n# Stations\n`,
    "Stations/Akasaka.md": `---\ntitle: Akasaka\nuid: "nfl00302"\n---\n\n# Akasaka\n`,
    ".moss/theme/style.css": `.nav-content { gap: 0 20px; padding-block-end: 0; }
.nav-content .nav-left { flex: 1 1 100%; padding-block: 22px 8px; }
.nav-content .nav-right { display: contents; }
.nav-content .nav-links { order: 1; flex: 1 1 0; justify-content: flex-start; gap: 0 28px; }
.nav-content .nav-icons { order: 2; margin-inline-start: auto; }
.site-name { font: 500 clamp(24px, 3.4vw, 34px) / 1.15 serif; white-space: normal; }
.main-nav .nav-links a { font: 500 15px/1 sans-serif; padding-block: 15px 12px; }
@media (max-width: 40rem) { .nav-content .nav-links { gap: 0 14px; } .main-nav .nav-links a { font-size: 14px; } .nav-content .nav-icons { gap: 4px; } }
`,
  },
};

/** A theme that flattens `.nav-right` on a phone and seats the name beside the toggles, the links below; the long name has to wrap there. */
export const NAV_FLATTENED_BESIDE_GATE: ScratchSiteSpec = {
  name: "nav-flattened-beside-gate",
  files: {
    "index.md": `---
title: The Harbour Almanac of the Northern Coast, 1921–1938
uid: "nfb00101"
---

# The Harbour Almanac of the Northern Coast, 1921–1938
`,
    ...Object.fromEntries(
      ["Projects", "Partners", "About the sources"].map((title, i) => [
        `${title.replace(/ /g, "-")}.md`,
        `---\ntitle: ${title}\nuid: "nfb0020${i}"\nnav: true\nweight: ${i + 2}\n---\n\n# ${title}\n`,
      ]),
    ),
    ".moss/theme/style.css": `@media (max-width: 48rem) {
  .nav-content .nav-right { display: contents; }
  .nav-content .nav-left { flex: 1 1 0; min-inline-size: 0; }
  .nav-content .site-name { white-space: normal; }
  .nav-content .nav-icons { order: 2; margin-inline-start: 0; }
  .nav-content .nav-links { order: 3; flex: 1 1 100%; justify-content: flex-start; }
}
@media (max-width: 20rem) {
  .nav-content .nav-left { flex: revert-layer; }
  .nav-content .nav-icons { margin-inline-start: revert-layer; }
}
`,
  },
};

// What a folder's word in the path opens, in the header and in the bar that
// comes back on scroll-up. Served by playwright/path-menu.config.ts.
const SCROLLS = Array.from({ length: 8 }, () => `${EIGHTY_WORDS}\n`).join("\n");
const pathMenuPage = (front: string, body = "") => `---\n${front}\n---\n\n${body}`;
export const PATH_MENU_GATE: ScratchSiteSpec = {
  name: "path-menu-gate",
  files: {
    ".moss/config.toml": CONFIG_TOML_WITH_ISLAND,
    "index.md": pathMenuPage("title: The Harbour Handbook\nbreadcrumb: true", "Home.\n"),
    "guide/index.md": pathMenuPage("title: Get started\nnav_label: Guide\nsort: order"),
    "guide/write/index.md": pathMenuPage("title: Writing and pictures\norder: 1\nsort: title"),
    "guide/write/tables.md": pathMenuPage("title: Tables"),
    "guide/write/links.md": pathMenuPage("title: Links", SCROLLS),
    "guide/write/forms/index.md": pathMenuPage("title: Forms and answers"),
    "guide/write/forms/request.md": pathMenuPage("title: A request form", SCROLLS),
    "guide/share.md": pathMenuPage("title: Share\norder: 2"),
    // One section: a path, and nothing for the bar's sections button.
    "guide/hosting.md": pathMenuPage("title: Hosting\norder: 3", `## Servers\n\n${SCROLLS}`),
    "guide/long.md": pathMenuPage("title: Two sections\norder: 4", `## One\n\n${SCROLLS}\n## Two\n\n${SCROLLS}`),
    "guide/bare.md": pathMenuPage("title: Bare\norder: 5\nchrome: none", SCROLLS),
    "guide/dated.md": pathMenuPage("title: Dated\nlisted: false\ndate: 2025-12-03", SCROLLS),
    "guide/unlisted.md": pathMenuPage("title: Unlisted\nlisted: false", `A claim[^1].\n\n${SCROLLS}\n[^1]: A margin note, which moves the column.\n`),
  },
};

/** The same site published under a path. */
export const PATH_MENU_MOUNT_GATE: ScratchSiteSpec = {
  name: "path-menu-mount-gate",
  files: { ...PATH_MENU_GATE.files, ".moss/config.toml": `${CONFIG_TOML_WITH_ISLAND}url = "https://example.edu/~alice/"\n` },
};

// A note long enough to run well past the short paragraph and heading that
// follow its marker at every gated width.
const LONG_NOTE = Array.from(
  { length: 14 },
  (_, i) => `Sentence ${i + 1} of a long source note that keeps the margin busy.`,
).join(" ");

function notePage(title: string, uid: string, body: string): string {
  return `---
title: ${title}
uid: "${uid}"
---

# ${title}

${body}
`;
}

// The three section breaks a note may run past, with the markdown that writes each.
const BREAKS = { h2: "## After the note", h3: "### After the note", hr: "---" } as const;

// Served by playwright/margin-notes.config.ts. Each page isolates one way a
// floated margin note meets a section break, a wrap picture, a wide band or
// the end of the article; each plain-* page is its long-* twin without the
// long note, the baseline the break's position is measured against.
export const MARGIN_NOTES_GATE: ScratchSiteSpec = {
  name: "margin-notes-gate",
  files: {
    "tall.svg": TALL_SVG,
    "wide.svg": WIDE_SVG,
    "index.md": `---
title: Margin Notes Gate
uid: "mng00101"
breadcrumb: true
---

# Margin Notes Gate

Home page for the margin-note render gate.
`,
    ...Object.fromEntries(Object.entries(BREAKS).flatMap(([kind, md], i) => [
      [`Long-${kind}.md`, notePage(`Long ${kind}`, `mng0020${i}`, `A claim with a long note[^1].

A short paragraph.

${md}

Text after the break.

[^1]: ${LONG_NOTE}`)],
      [`Plain-${kind}.md`, notePage(`Plain ${kind}`, `mng0030${i}`, `A claim with a long note.

A short paragraph.

${md}

Text after the break.

A second paragraph cites a short note[^1] so this page ships the same notes code.

[^1]: Short.`)],
    ])),
    "Stack.md": notePage("Stack", "mng00104", `A claim with a long note[^1].

## Between the notes

A claim right after the heading with its own note[^2].

[^1]: ${LONG_NOTE}
[^2]: The second note.`),
    "Wrap.md": notePage("Wrap", "mng00105", `![[tall.svg|align-left]]

A short paragraph beside the left picture.

## After the left picture

Text after the heading.

![[tall.svg|align-right]]

A short paragraph beside the right picture.

## After the right picture

Text after the heading.`),
    "Mixed.md": notePage("Mixed", "mng00106", `![[tall.svg|align-right]]

A paragraph beside the right picture with a long note[^1].

## After both

Text after the heading.

[^1]: ${LONG_NOTE}`),
    "Band.md": notePage("Band", "mng00107", `A claim with a long note[^1].

![[wide.svg|wide]]

Text after the band.

[^1]: ${LONG_NOTE}`),
    "End.md": notePage("End", "mng00108", `The last paragraph carries a long note[^1].

[^1]: ${LONG_NOTE}`),
    "Title.md": notePage("Title", "mng00109", `## Straight after the title

A paragraph with a note[^1].

[^1]: The note.`),
    "Passages.md": `---
title: Passages
uid: "mng00110"
lang: zh-hans
---

这段中文谈论河流如何穿过城市，也记下人们走过街道时看到的树木与桥梁。

This English paragraph describes how a river crosses a city and what a walker sees from a bridge.

更多资料见 https://example.com/river/archive/notes，读者也可以在这里查看河流沿岸的地图。
`,
    // No header pins the island, which puts the nav controls beside the
    // title: the only setting that carries their float.
    ".moss/config.toml": CONFIG_TOML_WITH_ISLAND.replace("[site]", '[site]\nheader = "none"'),
  },
};

// Served by playwright/note-number.config.ts.
export const NOTE_NUMBER_GATE: ScratchSiteSpec = {
  name: "note-number-gate",
  files: {
    "index.md": `---
title: Note Number Gate
uid: "nng00101"
---

# Note Number Gate

Home page for the footnote number return-link render gate.
`,
    "Notes.md": `---
title: Notes
uid: "nng00102"
---

# Notes

The first claim carries a note[^1], and later cites it again[^1].

A short second claim[^2] sits beside a third[^3], a list note[^4], and a code note[^5].

## Filler section

Enough body copy that the endnotes sit well below the fold, so pressing the
number beside a note performs a real upward scroll back to its reference.

Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod
tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim
veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea
commodo consequat.

Duis aute irure dolor in reprehenderit in voluptate velit esse cillum
dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non
proident, sunt in culpa qui officia deserunt mollit anim id est laborum.

## Another section

Sed ut perspiciatis unde omnis iste natus error sit voluptatem
accusantium doloremque laudantium, totam rem aperiam, eaque ipsa quae ab
illo inventore veritatis et quasi architecto beatae vitae dicta sunt
explicabo.

Nemo enim ipsam voluptatem quia voluptas sit aspernatur aut odit aut
fugit, sed quia consequuntur magni dolores eos qui ratione voluptatem
sequi nesciunt. Neque porro quisquam est, qui dolorem ipsum quia dolor
sit amet, consectetur, adipisci velit.

A closing paragraph near the bottom of the article so the endnotes list is
clearly separated from the first reference[^6].

[^1]: First note, cited twice so both the number and the two arrows work.
[^2]: Short one-line second note.
[^3]: Short one-line third note.
[^4]:
    - List item one in note four.
    - List item two in note four.
[^5]:
    \`\`\`txt
    code in note five
    \`\`\`
[^6]: Final cited note near the end of the page.
[^orphan]: An uncited note whose number is not a link.
`,
    "Vertical.md": `---
title: Vertical Notes
uid: "nng00103"
typesetting: vertical
---

# 豎排附註

第一段文字附有一個註釋[^v1]，用來確認直排模式下返回箭頭仍然能回到正文位置。

此處加入數段正文，使頁尾註釋與正文中的標記之間有足夠的捲動距離。春江潮水連海平，海上明月共潮生。灩灩隨波千萬里，何處春江無月明。

江流宛轉繞芳甸，月照花林皆似霰。空裏流霜不覺飛，汀上白沙看不見。江天一色無纖塵，皎皎空中孤月輪。

江畔何人初見月，江月何年初照人。人生代代無窮已，江月年年望相似。不知江月待何人，但見長江送流水。

[^v1]: 直排註釋內容，返回箭頭應回到正文標記。
`,
  },
};

// An all-white picture is the worst case for white words over a cover. Served
// by playwright/poster-listing.config.ts.
const POSTER_WHITE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="800" viewBox="0 0 600 800"><rect width="600" height="800" fill="#fff"/></svg>
`;

const posterFilm = (slug: string, title: string, date: string, cover: boolean, subtitle = "", tickets = false) => [
  `films/${slug}.md`,
  `---
title: ${title}
${subtitle ? `subtitle: ${subtitle}\n` : ""}uid: "poster${slug}"
date: ${date}
${cover ? "cover: white.svg\n" : ""}${tickets ? "start: 2099-03-01 19:30\ntickets: https://tickets.example.com/harbour\n" : ""}---

A film.
`,
] as const;

export const POSTER_LISTING_GATE: ScratchSiteSpec = {
  name: "poster-listing-gate",
  files: {
    "films/white.svg": POSTER_WHITE_SVG,
    "index.md": `---
title: Poster Listing
uid: "poster0001"
---

![[films/|style:poster,limit:1]]
`,
    "films/index.md": `---
title: Films
uid: "poster0010"
children_style: poster
---

Films.
`,
    ...Object.fromEntries([
      posterFilm("one", "A long title for a film that wraps onto a second line", "2026-04-01", true),
      posterFilm("two", "Harbour", "2026-03-01", true, "A short film", true),
      posterFilm("three", "No picture", "2026-02-01", false),
    ]),
  },
};

// One tall card (a portrait picture) among short ones, so packing into columns
// shows. Served by playwright/masonry-listing.config.ts.
const voice = (slug: string, title: string, cover = false) => [
  `voices/${slug}.md`,
  `---
title: ${title}
uid: "masonry${slug}"
description: A short line.
${cover ? "cover: portrait.png\n" : ""}---

A voice.
`,
] as const;

export const MASONRY_LISTING_GATE: ScratchSiteSpec = {
  name: "masonry-listing-gate",
  files: {
    "voices/portrait.png": syntheticBusyImage(600, 900),
    "index.md": `---
title: Masonry Listing
uid: "masonry0001"
---

![[voices/|style:masonry,sort:title]]
`,
    "voices/index.md": `---
title: Voices
uid: "masonry0010"
---

Voices.
`,
    ...Object.fromEntries([
      voice("a", "A tall one", true),
      voice("b", "B"),
      voice("c", "C"),
      voice("d", "D"),
      voice("e", "E"),
      voice("f", "F"),
    ]),
  },
};

/**
 * A picture hero wide enough for the webp ladder, and a theme that paints the
 * same picture again as the page's ground through `--moss-hero-image`.
 */
export const HERO_IMAGE_PROPERTY_GATE: ScratchSiteSpec = {
  name: "hero-image-property-gate",
  files: {
    "cover.png": syntheticBusyImage(2000, 1125),
    "index.md": `---
title: Example Cinema
uid: "hip00101"
---

:::hero {image=cover.png}
# A season of films
:::

The programme follows.
`,
    ".moss/theme/style.css": `body {
  background: #16232b var(--moss-hero-image, none) center top / 100vw auto repeat-y;
}
`,
  },
};

// Plain listings of rows, and a theme that centres a grid's short last row: the recipe is copied from
// "Centre a short last row" in the guide's authoring reference; change both together.
// Served by playwright/listing-rows.config.ts.
const EVENT = (title: string, start: string) => `---
title: ${title}
start: ${start}
location: Riverside Community Hall
---

Doors at seven.
`;

export const LISTING_ROWS_GATE: ScratchSiteSpec = {
  name: "listing-rows-gate",
  files: {
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"

[terms.places]
type = "place"
fields = ["location"]
`,
    ".moss/places.toml": `["Riverside Community Hall"]
lat = 40.7
lng = -74.0
precision = "city"

["Harbour Pavilion"]
lat = 40.71
lng = -74.01
precision = "city"
`,
    ".moss/theme/style.css": `.moss-cards[data-layout="grid"] { display: flex; flex-wrap: wrap; justify-content: center; }
.moss-cards[data-layout="grid"] > .moss-card { display: block; flex: 0 1 var(--moss-card-min, 280px); min-inline-size: 0; }
`,
    "index.md": `---
title: River Notes
uid: "lrows0001"
children: false
---

What is on this season.

![[events/]]

Every event is free; bring a friend.
`,
    "events/index.md": `---
title: Events
uid: "lrows0010"
children_style: list
children_group: none
---
`,
    "events/reading.md": EVENT("An evening of readings from the winter anthology", "2026-03-14T19:00"),
    "events/workshop.md": EVENT("Workshop", "2026-04-02T18:30"),
    "events/film.md": EVENT("Film night: three short documentaries", "2026-05-20T20:00"),
    // A folder with a description draws its date, places and count after the title.
    "events/festival/index.md": `---
title: Harbour festival
uid: "lrows0011"
date: 2026-06-13
location: [Riverside Community Hall, Harbour Pavilion]
description: Two days of music by the water.
---
`,
    "events/festival/opening.md": EVENT("Opening concert", "2026-06-13T11:00"),
    "season/index.md": `---
title: Season
uid: "lrows0020"
children_style: grid
---
`,
    ...Object.fromEntries(
      ["First", "Second", "Third", "Fourth", "Fifth"].map((n) => [`season/${n.toLowerCase()}.md`, `---\ntitle: ${n} round\n---\n\nShortlist.\n`]),
    ),
  },
};

// ── A marked area in every frame ──
// A 1000x500 picture with an area marked low and to the right. Each frame crops it differently, so
// each frame's `--moss-at-*` property differs from the area's centre; the gate reads the position
// a browser computes and compares it with the property written for that frame.
function solidPng(width: number, height: number): Buffer {
  const chunk = (type: string, data: Buffer): Buffer => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc32(body), body.length + 4);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  const row = Buffer.alloc(1 + width * 3, 0x66);
  row[0] = 0;
  const raw = Buffer.concat(Array.from({ length: height }, () => row));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const FRAME_AREA = "focus:60%,60%,20%,40%";
const frameAreaCard = (title: string, uid: string, date: string) => `---
title: ${title}
uid: "${uid}"
date: ${date}
cover: pics/wide.png|${FRAME_AREA}
---

${title}.
`;

export const FRAME_AREA_GATE: ScratchSiteSpec = {
  name: "frame-area-gate",
  files: {
    "pics/wide.png": solidPng(1000, 500),
    "index.md": `---
title: Frame area
uid: "far00001"
---

:::hero {image="pics/wide.png|${FRAME_AREA}"}
# Over the picture
:::

:::grid 2
![One](pics/wide.png)
+++
![Two|${FRAME_AREA}](pics/wide.png)
:::
`,
    "plain.md": `---
title: Plain hero
uid: "far00002"
---

:::hero {image="pics/wide.png|${FRAME_AREA}"}
:::

Body.
`,
    "footer.md": `:::hero {image="pics/wide.png|${FRAME_AREA}" align=top max-height=18rem}
Write to us.
:::
`,
    "cards/index.md": `---
title: Cards
uid: "far00010"
children_style: grid
---
`,
    "cards/one.md": frameAreaCard("One", "far00011", "2026-04-01"),
    "cards/two.md": frameAreaCard("Two", "far00012", "2026-03-01"),
    "cards/three.md": frameAreaCard("Three", "far00013", "2026-02-01"),
    "lead/index.md": `---
title: Lead
uid: "far00020"
children_style: lead
children_group: none
content_width: wide
---
`,
    "lead/one.md": frameAreaCard("Lead one", "far00021", "2026-04-01"),
    "lead/two.md": frameAreaCard("Lead two", "far00022", "2026-03-01"),
    "themed/index.md": `---
title: Themed
uid: "far00030"
children_style: grid
---
`,
    "themed/one.md": frameAreaCard("Themed one", "far00031", "2026-04-01"),
    "themed/two.md": frameAreaCard("Themed two", "far00032", "2026-03-01"),
    // A theme with its own cover shape puts the picture on the area's centre.
    ".moss/theme/style.css": `body[data-path="/themed/"] { --moss-card-cover-ratio: 1 / 2; }
body[data-path="/themed/"] .moss-card-cover img { object-position: var(--moss-at); }
`,
  },
};

/** Photo sets written as plain paragraphs of pictures, one section per mix of
 * shapes. Served by playwright/gallery-phone-rows.config.ts. */
const PHOTO_SHAPES = { wide: [400, 300], broad: [450, 300], tall: [300, 400] } as const;
export const GALLERY_PHONE_SETS: Record<string, (keyof typeof PHOTO_SHAPES)[]> = {
  one: ["wide"],
  two: ["wide", "wide"],
  three: ["wide", "wide", "wide"],
  four: ["wide", "wide", "wide", "wide"],
  five: ["wide", "wide", "wide", "wide", "wide"],
  broad: ["broad", "broad", "broad"],
  mixed: ["wide", "tall", "wide", "tall", "wide"],
  lone: ["wide", "wide", "tall"],
  tallOne: ["tall"],
  tallFive: ["wide", "wide", "wide", "wide", "tall"],
  portraits: ["tall", "tall", "tall", "tall", "tall"],
};
export const GALLERY_PHONE_ROWS_GATE: ScratchSiteSpec = {
  name: "gallery-phone-rows-gate",
  files: {
    ...Object.fromEntries(
      Object.entries(PHOTO_SHAPES).map(([shape, [w, h]]) => [`${shape}.png`, syntheticBusyImage(w, h)]),
    ),
    "index.md": `---
title: Photo sets
uid: "gpr00001"
---

${Object.entries(GALLERY_PHONE_SETS)
  .map(([name, shapes]) => {
    const pictures = shapes.map((s) => `![${name}](${s}.png)`).join("\n");
    // A picture alone in a paragraph is a figure, so a set of one needs the fence.
    return `## ${name}\n\n${shapes.length > 1 ? pictures : `:::gallery rows\n${pictures}\n:::`}\n`;
  })
  .join("\n")}`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "en"
`,
  },
};

const VERTICAL_SECTION = (title: string, uid: string, order: number): Record<string, string> => ({
  [`${title}/${title}.md`]: `---\ntitle: ${title}\nuid: "${uid}"\norder: ${order}\ncover: ../cover.png\n---\n\n紙本墨筆。\n`,
  [`${title}/one.md`]: `---\ntitle: ${title}一\nuid: "${uid}a"\n---\n\n紙本墨筆。\n`,
});

/** A vertical-writing home with the same three folders written twice: as
 * `:::grid 3` and as one embedded folder. Served by
 * playwright/vertical-card-grid.config.ts. */
export const VERTICAL_CARD_GRID_GATE: ScratchSiteSpec = {
  name: "vertical-card-grid-gate",
  files: {
    "cover.png": syntheticBusyImage(400, 300),
    ...VERTICAL_SECTION("書", "vcg00001", 1),
    ...VERTICAL_SECTION("畫", "vcg00002", 2),
    ...VERTICAL_SECTION("文", "vcg00003", 3),
    "index.md": `---
home: true
uid: "vcg00000"
children: false
---

生在曹洞臨濟有。

:::grid 3
[[書]]
+++
[[畫]]
+++
[[文]]
:::

![[/|style:grid,sort:order]]

穿過臨濟曹洞有。
`,
    ".moss/config.toml": `schema_version = 6

[site]
lang = "zh-hant"
typesetting = "vertical"
implicit_figure = false
`,
  },
};

// ── A clip in the text plays only while it is near the window ───────────────
// `near.mp4` sits at the top, `far.mp4` several screens below it. A function,
// not a constant: it shells out to ffmpeg. Served by playwright/loop-clip.config.ts.
export function loopClipGate(): ScratchSiteSpec {
  return {
    name: "loop-clip-gate",
    files: {
      "near.mp4": syntheticTestClip(640, 360, { seconds: 3 }),
      "far.mp4": syntheticTestClip(640, 360, { seconds: 3, source: "testsrc2" }),
      "index.md": `---
title: Loop Clip Gate
uid: "lcg00001"
---

# Loop Clip Gate

![[near.mp4|loop]]

${Array.from({ length: 12 }, (_, i) => `Paragraph ${i}. ${EIGHTY_WORDS}`).join("\n\n")}

![[far.mp4|loop]]

The end.
`,
      ".moss/config.toml": CONFIG_TOML,
    },
  };
}

// ── A picture names its dark twin ────────────────────────────────────────────
// The first picture on the page is the pair. Served by playwright/picture-dark-twin.config.ts.
export function pictureDarkTwinGate(): ScratchSiteSpec {
  return {
    name: "picture-dark-twin-gate",
    files: {
      "window.png": syntheticBusyImage(1200, 700),
      "window-dark.png": syntheticBusyImage(1201, 700),
      "index.md": `---
title: Picture Dark Twin Gate
uid: "pdt00001"
---

![[window.png|dark:window-dark.png|The settings window]]

${EIGHTY_WORDS}
`,
      ".moss/config.toml": CONFIG_TOML,
    },
  };
}
