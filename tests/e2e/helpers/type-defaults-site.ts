/**
 * The scratch site the type-defaults render gate builds: a headerless site
 * (so the title keeps room for the theme controls) whose pages each isolate one
 * default that a hand-built design pinned down: the spacing of a captioned
 * picture in a grid card, the colour of a link, a year range in a heading, a
 * subtitle beside the title, a grid of equal rows, a quote in Chinese or
 * Japanese in a collage, and a quotation in running text. All names and text are invented.
 * Served by playwright/type-defaults.config.ts.
 */
import { EIGHTY_WORDS } from "./gate-sites";
import type { ScratchSiteSpec } from "./scratch-site";

const svg = (w: number, h: number, fill: string): string =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="${fill}"/></svg>\n`;

export const RANGE_TITLE = "Maren Oduya of the Lantern Coast, 1626–1705";
export const LONG_NAME = "Bartholomew Wickersham-Okonkwo";
export const SUBTITLE = "A painter of invented birds";
/** Short enough to share a 390px line with "Cove" in any fallback font; the full SUBTITLE fits only in system-ui on macOS. */
const SHORT_SUBTITLE = "Painter of birds";
export const LONG_TITLE =
  "The Complete Correspondence of the Harbour Board with the Lighthouse Keepers of the Northern Coast, Their Wives, Their Sons and the Ferrymen";
export const CJK_QUOTE = "海天一色，燈塔獨明。";
export const KANA_QUOTE = "朝の港に霧が降りて、船は静かに眠る。";
export const LONG_CJK_QUOTE = "潮聲入夢，漁火星沉。".repeat(16);
export const LATIN_QUOTE = "Communication is health; communication is truth.";

const card = (n: number, title: string, text: string, extra = ""): string =>
  `![Picture ${n}](p${n}.svg)\n*Caption ${n}*\n\n### ${title}\n\n${text}${extra}`;

/** Three cards of different shapes: a short one, one with a long title and text, one with a list too. */
const CARDS = [
  card(1, "Quays", "Short."),
  card(2, "The ferry that crossed the estuary at night", "A longer text that takes several lines where the others take one, so the cards differ in height.", "\n\n- a list\n- of two"),
  `### No picture\n\nA card without one.`,
].join("\n+++\n");

