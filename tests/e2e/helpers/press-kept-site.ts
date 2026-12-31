/**
 * The scratch site of the press-kept render gate: a home page whose text is set
 * in the theme's own web font and whose pictures sit above a sign-up, so the
 * form moves when they arrive. All content is invented.
 */
import fs from "node:fs";
import path from "node:path";
import { WORKTREE, syntheticBusyImage, type ScratchSiteSpec } from "./scratch-site";

const FONT = fs.readFileSync(path.join(WORKTREE, "crates/moss-build/tests/fixtures/fonts/han-boxes.ttf"));
const THINGS = ["kite", "lantern", "compass", "teapot", "bicycle", "ladder"];

const list = (from: number) =>
  THINGS.map((t, i) => `- Drawings of a ${t} and the people who keep one, part ${from + i}`).join("\n");
const card = (t: string) => `[![The ${t}](assets/${t}.png)](${t}.md)

### [The ${t}, and why anyone would draw it so slowly](${t}.md)

A short note on the ${t}.`;

export const PRESS_KEPT_GATE: ScratchSiteSpec = {
  name: "press-kept-gate",
  files: {
    ".moss/state.toml": `[deployment]
site_id = "invented-workshop"
`,
    ".moss/theme/style.css": `@font-face { font-family: "Workshop"; src: url("workshop.ttf") format("truetype"); font-display: swap; }
:root { --moss-font-body: "Workshop", monospace; --moss-font-heading: "Workshop", monospace; }
body { font-family: "Workshop", monospace; }
`,
    ".moss/theme/workshop.ttf": FONT,
    "assets/poster.png": syntheticBusyImage(900, 500),
    ...Object.fromEntries(THINGS.map((t) => [`assets/${t}.png`, syntheticBusyImage(1600, 800)])),
    ...Object.fromEntries(THINGS.map((t) => [`${t}.md`, `---\ntitle: The ${t}\n---\n\nNotes on the ${t}.\n`])),
    "index.md": `---
title: Invented workshop
---

# Ordinary things, drawn slowly, for people who like to look at them twice

<img src="assets/poster.png" alt="A poster" style="max-width:100%">

:::grid 2
### Drawn

${list(1)}
+++
### Shown

${list(7)}
:::

:::grid 3
${THINGS.map(card).join("\n+++\n")}
:::

## Letters

:::subscribe {button="Subscribe"}
:::
`,
  },
};
