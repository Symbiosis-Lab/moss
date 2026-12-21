// The site the section-bands render gate builds: the same body built with and
// without `sections`, a dated `block_width: wide` page, and a sectioned page with a
// local iframe embed; and the plain and sectioned pages again with
// `header = "none"`, the one setting under which the header controls stand on
// the title line. Served by playwright/section-bands.config.ts.
import { landscapePng } from "./closing-picture-site";
import type { ScratchSiteSpec } from "./scratch-site";

const LONG = "The paragraph runs on long enough to fill the reading column from one edge to the other. ".repeat(4);

/** One body, written once, so the two pages differ only in the setting. */
const body = `Lead paragraph before any section. ${LONG}

## First

A paragraph that cites a source.[^1] ${LONG}

A second paragraph in the first section. ${LONG}

> A quoted line that keeps the quotation's own inset. ${LONG}

- A list item that keeps the list's own inset.
- A second item.

:::grid 2 {wide}
Text in the first cell.

---

Text in the second cell.
:::

## Second

A paragraph in the second section. ${LONG}

[^1]: The source, which sits in the margin on a wide screen.
`;

export const SECTION_BANDS_GATE: ScratchSiteSpec = {
  name: "section-bands-gate",
  files: {
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
`,
    ".moss/theme/style.css": null,
    "index.md": `---
title: Home
---

Home.
`,
    "plain.md": `---
title: Plain
---

${body}`,
    "sectioned.md": `---
title: Sectioned
sections: true
---

${body}`,
    "wide.md": `---
title: Wide grids
date: 2026-03-04
block_width: wide
---

A paragraph that cites a source.[^1] ${LONG}

:::grid 2
![A field under a pale sky](field.png)

---

Text in the second cell.
:::

[^1]: The source, which sits in the margin on a wide screen.
`,
    "embed.md": `---
title: Embed
sections: true
---

Lead paragraph.

## The widget

![[widget.html]]
`,
    // Written by hand, on a page without `sections`: only moss's own section
    // takes the hero rules a band takes.
    "handwritten.md": `---
title: Handwritten
---

Lead paragraph.

<section data-width="screen"><p>A section written by hand, as wide as the window.</p></section>

<section class="mine"><div data-width="screen" data-header="over"><p>A band inside a section of its own.</p></div></section>
`,
    "widget.html": `<!doctype html><html lang="en"><head><title>Widget</title></head><body><p>A framed page.</p></body></html>`,
    "field.png": landscapePng(1600, 900, [190, 205, 220], [90, 120, 70], 0.5),
  },
};

export const SECTION_BANDS_PINNED_GATE: ScratchSiteSpec = {
  name: "section-bands-pinned-gate",
  files: {
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
header = "none"
`,
    ".moss/theme/style.css": null,
    "index.md": SECTION_BANDS_GATE.files["index.md"],
    "plain.md": SECTION_BANDS_GATE.files["plain.md"],
    "sectioned.md": SECTION_BANDS_GATE.files["sectioned.md"],
  },
};