export const TYPE_DEFAULTS_GATE: ScratchSiteSpec = {
  name: "type-defaults-gate",
  files: {
    "p1.svg": svg(600, 400, "#4a7"),
    "p2.svg": svg(400, 600, "#a47"),
    "p3.svg": svg(500, 500, "#47a"),
    "p4.svg": svg(800, 300, "#a74"),
    "index.md": `---
title: Shelf
subtitle: ${SUBTITLE}
uid: "tdg00001"
---

A short welcome.
`,
    "cards.md": `---
title: Cards
uid: "tdg00002"
---

:::grid 2
${card(1, "One", "Text one.")}
+++
[${card(2, "Two", "Text two.")}](/links/)
:::
`,
    "links.md": `---
title: Links
uid: "tdg00003"
---

A paragraph with [a link](/cards/) in it.
`,
    "range.md": `---
title: ${RANGE_TITLE}
uid: "tdg00004"
---

## ${LONG_NAME}, 1626–1705

${EIGHTY_WORDS}

## Reign, 1558-1603

${EIGHTY_WORDS}

## Plain heading

Text.
`,
    "short.md": `---
title: Cove
subtitle: ${SHORT_SUBTITLE}
uid: "tdg00005"
---

Text.
`,
    "long.md": `---
title: ${LONG_TITLE}
subtitle: ${SUBTITLE}
uid: "tdg00006"
content_width: full
---

Text.
`,
    "rows.md": `---
title: Rows
uid: "tdg00007"
---

:::grid 3 {rows=equal}
${CARDS}
:::

:::grid 3
${CARDS}
:::
`,
    "hero.md": `---
title: Hero
uid: "tdg00009"
---

:::hero
[Read the cards](/cards/)
:::

:::grid 2
${card(1, "One", "Text one.")}
+++
${card(2, "Two", "Text two.")}
:::

After the grid.
`,
    "gap.md": `---
title: gap
uid: "tdg00012"
---

:::grid 2 {rows=equal}
Label

Body text of card 1.
+++
Label

Body text of card 2.
+++
Label

Body text of card 3.
+++
Label

Body text of card 4.
:::

## After the grid

Text.
`,
    "gap3.md": `---
title: gap3
uid: "tdg00014"
---

:::grid 3 {rows=equal}
Label

Body text of card 1.
+++
Label

Body text of card 2.
+++
Label

Body text of card 3.
+++
Label

Body text of card 4.
+++
Label

Body text of card 5.
:::

## After the grid

Text.
`,
    "gapmid.md": `---
title: gapmid
uid: "tdg00016"
---

:::grid 3 {mid=2 rows=equal}
Label

Body text of card 1.
+++
Label

Body text of card 2.
+++
Label

Body text of card 3.
+++
Label

Body text of card 4.
:::

## After the grid

Text.
`,
    "gapratio.md": `---
title: gapratio
uid: "tdg00017"
---

:::grid 2 9:11 {rows=equal}
Label

Body text of card 1.
+++
Label

Body text of card 2.
+++
Label

Body text of card 3.
+++
Label

Body text of card 4.
:::

## After the grid

Text.
`,
    "gapplain.md": `---
title: gapplain
uid: "tdg00015"
---

:::grid 2
Label

Body text of card 1.
+++
Label

Body text of card 2.
+++
Label

Body text of card 3.
+++
Label

Body text of card 4.
:::

## After the grid

Text.
`,
    "margins.md": `---
title: Margins
uid: "tdg00013"
---

:::grid 2 {rows=equal}
### Plain

A description.

The stage.
+++
### Listed

- one
- two

The stage.
:::
`,
    // Parts that are fenced divs around one paragraph, and a card with a word that has no break point.
    "divparts.md": `---
title: Div parts
uid: "tdg00040"
---

:::grid 2 {rows=equal}
::: {.label}
Label one
:::

::: {.facts}
Fact one.
:::

Body of card one.
+++
::: {.label}
Label two
:::

::: {.facts}
Fact two.
:::

Body of card two, which runs a little longer than the first card's body does.
:::

:::grid 2 {rows=equal}
Find it at [https://example.org/a/very/long/address/with/no/break/points/at/all/that/runs/past/any/phone/screen/width/1234567890](https://example.org/a/very/long/address).
+++
A short card.
:::
`,
    "wrapped.md": `---
title: Wrapped
uid: "tdg00011"
---

:::grid 2 {rows=equal}
<div class="part" style="margin:0;height:20px">A1</div>

<div class="part" style="margin:0;height:20px">A2</div>

<div class="part" style="margin:0;height:20px">A3</div>
+++
::: {.work}
<div class="part" style="margin:0;height:20px">B1</div>

<div class="part" style="margin:0;height:20px">B2</div>

<div class="part" style="margin:0;height:20px">B3</div>

<div class="part" style="margin:0;height:20px">B4</div>

<div class="part" style="margin:0;height:20px">B5</div>
:::
+++
<div class="part" style="margin:0;height:20px">C1</div>

<div class="part" style="margin:0;height:20px">C2</div>

<div class="part" style="margin:0;height:20px">C3</div>
+++
<div class="part" style="margin:0;height:20px">D1</div>

<div class="part" style="margin:0;height:20px">D2</div>

<div class="part" style="margin:0;height:20px">D3</div>
:::
`,
    "mixed.md": `---
title: Mixed
uid: "tdg00010"
---

:::grid 3 {rows=equal}
${card(1, "A prose card with a title that runs to several lines", "Some text.", "\n\n- a list\n- of two")}
+++
[[cards]]
+++
${card(2, "Short", "Short.")}
:::
`,
    // The same long heading on a German page and on the site's English one.
    "hyphens-de.md": `---
title: Seite
lang: de
uid: "tdg00041"
---

## Bürgerbeteiligungsveranstaltungen der Stadtentwicklungsgesellschaft: wer darf mitreden?
`,
    "hyphens-en.md": `---
title: Page
uid: "tdg00042"
---

## Bürgerbeteiligungsveranstaltungen der Stadtentwicklungsgesellschaft: wer darf mitreden?
`,
    // Chinese and Japanese pages on the English site, for the fonts each script gets. Not
    // named zh/ja: a root page with a language tag for a name is read as that language's edition.
    "han-sc.md": `---
title: 港口与灯塔 Harbour
lang: zh-Hans
uid: "tdg00043"
---

海天一色，灯塔独明。The keeper wrote in two languages.
`,
    "han-tc.md": `---
title: 港口與燈塔 Harbour
lang: zh-Hant
uid: "tdg00044"
---

海天一色，燈塔獨明。
`,
    "kana.md": `---
title: 港の灯台 Harbour
lang: ja
uid: "tdg00045"
---

朝の港に霧が降りて、船は静かに眠る。
`,
    "quoted.md": `---
title: Quoted
uid: "tdg00009"
---

The harbour board wrote to the keepers every spring, and the keepers wrote back.

> The lamp was lit at dusk and trimmed at midnight, and no ship was lost that winter.
`,
    "quotes.md": `---
title: Quotes
uid: "tdg00008"
---

:::grid {collage}
![Lead](p1.svg)
*Lead credit.*
+++
> ${CJK_QUOTE}

*Inscription*
+++
> ${KANA_QUOTE}

*Haiku*
+++
> ${LATIN_QUOTE}

*Essays*
+++
> ${LONG_CJK_QUOTE}

*Long inscription*
+++
![Fourth](p4.svg)
*Fourth credit.*
:::
`,
    "passages.md": `---
title: 段落
lang: zh-Hant
uid: "tdg00046"
---

秋季海灣文集由 North Dock 主辦，邀請各地的寫作者提交地方觀察筆記。

The autumn anthology invites readers and contributors to share coastal field notes in English.

- 參加者可以提交一篇或多篇筆記。
- Contributors may submit one or more field notes for the issue.

> 我們期待讀到你的來稿。

> We look forward to reading your coastal field notes this season.

投稿方式與完整說明請見 <https://example.org/harbor/autumn-issue/field-notes/guidelines>
`,
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"
header = "none"
`,
    // The subtitle stands beside the title.
    ".moss/theme/style.css": `.moss-folder-title, .moss-article-title, .moss-subtitle { display: inline; margin-block: 0; }
`,
  },
};
