/**
 * The scratch site the embed-height render gate builds: one page holding a
 * site-local `.html` page embedded with no size, at `100%x600` and at
 * `100%x100vh`, and a PDF at `100%x100vh`. All text is invented. Served by playwright/embed-height.config.ts.
 */
import type { ScratchSiteSpec } from "./scratch-site";

export const EMBED_HEIGHT_GATE: ScratchSiteSpec = {
  name: "embed-height-gate",
  files: {
    "index.md": `---
title: Tide tables
uid: "ehg00001"
---

The tide comes in twice a day.

![[tides.html]]

![[tides.html|Tides at the quay|100%x600]]

![[tides.html|Tides all window|100%x100vh]]

![[charts.pdf|Tide charts|100%x100vh]]
`,
    "tides.html": `<!doctype html><title>Tides</title><p>High water at noon.</p>`,
    "charts.pdf": "%PDF-1.4\n%%EOF\n",
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
`,
  },
};
