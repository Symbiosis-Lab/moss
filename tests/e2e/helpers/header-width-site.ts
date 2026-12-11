/**
 * The scratch site the header-width render gate builds: one page of each kind
 * whose column differs from a plain text page, so the header can be compared
 * with the same header on a text page. All text is invented.
 * Served by playwright/header-width.config.ts.
 */
import type { ScratchSiteSpec } from "./scratch-site";
import { paragraphs } from "./contents-ruler-site";

const sections = (n: number): string =>
  Array.from({ length: n }, (_, i) => `## Section ${i + 1}\n\n${paragraphs(3)}`).join("\n\n");

const page = (title: string, uid: string, extra: string, body: string): string =>
  `---\ntitle: ${title}\nuid: "${uid}"\n${extra}---\n\n${body}\n`;

const CONFIG = `schema_version = 5

[site]
lang = "en"
floating_nav = true
`;

/** No footnote anywhere, so no page makes room for margin notes. */
export const HEADER_WIDTH_GATE: ScratchSiteSpec = {
  name: "header-width-gate",
  files: {
    "index.md": page("Harbour", "hdw00001", "", "Home text."),
    "Text.md": page("Text", "hdw00002", "", sections(4)),
    "Wide.md": page("Wide", "hdw00004", "content_width: wide\n", sections(4)),
    "Full.md": page("Full", "hdw00007", "content_width: full\n", sections(4)),
    "Vertical.md": page("Vertical", "hdw00005", "typesetting: vertical\n", sections(4)),
    "Bare.md": page("An open day at the harbour for everyone who lives along the estuary", "hdw00006", "chrome: none\n", sections(2)),
    ".moss/config.toml": CONFIG,
    ".moss/theme/style.css": null,
  },
};

/** The same text page beside one with margin notes: a site with a footnote makes room for them on every page. */
export const HEADER_WIDTH_NOTES_GATE: ScratchSiteSpec = {
  name: "header-width-notes-gate",
  files: {
    "index.md": page("Harbour", "hdw00101", "", "Home text."),
    "Text.md": page("Text", "hdw00102", "", sections(4)),
    "Notes.md": page("Notes", "hdw00103", "", `${sections(4)}\n\nA remark with a note[^1].\n\n[^1]: A margin note, long enough to stand beside the text.`),
    ".moss/config.toml": CONFIG,
    ".moss/theme/style.css": null,
  },
};
