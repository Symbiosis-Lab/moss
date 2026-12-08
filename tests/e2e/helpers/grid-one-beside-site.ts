/**
 * The scratch site the grid-one-beside render gate builds. Each cell's heading
 * is the name the spec finds it by. All text is invented. Served by
 * playwright/grid-one-beside.config.ts.
 */
import { syntheticBusyImage, type ScratchSiteSpec } from "./scratch-site";

const BIO = "Studies how rivers carry carbon to the sea, and builds the field sensors that measure it through a whole winter under the ice of the upper valley.";

const cell = (name: string, picture = `![Portrait of ${name}|](portrait.png)`) => `${picture}\n\n### ${name}\n\n${BIO}`;

const CELLS = `:::grid 1
${cell("Plain")}
+++
${cell("Wiki", "![[portrait.png]]")}
+++
${cell("Captioned", "![Ana in the field](portrait.png)")}
+++
![Portrait of Para|](portrait.png)

${BIO}
:::

:::grid 2
${cell("Two")}
+++
${cell("Two b")}
:::

:::grid 1 {rows=equal}
${cell("Equal")}
:::

:::grid 1 {scroll}
${cell("Scroll")}
+++
${cell("Scroll b")}
:::

:::grid 1 {mid=2}
${cell("Mid")}
:::

:::grid 1 {collage}
${cell("Tile")}
+++
${cell("Tile b")}
+++
${cell("Tile c")}
:::

::::grid 2
:::grid 1
${cell("Nested")}
:::
+++
Words only.
::::
`;

// The rule the guide used to print for this layout, with no narrow variant.
const OWN_RULE = `.moss-grid-card:has(> p:first-child > picture):has(> :nth-child(2)) {
  --portrait-width: 8rem;
  --portrait-gap: 1.5rem;
  display: flow-root;

  > p:first-child {
    float: inline-start;
    inline-size: var(--portrait-width);
    margin-inline-end: var(--portrait-gap);
  }
  > :not(:first-child) {
    margin-inline-start: calc(var(--portrait-width) + var(--portrait-gap));
  }
}
`;

const page = (uid: string, title: string, cover = true) =>
  `---\ntitle: ${title}\nuid: "${uid}"\ndescription: ${BIO}\n${cover ? "cover: wide.png\n" : ""}---\n\nText.\n`;

// Page cards: alone, in a list with a coverless page and the author's own cell, and two per row.
const CARDS = `---
title: Reports
uid: "gob00004"
---

:::grid 1
[[ice]]
:::

:::grid 1 {.picks}
[[ice|Ice again]]
+++
[[silt]]
+++
[[bare]]
+++
${cell("Own words")}
:::

:::grid 2
[[ice|Ice tile]]
+++
[[silt|Silt tile]]
:::
`;

export const GRID_ONE_BESIDE_GATE: ScratchSiteSpec = {
  name: "grid-one-beside-gate",
  files: {
    "index.md": `---\ntitle: Field team\nuid: "gob00001"\n---\n\n${CELLS}`,
    "themed.md": `---\ntitle: Field team, own rule\nuid: "gob00003"\n---\n\n:::grid 1\n${cell("Themed")}\n:::\n`,
    "themed.css": OWN_RULE,
    "cards.md": CARDS,
    "ice.md": page("gob00005", "Ice"),
    "silt.md": page("gob00006", "Silt"),
    "bare.md": page("gob00007", "Bare", false),
    "wide.png": syntheticBusyImage(1200, 800),
    "portrait.png": syntheticBusyImage(600, 600),
    ".moss/config.toml": `schema_version = 5\n\n[site]\nlang = "en"\n`,
  },
};
