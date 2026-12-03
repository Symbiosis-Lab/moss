/**
 * The scratch site the embed-height render gate builds: one page holding a
 * site-local `.html` page embedded with no size, at `100%x600` and at
 * `100%x100vh`, and a PDF at `100%x100vh`; a second page holds a before/after
 * slider from another site, whose frame the theme sizes by its attributes. All
 * text is invented. Served by playwright/embed-height.config.ts.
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
    "slider.md": `---
title: The quay before and after
uid: "ehg00002"
---

The quay in two summers.

![[https://slider.example/embed?uid=quay|The quay, two summers|1600x900]]
`,
    ".moss/theme/style.css": `article > iframe[src*="slider.example"] { block-size: min(70vh, 640px); }
article > iframe[src*="slider.example"][width][height] { block-size: 320px; }
`,
    "tides.html": `<!doctype html><title>Tides</title><p>High water at noon.</p>`,
    "charts.pdf": "%PDF-1.4\n%%EOF\n",
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
`,
  },
};
