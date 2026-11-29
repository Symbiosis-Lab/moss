/**
 * The scratch site the search-link render gate builds: search on, one page
 * with a link to `#search`, and one page whose own `## Search` heading is the
 * link's target. All text is invented. Served by playwright/search-link.config.ts.
 */
import type { ScratchSiteSpec } from "./scratch-site";

export const SEARCH_LINK_GATE: ScratchSiteSpec = {
  name: "search-link-gate",
  files: {
    "index.md": `---
title: Harbour archive
uid: "slg00001"
---

Letters from the harbour master. [Search every letter](#search).
`,
    "guide.md": `---
title: Reading guide
uid: "slg00002"
---

Jump to [the search notes](#search).

${"The harbour kept its letters in boxes by year.\n\n".repeat(40)}
## Search

Search by sender or by year.
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
search = true
`,
  },
};
