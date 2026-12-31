# Authoring a moss site

Read `moss guide` first: it holds the rules every task shares.

The canonical worldview is already embedded in this skill. Always confirm live
vocabulary with `moss describe --json` — it reports the token names, values and
component vocabulary of the binary you are running, which is the only
authority. Never take a `--moss-*` name from prose, including this file.
Site-specific notes live in the project's `.moss/AGENTS.md` (if present).

## The one-sentence author model

Edit `.moss/theme/style.css`: override any `--moss-*` token in `:root {}` (light)
and `:root[data-theme="dark"] {}` (dark), then write ordinary CSS selectors for
the rest. No `@layer`, and no `!important` except to restyle a plugin's part of a page.

moss's default rules ship **compiled into the binary** — there is no readable
default stylesheet on disk anywhere in a site folder. Everything in the build output
(the `output` path `moss build --json` prints) is regenerated, not source. A themed site has at least two
stylesheets there: `_moss/style.<hash>.css` (the built-in defaults, minified to
one line with comments stripped) and `_moss/theme/style.<hash>.css` (a
hashed copy of your own `.moss/theme/style.css`), plus one
`_moss/css/<name>.<hash>.css` for each enabled feature (comments, email,
review). Never read any of them — the defaults alone are ~20k tokens of
unskimmable minified text — and never edit them: the next build overwrites all
of them. Read the defaults with `moss describe --css <selector>`; write
overrides in `.moss/theme/style.css`.

## Adapt, and never ship less

Keep three things legible: the **prose** (`.md` files), the **visual voice** (`.moss/theme/`) and the **shipped HTML**, preferring the cheapest representation that works (prose over markup, markup over code, shared rules over duplicated ones).

**Personalize, don't generate.** Find the closest existing pattern and adapt it. Generation from scratch scatters one-off HTML and gradient-soup themes; both erode legibility.

**Never ship less than the design needs.** moss has a low floor and a high ceiling: the simple parts of a site are plain markdown and folders, and anything a hand-built site can put on the web a moss site can put there too. When markdown cannot say something — an interactive drawing, a scroll-driven scene, a custom component — keep the words in markdown and take an escape hatch for the rest: raw `<svg>` or `<canvas>` in a partial, `.moss/theme/script.js`, a plugin. Do not cut the design down to what is easy in markdown. If moss blocks something the web can do, or forces a workaround, tell the user it is a moss gap and name the reproduction, rather than quietly shipping less.

## Canonical project shape and naming convention

- **A folder is a site (or a section); its name is the title.** Name the
  folder as you want the title to appear — moss does not case it for you.
  Add `logo:` on a home page (the site root's, or a language edition's own)
  to put a mark before that name in the nav — on every page, every
  language; `logo:` anywhere else in the site is read by nothing.
- **A grouping a folder can hold is a folder.** A research stream, a series or a section is a folder with its pages inside, and its `color:` and `cover:` on the folder's `index.md`. A page in two groups lives in one folder and is listed in the other with `also_in:`. Declare a term kind only for what folders cannot say, such as the people named across many folders.
- **A folder's pictures and files live in its `assets/` subfolder**, not loose beside its pages: `events/assets/poster.jpg` for `events/talk.md`, and the root's in `assets/`, so a person opening a folder sees its pages. Write the bare name (`![[poster.jpg]]`, `cover: poster.jpg`) and moss finds the file there; an `assets/` folder gets no page, listing card, navigation entry or sitemap line. Three things stay beside the pages: a page's own script and stylesheet (`talk.js` and `talk.css` beside `talk.md`), anything a source-owned HTML page links, and a folder's share picture (`cover.png`), which moss looks for in the folder it covers and not in its `assets/`. The editor stores a new picture beside its page unless `.moss/config.toml` sets `[editor] attachment_folder = "./assets"`.
- **The filename IS the title** (Obsidian-style). `My First Essay.md` → title
  "My First Essay". The only transform is hyphens and underscores becoming
  spaces — nothing is capitalized or reworded, so `about.md` titles "about"
  and `our-mission.md` titles "our mission", not "About" or "Our Mission" (a
  folder's own name goes through the same transform: `my-blog/` titles "my
  blog", not "My Blog"). Add `title:` whenever the title you want differs from
  that result even slightly; it is redundant, and safe to omit, only when it
  matches the filename's derived title character for character. What
  the page shows when its body opens with a heading, a hero or a picture:
  `moss guide "Which title a page shows"`.
  A name that starts with a date stamp (`2026-11-06 Autumn hotpot.md`) dates the page and the words after it
  are the title; a name that is only the stamp is an untitled, dated post (`moss guide authoring`, "Content structure").
- **Name files in their own language; pin a non-ASCII URL.** The
  filename-as-title rule lets a localized name title the page for you —
  `隐私.md` → "隐私". When the name isn't ASCII, add `url:` to keep the public
  path clean and stable: `url: privacy` publishes `隐私.md` at `/privacy`.
- **A folder's home page is a markdown file** whose stem is `index`, `readme`,
  `_index`, or `main`, **or** that is named after its folder (`recipes/recipes.md`
  is the home of `recipes/`). Every other `.md` file is an article.
  The site's own folder counts: copy a site whose home is `Harbour/Harbour.md`
  into a folder named `copy/` and the build, without a warning, makes
  `Harbour.md` an article and names the site "copy". Keep the folder's name
  in a copy, or set `home: true` on the home page so it survives any rename.
- moss classifies every page as **Article** or **Folder**.

### Which title a page shows

A body that opens with a `# Heading` whose text is the title is the page's one title, and moss adds none above it; so is the first `# Heading` of a `:::grid` at the top of the body, when its text is the title. A `:::hero` at the top (its picture an embed on its own line, first in the block) that holds words takes the title's place: a `# Heading` in it is the page's title, and without one the title is kept for screen readers only. A wide picture (wider than tall, at least 1200 pixels) alone above the page's only `# Heading` is that page's banner with no fence: write the picture, then the title. A logo, a portrait or a smaller picture stays in the column with its caption, and so does one with a width word (`|body`), a caption line under it or a second `# Heading` on the page. A page in the navigation takes any `# Heading` it opens with as its title, after a leading picture too. Anywhere else the page shows its title above the body, so a heading whose text differs follows it.

## Pages stay plain

The page holds every choice its writer makes: what groups together, how many sit in a row, their order, where a divider falls, which picture, the headings. Write those in Markdown and in moss's shortcodes with their documented options (`moss describe --json` lists them under `shortcodes`). A fact about the page goes in its frontmatter, where the theme reads it. The theme decides how that structure looks: type, colour, spacing, and how a cell that holds a picture and words arranges itself. It works through rules on the markup moss writes, the hooks `moss describe` documents, and site-wide tokens.

So a page carries nothing that only one stylesheet understands: no `::: {.team}` fence, no `{.class}` after text, a heading or a picture (moss prints those as text), no `<div class="…">`, no attribute of your own on a fence. And a theme rule never picks a layout by a page's address, a folder's name or one page's content (`body[data-path="/team/"]`, `body[data-section="work"]`, `img[alt*="Director"]`): the writer cannot see that choice in the page, and it breaks without a warning when the page is renamed or the theme changes. `body[data-page="home"]` is fine, since every site has a front page. A divider is Markdown's own `---`; a theme that wants a different mark styles `hr` once, for every page.

A choice the writer would want that Markdown and the shortcodes cannot say is a gap in moss, not something to patch in the page or the theme. It is closed with a general option that moss documents and `moss describe --json` lists, never with a class.

Reach for the plainest form that says it: Markdown first, then a wikilink or an embed, then a callout, and a fence last, for a layout words cannot state, such as words beside a picture (`:::grid 2`, or `:::grid 2 1:2`) or a sideways strip of pictures (`:::grid 3 {scroll}`). Questions and answers are headings or folded callouts (`> [!faq]- Question`) before they are an `::: {accordion}`, which adds only that one opens at a time. A footer's columns are the headings in `footer.md`, not grids. A link target needs no heading of its own: a block id names the block itself, so a paragraph or list item that ends in ` ^mission` gets `id="mission"`, and a line that is only `^mission` after a list, quote, callout or table names that whole block; a heading with the same id keeps it (authoring: "Before styling: where a fact lives"). A one-line lede under the title is `subtitle:`; a paragraph-long one is a title-less `> [!abstract]` callout, which moss draws without a label, not a `>` quote, which says someone else said it.

The theme styles a block by what it is, never by where it sits or what else is on the page: the lede is `.callout[data-type="abstract"]`, not the quote on the page that also has a logo gallery. A kind of page the site adds again and again (posts, events, news) gets a template whose `_template_folder` names its folder, so each new one starts the same way (`moss guide authoring Templates`).

The test, for every page: reading only its `.md` file, could the writer predict the layout and change it? Does the page still make sense under another theme?

#### Worked example: a team page

People sit in rows by role, the director in a row alone, each photo beside its person's name and bio. Written against the page's address, the layout lived only in the stylesheet, and the writer could not see why two people shared a row:

```css
body[data-path="/team/"] main > article { display: grid; grid-template-columns: 1fr 1fr; }
body[data-path="/team/"] .moss-grid:has(img[alt*="Director"]) { grid-column: 1 / -1; }
```

Written plainly, the page says it: one `:::grid` per role, its number the people per row, one person per cell.

```markdown
## Postdoctoral researchers

:::grid 1
![Portrait of Ana Ruiz|](ana.jpg)

### Ana Ruiz
Ana studies how rivers carry carbon to the sea.
+++
![Portrait of Ben Okafor|](ben.jpg)

### Ben Okafor
Ben builds the lab's field sensors.
:::
```

In a `:::grid 1`, an uncaptioned picture that opens a cell sits beside its words, small on a phone, with no theme rule; a captioned one stays above. Changing `1` to `3` puts three in a row, as cards with the photo above, and a new cell adds a person.

#### Checking pages with moss doctor

`moss doctor --surface` names, with its line, each thing in a page that breaks this: a classed div (`::: {.eyebrow}`), even on one page, a `{.class}` written after text, a heading or a picture, and a raw HTML block, which the theme and the editor cannot reach. It exits 1 when it finds any of these, or a theme rule that styles nothing or styles a block by its place among the page's blocks, a selector keyed on a page address or a class the theme invents, so a script or a hook can hold a site to plain pages. Bare `moss doctor` builds the site and runs this with the math, simplify and templates checks in one report (`--json` prints it as one object), and each finding names the guide section it enforces; `moss doctor --templates` names a folder of dated pages with no template, without failing; `moss doctor --simplify` names a setting that changes nothing in the build, a value every page of a folder repeats that `cascade:` can hold once, and a setting equal to its default, each as a line to delete or move.

## Rules every page and theme keeps

- Show a destination once. What the home page already shows (a set of listings, a map) is not also a nav item, and a nav item's page is not repeated on the home page; the same holds for a footer link that repeats the nav.
- No class or attribute of your own in a page, as `::: {.class}` or as
  `<div class="...">`: the layout is in Markdown and moss's shortcodes ("Pages
  stay plain"). Literal HTML earns its place only for semantics markdown cannot
  express — a `<nav>` or `<section>` landmark with an `aria-label`. Say so, in a
  comment, at the point of use. A hook that tells your own script which drawing
  goes here is the one exception, since it names content, not a layout: write
  it as `::: {fig=teapot}` (which emits `data-fig="teapot"`), or as a raw
  `<svg data-figure="…">`/`<canvas>` where the element itself is the drawing.
  Drawings and your own JavaScript: `moss guide authoring "Your own JavaScript and drawings"`.
- Never write inline `style="..."` — put the rule in `.moss/theme/style.css`.
- Leave the author's words as they wrote them: change layout, styling and structure around their sentences, never the sentences, unless they ask.
- To change how something looks, edit the stylesheet rule that already styles it; do not add a second rule after it that overrides it. Two rules fighting over one element leave the next reader guessing which one wins.
- Images and media use the standard form: `![](photo.jpg)`, written as a path relative to the page (or its bare name when it is in `assets/`). Wikilinks (`![[photo.jpg]]`) work too and find the file by name. Either way moss resolves the file, so never write a site-absolute or `https://` address for a file in the folder.
- Links to pages keep the form you wrote: a relative path or a wikilink, which moss resolves to each page's own relative address. Never rewrite them as site-absolute or `https://` addresses, and select a body link by that relative form (`principles/`, `../about/`), not by a leading slash. Links in slot files such as `footer.md` build site-absolute (`/collections/`).
- A deck (standfirst) is a `> blockquote` as the first thing in the body. moss
  injects the title itself, so the deck sits directly under it — do not write a
  `# Title` above the blockquote to position it.
- Frontmatter is for metadata and declared controls, never prose. Some of those
  controls *are* visual — layout, cover, children rendering, content width — so
  check `.frontmatter[]` before reaching for CSS to do something a declared
  field already does.

## Harvest, don't unilaterally invent

If a pattern recurs across pages, tell the human — don't canonicalize a new
class yourself. Site-local classes with clear CSS are fine; minting a
contract-shaped name from one site's habit is not.

## Before styling: where a fact lives

A fact is a field, and moss places it. Before writing CSS, a classed div or HTML for something a page states (a date, a credit, a place, a role, a label), stop at the first of these that holds:

1. It is a fact about this page: declare a field with a `place` in `.moss/config.toml` (Declared fields, below), and write the value in frontmatter.
2. Every page in a folder shares the value: write it once in `cascade:` on the folder's home page; a page's own value wins, then the nearest folder's.
3. Several facts read as one line: a group field, `type = "group"` with `of = [...]`, draws the parts that have a value, in order.
4. A picture needs its crop or framing: display words on the embed, `![[photo.jpg|focus:30%,20%]]` keeps that point in view, `|contain` shows it whole (Embedding media, below).
5. A section a link must reach: a heading's own words already give a clean id (`## Opening hours` is `#opening-hours`, punctuation dropped); add `{#hours}` only to give it a different name, linked as `[[Page#hours]]`.
6. A place a link must reach that has no heading: a block id, written as Obsidian writes it, names the block's own element. `Text. ^nodes` at the end of a paragraph names that `<p>`; at the end of a list item's text (`- item ^nodes`) it names that `<li>`. A line that is only `^nodes`, after a blank line, names the whole block before it: a list, quote, callout or table. Link it as `[[Page#^nodes]]` or `/page/#nodes`; `![[Page#^nodes]]` embeds that block; an id inside a quote or callout embeds the whole quote or callout. An id a heading on the page also has stays with the heading, and a `^id` on a heading line is dropped (link a heading by its name); the build warns for both.

Only then style it, with the rungs below. Never write `{.class}` on an image, link or inline span: other markdown tools print it as text.

## The four styling rungs

The pages are what the site's owner keeps editing, so keep them plain. Of two routes to the same design, take the one that leaves less markup in the pages: a convention or a selector over a shortcode, a shortcode over HTML. Every `:::` fence, `{.class}`, `{#id}`, definition list (`: ` lines) or HTML block in a page is something the owner must keep intact on every edit and that other markdown tools show as clutter. When a design is done, list what the pages still carry (`grep -rn --include='*.md' --exclude-dir='.*' '^:::\|^: \|{[.#]' .`) and keep each one only if no field, convention or selector could replace it; "Style by what the content is", below, shows the selectors that replace buttons, fact tables and section anchors.

When a design call needs a visual treatment, stop at the first rung that reaches it:

1. **Token override.** Set `--moss-*` tokens in `:root {}`. Run
   `moss describe --json` for every current token name, its light value, and its
   `dark_value`. To keep nav/buttons neutral, set
   `--moss-color-ui-accent: var(--moss-color-text)`; to accent links in prose
   at rest, set `--moss-link-color` (and `--moss-link-hover-color`).
2. **Selector on semantic HTML.** Target the existing semantic structure (a
   heading, a blockquote, a list) with a plain CSS rule. No new markup. Select
   by what an element holds (`:has()`) before adding a
   class: "Style by what the content is", below, has checked
   selectors for bands, columns, cards and anchors.
3. **A declared field with a `place`, or a shortcode option.** First ask
   whether the content is a fact about the page (a year, a count, a role, a
   place). If it is, declare it as a field and give it a `place` (see Declared fields below),
   so moss draws it from frontmatter instead of a block repeated on every page.
   If it is a choice about the page's shape (how many per row, which column is
   wider, a band across the window), write it with the shortcode and option that
   say it (`:::grid 3`, `:::grid 2 1:2`, `{screen}`). If neither reaches it, it
   is a gap in moss (`moss guide`, "Pages stay plain"), not a place for `::: {.your-class}`. A heading takes no class or key=value: `## Title {.x}` prints the braces as text, in the heading and in its anchor id, and the build warns. A lone `{#id}` is the exception: `## Title {#id}` names the heading's anchor. The warning looks at `#` headings that start a line: a heading inside a blockquote or a list item, and a setext heading (underlined with `===` or `---`), are not checked.
4. **Structural override.** Re-lay-out a page against moss's defaults: scope to
   a declared attribute (`body[data-page="home"]`, `[data-theme="dark"]`), never
   a page's address or a folder's name, set
   the component's declared custom properties rather than re-declaring its
   layout, and read `moss describe --css <selector>` for the rules you are
   displacing. Reach here when a whole page has a different shape, not when one
   element has a different colour.

After moving a theme rule onto a new selector, build and run
`moss doctor --surface`: it names every rule in `.moss/theme/` that matches no
element on any built page, which is how a rule left on a class the pages no
longer carry shows up.

Rung 4 exists because rungs 1–3 restyle a component and some designs need to
re-lay-out a page. It is the last rung, not an escape hatch: `moss describe`
lists which properties a component exposes precisely so that "override the
layout" stays a supported operation rather than a fight with the cascade.

### Style by what the content is, before adding a class

Rung 2 reaches further than it looks. CSS `:has()` selects an element by what it holds, so a layout that seems to need `::: {.class}` fences needs none, and the page stays plain Markdown its owner can edit without a fence to break. Each selector below was checked on a built site against the same design written with classes:

- The band that holds the page's title, and every other band: `article.container > .moss-grid:has(> .moss-grid-card > h1)` and `article.container > .moss-grid:not(:has(> .moss-grid-card > h1))`.
- A column by what it holds: `.moss-grid-card:has(> h1)` for the column with the title, `.moss-grid-card:has(> .moss-cards-container)` for the column with a listing embed.
- A statement set apart from the text around it: write it as what it is, a quote (`> …`), and style `article.container > blockquote`. It keeps its look wherever its author moves it.
- A lede, the paragraph under the title that says what the page is about: write it as a title-less `> [!abstract]` callout (or `[!summary]`, `[!tldr]`) and style `.callout[data-type="abstract"]`. moss draws no "Abstract" label over it, where Obsidian does, on purpose; a title or a fold (`> [!abstract]-`) brings the label back.
- A card in a grid: a cell that opens with a bold line, `.moss-grid-card:has(> p.moss-bold-line:first-child)`. moss marks a paragraph that is one bold run and nothing else `class="moss-bold-line"`, anywhere on a page; a sentence with one bold word does not get it, which `strong:only-child` cannot tell apart because it does not see the text around the bold. moss draws nothing for the class.
- A band's anchor: write the band's heading as the plain name of what it holds (`## Opening hours`). moss names the heading from its text, so the nav links to `/#opening-hours` with no `{#id}`, and rewriting the heading never breaks that link. A lone `{#id}` on a heading, or on a `:::grid` in its braces (`:::grid 2 {#hours}`), is for an anchor that must differ from the heading's text; the other typed blocks (`:::gallery`, `:::buttons`, `:::hero`) do not carry an id and the build warns if one is written.
- A page's sections, with `sections: true`: `.moss-section` is each `##` heading and what follows it, `.moss-section:nth-child(1 of .moss-section)` the lead before the first one (on a page that opens with `##` there is no lead, and it is the first `##` section), `.moss-section:nth-child(even of .moss-section)` every other section, and `.moss-section:has(> .moss-grid)` a section by what it holds. The endnotes and a hero are sections too, without that class, so `article > section` also matches them.
- A `screen` band whose content keeps the text measure: `padding-inline: max(var(--moss-container-padding), calc((100cqi - 1240px) / 2))`. A percentage there resolves against the text column, not the band; `cqi` measures the page.

Style a block by what it is, never by where it sits among the page's blocks, so a page keeps its look when its author moves a section. A rule that reads a body block's position (`article.container > p:first-of-type`, `.moss-article-title + p`, `:has(+ …)`, `:nth-child()`) restyles whichever block lands there. Placing a block by number is fine when the selector names what it is (`[data-field="stand"] { order: 2 }`, `.moss-facts > .x { grid-column: 2 }`). Order inside one block moves with the block and is fine: `ul > li:last-child`, `.moss-grid-card:first-child > p:first-child`. To set blocks side by side, put them in a `:::grid` and key on its cells. One exception: a rule that sets only the space or the line between two blocks (`margin-block-*`, `border-block-*` and their `top` and `bottom` forms) may read a neighbour, as `p + p { margin-block-start: 0.75em }` does. Padding is not one of them, since on a block with a background it changes the block itself, unless the same rule sets that side's border to 0 or none (`padding-top: 0; border-top: 0`). The build warns where the selector alone shows that a rule reads a body block's position; `moss doctor --surface` matches the rest against the built pages and lists each with its line.
- A row of buttons: a paragraph made only of links, one per line. moss marks such a paragraph `class="moss-links"` (a link around a picture does not count, and a sentence holding a link does not get it), so `p.moss-links > a` styles each button and `p.moss-links > a:only-child` is one call to action alone in its paragraph. moss turns the line break between links into a `<br>`, so `a + a` never matches; hide it with `p.moss-links > br { display: none }`. moss draws nothing for the class. This replaces `:::buttons`.
- A linked title, a heading whose words are a link: `h3:has(> a:not(.moss-heading-anchor))`, and `h3 > a:not(.moss-heading-anchor)` for the link itself. A heading that ends in a link, emphasis or code has its permalink mark, `<a class="moss-heading-anchor">`, as a second link of its own, so a plain `h3 > a` also matches that.
- A page or a card by its term or choice value: a card credited under a term kind with `cards = true` carries `data-term` and `data-value`, and a placed `choice` field carries `data-value`, so `.moss-card:has(.moss-credit[data-term="marks"][data-value="wanted"])` selects a card and `article:has([data-field="mark"][data-value="wanted"])` a page, with no class in the content.
- A table of facts: a list whose items open with the label in bold, the value on the next line (`- **Capacity**` then `  about ten people`), styled by `ul:has(> li > strong:first-child)`. The label can sit in its own column with `position: absolute` on `li > strong:first-child` and a matching `padding-inline-start` on the item; the line break after the label is a `<br>`, hidden as above. Definition lists (`Term` then `: value`) are not CommonMark: GitHub and most editors show the colon lines as written.

- A register of dated entries, one row each (a bibliography, a list of talks): a listing embed with `style:list` writes each entry as `.moss-prefix-link` holding `.moss-prefix-link-prefix` (the `time`, then each `card = true` field as `.moss-card-field`) and `.moss-prefix-link-title`. `display: grid` on `.moss-prefix-link` with `.moss-prefix-link-prefix { display: contents }` puts the year in its own column, the title beside it and the fields under the title; a field's `data-field` picks one out. A journal's name italic inside a venue line is written in the field's value (`venue: "*Example Journal,* 4(2): 1-7"`), not as a rule that italicises the whole field.
- A title with a line of data above it, such as a date or a category the reader filters by: two headings, `#### 2026` then `### The book's title`, styled by the level of the upper one, `article > h4`. Each heading keeps its anchor, and the page reads as an outline in any editor. The upper line is content, never a name for the section.
- Detail on demand: a folded callout (`> [!note]- Background` with the paragraphs quoted under it) is a native `<details>` that starts closed. `.callout` and `summary.callout-title` restyle it as a quiet label, so the page shows its first lines and keeps the rest one click away with no HTML in the Markdown.
- A folded callout drawn as a row the reader opens: `details.callout` for every folded one, `details.callout[data-type="quote"]` for one type, with `summary.callout-title` as the row and `.callout-content` as what opens.
- Pages from several folders as picture cards: a `:::grid` cell holding only `[[Page]]` is that page's card, `.moss-grid > a.moss-card` (a cell holding only a text link is a card too, a link to another site included), with `.moss-card-cover`, `.moss-card-title`, `.moss-card-meta` and `.moss-card-description` inside it.
- A wall of linked pictures: `.moss-grid:has(> a.moss-grid-card[data-kind="link"])`, a grid whose cells are each a picture inside a link and nothing else.
- The footer's parts, with no HTML wrapper in `footer.md`: `body > footer > .moss-subscribe` is the subscribe form, `body > footer > .moss-grid` the link columns and `body > footer > p` the lines around them.
- A row of equal choices, none of them the main one: a paragraph of two or more links, `p.moss-links:has(> br)`, which leaves a lone link on its own line a plain link. A `:::buttons` row is for a main action and its alternatives, since moss draws its first button filled.
- The home page's own hero and header: `body[data-page="home"] > .moss-hero` and `body[data-page="home"] > header`, with no class on the hero's fence.

Some shapes have no hook of their own, and a selector for one keys on how the author happened to write it: credits under a work's heading as a list whose items open with the role in bold (`article ul:has(> li > strong:first-child)`). Such a selector also matches any other content written the same way, and stops matching when the author adds a line. Use one only with the count below, and bound it (a level of heading, a number of items).

On a personal site built this way the theme named no class of its own: `moss doctor --surface` listed none, the pages held no braces and no HTML, and the only fence was the picture block for the opening and closing pictures. Write the selectors before reaching for a class, and run that check before calling a theme done.

A selector list inside `:is()` takes the specificity of its strongest member. When a group of roles shares one `:is()` list (the main button and the secondary one, say), write each role's rule with the same list, or a weaker rule written later loses to it.

The result is a page in standard Markdown, which reads the same in any editor and on GitHub, with the design in the theme. Before adding a fence or a brace, check whether the content already has a shape a selector can find.

To tell whether a change held, build the site before and after and compare the positions of the main blocks at a desktop, a laptop (1024 to 1280), a tablet and a phone width. Then check every built page, not only the one you changed: a selector chosen by content matches wherever that content occurs. Count it: run the selector on every page of the built site and compare the total with the number of places you meant, since one match too many is a different kind of content with the same shape (a rule for credits under a heading also restyled a short jury list). When classes come out of pages that already look right, take full-page screenshots of each affected page before and after at a desktop and a phone width and compare them pixel by pixel; what differs is either a mistake or a change you can name. A class neither your theme nor moss has a rule for (`moss describe --css .name` prints none) is deleted with no other change, and the built pages then differ only in that attribute. `moss doctor --surface` lists rules that match nothing, and the class names your theme invents that moss does not write, each marked as used in pages or nowhere: a short list means the page is styled by what it is, a long one means the Markdown is carrying design.

A text field shows focus on its own edge, never as a ring inside or outside it, and moss draws it that way on every field it ships (subscribe, search, request and comment forms): an underlined field's underline and a boxed field's border turn `--moss-focus-ring` (the UI accent unless the theme sets it) and thicken to 2px without moving anything. To change how focus looks, set `--moss-focus-ring`; a theme that draws its own underline on a field reads `--moss-field-edge` for the underline's colour, and moss sets that on focus. A theme's site-wide focus ring should exclude fields, for example `:focus-visible:not(input, textarea, select)`, so a field never shows two treatments at once.

After a reader subscribes, the button becomes a circle one line of the confirmation across, with a check inside. The success circle's size and shape are moss's and a theme cannot change them; a theme sets its colour and border, and its size through `--moss-subscribe-status-size` and the form's line height.

#### A press answers at once

A press answers at once. A button that sends or waits (subscribe, sign in, request, pay) changes the moment it is pressed, and while the answer is on its way, through a bot check, a server or an email, it shows a loading state; it never sits unchanged. moss's subscribe, request and comment forms do this: the label gives way to a spinner the instant the button is pressed. A form a theme writes itself, in a page's HTML or in `.moss/theme/script.js`, uses the same button instead of a spinner or a "Sending…" line of its own:

```html
<form data-state="idle">
  <input type="email" name="email" required aria-label="Email">
  <span class="moss-btn-slot">
    <button type="submit" class="moss-btn">
      <span class="moss-btn__label">Send</span>
      <span class="moss-btn__spinner" aria-hidden="true"></span>
    </button>
  </span>
</form>
```

The submit handler's first lines, before any `await` (a bot check included), set `form.dataset.state = "loading"` and `aria-disabled="true"` on the button; when the answer comes, set `idle` again, remove `aria-disabled` and say what happened. moss's stylesheet draws the spinner in any `.moss-btn-slot` inside an element whose `data-state` is `loading`, in the button's own colours, at the button's own size. Do not mark the form `class="moss-subscribe-form" data-moss-hosted="true"`: that pair hands it to moss's subscribe script, which sends it as a subscription.

A form that posts to a moss service may be refused with a bot check: status 403 and a JSON body with `need_captcha` and `captcha_url`. `mossTheme.botCheck(url)`, there for every theme with a `script.js` or `script.mjs`, runs it. It shows nothing unless the check needs the reader, and then opens over the page, a modal `<dialog>` of the theme's own included. It answers `true` when the same request should be sent once more (the check passed, or could not finish and the service lets the reader through) and `false` when the reader closed it. The theme needs no frame and no waits of its own:

```js
let res = await post();
if (res.status === 403) {
  const refused = await res.json();
  if (refused.need_captcha && refused.captcha_url) {
    if (!(await mossTheme.botCheck(refused.captcha_url))) return show("idle");
    res = await post();
  }
}
```

Ask with `if`, never in a loop: a second refusal is an error to show. `botCheck` throws only when it cannot load, which belongs in the form's own error line.

To check a button, hold its request back and press it. In Playwright, route the page's requests before it loads (`context.route("**/*", ...)`): let GET through while the page loads, abort anything else, and from the moment of the press hold every request two seconds and then abort it, so nothing is sent. Fill the form's fields first, since a submit button sends nothing while its form is invalid, then click and confirm that within 150 ms the button's text, its label's or spinner's opacity, or its disabled state has changed. A check that waits for the final answer passes a button that sat still for the whole wait.

#### A refused press says why

A refused press says why. When a form cannot be sent because a field is empty or malformed, the press is answered at once on the page: the reason beside each field, focus on the first one, and the form's status line, which screen readers announce, naming what is left. A greyed-out button or the browser's own bubble says nothing a person can rely on: the bubble vanishes on scroll and is never read out, and a disabled button gives no reason at all, so the submit button stays enabled until the request starts. moss's request, subscribe and comment forms do this. A form a theme or plugin draws itself gets it by following the same markup and adding `data-moss-check`; moss's form script then checks the form before the form's own submit handler runs:

```html
<form data-moss-check>
  <div data-field="start" data-required="true" data-missing="Choose a time.">
    <span data-field-name>Start</span>
    <button type="button" aria-pressed="false">10:00</button>
    <p class="moss-form__error" id="start-error" hidden></p>
  </div>
  <label data-field="phone" for="phone">
    <span data-field-name>Phone</span>
    <input id="phone" name="phone" type="tel" required>
    <span class="moss-form__error" id="phone-error" hidden></span>
  </label>
  <button type="submit">Pay</button>
  <p class="moss-form__status" aria-live="polite"></p>
  <div hidden><span data-copy="required">Fill this in.</span><span data-copy="email">Enter an email address like name@example.com.</span><span data-copy="left">Still to fill in:</span><span data-copy="sep">, </span></div>
</form>
```

Each `[data-field]` is a field: a box holding its control and a `.moss-form__error` line, or a control on its own, whose reason then goes in the status line. A `required` control must be filled; `data-required="true"` on a box needs one of its choices checked or one of its buttons pressed (`aria-pressed="true"`); `data-missing` gives that field its own words. The `data-copy` spans hold the shared words in the page's language. The form must be sent by its submit button or `requestSubmit()`: `form.submit()` fires no submit event, so nothing checks it. A plugin whose block draws such a form sets `"forms": true` on the block in its manifest, so a page that places the block loads moss's form script.

To check a form, press its submit button with every field empty, in Chromium and WebKit at phone and desktop width, holding back any request as above: the first field to fix has focus and `aria-invalid="true"`, its `aria-describedby` names a visible line with its reason, the status line holds the names of what is missing, and nothing was sent.

### Rung 4 in detail

The first three rungs restyle a component in place. Rung 4 is for the other
kind of design call — a page whose whole shape differs from the default: a
front page that is one full-bleed image, a section index laid out as a poster
wall. Three moves, in order:

**Scope to a declared attribute.** `moss describe --json` reports `scope_attributes`: the attributes moss guarantees it sets, on which element, with which values. Scope to those, not to something merely unique to this page. `data-path` carries the page's published address, but a layout keyed on it (`body[data-path="/team/"]`) is a choice the page's writer cannot see and that breaks when the page is renamed: write the choice in the page instead, as a shortcode option or a frontmatter setting such as `content_width`, and style the structure it produces for every page (`moss guide`, "Pages stay plain"). To give a whole folder an accent, put `color: "#a3312a"` on the folder's home page: that page and every page under the folder then carry `data-section="<folder>"` and `--moss-section-color` on `<body>`, and a listing card for such a page carries the same property. `color:` on an ordinary page colours that page alone and beats its folder's colour; `data-section` still names the folder, and is the page's own name only where no folder is coloured. Accent colours are often poor text colours, so moss also writes `--moss-section-text`: the same hue, adjusted until it reaches 4.5:1 contrast against moss's default page background, one value each for light and dark, switching with `data-theme` like moss's own colour tokens. Write `color: var(--moss-section-text)` for text in the section's colour and keep `var(--moss-section-color)` for fills, borders and anything that is not text. The guarantee is against moss's default background, so a theme that changes the page background checks its own contrast. Style a section with `[data-section]` and `var(--moss-section-color)` instead of `body[data-path^=…]`, which breaks when a folder is renamed. To style one kind of listing, scope to what its wrapper says about it (declared on `.moss-cards` in describe's `components`, not in `scope_attributes`): every `.moss-cards` carries `data-list-axis` (`date`, `weight`, `title`: its order) and `data-list-holds` (`entries`, `collections`, `mixed`: whether its cards are pages, folders and terms with a count, or both), so `.moss-cards[data-list-holds="collections"]` styles a listing of folders apart from a listing of pages, with no page address. A folder's listing also names the folder it lists, `data-list-folder="/reading/"` (the form `body[data-path]` takes, with the language folder in front on a translation), on every page that draws or embeds it, so `.moss-cards[data-list-folder="/reading/"]` styles the reading list wherever it appears; scope a kind of listing that way rather than by `body[data-path^=…]`, which also catches every other listing on those pages. A hand-picked `:::grid` lists no folder and carries none.

```css
body[data-page="home"] .moss-hero { --moss-hero-object-position: center; }
```

**Set the component's custom properties.** A component's declared properties are its supported configuration surface — they are the difference between reconfiguring a component and fighting it. Re-declaring `grid-template-columns` on an internal class breaks on the next release; setting `--moss-card-min` does not. These replace selectors themes used to write by hand: `--moss-header-bg` and `--moss-header-ink` paint the header band and its nav links and site name (a `header=over` hero still wins on its own page), `--moss-header-rule` sets the hairline under the navigation (`transparent` hides it on a banded header), `--moss-menu-bg`, `--moss-menu-ink` and `--moss-menu-link-size` restyle the phone menu (below 320px the nav links become a full-screen sheet under the header, on the header's background and in its ink unless these are set), `--moss-footer-bg`, `--moss-footer-ink` and `--moss-footer-rule` do the same for the footer, and `--moss-cover-color: transparent; --moss-cover-ink: var(--moss-color-text)` gives plain cards on the page background with readable text. Set them on `:root`, with dark-mode pairs.

**Widths include the gutter.** `--moss-site-max-width` and `--moss-nav-width` are the container's whole width with `box-sizing: border-box`, so the text and nav links sit one `--moss-container-padding` inside each edge: at `800px` and a `2rem` gutter the container's content box is `736px` wide (article text is further capped by `--moss-content-width`). Two controls set widths and neither moves the other: `content_width: wide` makes the whole page column `calc(50 * var(--moss-reading-size))` (900px at an 18px reading size) and `full` makes it `--moss-site-max-width` (`screen` gives the same column and also widens the page's top-level grids and bands to the window), so to retune wide pages set `--moss-content-width` on `body[data-content-width="wide"]` (set on `:root` it changes only default pages); `--moss-width-wide` (1008px at 18px, capped at the site max) is the width of a single block marked `wide`, such as `![alt|wide|](x.png)`, and does not touch the page column. The header and floating navigation follow each page's reading column by default. On pages with a sidebar, they span both columns. For a consistent width across pages, add `body { --moss-nav-width: var(--moss-site-max-width); }` to the theme. The nav's inner edge follows `--moss-container-padding` as well as `--moss-nav-width`, so a theme whose bands use a gutter of their own sets both on `header` to line the nav up with them.

**The header's vertical spacing has three owners.** `header` has the top padding (`--moss-space-lg`) and a bottom padding (`--moss-space-sm`), `.main-nav` has a bottom margin (`--moss-space-sm`), and `.nav-content` has the padding above the hairline rule (`--moss-space-md`); change the one that owns the gap you see, in `.moss/theme/style.css`.

**The side gutter.** `--moss-container-padding` is the page's side gutter from 48rem up (`2rem`); `--moss-container-padding-narrow` (default `1.5rem`) is the gutter below 48rem, so set that one to change a phone's gutter (`1rem` for 16px) and leave the desktop alone. It is the one inset every container takes (the header's nav, the article, comments, the footer, a sidebar page), so a theme that moves the nav into a side column sets it once on `header` or `main` instead of overriding each element's padding. The section headings in a page's text use the body face: `--moss-font-heading` sets the page, folder and card titles, and `--moss-font-section` sets the section headings. A page's running text uses the body face too; `--moss-font-reading` gives it a face of its own (a serif text under a sans interface, say), while the date line, byline, cards and forms keep the body face.

**The ground behind a picture.** `--moss-picture-ground` is the colour behind a picture that does not fill its box: a card cover fitted with `--moss-card-cover-fit: contain` or shaped by `--moss-card-cover-ratio: auto`, a card's empty cover slot, and a collage picture shown whole. It is the surface colour by default; set it once under `:root` and every such picture sits on the same ground.

**Fonts by language.** moss's font stacks split by the page's language: Latin faces first by default, Han faces first on a Chinese, Japanese or Korean page. To change one language's faces on a bilingual site, set `--moss-font-heading` or `--moss-font-body` under `html:lang(en)` (or that language's tag) instead of `:root`, and the other language's pages keep theirs. On a Chinese, Japanese or Korean page the two tokens take moss's Han stacks, `--moss-font-body-han` and `--moss-font-heading-han` (Traditional faces first on a `zh-Hant` page); to put a face of your own in front and keep them behind it as the fallback, write `html:is([lang|="zh"], [lang|="ja"], [lang|="ko"]) { --moss-font-heading: 'Your Face', var(--moss-font-heading-han); }`, and the same with the body pair. Give each `@font-face` a `unicode-range` for the script its file covers, so text in the other script never downloads it (a Han font hosted whole is the exception: see the next paragraph).

**A Han font of your own.** Put the font file in `.moss/theme/` as `.ttf` or `.otf` and declare it with one `@font-face` that has no `unicode-range`. moss publishes it in about a hundred slices, each declared with its own `unicode-range`, so a page fetches only the slices its text uses, and a character your pages do not use yet still draws in your face. The slices follow the site's `lang`: Traditional (`zh-Hant`, `zh-TW`), Hong Kong (`zh-HK`), Simplified (`zh`, `zh-Hans`), Japanese (`ja`) or Korean (`ko`). Host the variable TrueType file if the font has one: it serves every weight in about two thirds of the bytes of two static files. A font whose licence forbids subsetting is published whole, with a build note. Do not cut the font into ranges yourself; the slices are encoded once per font and kept on the computer for every site that uses it.

**Bold in a hosted font.** Bold text is set at a medium weight, `--moss-font-weight-strong` (480). When the family leading `--moss-font-body` is one your theme hosts with `@font-face` and it has no face from 401 to 500, where a browser would fall back to Regular, moss sets that weight to the family's lightest face above 500 (700 for a Regular and Bold pair); a weight your theme sets itself is kept. Headings, at `--moss-font-heading-weight` (480), draw in whatever face that weight reaches, Regular in such a pair; set the token to 700 for Bold headings.

**The title size.** `--moss-title-size` sets the size of a page's title and a folder's title at every width (a length or `clamp()`). Unset, an article's title follows the reading size (40px by default) and a folder's title is 32px on a desktop and never larger on a phone.

**Centre a short last row.** moss's card grid fills each row from the start, so a last row with fewer cards sits at the start of the line. To centre it, lay the grid out as a wrapping flex row of cards of one width: `.moss-cards[data-layout="grid"] { display: flex; flex-wrap: wrap; justify-content: center; }` and `.moss-cards[data-layout="grid"] > .moss-card { display: block; flex: 0 1 var(--moss-card-min, 280px); min-inline-size: 0; }`. Each row then holds as many whole cards as fit, centred, and the cards keep one width instead of stretching to fill their row. The `display: block` is needed whenever a theme lays `.moss-cards` out as anything but moss's grid, because a card's cover and text are rows of that grid and collapse without it.


**Content images.** Every content image carries its `width` and `height`, and moss sets `block-size: auto` on it. Never set `width: auto` or `inline-size: auto` on `article img` (or any rule reaching content images): a lazy image that has not loaded yet then has no width and measures 0 by 0 until it is scrolled near, so the page shifts and a full-page capture shows gaps. Size them with `inline-size: 100%` or a `max-inline-size` instead.

**Read the rule you are displacing.** `moss describe --css <selector>` prints
every shipped rule mentioning that selector, across all of moss's stylesheets,
with its `@layer` and its comments. Read it before overriding it — half of a
default you did not know about is worse than none of it.

Everything you write lands in the `themes` layer, which is last, so your rules already beat moss's. If you find yourself reaching for `!important` against one of moss's rules, the selector is wrong, not the specificity.

## Dark mode

For a light-only design, set `color_scheme = "light"` under `[site]` in `.moss/config.toml`. moss fixes the page and browser colour scheme to light, ignores saved and OS dark preferences, and omits only the theme toggle; search and language controls stay. `"dark"` fixes the dark palette the same way. The default, `"auto"`, keeps the reader's choice. Keep dark CSS under `:root[data-theme="dark"]`, never an OS media query.

moss sets `data-theme="dark"` on `<html>` **before the first paint** (via an
inline script), so the browser never shows a flash of the wrong theme. One dark
block covers both the manual toggle and the system preference.

Set tokens in `:root {}` (light) and `:root[data-theme="dark"] {}` (dark). Do
not write an `@media (prefers-color-scheme: dark)` block — moss handles that for
you via `data-theme`.

A theme that sets a colour token on `:root` without the dark counterpart wins over moss's own dark values, silently: dark mode then paints the light background behind light text. The build warns once per theme file, naming each such `--moss-color-*` token; every colour token declared in `:root {}` needs its pair in `:root[data-theme="dark"] {}` (an `@media (prefers-color-scheme: dark)` block does not count).

Example — a warm "lamplight" dark palette:

```css
:root {
  --moss-color-bg: #faf7f2;
  --moss-color-text: #2c2825;
  --moss-color-accent: #7c5c3e;
}

:root[data-theme="dark"] {
  --moss-color-bg: #1e1a16;
  --moss-color-text: #e8e0d5;
  --moss-color-accent: #c4956a;
}
```

A `logo:` image is not exempt from this. Dark ink on a transparent background disappears against a dark `--moss-color-bg`, and moss ships no dark-mode handling of its own for it — the nav logo is a plain `<img class="site-logo">`, so the fix is ordinary CSS scoped to `:root[data-theme="dark"] .site-logo {}`, the same selector pattern as any other dark-mode override. Two ways: point at a second file (`content: url("logo-dark.svg");`), or recolour the one file with a filter (`filter: invert(1);`, right when the mark is a single flat colour on transparency). Do not let the SVG recolour itself with its own `@media (prefers-color-scheme: dark)` rule: inside an image that rule answers to the reader's OS setting, while the page's theme is the reader's choice on the toggle first and the OS only when they have made none. A reader on a dark OS who picks the light theme then gets the light-on-dark ink on a light page, and nothing in the build reports it. (A favicon is the opposite case: it sits on the browser's tab strip, so the OS rule is right there.) An SVG that recolours itself with its own `@media (prefers-color-scheme: dark)` rule follows the page's theme in Chrome and Firefox, because moss sets `color-scheme` on `<html>` with the theme; Safari gives an image the OS setting instead, so where Safari must match use one of the two ways above.

## Quiet chrome

moss splits "accent" in two: `--moss-color-accent` is the content accent (links
in prose), and `--moss-color-ui-accent` is the chrome accent (nav, buttons). To
keep chrome neutral, point the chrome one at the text color:

```css
:root {
  --moss-color-ui-accent: var(--moss-color-text);
}
```

That makes buttons and nav blend with the surrounding text. Links in prose
rest in the text color, underlined, and take `--moss-color-accent` only on hover
and focus. To accent them at rest, set `--moss-link-color`, and set
`--moss-link-hover-color` to a different color (for example
`var(--moss-color-accent-hover)`) so a hover or focus still shows. Run
`moss describe --json` for the current values.

### The header's navigation

A site with a theme stylesheet (or a page with its own) keeps the flex header that stylesheet is written against: the name, then `.nav-right` holding the menu button, the links and the toggles, in that order; when the row no longer fits, the name and the toggles keep the first row and the links move to a second (`data-nav-split` on `.nav-content`). Without one, moss's own header lays out as follows. With a plain site name, the toggles sit at the end of the header's first line from the first paint, the name wraps beside them, and the nav links follow on that line when they fit beside the name's last line; otherwise they sit at the end of the header under the toggles. The toggles and links are centred on the first line, so a logo taller than the toggles sets its height. Links on a row of their own take that height too, so shrink a tall logo on narrow screens (`@media (max-width: 47.999rem) { .site-logo { block-size: 2.25rem; } }`). Size `.site-logo` in px or rem, or in em of the site name's size (moss's own is `1.15em`, with its width following the image). A breadcrumb trail is measured instead: when the one row no longer fits, the trail and the toggles keep the first row and the links move to a second row under it, after the outer and toggle gaps are drawn in on a phone (`data-nav-compact` on `.nav-content`); on a phone a breadcrumb header holds each row at the toggles' height (`--moss-nav-toggle-size`, `2.25rem`), so a theme that resizes the toggles sets that property and the rows stay equal. At 20rem and narrower the links fold into a menu button and a sheet; a theme that wants that menu up to its own breakpoint writes one line in its own media query, `@media (max-width: 48rem) { :root { --moss-nav-menu: sheet; } }`, and none of the sheet's rules. A theme that sets `flex-wrap: nowrap` on `.nav-content` keeps the one row, with a plain name or a trail: the links that no longer fit scroll sideways inside it (`data-nav-scroll`) instead of moving below. A theme that sets `display: contents` on `.nav-right` has laid the header out itself, with a plain name or a trail: moss leaves it as the theme placed it, and a long name wraps as the theme's `white-space` says. To keep the nav on one row, use fewer or shorter nav entries (`nav_label:` gives a page a shorter name in the nav than its title) or a smaller logo.

moss marks the current page's nav link with a 2px rule under it (`.main-nav a.active`, a bottom border in `--moss-color-ui-accent`). That rule is the link's one mark, so a theme that wants a different mark (an underline, a dot) sets `border-block-end: 0` in the same rule, or the link shows both, and `padding-block-end: 0; margin-block-end: 0` with it: the rule's padding and a negative margin keep the current link the same size as the others, so the row does not shift between pages.

## Never use @layer

Never write `@layer` in your `style.css` — moss handles cascade order for you.

moss declares the order once, `@layer reset, tokens, base, layout, shortcodes,
plugins, themes;`, and imports your stylesheet into the last layer:
`<style>@import url("/_moss/theme/style.<hash>.css") layer(themes);</style>`.
`themes` is last, so your rules beat every built-in rule wherever they appear in
the document. You never need `!important` against moss's own rules.

An installed plugin's stylesheet is the exception: it is in no layer, so whatever it sets beats your plain rules. A theme's `h1` or `button` rule reaches inside a plugin's block only for properties the plugin leaves unset. To restyle one on purpose, first set the custom properties the plugin documents. For anything they do not cover, name the block's element and add `!important`: `catalog-card h3 { font-size: 1.5rem !important; }`. The same works for a plugin's listing style, by the class it draws. Such a rule also beats the plugin's own states. Size, weight and spacing are safe to set this way; if you set a color, background, border or text decoration, restate it for each state the plugin styles (hover, selected, disabled), or they will all look the same.

A `@layer` block written inside your own `style.css` becomes a layer nested inside `themes`: it still beats moss, but every plain rule in your stylesheet beats it, whatever the specificity. It only adds a second order to keep in your head. Write plain CSS.

A raw `<style>` block in a page body is not in any layer, so its rules beat every theme rule, yours included. Build notes name the page; put those rules in `.moss/theme/style.css` instead, where they stay in `themes` and can be overridden.

## Keep the theme stylesheet readable

`.moss/theme/style.css` is read and edited by the person who owns the site long after you finish, so write it for them. Before handing it over, simplify and consolidate:

- Delete rules that restate a moss default or repeat another rule.
- Delete rules that match nothing (`moss doctor --surface` names them) only after a build that has every kind of content the site will carry, an upcoming and a past event included: a listing filtered by date or by drafts is empty on some days, and the rules for its entries match nothing on those days, and a rule for an empty listing matches nothing on the days it has entries. Doctor lists rules that name a listing's markup apart from the dead ones for that reason.
- Fold a value that appears more than twice (a colour, a gap, a width) into a `--moss-*` override or a custom property of your own in `:root {}`. Never retype the value of a moss token: name the token.
- Merge rules that differ in one property into one selector list; prefer one rule per component over the same selector reopened in several places.
- Group the file by what it styles: tokens first, then page-wide type and layout, then one block per component, then page-specific blocks, with each block's responsive and dark-mode overrides right after it.
- Head each group with a one-line comment, and comment a rule only for the reason the CSS cannot show (why this offset, which default it displaces). No commented-out code, no history.

A stylesheet that is longer than the design needs is a defect even when it renders correctly: build before and after and compare the pages.

## Style a building block once

moss draws a card, a list and a divider the same way wherever they appear: a folder's listing, a folder embedded in a page, a grid. Each card says its shape (`data-shape="grid"`, `"list"` or `"minimal"`), and each part has one class (`.moss-card-title`, `.moss-card-body`, `.moss-card-meta`, `.moss-card-cover`). Write the theme's rules on those, so that one rule reaches every page that shows the block.

- Select a block by its own class and attributes, never by what it sits in. `.moss-card[data-shape=list] .moss-card-title` reaches every list card; `.moss-cards[data-layout=list] .moss-card-title` misses the same card in an embed or a grid. `moss doctor --surface` names a card rule that reaches only some of its cards. The same holds for room made for a part: put it on the card that has the part, `.moss-card:has(.moss-card-meta) { grid-template-columns: … }`, so a row without a date gets no empty column, and draw nothing in place of a missing part: no placeholder image, icon or tile.
- When the theme styles an element, it draws all of it. moss's own decoration of that element steps aside: a `---` is drawn as moss's three dots until the theme styles `hr`, and a card keeps moss's fill, cover band, ink and hover lift until the theme styles `.moss-card`. Any rule whose selector ends at the element counts, one that only sets a margin or styles a variant (`.moss-card[data-when=past]`) included, so that rule must also give the element what it should still show: a line or a mark for the divider, a hover and focus state for the card.
- Before handing the theme over, build a page that shows the same block through each route the site uses (a listing, a folder embed, a grid, a link card) and compare them side by side.
- A `:hover` rule that changes how a link or a card reads also names `:focus-visible` in its selector list, so that a keyboard reader sees the same change. Check each hit of `grep -n ':hover' .moss/theme/*.css`.
- A rule that stands in for something moss lacks says in its comment which moss version ends it, and is deleted when `min_moss_version` reaches that version. Check each hit of `grep -n -i 'shim\|stand-in' .moss/theme/*.css` against `min_moss_version`.

## The `.moss/theme/` packaging API

`.moss/theme/` is mirrored **verbatim** to `/_moss/theme/` in the built site.

Consequences you can rely on:

- `.moss/theme/style.css` is served at `/_moss/theme/style.css` (content-hashed)
  and imported into `layer(themes)`, which is why your rules win — see the
  cascade section above, not source order.
- Sibling assets resolve **relatively**: `url("grain.png")` in `style.css`
  points at `.moss/theme/grain.png` → `/_moss/theme/grain.png`. Drop fonts,
  textures, and overlay videos next to `style.css` and reference them by
  relative name. The files the stylesheet refers to are also published under
  names that change whenever the file changes, and the built stylesheet points
  at those (`url("fonts/a.woff2")` becomes `url("fonts/a.<hash>.woff2")`, the
  hash being 16 lowercase hex digits before the extension), so a host can let
  browsers keep them indefinitely. The plain `/_moss/theme/fonts/a.woff2` is
  still published for pages and HTML you write yourself. Only relative
  `url()`s to fonts and pictures up to 5 MB that sit inside `.moss/theme/` are
  rewritten; larger files, absolute paths, full URLs and `data:` URLs stay as
  written. A stylesheet you bring in with `@import "fonts.css"` or
  `@import url("fonts.css")` is treated the same way: it is published under a
  name that changes with it, and the files it refers to, counted from its own
  folder, are renamed inside it too. A subset or instanced copy of an OFL font is a modified
  version: where its licence names a Reserved Font Name (Source Serif's is
  "Source"), rename the family inside the files and in `font-family`, and keep
  the licence beside them.
- For JS that needs theme assets, moss injects `window.mossTheme.base` (the
  `/_moss/theme/` URL) before your `.moss/theme/script.js` runs. Resolve assets
  with `new URL("asset.woff2", mossTheme.base)`.

## Site icon

Drop `assets/favicon.svg` (or `.png`/`.ico`) at the project root for the site's own tab icon (the root `assets/` folder holds files, not a section: it and the folders under it get no page, and their addresses forward to the home page); without one, moss ships its own default mark on a round ground of its own (paper in a light browser, near-black in a dark one) rather than leaving the tab blank, so the mark stays legible on any tab strip. A favicon you supply is served as is and never given a ground. An SVG favicon — yours or moss's default — is also rasterized into `assets/favicon-16.png`, `assets/favicon-32.png`, and `assets/favicon-180.png` (the last doubles as the apple-touch-icon), each fitted whole inside the square, centred, and set on an opaque paper ground, since iOS fills a transparent home-screen icon with black; a wide wordmark shows that ground above and below it. A `.png` favicon passes through moss's ordinary image optimizer like any other picture on the site, so the served file is often smaller than the one you dropped in. If it is at least 32 px on its shorter side, moss also writes `favicon-16.png` and `favicon-32.png` from it, and `favicon-180.png` when it is at least 180 px; each is scaled down to fit a square and centred on transparency, and never enlarged. A smaller `.png`, or an `.ico`, is served alone at its own size.

The SVG must be pure vector, with no embedded bitmap. moss's SVG renderer ships without raster-image decoding, so an `<image>` element inside the SVG — a logo exported as "SVG" that actually wraps a PNG or JPEG — renders as nothing: the icon comes out blank (or missing whatever part of it was the raster), with only a warning in the build log to say why.

## The site's name, icon and look as data

The site's name is the home page's `title:`; with `tagline:` beside it the tab and link previews read "Name - tagline" ("Content structure"). The icon is a file of its own ("Site icon").

#### Files that describe the site

Every build writes two files that describe the site to software other than a browser tab: home-screen shortcuts, link previews, and moss's own services, such as the mail a reader gets after subscribing. Both hold the site's name and presentation values only, never page content, private paths or identifiers, and both are rewritten from the site on every build, so there is nothing to edit.

`/manifest.webmanifest` is a [web app manifest](https://www.w3.org/TR/appmanifest/), linked from every page with `<link rel="manifest">`. It carries `name` (the site's name, as its header and `og:site_name` show it), `lang` (`[site] lang`), `start_url`, `display: "browser"`, and `background_color` and `theme_color` (the page colour: the light one, or the dark one for a site with `color_scheme = "dark"`). It lists `icons` only when the site has its own icon (see Site icon): the PNGs made from it at 144 px or more (180 px today), and the SVG when the icon is one. moss's default mark is moss's, not the site's, so a site without its own icon has no `icons`. The paths inside it are relative to the manifest. A `manifest.webmanifest` of your own at the root is published as written instead, and whatever reads it reads yours.

`/_moss/tokens.json` is the site's colour and font tokens as its pages resolve them, in the format and under the names of moss's token registry (the `--moss-*` properties this guide documents, without the leading dashes), grouped as the registry groups them. A colour is `{"$type": "color", "$value": {"light": "#rrggbb", "dark": "#rrggbb"}}`, both schemes always present (a site fixed to one scheme gives that one twice); a font is `{"$type": "fontFamily", "$value": "<the font stack>"}`. The values are what a page shows at its root: the theme's stylesheet over moss's own values, a `:root {}` value holding in both schemes and a `:root[data-theme="dark"] {}` value winning in dark, with `var()` followed, and on a site whose `[site] lang` is Chinese, Japanese or Korean, moss's Han font stacks unless the theme sets its own. A value set only in a section or a media query does not change it. An opaque colour written as hex, a named colour, `rgb()`, `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()` or `oklch()` is written as hex, the last four brought into sRGB the way CSS Color 4 maps a colour sRGB cannot show. A token whose value the build cannot reduce to a plain one (`color-mix()`, `color()`, a translucent colour, a `var()` that leads nowhere) is left out rather than guessed, so a reader falls back to its own default for it, as it does for a token the registry has renamed. `$extensions.moss.version` is `1`; it rises only when a reader of version 1 would misread the file.

#### The share picture

A picture whose name holds `cover`, `feature` or `thumbnail` (`cover.png`) is the share image of every page in its folder that has no `cover:` of its own, and of every page in the folders inside it that has no picture at all; one `cover.png` beside the home page is the whole site's. A page with no picture of its own and no such cover around it gets a link-preview card that moss draws: its title and the site's name in the theme's own colours (`--moss-color-bg`, `--moss-color-text` and `--moss-color-muted` from its `:root`), or on moss's paper when the theme sets none, set in Inter. A theme gives the card a look apart from its pages in `:root`: `--moss-share-card-bg`, `--moss-share-card-ink` and `--moss-share-card-muted` colour the ground, the title and the site name over those, and `--moss-share-card-picture: url("card.jpg")` fills the card's full height at its right edge with a picture from `.moss/theme/` (as wide as its shape, at most 540 of 1200 pixels). `--moss-share-card-logo: url("logo.svg")` signs the card with a logo from `.moss/theme/` instead of the site name, at the card's foot, at most 112 pixels high and 480 wide; an SVG is drawn at that size, so it stays sharp. A picture or logo whose `url()` names no picture in `.moss/theme/` that moss can read is left out, and the build says which token. A card on the theme's own ground drops moss's coloured edge. The card takes the theme's heading face, the first family of `--moss-font-heading`, when the theme hosts it as a `.ttf` or `.otf`; a web font needs a `.ttf` of the same name beside it (`fonts/Serif.ttf` beside `fonts/Serif.woff2`), and a build without one says which file to add. A page's own cover is shared as it is only when its shape is close to landscape (1.25:1 to 2.4:1); a portrait poster or a square is drawn into the card. A site whose links are shared mostly through apps that crop to a square sets `share_cover = "as-is"` under `[site]`, and every page's own cover, or its first usable body picture, is then its share image whatever its shape; the card stays for pages with no picture. `sharing_cards = false` under `[site]` draws no cards at all: a page shares its own picture whatever its shape, a page with none names no share image, and the next publish removes the cards already online. Check: open a built page's `og:image`; with cards off, a page with no picture has none.

## The not-found page

A page named `404.md` at the site root is the page a visitor sees at an address that does not exist. moss builds it at `/404/` like any page and also writes the same page at `/404.html`, where static hosts look for it. It is left out of the sitemap, feed, search and `llms.txt` and out of every listing, so it needs no `listed: false`, and both addresses carry a `noindex` robots tag so a crawler never indexes it. A `404.html` file of your own at the root is served as written and wins over the generated copy. Its body carries `data-page="404"` at both addresses, so a theme styles it with `body[data-page="404"]`, never with its address.

## A source-owned HTML homepage

For a homepage that must own its complete HTML document, keep `index.md` for site metadata, put the authored document at `index.html`, and declare the exact file in `.moss/config.toml`:

```toml
[build]
passthrough = ["index.html"]
```

A passthrough page receives none of moss's injected features: no visit counter, comments or subscribe form. To be counted on a site published to mosspub.com, it adds `<script src="/_moss/js/beacon.js" defer></script>` itself.

The explicit entry makes the source HTML win only the root `index.html` output collision. moss still generates every Markdown page, and a served preview rebuilds when either source changes. The HTML document owns its own head, styles, scripts, accessibility, and asset links. A root `index.html` without this explicit entry remains an ordinary source asset and does not replace moss's generated homepage. The `index.md` beside a declared document, at the root or in a language folder like `fr/`, is only that page's metadata: its title and description still serve the site, but its text is never published to `llms.txt`, a feed or search, and the build warns when it has any.

## Files moss does not render, and where they belong

A file in the site folder that is not a page — a script, a data file, a stylesheet a page links itself — reaches the built site at the same path: `closing.js` beside `index.md` is served at `/closing.js`, byte for byte. Outside a passthrough folder, images and videos go through moss's media conversion instead, the same as an embed's. A folder is passthrough when it holds its own `index.html`, or when `[build].passthrough` names it (`passthrough = ["index.html", "demo"]`; a leading `!` opts out a folder moss detected). Its pictures and videos are copied byte for byte, at any size and with their metadata (a photo's recorded location included), and it gets no folder listing page. Markdown inside it is still rendered as pages. A markdown file named by its own entry (`passthrough = ["start.md"]`) is a file, not a page: it is served at its own path byte for byte, appears in no navigation, listing, sitemap, search or `llms.txt`, and is how a site publishes a file for agents to read, such as a `start.md` or `AGENTS.md`.

A passthrough folder's own `index.html` is a row in its parent folder's listing, like a page there, so a folder of hand-made pages (`reports/2026-03-02/index.html`, `reports/2026-06-14/index.html`) lists them all with no file per row. The row's title, line and picture are the page's `<title>`, `<meta name="description">` and `og:image` (an absolute one under the page's own `og:url` is read inside its folder), and its date is the folder name's date stamp. An `index.md` beside the `index.html` (that name only; a `README.md` there stays a page) is that row's settings and publishes nothing of its own, so text in it is reported: its `title`, `description`, `date` and `cover` win over the head, and `listed: false` leaves the page out of the listing while it stays at its address. A page whose head says `noindex` is listed only inside a folder whose home has `search_engines: false`, unless its settings say `search_engines: true`. A row joins a listing the parent folder already has and never creates one, so a folder holding nothing but such folders needs its own `index.md`. A folder that a page shows in an iframe, through `![[app/]]` or an `<iframe src>`, is part of that page and gets no row; neither does a folder inside another such folder, nor a page still in the cloud until it has downloaded. A page-less row written by hand for such a folder is reported as a problem, since the folder already lists itself; delete it.

A raw `.html` page is listed in `sitemap.xml` unless its head holds `<meta name="robots" content="noindex">` (or `none`; `name="googlebot"` counts too; a tag after `<body>` starts is ignored, and a head that cannot be read in full, past 4 MiB, counts as noindex); such a page is left out of the site's own search too. The frontmatter equivalent for a Markdown page is `search_engines: false`; `listed: false` only takes a page out of listings and the sitemap.

Where a file goes follows what owns it. `.moss/theme/` is the site's theme, for every page moss generates: its `style.css` and `script.js` load on each of them, and whatever sits beside them ships with the theme under `/_moss/theme/`. A source-owned HTML document owns its own scripts and assets instead, so keep them beside it as ordinary files, or in a passthrough folder, and link them by path.

A markdown page can own a script and a stylesheet too: put `essay.js` and `essay.css` in the same folder as `essay.md`, with the same name, and that page, and no other, links them. The stylesheet goes into the page's `<head>` after the theme's, in the same `themes` layer, so at equal specificity the page's rule wins; the script loads as a module after the theme's script. Both files are still served at their own address, byte for byte, and a folder's home page owns `index.js` and `index.css` beside it by the same rule (the file name is the page's source file name, so `notes/notes.md` owns `notes/notes.js`). A language edition's page owns the files in its own folder. A raw HTML page owns its whole document and gets nothing added.

## A folder other people write in

A shared cloud folder lets visitors add pages with no account and no moss. Name it in `.moss/config.toml`, because whatever they write becomes part of the site:

```toml
[build]
guest = ["Gifts/New"]
plain = ["Gifts"]
```

A **plain** folder is one its owner sorts, such as the folder they move a visitor's page to. A page there is text, links and pictures: headings, lists, quotes, emphasis and code stay, and HTML, fences, embeds, wikilinks, math, tags and every other sign moss reads show as they were typed. The front matter keeps `title`, `cover`, `external_url`, `order`, `weight` and `draft`. A picture is shown if it lies in the site folder; one on another site becomes a link. Only pages and pictures are taken from the folder, and a script, a stylesheet, an HTML page or any other file is left out, as are a page over 64 KB and a picture over 10 MB or 64 million pixels, each with a line in the build's output. A link says `rel="nofollow ugc noopener"`.

A **guest** folder is one anyone may write in, so it gives even less: a page is its name, its text and its links to http and https addresses. Its front matter is dropped, and a picture, an HTML tag or a link to any other kind of address (`javascript:`, `mailto:`, another page) shows as it was typed. Only markdown pages are taken from it, and only from the folders named: a subfolder publishes when it is named too, so a folder a visitor makes adds no pages and no addresses.

- A page needs no front matter: its file name is its title, and when it holds one link, its card leads there. `Honey.md` with a link and a sentence is a whole entry.
- A guest folder has no index page of its own, since a visitor could write it. An `index.md` in it is left out; one in a plain folder works as usual. moss's listing of the folder holds its pages and those of the guest folders named below it, and is not in the menu: link to it from a page you own. The listing is there while the folder holds no page yet; a named folder inside a guest folder gets one only once it holds a page.
- Guest pages are in the site's lists and its search, and never in search engines, the sitemap, `llms.txt` or the feeds: they go live before anyone has read them, and a feed reader keeps an entry after its page is deleted. No setting or front matter changes that. Move a page into a plain folder to have it found.
- Pages in either folder are never posted to a channel.
- Two visitors may give their files one name; the second page gets a numbered address.

A publish is refused while a folder named here is not in the site, so a renamed folder can't put visitors' files on the site whole, and while the folders hold more than 1,000 files. A named folder inside a guest folder is the exception: a visitor could delete it, so when it is gone it publishes nothing and the publish goes on. The site then needs the moss version that reads these settings, which the publish writes into `min_moss_version`.

## Your own JavaScript and drawings

`.moss/theme/script.js` is one classic script, emitted as a plain `<script src>` at the end of `<body>` on every page that uses the moss shell, after moss's own scripts. It has no `type="module"`, no `defer` and no `async`, so a top-level `import … from` statement is a syntax error. A dynamic `import("./vendor/kernel.js")` works: it resolves against the script's own address, and every other file under `.moss/theme/` is served byte for byte at `/_moss/theme/<path>`, so `.moss/theme/vendor/kernel.js` is `/_moss/theme/vendor/kernel.js` and the relative path above reaches it. Every `.js` and `.mjs` file in `.moss/theme/` is served from a content-hashed URL through an import map in `<head>`; `script.mjs` also loads as a module. So `import("./vendor/kernel.js")` in `script.js`, or `import { drawFigure } from "./figures.js"` in `script.mjs` (or in a file it imports), loads `/_moss/theme/…/figures.<hash>.js`, and editing `figures.js` changes only that address, not the entry's. `script.js` still runs first as a classic script; the module is deferred, strict and scoped to its file, so hand a value to the page with `window.x = …`, and a page opened straight from disk with `file://` will not run it. Every script file is published twice, plain (the verbatim mirror above) and hashed, so a large vendored library is uploaded twice; a file that is not UTF-8 is left unhashed with a warning. Images, fonts, wasm and other non-script files stay unhashed under `/_moss/theme/`, and a theme with no script file besides `script.js` gets no import map.

Raw HTML in a page passes through untouched: `<svg>`, `<canvas>`, `<script>`, inline `<button>`, `data-*` attributes and event handlers all reach the built page as written. Markdown inside a raw HTML block is not processed. A fenced div's `key=value` pairs are written onto the div, a `data-` prefix on every key that is not a standard attribute (see Shortcodes above), which is the way to hand a value to your script without raw HTML.

A diagram written as text needs neither: a fenced block whose language is `mermaid`, as Obsidian, GitHub and GitLab read it, is drawn when the site is built into an SVG in the page (`<figure class="moss-diagram">`), in the site's fonts and colours, light and dark, so it reads with JavaScript off. `accTitle:` and `accDescr:` inside the diagram name and describe it for a screen reader; without them its front matter `title:`, or else its type, names it. `class A internal-link;` makes node `A` link to the note its label names, resolved as `[[label]]` would be, and `click A "https://example.com"` links it to a web address (http, https, mailto and tel only). The site sets the colours, so `%%{init}%%` themes do not change them; set `--moss-chart-1` to `--moss-chart-8` for chart series. A diagram that does not parse shows its source as code with the reason above it, and `moss build` warns with the page, which fails `--strict`, as does a note link that matches no page. A drawing shrinks with its column until its smallest text would fall below 11px, then scrolls; under 640px a wide diagram switches to a layout drawn for a 360px column. A feed or a newsletter carries a picture of the diagram (`/_moss/diagrams/<hash>.png`) in place of the SVG, which mail clients strip. The picture uses moss's default light colours and Inter, not a theme's overrides, and a diagram with a character neither Inter nor the system CJK font has (an emoji, say) gets no picture, so a feed shows it only where the reader keeps SVG.

A drawing belongs in a partial (`partial: true`, transcluded with `![[Fig teapot]]`) so the page stays readable. An HTML block must start on its own line and contain no blank line inside. If an `<svg …>` open tag shares its line with the markup after it, CommonMark treats it as inline text and wraps it in a `<p>`, which applies the paragraph's reading-width rule to the drawing. A blank line inside the SVG ends the HTML block, and the rest of the file is read as markdown, so keep the drawing free of blank lines:

```markdown
---
partial: true
---
<svg viewBox="0 0 400 320" data-figure="teapot" role="img" aria-label="A teapot on a table">
<path d="M40 220h320" />
<circle cx="120" cy="220" r="18" />
</svg>
```

For an animated or interactive drawing, write the still version in the partial and let the theme script enhance it: it finds `svg[data-figure]`, reads `dataset.figure`, and replaces or animates the still. With no script, or when the script bails out, the reader sees the static drawing. Honour reduced motion in the script itself, `window.matchMedia("(prefers-reduced-motion: reduce)").matches`, and leave the static drawing in place when it is true. moss gives no motion switch of its own: reduced motion is the site's job, in CSS with a `prefers-reduced-motion` media query and in script with `matchMedia`.

## Counting clicks and other events

A site published to mosspub.com, or to a domain connected to it, counts its visits; on another host this section does nothing. To count something else, give it a name with `data-track`: each click on the element, or on anything inside it, counts once under that name. The nearest name wins. The counts are in Settings › Analytics, under Events.

| To count | Write |
|---|---|
| A button in `:::buttons` | nothing: moss names it after its text (`give-now`) |
| A link in markdown | `::: {track=donate}` on the line before it, `:::` on the line after |
| A link, button or form button in HTML | `data-track="donate"` on it |
| An amount, a language or another detail | one name each: `donate-25`, `donate-50` |
| Many links, downloads, how far a page is read | `.moss/theme/script.js`, below |

A name starts with a letter or digit, then has only letters, digits, `-` and `_`. A click with any other name isn't counted, and the browser's console says so. What comes after 64 characters is cut off, so two long names with the same beginning become one. The preview counts nothing, so test on the published site.

```js
// The counter starts after this script, so wait until the page has loaded.
document.addEventListener('DOMContentLoaded', () => {
  const name = (text) => text.normalize('NFC').replace(/[^\p{L}\p{M}\p{N}]+/gu, '-').replace(/^[-\p{M}]+|-+$/gu, '').slice(0, 50);
  for (const link of document.querySelectorAll('a[href]')) {
    // Skip mail and phone links, and keep a name that is already there.
    if (!link.protocol?.startsWith('http') || link.closest('[data-track]')) continue;
    if (/\.(pdf|zip|epub|mp3)$/i.test(link.pathname)) {
      let file = link.pathname.split('/').pop();
      try { file = decodeURIComponent(file); } catch { /* not valid UTF-8: keep it as written */ }
      link.dataset.track = 'file-' + name(file);
    } else if (link.host !== location.host) link.dataset.track = 'to-' + name(link.hostname);
  }

  // Something that is not a click: click a hidden element that has the name.
  const count = (event) => {
    const el = document.createElement('span');
    el.hidden = true;
    el.dataset.track = event;
    document.body.append(el);
    el.click();
    el.remove();
  };
  const parts = document.querySelectorAll('article.container > *');
  // A page that fits on the screen has nothing to scroll.
  if (!parts.length || document.documentElement.scrollHeight <= innerHeight) return;
  new IntersectionObserver((seen, watch) => {
    if (!seen.some((s) => s.isIntersecting)) return;
    watch.disconnect();
    count('read-half');
  }).observe(parts[Math.floor(parts.length / 2)]);
});
```

Count only what answers a question the site has. Never build a name from what a reader typed or from anything that points to one person. Whether readers must agree first depends on what is counted, why, and the law where they live; name the counted clicks in the site's own privacy page.

## Pages read without JavaScript

Every page serves its words in its HTML. A crawler, a reader's mode, a feed reader and a slow connection get the page without running a script, so a sentence that only a script writes is not on the page for them. Scripts enhance: they animate, switch, fetch, play. They do not supply text.

- Write the words in the markdown or the template, never in a string a script inserts (`textContent = "…"`, a catalog object, a template literal that builds a paragraph). The same goes for a heading, a button label, an `aria-label` and a status message: put the message in the markup, hidden, and let the script show it.
- A language is a page of its own (`zh-hant/about.md`, "Multilingual sites" below) with `<html lang>` and `hreflang` alternates, and the switch is a plain link. No runtime catalog translating one page in place.
- A control or drawing that works only with a script (a filter field, a pause button, a chart, the labels of a map) may be made by the script, as long as the words it stands for are in the HTML: the list it filters, the page the chart summarises.
- A script that needs a word reads it from the markup (a `data-*` attribute, a hidden element), so the markup stays the only source.

Check a built page the way a crawler reads it: fetch it, drop script, style, noscript and svg, and look for each section's words.

```bash
curl -s https://example.com/ | perl -0pe 's/<(script|style|noscript|svg)\b.*?<\/\1>//gis; s/<[^>]+>/ /g' | tr -s '[:space:]' ' ' | grep -o "a phrase from each section"
```

A phrase that does not come back is on the page only if a script writes it. moss's own output passes: a markdown page's text is in its built HTML, and the default theme's script adds behavior only.

## Embedding media and pages

For the concept and a rendered example of one source used twice, see [Transclusion](https://mosspub.com/docs/write/transclusion/).

For a note link or transclusion, use a unique name (`[[Hours]]`) or enough trailing folders to make it unique (`![[Library/Hours]]`). If several notes match, moss shows the nearest one and the build log names it. If none is in the written folder, moss shows the nearest note with that name and warns, naming any others. For a specific location, use `./` for the current folder, `../` for its parent or `/` for the site root. These paths never search elsewhere. Check a template's references from the folder where the new page will live.

All media via embeds — never raw `<img>`, `<video>`, or `<audio>`. For a picture, video or audio the standard Markdown form is the default; the wikilink form renders the same thing:

```
![](photo.jpg)          → image with LQIP, WebP, dimensions
![](clip.mp4)           → video player with controls
![](track.mp3)          → audio player
```

`![[photo.jpg]]`, `![[clip.mp4]]` and `![[track.mp3]]` are the wiki spelling of the same three embeds. For Markdown media embeds, write the path relative to the page. If the file is missing, moss tries the site root, then the nearest file with that name, and `%20` stands for a space. A note wikilink can use a unique file name. Matching ignores letter case and surrounding spaces, so `[[Field Notes]]` reaches `  Field Notes.md`. Text in the brackets plays the role the text after the pipe plays in a wikilink: `![640x360 loop](clip.mp4)` equals `![[clip.mp4|640x360 loop]]`, and on an image it is the caption unless an italic line follows the image or the text ends in a bare `|` (below). A page, a section of one, a folder, a table or a notebook brings its content into the page, and is written in the wiki form: `![[essay]]` inlines the page, `![[essay#Method]]` its section under that heading, `![[journal/|limit:2]]` lists the folder's pages, and `![[data.csv]]` draws the table. Name a page by its file name without `.md`; where another file has the same name, write its path from the site root (`![[/notes/essay]]`). Write a folder from the page's own folder or from the root (`![[/journal/]]`), never by its name alone. The standard spelling embeds the same things: `![](/notes/essay.md)` embeds the page at that path, and `![limit:2](journal/)` equals `![[journal/|limit:2]]`. On a page or notebook the bracket text is ignored; on a table it is the table's options (below). One word is not interchangeable: `cover` (and the other display keywords) crops an image after the pipe but captions it in the standard brackets.

A width token after the pipe sets the band an image is laid out in: `![[harbor.jpg|page]]` lays the picture out at page width and tells the browser to fetch a larger copy for it, where a plain embed gets the body-column size. The tokens are `body`, `wide`, `page` and `screen`; `full` means `screen`. The word takes effect only when the image is alone in its paragraph; `![alt|wide|](x.png)` inside a sentence stays in the text column, and the build notes that it was ignored, so put the image in its own paragraph.

#### Captions

An image followed on the next line by one italic line becomes a figure: the bracket text is its alt text and the italic line is the visible caption, as in `![Harbour from the east pier](harbour.jpg)` then `*Dusk, 14 May*`. A caption-only image, `![Dusk, 14 May](harbour.jpg)`, keeps `alt=""` so the text is read once. A bare `|` ending the bracket text makes it alt only, with no caption: `![Two dancers face each other on a pink stage|](dancers.jpg)` renders the image with that alt text and no figcaption. A width token can sit between the alt text and that bare `|`, and the image keeps the width with no caption: `![A lake at dusk|page|](lake.jpg)`. A picture a reader may want to see closely opens in moss's full-screen viewer when they click it or press Enter on it: a figure, a picture alone in its paragraph, a picture in a `:::grid` cell and a photo of a gallery (a paragraph of pictures too), with the caption (links and credit included) under it, and the arrow keys step through all of them on the page in reading order. It needs a name, so give it alt text or a caption; `![](x.jpg)` with neither is decorative and stays a plain image. A picture inside a link (`[![](a.jpg)](page/)`), a hero, a listing card or an element with the class `no-viewer` stays plain too: wrap pictures that should not open in `:::{.no-viewer}`, or add `{.no-viewer}` to the `:::grid` or `:::gallery`. Without scripting every picture is an ordinary image.

A picture alone in a `:::grid` cell is a figure whose caption is its alt text, as anywhere else on the page. End the alt text with a bare `|` (`![Two dancers face each other|](a.jpg)`) when the picture is the cell's whole content and should show no caption.

A picture that is all of a link, `[![Harbour from the east pier](harbour.jpg)](/harbour/)` or `[![[harbour.jpg|Harbour from the east pier]]](/harbour/)`, takes the bracket text, or the text after the pipe, as its alt text, never as a caption, with no trailing `|` needed. That text is the link's name for a screen reader, so a linked picture without it leaves the link unnamed, and the build notes it.

A picture can name the one dark mode shows in its place: `![[window.png|dark:window-dark.png|The settings window]]`, the same word a hero's `dark=` is. The figure holds both pictures with one caption and one alt text, only the one the reader's theme picks is downloaded, and each keeps its own width and height, so draw the two in the same shape (the build warns when they differ). Feeds, newsletters, the sharing picture and the Markdown copy take the light one. With scripts off the page stays light. It works only in the `![[…]]` spelling, not in `![](…)`.

A clip written `![[clip.mp4|loop]]` is its poster picture until it is near the window: moss's script then plays it, muted and looping, and pauses it when it is away, and a clip the reader paused with its button stays paused. Nothing of it is downloaded before then, and under reduced motion, or without scripts, it stays the poster. A hero's film is the exception: it is on screen when the page opens, so it starts at once.

A video whose MP4 is under 2 MiB is sent whole: moss writes no adaptive ladder for it and no player script for it, since the ladder and the script would weigh more than the clip. A larger video keeps its whole ladder, up to its best picture.

#### What moss makes of a picture

moss warns and you lose enhancement (LQIP, WebP encode, thumbnails, dimensions) if you use raw HTML tags for media that moss owns.

A picture is published under its own name and as a `.webp` of the same name; a video as an `.mp4`, a `.hls/` folder and `.thumb.jpg` and `.poster.jpg` stills. So two pictures, or two videos, whose names differ only in the extension (`photo.jpg` and `photo.png`, `clip.mov` and `clip.mp4`) stop the build, which names both: rename one.

A `.heic` or `.heif` photo (an iPhone's) is a picture like any other. A Mac makes its `.webp` copies; a computer that cannot read HEIC uses the copies kept in the folder, so build once on a Mac first. The smaller video sizes need FFmpeg (the app offers to download it; on Linux, install it with the package manager); without it a video is published at full size.

A picture that is only decoration, with nothing a reader needs to be told (a texture, a band of ornament, a faded page behind a heading), belongs in the theme, not in a page: put the file in `.moss/theme/` and paint it with CSS (`background` or `mask` on a moss selector or pseudo-element). An image embedded in a page is content, so it needs alt text. An image without it builds with a note in the build log (`Accessibility: image … has no alt text`), which `--strict` does not fail on, so check the log yourself. A picture inside a link that has its own words, `[![](icon.svg) Opening hours](hours/)`, is named by them and gets no note; a picture that is a link's only content does. Giving decoration made-up alt text to quiet that report makes screen readers announce it.

#### A looping background video

Add `|loop` to a video embed for a silent background loop — autoplays, no controls, respects `prefers-reduced-motion`:

```
![loop](clip.mp4)           → ambient loop
![640x360 loop](clip.mp4)   → ambient loop + explicit size
```

The wiki spelling is `![[clip.mp4|loop]]`.

The `|loop` preset atomically forces `autoplay muted loop playsinline` and
removes the control bar. It is a fixed preset, not a set of per-attribute flags
— moss enforces this to keep the browser's autoplay policy from blocking
the video.

For the exact per-type attribute vocabulary (data-loop, data-type, sizing
tokens, etc.) run `moss describe --json`, or see `mosspub.com/docs/reference`
— those reflect the running binary.

### Picture size and placement

A picture can sit beside the running text: `![[photo.jpg|align-left 40%]]` floats it to the left at 40% of the column and the text runs around it; `align-right` does the same on the other side, and with no percentage the float takes at most half the column. It works for an image, a captioned figure, an embed and a folder listing. Below 48rem the float is dropped and the picture takes the full width, so nothing needs a theme rule for phones.

#### How a picture fills its frame

A picture also takes display words after its pipe, which set how it fills its frame, not where it sits on the page. Both image forms take them: `![[eagles.jpg|focus:50%,20%]]` and `![Two eagles|focus:50%,20%](eagles.jpg)` keep the point 50% across and 20% down in view when the picture is cropped. `![[eagles.jpg|focus:30%,10%,40%,50%]]` marks an area instead (left edge, top edge, width and height, all in percent): every frame that crops the picture keeps as much of the area in view as its shape allows. Each shape moss draws gets its own position, written as a custom property on the picture (`--moss-at-card`, `--moss-at-card-narrow`, `--moss-at-card-lead`, `--moss-at-cell`, `--moss-at-hero`, `--moss-at-hero-phone`) beside `--moss-at`, the centre of the area. A theme that draws one of those shapes at a ratio of its own sets `object-position: var(--moss-at)` on that picture, with the selector it already uses for the ratio (`.moss-card-cover img` beside `--moss-card-cover-ratio`, `.moss-grid-card img` beside `--moss-grid-image-ratio`), so the picture sits on the centre of the area in the theme's shape. `![[leaf.jpg|contain]]` shows the whole picture instead of cropping it; `whole` says the same. `![[dock.jpg|cover]]` crops it to fill the frame, `![[dock.jpg|fill]]` stretches it to the frame, `![[dock.jpg|none]]` keeps its own size, and `![[dock.jpg|scale-down]]` is whichever of `none` and `contain` is smaller. The position words `top`, `bottom`, `left`, `right`, `center`, the corners written `top-left` or as two words (`![[harbour.jpg|bottom left]]`) choose the edge a crop keeps; bare `left` and `right` move the crop, and `align-left` and `align-right` float the picture. Each `|` segment is read on its own as placement, display words or caption, so `![[leaf.jpg|focus:20%,62%|A leaf in autumn]]` keeps both the point and the caption. On a standard image the words count only after a pipe: `![Cover](c.jpg)` keeps "Cover" as its alt. They reach a picture embedded on its own, a hero, a page's cover, a grid or link card's cover, a folder listing's cover, and the pictures of a gallery and of a collage. Two traps. A word moss does not know becomes the picture's caption and alt text, so `![[leaf.jpg|contian]]` captions the picture "contian"; the build notes a misspelling only where it is unambiguous, a `focus:` point that does not parse or a known word with two adjacent letters swapped (`contian`, `cvoer`). Within one segment, a display word mixed with anything else makes the segment a caption: `![[leaf.jpg|contain color=black]]` captions the picture "contain color=black" and crops nothing; put a pipe between them. A display word in a frontmatter `cover:` or a hero's value skips unknown words silently and is not checked for typos.

#### A picture's size in pixels, and rows of logos

A number after the last pipe is the picture's size in pixels, as in Obsidian: `![Partner|120](logo.svg)` or `![[logo.svg|120]]` shows it 120 pixels wide with its height kept to scale, and `![[logo.svg|200x150]]` sets both. The number never becomes alt text or a caption; on a standard image it counts only after a pipe, so `![120](x.png)` keeps "120" as its alt. A picture with a size and no italic line under it stays in its paragraph rather than becoming a figure, and its bracket text is its alt, never a caption; with the line it is a figure as wide as the picture. A sized picture that also carries a display word or a placement (`![Org|cover|200x150](logo.png)`) is a figure with no caption, and a figure given both a percent and a size is that percent wide with the picture at its size inside. A number of 1000 or more is still a width, and the build notes it; put a year caption (`![[harbour.jpg|1931]]`) on the next line in italics.

A row of logos is one paragraph of sized pictures, each on its own line and inside its link:

```
[![Harbour Trust|120](harbour-trust.svg)](https://example.org)
[![Quay Books|120](quay-books.svg)](https://example.com)
[![North Press|120](north-press.svg)](https://example.net)
```

When every picture in a paragraph carries a size, in pixels or as a percentage, the paragraph stays one row at those sizes instead of becoming a gallery, its pictures do not open the viewer, and it renders as `<p data-pictures="sized">`. A percentage sizes a picture only there, on a page or in a grid cell: beside words or an unsized picture it is ignored, where a pixel size still applies. The row starts where the text does. A theme centres it with one rule:

```css
p[data-pictures="sized"] { text-align: center; }
```

To give every logo one height in place of their own sizes, add `p[data-pictures="sized"] img { block-size: 4rem; inline-size: auto; }`.

A picture inside a link is a figure when an italic line follows it, the same rule as for an unlinked picture: `[![Newton](newton.jpg)](/works/newton/)` then `*Newton, c. 1800*` on the next line links the picture and keeps the line as its caption, on any page. Without the line a linked picture (a logo, a badge) stays as it was, and in a grid cell it is a link card. A link that holds a picture and words (`[![Alt](a.png) Words](/page/)`) is a plain `<a>` around the picture and the words, with no card or caption added, so a theme styles it with an ordinary selector such as `p > a`.

### A folder as a list

A folder embed takes comma-separated options after the `|` that follows the folder name, for example `![[Opera/|style:grid,limit:6,sort:date]]`:

- `limit:N`
- `sort:` one of `date`, `date-asc`, `order`, `title`
- `style:` one of `list` (the compact dated index), `summary` (rows with covers and descriptions), `lead`, `grid`, `poster`, `masonry`, `stream` (see "Folder styles")
- `group:` a property name, `year`, `upcoming` or `none`
- `depth:all`: every descendant, not just the direct children
- `covers:only`: only pages that have a listing picture, below
- `when:past` or `when:upcoming`: only events that have ended, or that have not; a page with no `start` or `date` counts as past, while an event whose `start` is still empty or cannot be read is in neither until it has a date, so `![[work/|style:grid,when:past,limit:3]]` shows the three latest past pieces; an upcoming-only listing reads soonest first unless a `sort:` is given, so `![[events/|when:upcoming,limit:1]]` is the next event
- `repeat:none`: leave out the pages a listing higher on the same page already shows, before `limit:` counts, so under a lead `![[events/|group:upcoming,limit:1]]` the wall `![[events/|when:past,limit:12,repeat:none]]` shows twelve past events without the one the lead fell back to; without it, two listings of one folder may show the same page, as a featured-then-all page means to
- `dates:none`: the cards keep their order but show no date, in every style but `stream`, for a list read newest first where the date is not the point: `![[reading/|style:summary,sort:date,dates:none]]`; a card's kicker stays, without its year, and year headings are left out unless `group:year` asks for them
- `more:<folder>`: where the "More" link points; `more:none` draws no link, for a page that writes its own under the listing; `children_more: none` in a folder's own frontmatter does the same
- `pictures:N` and `motion:marquee`: see "Picture strips in a listing"

A folder's own listing takes the same filter as `children_when: upcoming` or `children_when: past`. An option moss does not know (a typo such as `stlye:grid`) is ignored and the others still apply; the build warns with the page, the option and the list of known ones, and `--strict` fails. A folder note can list its own folder as `![[<FolderName>/]]`: when the relative target is missing beside the note and starts with the note's own folder name, it is read from the note's parent folder, so `![[Opera/]]` in `work/Opera/Opera.md` lists `work/Opera/`. A path that starts with `/` names the folder from the site root, so it reads the same from any page: `![[/work/Opera/]]`.

#### Groups in a listing

Group a card listing by a property with `![[Opera/|style:grid,group:tags]]`, or set `children_group: tags` on the folder page. A declared choice such as `group:stage` uses the option label as the heading. Grouping alone creates no pages. Use a declared property, a name list the site indexes, or a public built-in property. For a property named `year`, `none` or `upcoming`, write `group:property:year`, for example.

Filtering, sorting and the limit apply to pages first. Groups follow the first appearance of each value. A page with a list appears once under each distinct value. Names such as tags ignore case and surrounding spaces. Choices group by their stored value. Pages without a value come last without a heading. This works with `list`, `summary`, `lead`, `grid` and `poster`.

A folder embed that names no `style:` draws the folder in the `children_style` its home page declares, as it already takes the home's sort, so `![[nodes/]]` looks like the nodes page's own listing everywhere it is embedded.

#### A heading over a listing that is still empty

A heading of level 2 or below whose section holds nothing but folder embeds is left out of the page while every one of those embeds lists nothing, so a `## Posts` or `## Upcoming` section can be written before its first entry exists; a sub-heading over only such embeds goes with it, and the build prints a note naming the heading's anchor, so a link to that anchor has no target until the first page exists. A section with any other content under the heading stays, and so does a `#` heading. A folder that cannot be found still shows its error. A heading marker with no text after it (a stray `## ` line) draws nothing.

#### Where the folder's own listing goes

A bare embed of the page's own folder, `![[./]]` or the folder by name (`![[Opera/]]`, `![[/]]` on the site home), places the page's own listing, the one its `children_*` front matter sets, at that spot instead of after the body, on a page that draws one: a folder home or the site home. Only the first such embed on a page places it, and an embed with options (`![[./|limit:1]]`) stays a plain embed. On a page that draws no listing (`children: false`, `children_in: sidebar`, an explorer root) every one is a plain embed of the page's own folder. This lets a home keep its article listing and then show something else below it: the front matter lists the articles, `![[./]]` places that listing, and a heading with a folder embed follows, as in `## Notes` then `![[notes/|limit:1]]` for the newest short post.

#### Picture strips in a listing

`pictures:N` on `style:summary`: each row draws up to N, from 2 to 12, of the page's own pictures as one strip in place of its single picture: the cover, then the hero picture, then the body's pictures in reading order, without repeats; a page with one picture draws that one and a page with none draws none; `children_pictures: 5` in a folder's own frontmatter does the same for its own summary listing; a work feed, one row per project with a strip of its pictures, is `![[work/|style:summary,pictures:5]]`; on a phone the strip scrolls sideways, and `--moss-card-pictures-ratio` and `--moss-card-pictures-gap` set each picture's shape and the gap.

`motion:marquee`, with `pictures:N`: each row's strip slides sideways in a loop at a constant pace, rows alternating direction, so `![[work/|style:summary,pictures:5,motion:marquee]]` is a work feed whose rows drift; `children_motion: marquee` in a folder's own frontmatter does the same; the loop pauses under the pointer and while focus is inside it, and `--moss-marquee-hover: running` on the theme keeps it moving under the pointer; a "Pause motion" button (`.moss-marquee-control`, drawn by the page's script before the first strip that moves) stops and restarts every strip on the page and remembers the choice on the other pages, so a reader can stop the motion for good; a theme may restyle it but should keep it visible, and it is not shown when nothing moves; `--moss-marquee-speed` is the pace in pixels per second, 60 by default, and `--moss-marquee-item-width` each picture's width; for a reader who asks for less motion, and without scripts, the strip is the still one described above, and so is a strip whose pictures together are narrower than the strip's box, since two copies could not fill it; the pictures are drawn a second time for the loop, hidden from screen readers and the keyboard, so a row reads once; `marquee` is the only motion, and another value is reported like an unknown option.

#### Folder styles

`children_style: lead` (or `style:lead` in an embed) draws a folder as a front page: the first item leads, with its picture beside its date, title and opening line on a wide screen and stacked above them on a phone, and the remaining items form a register of three equal columns on a wide screen and ruled rows on a phone, with no pictures. A first item with no picture leads with type alone. It takes `children_limit`, `children_more` and `children_group: none` like any listing, so `children_style: lead` with `children_limit: 4` is a newest piece and three more. The listing carries `data-lead` for a theme that restyles it.

`children_style: poster` (or `style:poster` in an embed) is the grid with each card's words set over its picture: the picture fills the card, and the date, title and meta sit over its lower edge on a shade that keeps them readable over any picture, so a wall of film stills or posters reads as pictures first. A card with no picture stays a plain grid card: its description stands as a quote in the picture's place, with the words below. `--moss-poster-scrim` sets the shade and `--moss-poster-ink` the words' colour, and the listing carries `data-poster` beside `data-layout="grid"`, so every grid rule still applies to it. With `limit:1` the one poster spans the listing.

`children_style: masonry` (or `style:masonry`) is the grid with each card at its own height, packed into columns: a card goes under the shortest column, in reading order, and a picture cover keeps its own shape. It suits testimonials, quotes and pictures of mixed shapes. Only browsers with CSS grid lanes draw it (Safari 26.4 and later; Chrome, Edge and Firefox have it behind a flag); the others show the plain grid in the same order, so nothing is lost. The listing carries `data-masonry` beside `data-layout="grid"`, so every grid rule still applies to it.

`children_style: stream` (or `style:stream` in an embed) draws each page whole instead of as a title and an excerpt: one column with a hairline between pages, each page's title as a heading when it has one of its own (a post named only by a date stamp has none), then its body, then its date as a link to the page, with the time when the file name or `date:` gives one (`2026-11-06 1432.md` reads "Nov 6, 2026, 14:32"), so two posts of one day read apart. It suits short dated posts, a changelog or a page of quotes: put `children_style: stream` on the posts folder's home, and show the newest post elsewhere with `![[posts/|style:stream,limit:1]]`. A page that lists a folder itself, and a subfolder, is drawn as a row of its title and opening words, never whole. Pictures in a stream are at most `--moss-stream-media-max` tall (28rem by default) and load lazily, except the first page's when nothing above it on the page has a picture of its own, so a stream that opens a page shows its first picture at once. A `---` inside a post stays a thread break.

### Counts from pages

A listing embed can draw how many pages it holds, so a number on the site follows the pages: edit or add one and the next build has the new count, with nothing to run. `where:<field>=<value>` keeps only the pages whose field holds that value, ignoring case as term names do (any one item of a list field is enough), in any listing style; several `where:` options must all hold, and a value cannot contain a comma or a `|`. A `where:` naming a field no page has is reported by the build and fails `--strict`, rather than counting 0.

`style:count` is the number alone, as text in the sentence that holds it (a `<span class="moss-count">`, so a theme can style the figures; on a line of its own it is a paragraph): `Of ![[/reach/nationwide/|style:count]] projects that work nationwide, ![[/reach/nationwide/|style:count,where:stage=funded]] are funded.` It counts what the listing would hold (with `depth:all`, every level below), before `limit:`.

`style:bars` draws one row per group of an address whose cards are groups (a term kind's root such as `/themes/`, or a folder of subfolders): the group's name, a bar of its count against the largest row, and the count, the row linking to the group's page. `by:<field>` splits each bar into one segment per value of that field among the group's pages, at most seven, and a page may hold only one of them; a page with none is the bar's grey end. The row then reads the first value's share ("12 of 34"), with a key under the list. `count:<kind>` makes each row count its group's namesake term in another kind: on `/regions/`, whose pages claim the `seat` kind with `place_page:`, `style:bars,count:works` counts the pages that work in each region rather than those seated there, and the row still links to the region's page. A `count:` naming no kind is a build problem, and so is a kind with no term for any of the groups. A group with nothing to count, after `count:` and `where:`, gets no row. Rows are largest first unless the folder's `sort:` list or the kind's `sort` (below) gives an order; values follow the `sort` of the term kind that field feeds, else largest first. On an address that lists only pages it is a build problem. Segments take `--moss-bar-fill-1` (the accent, for the first value) to `--moss-bar-fill-7` (lightest); each `<rect>` carries `data-value="<value slug>"`, so a theme can colour a value by what it is: `.moss-bars rect[data-value="funded"] { --fill: seagreen }`. The bar is an SVG whose width is the largest count, so it needs no script.

### Rows from a data file

A CSV or TSV file in the folder embeds as a table: `![[books.csv]]` draws every row under a header made from the file's first line, scrolling sideways on a narrow screen like any table. `![[books.csv|style:list]]` draws the rows as a bulleted list instead, one item per row in the file's order: the `title` cell (the first column when there is no `title` column), linked to the row's `link` cell when it has one, then a comma (`，` on a Chinese page) and the `description` cell. Cells are markdown in the list, as in a page, raw HTML included, so a title can be in italics and a description can carry its own links; a row with an empty `link` is plain text, and an embed or picture written in a cell is shown as text, not drawn. Column names match whatever their case. The list needs the embed on a line of its own: inside a quote, a list item or a sentence the file stays a table, and the build says so. `where:<column>=<value>` keeps only the rows whose cell holds exactly that value, in a list or a table, and several `where:` options must all hold, so one file can feed a page in sections: a heading, then `![[books.csv|style:list,where:shelf=Poetry]]`, and so on. A value cannot contain a comma or a `|`. The standard spelling takes the same options, `![style:list|where:shelf=Poetry](books.csv)`. A link is read from the page that embeds the file, not from the file's folder. The file is the source: edit a row and the next build shows it, and the file stays a sheet anyone can open in a spreadsheet. A `where:` that names no column or matches no row, and an option moss does not know, are reported by the build and fail `--strict`.

### Text from a file

When an installed plugin can read a kind of file (a PDF, a deck), `![[report.pdf#text]]` puts the text it derived into the page as ordinary markdown, with a placeholder while it is still being read and a plain note if the file could not be read. Text that is ready sits in `<div class="moss-derived" data-fragment="text">`, so a theme can set it apart from your own writing or lay it beside its source file; the `moss-derived--pending` and `moss-derived--skipped` forms are the placeholder and the note. The fragment name (`text` here) is the plugin's; `moss import --status` and the plugin's manifest list what it offers. An embed of a file type no installed plugin derives shows no text: the page keeps the file's own viewer, and the build reports a problem naming the embed. A page whose only content is such embeds is a **stub**: `moss import <folder> --allow-plugins` writes one beside each file in a folder, containing `inferred: [title, description]` in its frontmatter (the page takes its title and description from the first embedded file that has them, and a `title:` or `description:` you write wins) and the embeds the plugin's layout asks for. Write your own text above or below them; a stub is never overwritten. `moss expand <page> --allow-plugins` replaces each line holding only an embed with the text it stands for, when the page should keep the text without the source file. `--allow-plugins` is needed whenever the plugin came with the folder rather than being allowed in the app; without it import and expand stop and say so.

### External media embeds

Embed a video or pen by URL. The standard form makes the same player as the wiki form for a YouTube, Vimeo or CodePen address; any other `![](https://…)` stays a plain image:

```
![](https://www.youtube.com/watch?v=dQw4w9WgXcQ)
![](https://vimeo.com/123456789)
![wide](https://www.youtube.com/watch?v=abc)
![640x360](https://www.youtube.com/watch?v=abc)
```

The wiki spelling is `![[https://www.youtube.com/watch?v=dQw4w9WgXcQ|640x360]]`. YouTube, Vimeo, and CodePen get provider-aware players (YouTube's from `youtube-nocookie.com`, which sets no cookie until the reader starts the video); only the wiki form turns another https page URL into a generic iframe. Give a frame a title and a size together as `![[https://example.test/form|Sign-up form|420x620]]`; a frame without a title gets a default name: the player's for YouTube, Vimeo and CodePen, or the site's for any other page.

An `.html` page of your own in the site folder embeds the same way, with its title and size: `![[orbital-mechanics.html|Orbital mechanics|100%x600]]`. A height in `vh` is a share of the window, so `|100%x100vh` fills it.

## Words on the page

Say what a thing is, in the name its readers already use, and stop. A heading is the plain name of what follows it (`Patrol`, `Opening hours`, `Courses`), a sentence under it says what it is or what it costs, and a call to action names the action (`Book a table`). Write for the reader's task, not for a judge of copywriting.

- No slogan, riddle or invented term for a service, product or place. If the people it is for would not say the word, replace it with the word they would say.
- No label above a heading that restates the heading or names the section's role (`Our services` over `Services`). One heading per section.
- No sentence that explains the page, reassures, or describes the design. Show it with the layout, a picture, a number.
- Test every sentence by deleting it. If the reader loses nothing they would act on, it stays deleted.

Before: `#### Night patrol` over `### A watchful presence for the whole street.` After: `### Night patrol`, then `Two uniformed guards on foot, 10 pm to 6 am, Monday to Sunday.`

## Content structure

The home page's title is the site's name; moss adds it as a hidden heading for screen readers unless the page opens with its own `# ` heading or a hero.

To title the home page "Name - tagline" in the browser tab and in link previews, as WordPress's Tagline does, give the home page `tagline: A line about the site`. It follows the site name in the home page's `<title>`, `og:title` and `twitter:title` only; every other page's title, the nav, the feed and the structured data keep the plain site name, and the tagline is not drawn on the page (use `subtitle:` for a visible second line).

A page's title is its visible heading, including a page in the navigation, whose nav label may differ from its title. A home page, and any page whose opening `:::hero` stands in for its masthead, gets its title as a visually hidden `<h1>` instead, so screen readers have a heading, unless the body already supplies one: a `# Heading` in the body, or in a `:::hero` block. A hero of only an image and a link does not supply one. To show a visible title on an article, write the title as a `# Heading` that opens the body: when its text equals the page's title, moss keeps it as written and adds no second copy above it. On an article outside the navigation, a different `# Heading` sits below the injected title. On a page in the navigation, any body `# Heading` (not only an opening one) replaces the injected title, so the title written in frontmatter no longer shows; the build prints a note naming the page. To keep the title as the page's heading there, open the body with it and make the others `##`.

Equations are LaTeX: `$…$` inside a sentence, `$$…$$` on their own lines. Write `\$` for a dollar sign that must stay one, since two in a paragraph can make a formula of the text between them.

A file named by a date stamp is a dated post. The stamp is `YYYY-MM-DD`, optionally followed by a time (` 1432`, ` 14.32`, ` 14-32` or `T1432`), or the compact `YYYYMMDDHHMM` that Obsidian's Unique note creator writes, and it must start the name. With no `date:` and no `start:` in the page, the stamp is its date, and a time is the local time of day, so several posts of one day list in order. Four digits after the date that make a time (HHMM) are read as one, so `2026-11-06 2024 Review.md` is 20:24 with the title "Review"; write `2026-11-06 - 2024 Review` for a title that starts with a year. A page whose name is nothing but the stamp (`2026-11-06.md`) and which has no `date:` or `start:` of its own is an untitled post, the shape of a short note or microblog entry: the page has no heading, and its title in the browser tab, the feed, listings and share cards is the opening words of its body, about 20 characters of Chinese, Japanese or Korean or 8 words of other text, cut with an ellipsis. Words after the stamp (`2026-11-06 Autumn hotpot.md`) are the title, with the stamp removed and still the date. `title:` and `date:` in the page win over the name, and the page's address is still made from the whole file name.

A date known only to the year or the month (`date: 2024`, `date: 2024-03`) sorts as its first day, `2024-01-01` or `2024-03-01`: after any earlier date, before any later day of that year or month. Write what you know; do not pad a day you do not.

Every `.md` file in the folder is a page, a note at the root such as `README.md` or `SOURCE.md` included. To publish such a note under another title, add frontmatter above it (`title: About the sources`) and leave its text as written: a source note is a record, and a copy of it would publish twice. Link to it by its file name, `[About the sources](SOURCE.md)`, whatever its `title:` or `url:` say. A folder that holds only pictures your pages embed (an `images/` folder) still gets a listing page at its own address, though not a nav entry; give it an `index.md` with `listed: false` to keep it out of listings. A folder with no file anywhere beneath it publishes nothing, and the build names it; it gets its page once it holds a page or a file. A folder that holds only drafts has no page either, so its name stays off the site until one of them is published. A home page or folder page lists its child pages by default. `children: false` in its frontmatter turns that listing off, and on a place page it also drops the place's term listing, while links to the place still resolve. When the body's own embeds already list the pages that child listing would show, the build prints a note with that count, and `children: false` keeps only the embeds.

To keep a working file in the folder out of the site, start its name with a dot (`.scratch.md`): a file whose name starts with a dot is never built. `draft: true` is not that, a draft still builds into the preview output. A symlink or Finder alias that points outside the site folder is never published, and the build always prints a note naming it (a note does not fail `--strict`); a page that links to it also reports an unresolved link as a problem. Delete the file, or put a copy of the target inside the folder.

Quote a frontmatter value that contains a colon followed by a space, such as `title: "Notes: spring"`. Unquoted, it is invalid YAML, and the whole frontmatter block is ignored rather than the one field, so every field on the page falls back to its default. The build prints `frontmatter: invalid YAML`; `moss build --strict` turns that warning into a failure.

A note to yourself between `%%` markers, as in `%% check the date %%`, is removed from the page. The two markers may sit on one line or on different lines, and everything between them goes, including headings and blank lines; markers inside code are left alone. A `%%` with no partner stays on the page as written and the build warns with its line.

A term line followed by a line starting with `: ` is a definition list, which renders as `<dl>` with the term as `<dt>` and the definition as `<dd>`, as in a credit written `Set Design` then `: Ines Varga`. Put a blank line between one term-and-definition pair and the next: without it, the next term is read as another line of the previous definition and renders inside its `<dd>` after a line break.

A page's listing picture is what its card shows in a folder listing, a grid card or a `covers:only` embed. Write `cover: photo.jpg` to choose it; with no `cover:`, moss uses the page's own first picture, the opening hero's image or else the first figure, gallery picture or grid-cell picture in the body, so a page that opens with its picture needs no `cover:` line. `cover: false` lists the page with no picture. In a grid or listing where other cards have a picture, a card with none shows its description as an italic quote in the picture's box (an empty box when the page has no description). A picture set in a sentence, a heading or a table, inside a link to another page, a vector or video, and a remote or `data:` address are not taken. The listing picture is for listings and the share image only and is not drawn in the page body: a leaf page shows only the pictures its body places, and a folder's home page, or a page that claims a name, shows a written `cover:` beside its title, which a first picture inferred from the body never does.

`==text==` highlights the text as `<mark>`; the `--moss-color-highlight` token sets its background. `==` inside inline code or a link URL is never a delimiter, and a pair cannot open outside a link and close inside it. A backslash does not escape `==`.

A single newline inside a paragraph is a line break (`<br>`), not a space as in plain CommonMark, so lines of an address or a verse stay on their own lines; a blank line starts a new paragraph. A heading is one line, so a second line inside it (a title over a subtitle) is written with `<br>`: `#### Almost home<br>A short film`. Its id reads the break as a space (`almost-home-a-short-film`). A backslash at the end of a heading line is a backslash, as in every markdown tool.

### Code to copy

A fenced code block has a Copy button, and so does a line of code that is a paragraph of its own, such as a command or an address to paste: write it as inline code between blank lines and it is drawn as a block line. Code inside a sentence has none, nor does a code span that opens a list item, where it is the term the item describes. The button needs no setting and speaks the page's language. `.moss-copy { display: none }` removes it from the site, for a theme that draws its own. The space above and below a block belongs to `.moss-code`, the element around `pre`: to change it, style `.moss-code`, not `pre`, and write `article > .moss-code` where you would write `article > pre`.

### Quotations and their sources

Write a quotation as a blockquote and put its source in the last paragraph, opening with an em dash (`—`) or a horizontal bar (`―`), with the link to the record where the quoted words sit:

```markdown
> The annual fiesta has become the day of days.
>
> — Jane Doe, ["The Pastoral Care of Migrants"](https://archive.example.org/record/123), 1958
```

Nothing visible changes: the page shows the `<blockquote>` with its source paragraph as before. moss adds the address of the first `http` or `https` link in that paragraph as the blockquote's `cite`, and lists each such address once under `citation` in the page's structured data (name from the link's words), so a machine can tell which record the words come from. A relative link, a last paragraph without the dash, or a dash line that is not last adds nothing. Link to the record itself, not to the site's home or a search page, because the address is what readers and machines will follow to check the words. In a grid cell, the italic source line under a quote (`*[Source](https://example.org/)*`) does the same. Style the cited ones with `blockquote[cite]`.

### Footnotes and margin notes

Write `Text[^1].` where the note belongs and `[^1]: The note.` on a line of its own:

```markdown
The parish agrees[^1].

[^1]: The note, with a [link](https://example.org/).
```

A note of several paragraphs indents each one after the first by four spaces, with a blank line between:

```markdown
[^1]: The first paragraph.

    The second paragraph of the same note.
```

Citing one note several times (`[^1]` again) keeps one number and one entry in the list, with a return arrow for each citation, and puts a full copy of the note in the margin at every one. For a long note cited often, cite the full note once and write a short one for the rest (`[^1b]: See note 1.`).

The notes are numbered in the order they are cited and listed at the end of the page. With scripting, on a window at least 76rem wide, moss copies each note into the right margin beside the line that cites it, stacks notes cited close together, and hides the list at the end. A long note runs on beside the headings that follow; a heading waits for notes only after a right-aligned picture earlier on the page. A band marked `wide`, `page` or `screen` always starts below them. If any note cannot be copied, none are hidden. Under 76rem the list at the end is the only place: tapping a marker lifts it as a sheet at the bottom of the window, showing that note (drag up to read all, press Esc, tap the article or drag down to close), and scrolling to the end puts it back in the page. Print and pages without scripting show the list. The home page, a page with `content_width: full` and a page with a sidebar have no margin and use the sheet at any width. To widen or narrow the margin column, set `--moss-sidenote-reserve` on `body` in `.moss/theme/style.css` (`body { --moss-sidenote-reserve: 24rem; }`; the default is at most `17.5rem`, and a declaration on `:root` has no effect because the sidenotes stylesheet sets the property on `body`).

### Threads and replies

A page that continues an earlier one, or answers a post elsewhere, says so with one line of frontmatter on the later page:

```yaml
in_reply_to: "[[2026-11-05 2210]]"                  # continues a page of this site
in_reply_to: https://example.social/@someone/1134    # answers a post elsewhere
```

Nothing is written on the earlier page. moss finds every page joined this way and draws the thread on each of them: the pages it continues above its title, oldest first, and the pages continuing it after its body, each drawn the way a `children_style: stream` listing draws it, joined by a line. The value is one page: a wiki link, which `moss rename` keeps pointing at the page, or an `http://` or `https://` address; any other value is a build warning. An address on another site draws "In reply to" and the address above the page. The thread is marked up for IndieWeb readers: each part is an `h-entry`, and the page's `u-in-reply-to` names the page it answers. A thread written in one sitting needs none of this: write it as one page with `---` between its parts. A wiki link that names no page draws nothing.

Style the thread through `.moss-thread` (`data-part="before"` above the title, `data-part="after"` after the body), its items `.moss-stream-item` and the outside line `.moss-in-reply-to`.

### Folder cascade

A folder's home page can declare `cascade:` to push values to every page beneath it, so a value that every page in the folder repeats is written once. The keys cascade carries are `nav`, `breadcrumb`, `footer`, `children`, `children_style`, `children_group`, `children_depth`, `tags`, `author`, `description`, `content_width`, `block_width`, `sections`, `title_block`, `reader_controls`, `sort`, `timezone` and `syndicate`. It also carries declared fields (see Declared fields), such as `credit_holder: "Example Museum"`. A cascaded field is checked as the page's own value would be: its type, and its `in` scope, so a page outside that scope gets nothing. The page that declares it is not included. A folder with no home page of its own, whose page moss draws, takes the folder's `content_width` the same way, so `Resources/index.md` cascading `content_width: wide` widens the listing of `Resources/Tools/` too; it lists its pages by its own rules, so the listing keys apply only under a home page. A page that sets one of these keys or fields itself keeps its own value, and a blank one counts: to switch a cascaded key or field off for one page, set it to an empty value there, such as `description: ""`, and the page then has no value for it rather than the folder's. A blank value in a cascade is ignored, as a blank value on a page is. A nested folder's value does not replace an outer folder's, even one that does not fit: the outer folder's value wins, as for the other cascaded keys. A key that is neither a cascade key nor a declared field has no effect; the build warns once per source page and names what cascade does carry.

### Shortcodes

Shortcodes are fenced blocks (`:::hero`, `:::grid`, …) and callouts are quotations (`> [!note]`, under "Callouts" below).

To centre a section's words, put them in a fenced div with the bare word `center`: `::: {center}`, the section, then `:::`. Only the words are centred: the section keeps the reading width, and a width word beside it (`::: {wide center}`) sets the width as usual, so a wide fence is never needed just to centre text.

```
moss describe --json | jq -r '.components[] | select(.authorable) | .class'
```

Each entry carries `example_markdown`, which is the invocation moss itself tests — copy that shape rather than reconstructing one. Keep the shortcode generic. To style one use of it, select it by what it holds ("Style by what the content is", above) before writing a class in its braces.

To pin an anchor id, wrap the section in a fenced div: `::: {#members}` … `:::` emits `<div id="members">`, and a heading names its own id with a lone `{#id}` at its end: `## Opening hours {#hours}` gives `id="hours"`, and the braces leave the title. Every section heading shows its permalink mark on hover and on keyboard focus, and pressing it copies the address; a heading in a `:::grid` cell shows one only when its id is named, and a footer's headings never do. `heading_anchors = false` under `[site]` turns the marks off everywhere. A class or key=value in the same braces is still printed as text. A heading only screen readers announce, such as one naming the run of steps under a page's title, goes in a hidden div: `:::{.visually-hidden}`, then `## Your first site`, then `:::`; it gives the page its outline without showing, and the contents list skips it. Without one, a heading's id is its own words, lowercased, with punctuation dropped and spaces turned into hyphens, as GitHub does (`## Breit, warm, hinter Möwenfelsen.` becomes `breit-warm-hinter-möwenfelsen`; letters of every script are kept), so `[[Page#Breit, warm, hinter Möwenfelsen]]` and a nav link `/#breit-warm-hinter-möwenfelsen` work without any mark: write `{#id}` only to give a heading a different name. A heading with no letter or digit is `section`. Ids this rule changed still answer: an empty element carrying the old id sits before the heading, so a stored `#breit,-warm,-…` link keeps landing there. A heading whose id is named by `{#id}` is linked by that id, `[[Page#hours]]`; its words no longer reach it.

#### Callouts

Callouts use `> [!note]`; a minus after the type (`> [!note]- Title`) makes a folded callout that starts closed and a plus (`> [!note]+ Title`) one that starts open, each a native `<details>` with the title as its `<summary>`, so write that rather than raw `<details>`. The type must be one moss knows (`moss describe --json | jq -r '.components[] | select(.class=="callout") | .data_attrs[].values[]'` lists them, and the entry's description names the aliases); any other name, such as `[!bio]`, renders as a note and `moss build` warns with the page and the name, which fails `--strict`. The set is version-specific, so read it rather than assuming:

A folded callout opens and closes with a short motion: the answer's height eases over `--moss-callout-fold-duration` (0.4s) along `--moss-callout-fold-ease` (an expo ease-out). It needs a browser with animated `<details>` content and is off for a reader who asks for reduced motion; elsewhere the answer simply appears, so there is nothing to write.

To make folded callouts open one at a time, as a list of questions usually should, put them in a fenced div with the bare word `accordion`: `::: {accordion}`, the callouts, then `:::`. Every folded callout directly inside the fence gets the same generated `name`, which is the native `<details name>`, so opening one closes the others without script. A callout outside the fence, or inside a different fence, is not part of the group, and a page may hold any number of groups. The fence carries `class="moss-accordion"`; a class written beside the word (`::: {accordion .faq}`) is kept.

#### Hero

A hero's picture is an embed on its own line, first in the block, with the words after it. Settings that belong to the picture go inside the brackets (`![A harbour at dusk|focus:50%,72%](harbour.jpg)`); settings for the hero as a whole stay on the fence. In a hero the brackets take the crop, fit and focus words (`cover top`, `contain`, `focus:50%,72%`). A size or an align word there is read and dropped, because the hero sets its picture's size, and `color=` is not read there: put it after the path. A word the brackets do not know stays in the alt text, and settings after the path win over those inside.

```markdown
:::hero {mobile=overlay header=over}
![A harbour at dusk](harbour.jpg)
# Example Harbour
Boats, nets and the evening tide.
:::
```

A second picture directly under the first is another slide of the same hero (see the rotation below), so a picture that belongs to the words comes after some words. `dark=`, `from=`, `caption=` and the layout settings stay on the fence: `dark=` is a second version of the same picture, not another slide. `image=cover.jpg` on the fence is also read and builds the same page.

A hero written as the last block of `footer.md` is the page's closing picture (`moss guide "A closing picture"`). A hero's words belong on its picture: the markdown written inside the `:::hero {…} … :::` fence overlays the picture, and that is what makes it a hero rather than an illustration with a heading. The overlay sits bottom-start on every overlaid layout by default; `align=end` moves it to the inline-end edge instead — the right in a left-to-right page, the left in a right-to-left one; `align=top` lifts it to the top of the picture, for a landscape whose quiet area is its sky; `align=center` sets the words in the middle of the picture with centred text, for a short title over a calm image. A paragraph made only of links is the hero's call to action, each link drawn as a button; a link inside a sentence stays a text link, underlined in the words' colour, so `[The archive](/archive/) holds the rest.` reads as a sentence, not a button. A theme styles the buttons alone with `.moss-hero-actions a`; `.moss-hero-content a` reaches every link in the words.

`dark=night.jpg` names the picture dark mode shows in place of the light one (not for a slideshow or a video); the words and crop follow the light picture (the panel or ink is measured on each picture apart), so pick a dark picture whose quiet area is where the light one's is.

Once the opening hero's picture has loaded, the script sets `--moss-hero-image` on `<html>` to the `url()` of the file the browser chose. A theme that paints the hero a second time, as a ground behind the page or a band behind the header, reads it rather than naming the file, and the picture downloads once: `body { background: #16232b var(--moss-hero-image, none) center top / 100vw auto; }`. The property is unset before the picture loads and with scripts off, so keep a `background-color` beneath it. With `dark=`, it names the light picture in dark mode too.

The overlay sits on a panel tinted from the image's own colour (`--moss-hero-panel-bg`, computed per image) and sized to its own content, never the hero's full height, so a busy photo with no calm corner no longer costs legibility and a short line of text never washes out most of the picture. The panel's edge fades into the picture over `--moss-hero-panel-feather` (2.5rem by default) on every side that faces it, so it never cuts the picture with a line; `0px` gives it a hard edge. A theme that widens the words' box (`max-width: none` on `.moss-hero-content`) widens the panel with it into a band across the picture: for words set straight on a calm or already darkened picture, write `panel=none` on the fence instead and look at it yourself, as for a closing picture. An ordinary hero keeps that panel unless it sets `panel=auto`, which gives it the closing picture's measurement: ink straight on the picture where the area under the words is quiet, the panel otherwise. The area is the words' own box: as wide as their longest line (up to `max(600px, 35%)`, or the `--moss-hero-content-width` a theme sets in `:root` or on `.moss-hero`) and as tall as their lines, at the `align` side; a list, a quote or a picture in the words, or type the build cannot read, reads the whole box instead. A phone reads the words only under `mobile=overlay`, since without it they sit below the picture. Cropping still matters for which part of the picture shows: set `--moss-hero-object-position` so a deliberate subject (a face, a line of text in the photo itself) lands where you want it, and look at the result at desktop and phone width in light and dark mode. The hero frame grows to fit however much the overlay holds, so a long paragraph is never clipped by a fixed-height box.

Phones show the image whole with the words below it unless the hero carries `mobile=overlay`, and under that mode the panel is already full width, so `align=end` makes no visible difference there; that mode also always keeps a band of the image showing above the panel — `--moss-hero-mobile-band`, default `min(45vb, 320px)` — so a long paragraph's panel never covers the whole picture. On a wide poster the words block is only as wide as its text, which can shrink a title to its longest word; set `--moss-hero-content-width` (e.g. `29%` or `24rem`, on `:root` or `.moss-hero`; it is the block's border box, padding included) to give it the poster's clear area, and use `align=center` when the words belong in the middle rather than at the bottom. Move the crop first; when the crop cannot move the subject out from under the words — a portrait image already spanning the full width of a wide frame cannot move sideways — put the words at the other end with `align=end` instead. A hero holding only its picture (the embed and nothing after it) or `caption="…"` is for an image that must be seen whole, which is a plate (next paragraph). To set the crop on the picture itself, write it inside the brackets: `![|cover top](cover.jpg)`. On `image=` the whole value is quoted, `image="cover.jpg|cover top"`, since an unquoted `|` ends the value, the attribute block fails to parse, and the hero loses its picture; the build warns, and `--strict` fails on it. A hero that opens the page (nothing but comments above it) is drawn above the page's title, edge to edge; a hero written after other content stays where it is in the page. `header=over` on the page's opening hero (`:::hero {header=over}`) lays the site header over the photo instead of above it, for a page whose first block is the picture. With `align=top` (and `mobile=overlay` on a phone) the words start below the header's 6rem band, or below the header's own height under `header_scroll`. The build reads the picture's top band and sets the header in white where that clears 4.5:1, in the hero's dark ink where only that does, and in white over a stronger wash where neither does (also for a video, which is not read); `--moss-header-ink` does not apply there.

#### A hero from a listing

A hero can take its content from a folder listing instead of from words typed into it: `from=` takes a folder embed's target and options, written exactly as in `![[…]]`, and the hero shows the first page that listing would show, with that page's listing picture, title, event line (time, place, tickets) when it is an event, description and a link to it. The hero's own `align`, `mobile`, `header` and crop apply unchanged. The picture and the words written inside the fence are the fallback: they show only when the listing is empty, so a theatre keeps its "between seasons" hero in the page and never edits it when a show begins or ends. With neither, an empty listing shows no hero. The listing is decided at build time, and a page whose event has ended swaps to the fallback when a visitor opens it. A listing below the hero can use `when:past` so no show appears twice:

```markdown
:::hero {from="work/|when:upcoming" mobile=overlay align=end}
![](company-photo.jpg)
# Example Theatre
Theatre that gathers, speaks and imagines.
:::

## Work

![[work/|style:grid,when:past,limit:3]]
```

Before the next show ends, the hero is that show, drawn from its own page; after it, the hero is the next one announced, or the company photo and its two lines when there is none. `from="news/"` features the newest post and `from="work/|sort:order"` the page the author put first; `limit` is ignored, and an unknown folder or option warns and shows the fallback. To feature a different picture, set the page's `cover:`.

The hero's words land in `.moss-hero-content`, the overlay panel, so a line is styled apart from the heading by where it sits, with no class in the page:

```markdown
:::hero
![Hall](hall.png)
# Example Show

12 October, Example Hall
:::
```

```css
.moss-hero-content h1 + p { font-variant-numeric: tabular-nums; letter-spacing: 0.02em; }
```

An image written in the hero's words, such as a small mark inside a link, stays inline at its own size; only the image on the fence line or the embed at the top of the fence is the picture.

#### Plates and slideshows

`:::hero {.plate}` (2026-09-11) is a moss default, not a per-site class to style: it renders the hero image whole — never cropped, never enlarged past the resolution it was delivered at, shrunk to fit the column instead. Reach for it over a plain hero whenever the image's own shape, not the page layout, should decide how large it appears — an artwork, manuscript page, or photograph reproduction where cropping would cut off part of the object, and especially a wide or tall outlier (a handscroll, a long strip) that a viewport-relative `100vw` sizing would otherwise fetch too small and stretch blurry. A plain `:::hero` (or `:::hero {caption="…"}`, which already avoids cropping but still bounds the frame at the default height cap) stays right for a banner meant to fill its slot.

The same rule extends past physical-object reproductions: any image that carries its own lettering, or whose full frame is the point rather than a subject inside it — a poster, a flyer, a book cover, a chart — is a plate too, because a crop can cut off a headline or an axis exactly as it would a manuscript's edge. That holds where the whole frame is shown, such as the work's own page; when the same poster heads another page as its hero, crop it to its picture, keep its lettering out of frame, and let the page's own heading and text overlay it, since they say what the lettering said. Give a plate's own text a `caption="…"` instead — moss places it below the image, in the reading column, never over it, the same slot a captioned (non-plate) hero uses. There is no documented way to set a plate beside running text on a wide screen; the caption below it is the only placement moss supports.

A hero can rotate through several pictures (2026-07-27, undocumented until 2026-10-02): write one image embed per line at the top of the fence, before the overlay, and leave `image=` off — `:::hero` / `![](hall.jpg)` / `![](lake.jpg)` / `# Title` / `:::` (`![[hall.jpg]]` works the same). The first embed is the primary slide: its pipe attributes set the crop for every slide, its colour tints the panel and picks the scrim, and it is the only picture a reader with reduced motion sees. The alt text of the first embed in a hero fence becomes the picture's alt, and an embed with no alt text leaves the picture decorative. The rest crossfade behind the words in order — seven seconds a slide, a 1.5 s dissolve, at most six slides; a seventh is dropped with a build warning. The rotation pauses while the hero is hovered or holds keyboard focus, and a small pause button in the corner opposite the panel stops it for good (a checkbox, no script; it is hidden for readers with reduced motion, who see only the first slide). It pauses the crossfade only: a video slide keeps playing. Image rotations stay interchangeable moods of one subject, never a set a reader needs to see whole: that is `:::gallery`. A slide may carry a caption, written as its embed's pipe text (`![[a.mp4|*Title* · Company · Year]]`); a pipe made only of frame keywords such as `cover top` sets the crop and carries no caption. A caption may link, for example to the production on screen: `![[a.mp4|[*Title*](work/title.md) · Company · Year]]`, and the link resolves exactly as it does in the body, and it is underlined in the caption's colour so it reads as a link. Captions never overlap the hero's words: with `align=end` or `align=center` on a wide screen the caption sits at the bottom start, clear of the words; otherwise (and always on a phone) the caption sits directly above the words over the picture, and in a stacked phone hero (no `mobile=overlay`) it is a quiet credit line between the picture and the text block. When captions are present the pause button stays at the bottom end corner (top on a phone). `--moss-hero-max-height: 100svh` also makes a `mobile=overlay` hero fill the phone's first screen. Every slide fills the hero at any height. On a phone with `header=over` the pause button sits just below the header instead of at the top corner. A hero whose every slide is a video plays as a sequence instead of rotating on a timer, and each caption names what is on screen. The script adds a clip indicator above the caption, one thin bar per clip: each bar is a button that jumps to that clip, and the playing clip's bar fills as it plays. The pause checkbox holds the current video and stops the advance until it is unchecked. Under reduced motion no video plays and neither control is shown; the first slide and its caption stay on screen. A slide may be a video: in an image rotation it gets the same ambient loop as a video hero, but in a sequence each video plays once and the next one follows when it ends. An `image=` hero has exactly one picture: its whole body is overlay, so an embed there is a picture inside the words, not a slide.

#### Grid

Separate a grid's cells with a line that holds only `+++`. A grid takes one to six columns: `:::grid N` with N above six builds at six columns and prints a warning. A two-column grid of two cards looks like this:

```
:::grid 2
[[harbor-walk]]
+++
[[lantern-trail]]
:::
```

A cell that links to another site, `[Episode 4](https://example.org/ep4)`, becomes a card with that page's icon and picture, and its title when the link has no text of its own. moss fetches them once, on the first build that sees the link, and keeps them in the site folder under `.moss/data/social/links/`, one file per link, so every machine that syncs the folder draws the same card. To fetch a card again, delete its file there; each file names its `url`.

`:::grid N {scroll}` keeps a grid's row on one line and lets the reader drag it sideways instead of it wrapping — `N` becomes how many cards fit in view at once, with a slice of the next one showing as the cue to keep going. Reach for it on a "related articles" or "more like this" strip where reading order matters more than seeing every card at once; add `label="…"` to give the row an accessible name when the surrounding heading doesn't already say what it is. Skip it when every card must be visible without scrolling and use the plain wrapping grid instead.

A collage quote written in Chinese or Japanese (moss reads the quote's own letters, and marks one with enough kana `lang="ja"`) is set in `--moss-font-cjk`, by default the heading face, at 17px to 21px (16px on a phone) with wide tracking; a long quote keeps its smaller size. A theme's `--moss-font-quote` still takes precedence.

A paragraph, list item, quotation or note written in another script than its page gets its own `lang`: an English paragraph on a Chinese page is `<p lang="en">`, so a screen reader reads it as English and moss sets it ragged where the Chinese text is justified. A Chinese passage with English names in it stays Chinese, and one holding a web or e-mail address is set ragged too (`data-address`). When moss gets a passage wrong, put it in a fenced div that says its language, `::: {lang=fr}`; moss marks nothing inside one.

`:::grid 3 {rows=equal}` lines the parts of the cards in a row up across it: the picture, the title and the text of every card start at the same heights, however many parts each card has. moss counts the children each card renders (a picture, a heading, a paragraph, a list, a fenced `::: {.label}` block each count one), takes the most, and gives every card that many shared tracks, so a card with fewer parts leaves its last tracks empty; a collection card from a `[[note]]` link has two parts. A wrapper around a whole card, raw HTML or a fenced `::: {.work}`, is one child, so the card's parts inside it are not lined up: leave the wrapper off. The parts of a card sit `--moss-grid-part-gap` apart (10px), and `--moss-grid-card-gap` is the space between cards (the grid's usual row gap by default); moss ignores a row gap set on the grid itself, because a card's tracks are the grid's, and raises a value below the part gap to it. Raw HTML with an unclosed tag cannot be counted: every build prints a warning for it, and `--strict` makes it fatal. It needs subgrid, which every current browser has, and does nothing on a collage or a scroll row. To change the column count between 48rem and 64rem write `mid=N` (`:::grid 3 {mid=2 rows=equal}`: three columns wide, two on a tablet; it replaces an author ratio there and a collage or scroll row ignores it). A theme rule that changes the grid's columns itself, without `mid=`, loses the card gap, because moss spaces the rows by the column count it emitted (`data-columns`, `data-columns-mid`): use `mid=` instead. The gap is placed on the cards after the first row of that count, one card per column in the order written: a hidden card is skipped, but a card spanning two columns or a theme's column override puts it on the wrong cards.

#### Collage

`:::grid {collage}` sets a collection's highlights as a collage: the first cell is the lead picture and the rest are smaller tiles, pictures or quotes. Write each picture with its credit as an italic line under it, starting with the work's title in bold, and a quote as a blockquote followed by its source as one italic line:

```
:::grid {collage}
![Lead picture|focus:40%,30%](a.jpg)
*__The harbour__ 1890 · City Museum · Public domain*
+++
[![Second](b.jpg)](/works/second/)
*__Second__ 1902 · Public domain*
+++
> Communication is health; communication is truth.

*[Source, 1924](https://example.org/essays/)*
+++
![Title page|contain](c.jpg)
*__Title page__ 1855*
:::
```

On a wide screen the lead takes one column at full height, half the collage or narrower when its picture is upright, and the other tiles pack the six columns beside it; moss chooses the rows and widths from what the cells hold, for every count from 3 to 9. A row is at least `--moss-collage-row` tall and grows only to fit a quote; on a phone the lead runs full width, a quote takes a full row, and the pictures sit in rows of three. Pictures crop to fill their tile, as their display words set. A credit sits on a band of the page colour at the tile's foot and slides up on hover and keyboard focus: the bold title on its own line, whole at every width from 48rem up, with ↗ ending it when the picture links (moss asks for the text glyph; an arrow you type yourself can be drawn as a colour emoji when the site's fonts lack it, so follow it with `&#xFE0E;` or use a font that has it), the rest smaller beneath, and only the title when the tile is small; the credit takes at most 55% of the tile and stops at a whole line, leaving the rest of a long credit to the viewer, in roman type set from the start, with no theme rule needed. Below 48rem no credit is drawn on a picture (the tile links to the picture's page); it stays in the page for screen readers. On a touch screen a tap opens the picture viewer with the credit, and a linked picture also gets a link to its page there. A quote is set as type on the page's paper, at the top of its tile with its source in small mono type pinned to the foot under a hairline, and is never cut off (the row grows to fit); the whole tile follows the source's link. It uses `--moss-font-quote`, its size follows its tile's width so a long word fits a narrow tile without hyphenation, and one over about 140 characters is set smaller. A picture shown whole (`contain`) keeps paper around it. The quote shape works in a plain `:::grid N` too, and only in a grid cell. It takes 3 to 9 cells; any other count builds a plain grid and warns with the line. No column count is needed. Set `--moss-collage-gap` for the space between tiles and `--moss-collage-lead` for the lead's share. Reach for it instead of a grid with a placement rule per tile (`:nth-child`, `grid-area`), which is written for one tile count and does not hold on a phone; use `:::gallery` when the pictures are a set to go through and `:::grid N` when the cells are cards.

Under a scroll row, moss shows where the reader is. A row of up to seven cards gets one dot per card. A longer row gets the current card's number and the total ("12 / 40") between ‹ and › buttons that move one view, because dots stop telling a reader where they are past about seven. The number is the first card in view, or the last card once the row is at its end, and its box is sized for the widest number so nothing beside it moves.

A theme can replace that indicator for one row. The row fires a `moss-scroll-position` event whenever the current card or the cards in view change, with `detail` holding `current`, `first` and `last` (1-based card numbers) and `count`; the indicator carries the same numbers as `data-current`, `data-first`, `data-last` and `data-count`, so a script that starts later can read where the row already is. Hide the default for that row and draw your own from the event in `.moss/theme/script.js`; move the row by scrolling a card into view (`card.scrollIntoView({ inline: "start", block: "nearest" })`):

```css
.moss-grid.timeline + .moss-scroll-dots { display: none; }
```

```js
document.querySelector(".moss-grid.timeline")?.addEventListener("moss-scroll-position", (e) => {
  const { current, count } = e.detail;
  // draw your own indicator for card `current` of `count`
});
```

#### Side by side and photo sets

A grid is also how two things sit side by side, because a cell takes any markdown, not only a card: headings, paragraphs, lists, images. `:::grid 2 1:2` gives a narrow column and a wide one (an address beside a text, a note beside a picture); the ratio has one part per column. Only the count and the ratio are read outside the braces; a width word, `scroll`, a class and every other option go inside them, as in `:::grid 2 1:2 {wide}`. `:::grid 2 wide` builds a grid at the text width and the build warns that `wide` was not read (a `:::gallery` warns the same way). The number after `:::grid` is how many cells share a row. With one per row (`:::grid 1`, or a bare `:::grid`), each cell's picture sits beside its words, whether the cell is a page link or your own text that opens with an uncaptioned picture (`![Portrait of Ana|](ana.jpg)` on a line of its own): beside at every width, small on a phone, and `--moss-grid-beside` sets its width (9rem). With a caption the picture stays above the words, and a grid of two or more columns is cards with the picture above, also when a phone stacks them. A `:::grid 1` with `mid=`, `rows=equal`, `collage` or `scroll` keeps the picture above too. Cells start level at the top and have no box or border, and below 48rem (768px) the grid becomes one column in the order you wrote the cells. A prose cell is as tall as its own content; a theme that draws a box on the cells (a border or a fill on `.moss-grid-card`) adds `align-self: stretch` to that rule, so the boxes of a row share its height and nothing inside a cell moves. To also start each card's picture, title and text at the same heights across a row, use `{rows=equal}` (above). Three defaults were chosen for cards and show in a prose cell: a picture in a cell is cropped to a square with rounded corners (set `--moss-grid-image-ratio: auto` and `--moss-grid-image-radius: 0` on the grid's class to show it whole), a cell's paragraphs sit 8px apart, not a paragraph's usual distance, and a cell holding nothing but a link becomes a card. When the page opens with a grid whose cell holds the first heading and that heading's text equals the page title, it is the page's title (an article gets no second one above the grid) and the `byline:` is printed right below it inside the cell; a different heading leaves the title above the grid with the byline under it, and a grid that comes after other content leaves the byline at the top of the page. Reach for it before any theme rule that floats, absolutely positions or places by `:nth-of-type` to get columns. Use the ratio for a one-off; when the theme needs to change the columns at a breakpoint, write `:::grid 2 {.your-class}` with no ratio and set `grid-template-columns` on the class, because a ratio is written as `--moss-grid-ratio` on the element: a class rule setting `grid-template-columns` overrides it (also inside `@media`), but a class rule setting `--moss-grid-ratio` does not, since the element's own value wins. (2026-10-13: a builder looking for a side column searched this guide for "sidebar" and "column", found only the child rail, and wrote eight float-and-offset rules that a grid replaces.)

`{.summary}` (or the flag `{summary}`) and `cols=` are older spellings: `:::grid {.summary}` is now `:::grid 1`, and `cols=` is `per-line=`. moss still builds them the same and the build notes each one; `moss migrate --apply` rewrites them.

A set of photos meant to be seen together needs no fence: two or more pictures in a paragraph of their own (on the page, or in a `:::grid` cell beside text, but not in a list, quote, callout, link card or hero), on consecutive lines or side by side on one line (`![The entrance door](door.jpg)` then `![The room under the vault](room.jpg)`), lay out as justified rows that fill the width and keep each photo's proportions, and `--moss-gallery-row-height` sets the row height. It is the same gallery as `:::gallery rows`, with the captions and viewer below, and the same markup (`.moss-gallery[data-layout="rows"]`): style a gallery by its `data-layout`, never by whether a fence wrote it. A paragraph with any text in it, a picture inside a link, a video, a picture with a width (`|55%`) or two italic lines under one picture stays an ordinary paragraph, and a single picture is a figure as before. Write `:::gallery` only for a layout the plain form cannot say: it takes one image per line, written as `![](a.jpg)`, `![[a.jpg]]`, or a bare file name; `:::gallery N` sets how many columns it has, and a bare `:::gallery` is an even grid at natural proportions. Each photo opens full screen in moss's own viewer, where the arrow keys step through the page's pictures in reading order (the gallery's photos and the page's figures) and Escape closes it and returns focus to the last picture shown. A photo with no alt text gets the link name "Open image 2 of 5", so write the description in the alt text whenever the picture needs one. A photo followed on the next line by one italic line takes that line as its caption, as a figure does: `![Harbour](a.jpg)` then `*Dusk, [the quay project](projects/quay.md), 1931*`. The caption shows under the photo, in `rows` too, may hold a link, and is what the viewer shows under the large photo; a photo without the line has no caption. The bare `|` form works in a gallery too: `![Two dancers on a pink stage|](a.jpg)` gives the photo that alt text with no title in the viewer. `:::gallery marquee` lays the photos out as one row at a fixed height that slides sideways in a loop, with the same pace, pause, reduced-motion and screen-reader behaviour as `motion:marquee` above: `--moss-marquee-speed` sets the pace, `--moss-marquee-height` the photo height (14rem), and the loop pauses under the pointer and while focus is inside it unless the theme sets `--moss-marquee-hover: running`; it takes no column count, and every other marquee on the page, listing or gallery, runs the opposite way; it needs the fence, since the plain paragraph of pictures cannot say it. A gallery is a set a reader goes through, unlike the hero rotation, whose interchangeable moods of one subject give no sign of which one is showing, and unlike `:::grid`, whose cells are cards that link to pages.

#### Page cards in a grid

A `:::grid` cell holding nothing but a page reference becomes one of two different things depending on the `!`. `![[page.md]]` is a transclusion — it inlines that page's markdown as the cell's own content, same as a partial anywhere else in a body. `[[page]]` or `[[page|Custom Title]]`, alone in the cell, becomes a **card** instead: the page's own cover, title and description, styled the same way a folder listing cards its children. The cover is the page's listing picture (below); a page with none shows a card with no picture. The title is the page's own (`|Custom Title` overrides it), and the text is the page's `description:` field, else its first `byline:` row, else the opening of its body, the same text every card of that page shows. A folder shown as a card is a tile: its cover, its page count and its title, with no description while its count shows (see `children_count`); the folder note's `description:` shows on the folder's own page and in list and summary listings. A card's cover is cropped to a fixed box by default (`4 / 3`), same as any other photograph; a cover with lettering or a full-frame subject wants to be shown whole instead, which is a scope override (rung 4), not a per-card frontmatter switch — set `--moss-card-cover-ratio: auto` (each cover takes its own picture's shape) on `.moss-card-cover` or a narrower scope, or keep one box with the image's own ratio and `--moss-card-cover-fit: contain`, rather than cropping it.

When a page has no `description:`, the description moss derives for cards and meta tags is the first paragraph of prose; a paragraph that is only links and separators (a row of section links such as `[About](#about) · [Cast](#cast)`) is skipped. A card shows that paragraph's first 160 characters, ending at a sentence or with "…"; a `style:summary` or `style:lead` listing whose cards are cut short says which pages in the build's notes, and a `description:` sets a card's words in full.

A card's title always shows in full, wrapping onto as many lines as it needs, so a long title is never cut off with an ellipsis on a phone. A card's description shows up to three lines and ends in an ellipsis after that; a longer one is a sign to shorten the `description:` rather than to restyle the card. A page's `subtitle:` shows under its title on the page itself, in `.moss-subtitle`, wherever its title block sits, and on every card and list row (grid, summary and list alike), muted and smaller by default; style it with `.moss-card-subtitle`, for example to set it in another script's font. A page without one draws nothing extra.

A page that lives in another folder can still be listed with this one: `also_in: [publications/book-project]` (each folder by its address, as it appears in the URL: `Field Notes/` is `field-notes`; the folder's name as written matches nothing, and the build warns about an address that names no folder or term; an address starting `./` or `../` is relative to the page's own folder in the site, so `also_in: [../works]` in `notes/` is `works`) adds it to those folders' listings and embeds, beside the pages that live there, without moving it or changing its address.

A listing row or card reads the page's own `subtitle:` frontmatter key, and the declared fields that say `card = true` or `card = "kicker"` (see Declared fields); no other declared field reaches a card. Text that must show on every row and is not a field is written as `subtitle:`:

```yaml
---
title: Spring Concert
subtitle: Saturday, 7pm
---
```

#### Fenced divs

A fence with a name or `{attributes}` opens a block, and a bare line of three or more colons closes the innermost open block; the number of colons does not matter, so use more only if you like the look. `::: {screen}` around `::::grid 2` nests, and every closer can be `:::`. An opener nothing closes, or a closer with nothing left to close, is a build warning that names the line, and the line shows on the page as written. `moss migrate --apply` deletes each closer with nothing left to close; before moss 0.15.30 one right under a paragraph turned that paragraph into a definition list.

A fenced div's `key=value` pairs are written onto the `<div>` by the rule pandoc's HTML5 output uses. A key that is a standard HTML attribute (`title`, `lang`, `dir`, `style`, `width`, `hidden`, `tabindex`, the `on…` event handlers and the rest of pandoc's list), starts with `aria-` or `data-`, or contains a `:`, is written as it is; any other key gets a `data-` prefix. So `::: {fig=teapot title="A teapot" aria-label="Legend"}` emits `<div data-fig="teapot" title="A teapot" aria-label="Legend">`. `id=` and `class=` written as pairs are not the fence's id and class (use `#id` and `.class`): they become `data-id` and `data-class`. The `data-` ones are hooks for your own script (`[data-fig="teapot"]`). Pairs come out in source order, with the value escaped.

### Partials

Extract repeated blocks to a partial file. Set `partial: true` in its frontmatter so moss includes it without building a standalone page; `listed: false` is not enough, since it only leaves a page out of listings and the page is still published at its address. Put `![[partial-name]]` on a line of its own where you want the block to appear.

A partial can also be a row in a folder listing that has no page. A file with `partial: true` and `listed: true` is listed in its folder (the folder's own page and every `![[folder/]]` embed) with its title, picture and card fields, and nothing links to a page it does not have; with `external_url:` too, the row links there: an http(s) address, or a site path to a file or folder the site serves, such as `/reports/annual-2025.pdf` or a hand-made HTML folder at `/demos/kiln/`. It is a row in its own folder only: tag pages and `also_in:` do not take it. It stays out of everything that needs an address: sitemap, feeds, search, prev/next and the folder's page count. Use it for an entry that is only a line in a list, such as a project with no case study yet. Turning a published page into one stops serving its address, so the publish asks you to add a redirect or pass `--accept-removals`.

#### The end of every article in a folder

A partial aimed at the `before-article-end` slot closes every article in its folder and in the folders beneath it, without a line in any of them. Saved as `letters/end.md` (any name), this ends each letter with a sign-up form and a way to keep reading:

```markdown
---
partial: true
slot: before-article-end
---
If this one was useful, the next letter arrives on Wednesday.

:::subscribe {button="Subscribe" placeholder="you@example.test"}
:::

[All letters](/letters/) · [By topic](/tags/)
```

moss draws it as `<aside class="moss-article-end">` inside the article, after everything the page itself ends with and before comments and the series' previous and next. The default stylesheet gives it the gap above it and nothing else; a theme styles it by that class. Links are root-absolute and shortcodes work as in a page, and a heading or `---` in it stays as written. The nearest file wins: `letters/2025/end.md` replaces `letters/end.md` for the pages under `letters/2025/`, so a folder's block stands where it applies, unlike `cascade:`, where the outer folder's value wins. A language tree, or a top-level section that shares the home page's `translationKey`, uses only blocks inside its own folders: `end.md` at the top of the site closes the default language's articles, a page under `de/` gets its block from `de/end.md` or `de/letters/end.md`, and the form in it signs readers up to that language's list. Only articles get a block; a folder's index page, a `layout: page` page and the home page have nowhere to draw one. Feeds, search and sent email never carry it. `partial: true` is required: without it the file would be a page in its own folder's listing, so it is left unused with a build warning. Two blocks in one folder are a build warning naming both, and the one whose path sorts first is used.

### Full-width bands

A fenced div takes a width word like any other block: `::: {screen}` makes the div as wide as the window (`wide` and `page` are narrower) and writes `data-width="screen"` on it. Its children keep the page's text column, starting where the article's text starts, inside the page gutter on a phone (the band itself stays edge to edge at every width), so the theme paints every full-width band at once with `article.container > div[data-width="screen"]:not([class]) { background: … }` (`:not([class])` leaves out a `:::grid {screen}`, which writes the same attribute) and no `100vw` or `box-shadow` trick. The div must sit directly in the page text, not inside another block. To let a band's children run wider than the text column, set `--moss-content-width` on the band (`--moss-content-width: 1100px` in that same rule): the children then measure that width minus the gutter on each side (`1036px` with a `2rem` gutter), centred.

```markdown
::: {screen}
A statement on a full-width background.
:::
```

`header=over` works on a `screen` band that opens the page (`::: {screen header=over}`) as it does on an opening hero: the band starts at the page top with the site header lying over it, and the build reads every picture in the band for the header's ink (white over a stronger wash unless dark or white reads on all of them). The header passes the pointer through to the band's links except on its own controls. On a band that is not the page's first block it does nothing.

A page sets the width of its top-level `:::grid` and fenced-div bands once instead of on every block with `block_width:` (`body`, `wide`, `page` or `screen`; in the page's frontmatter, in a folder's `cascade:`, or under `[site]`), so `block_width: wide` makes `:::grid 2 5:7` wide with no `{wide}`, and its pictures are fetched for that width. The text column and its margin notes stay as they are. A block that carries a width word of its own keeps it: `{body}` keeps one grid at the text width. Grids and bands inside another block, and a gallery, keep their width.

`content_width: screen` is shorthand for `content_width: full` with `block_width: screen`: the `full` column, which has no margin notes, and every top-level grid and band as wide as the window. A page that writes its own `content_width` replaces the site's whole, so `content_width: wide` on a page of a `content_width = "screen"` site widens no blocks, and a page's `content_width: screen` takes `screen` blocks even where the site sets another `block_width`. `content_width: full` alone only widens the column to the site maximum.

`sections: true` (frontmatter, a folder's `cascade:`, or under `[site]`) wraps each `##` heading written directly in the page, and everything after it up to the next, in a `<section>` as wide as the window, its text in the page's column; what comes before the first `##` (the title, an opening paragraph) is a section of its own. A `##` inside a list, a quote, a callout, a grid cell or a fenced div does not start one, and neither does a deeper heading. The endnotes, a listing and everything else moss adds after the page's own text stay after the last section. A picture aligned left or right in a sectioned page sits at the band's edge, not the text column's. A places-explorer page is never sectioned. The headings keep their ids, so links and the contents list do not change. A theme paints alternate sections with `.moss-section:nth-child(even of .moss-section) { background: … }`, with no fence in any page. The setting changes what `article > h2` and `article > p` select (they are inside a section), so a theme written for unsectioned pages selects `.moss-section > h2` instead, or both.

### Footer

A `footer.md` at the top of the site is the footer. Its markdown renders as written inside the page's `<footer>`, on every page, and replaces the row of links moss otherwise builds from pages marked `footer: true`. Shortcodes work there as they do in a page, so footer columns are a grid, and the theme only sets their widths:

```
:::grid 3
## Visit

12 Harbor Lane

+++
## Write

hello@example.com

+++
## Follow

[Newsletter](https://example.com)
:::
```

A heading in the footer gets no permalink mark (a `slot:` page has none on its own page either, since one render serves both), and a `---` there is a plain line, not the three-dot ornament.

#### A dark footer band

A dark footer band is three properties in the theme: `--moss-footer-bg`, `--moss-footer-ink` (text, links and headings) and `--moss-footer-rule` (the line above the footer and any `---` in it), with no selectors and no colours repeated for each element. The band runs the full page width. The grid's columns are equal and become one column below 48rem (768px); for other widths, or a different arrangement on a phone, give the grid a class (`:::grid 4 {.footer-cols}`) and set `grid-template-columns` on it in the theme. Short link lists read better as two columns side by side on a phone, with a long block (identity, address) spanning both; one column stacks them into a long footer. The footer sits in the page column; a width word (`wide`, `page`, `screen`) does not widen it.

#### The colophon and a credit line

moss's own one-line colophon is the footer's last line, inside it, so a footer band's background covers it. To leave the mark out, set `colophon = false` in the `[site]` table of `.moss/config.toml`: the build then emits no colophon on any page, where hiding it from the theme's CSS would still ship it. The footer keeps its own end space whether or not the mark is there. To sign the site with a line of your own, set `credit` in the same table as one line of inline Markdown: `credit = "Designed by [Example Studio](https://example.org)"`. It stands before the mark on the colophon's line, `Designed by Example Studio · (mark)`, in the footer's smallest size and its muted ink (`--moss-footer-ink`), so a dark footer band needs no rule for it, nor for the mark, which takes that ink when reached for. Only the links inside it are underlined; the mark sits on the text's baseline like a letter and shows no hover word, and its link is still named "Published with moss" for a screen reader. A heading, a list, an image or a second line is not inline: the build reports a problem naming `credit` and shows the colophon without it. Raw HTML is shown as text, and a link must go to http, https, mailto or a site-relative address, or the build reports a problem and keeps only the link's text. The credit wraps like any text, centred, and the dot stays with the mark. On a closing picture it takes the ink measured for the colophon there; a phone's closing picture reserves one extra line for the credit's wrap, so keep the credit to two lines at 360px. It is not the `colophon:` field of a page's frontmatter (credit rows at the foot of that page) nor a hero's `caption=`. With `colophon = false` neither shows, and the build notes that the credit is unused. A theme that places the mark in its own row sets the colophon's whole `margin` (the end margin cancels the footer's end space) and padding and keeps the link's padding, which holds the line the hover wording appears on. A site in several languages can keep one `footer.md` per language folder. (2026-10-13: a rebuilt site's theme carried 24 rules placing footer columns by `:nth-of-type` because nothing here said a footer could hold a grid; written as a grid, every one of them went.)

Links in the footer, a row of social links in a paragraph included, keep a 44px touch target on a phone and on any touch screen, however short the label ("X", "Email"). The area is invisible and does not change how the link looks or where it sits, so a theme needs no rule of its own for it.

Every page closes on moss's colophon: its mark, linking to mosspub.com, with its name under it on hover or keyboard focus. A phone or any other device with no pointer that can hover shows the mark alone. `credit` under `[site]` puts a line of inline Markdown before the mark, so `credit = "Designed by [Example Studio](https://example.org)"` closes the page with `Designed by Example Studio ·` and the mark. A site you design for someone else ends on the mark alone, with `credit` unset: the last line of their site is theirs, and a designer's name there reads as a claim on it. When the footer's words end in a paragraph (a row of links, a copyright line), the mark sits on that paragraph's line with its middle on the middle of the letters, and its name appears under it. The paragraph keeps the start column and wraps there, so it never runs under the mark, and the mark is centred across the footer unless the paragraph needs more than half the row for a 24rem measure, when its column grows to that and the mark stands just past it. On a phone the paragraph keeps the width it needs and the mark is centred in the rest. Any other footer (one ending in a form, buttons, columns or a closing picture, or a colophon with a credit) keeps the mark on a row of its own at the end, so put a `:::subscribe` above the closing line of links when the mark should share it. To leave the mark out, set `colophon = false` under `[site]`: hiding it in the theme's CSS keeps its place on the line, and a long paragraph still wraps beside the gap. A theme needs no rule to put the mark on the footer's line; to put links at both ends of that line, write the paragraph as two spans and set them in the row's outer columns, leaving the middle to the mark: `footer.container > p { display: contents }`, `footer.container > p > span:first-child { grid-column: 1 }`, `footer.container > p > span:last-child { grid-column: 3; justify-self: end }`. Measure the result rather than judging it by eye: the mark's ink against the middle of the line's lower-case letters, within 2px, at phone and desktop width.

### A closing picture

A footer can end in a closing picture. A `:::hero` written as the last block of `footer.md` closes the page with its picture, edge to edge and the last thing painted, with its words on it at every width, a phone included. The words start where the article's text starts and stay within its width, as a full-width band's children do, so the page has one left edge. With `align=top` they start `clamp(8px, 2vw, 24px)` below the picture's top edge, close to the page it rises from, and the display heading sets at a line height of 1.08. From 48rem the picture's box takes the picture's own shape at the window's width, so the whole picture shows, even when it is taller than the window. `max-height=` on the fence caps it: one length in px, rem or vw (`max-height=500px`), or `clamp()` of three px or vw lengths (`max-height="clamp(440px, 50vw, 680px)"`), and nothing else; any other value, `vh` and `svh` included (the build cannot know the window's height), is a build problem and caps nothing, and so is a cap under 22rem at 48rem wide, where the words may not fit. The crop then keeps the side away from the words (`align=top` keeps the foot, the other alignments keep the top), or the point the image names after its pipe (`![|focus:50%,72%](closing.jpg)`). The build measures the words' ink over the part of the picture that box shows, at each layout's widths, up to 2560px. Set the cap with the option, not with `--moss-hero-max-height` in the theme: the stylesheet still honours a theme's value, but the build cannot see it and measures the uncropped picture. moss's colophon moves onto the picture's bottom edge, and the footer's own padding, divider and fill go. For a sky, `align=top` puts the words there:

```
:::hero {dark=closing-night.jpg align=top}
![](closing.jpg)
## The shelf is open. What should stand on it next?

[Propose a collection](https://example.org/new)
:::
```

Set the closing words' type with tokens, not selectors, so the ink measurement can still read it: `--moss-hero-title-size` is the lead heading's size at every width (a length or `clamp()`), `--moss-hero-link-size` and `--moss-hero-link-padding` (`0.5em 1.2em` by default, in `em`) size the call-to-action button, `--moss-hero-words-gap` is the one space between the heading and the text and between the text and the links (`--moss-space-sm` by default; a heading followed straight by the links is two gaps from them, the heading's and the link's), and `--moss-hero-content-width` sets the width of the words block (a length such as `24rem`, or a percentage of the picture). That width is the block's border box, so it includes the block's padding: the text column is narrower than the value by twice that padding. A title's own measure belongs on the heading, not on the block: `max-inline-size` in `ch` on the closing heading (`.moss-hero-closing h2 { max-inline-size: 15ch; }`), which moss reads when it measures the ink. Declare them in `:root`; a value the build cannot read leaves the words their panel. Describe the picture in the embed's brackets (`![Two herons over a harbour at dusk](closing.jpg)`) or with `alt="…"` on the fence; a hero with neither is decorative to a screen reader, and the build notes a closing or picture-only hero that has none.

#### The closing picture's caption and fade

Add `caption="Credit line for the picture."` to the fence line for the credit: a closing picture sets its caption small inside the picture, at its foot, right-aligned to the end of the page's text column (not the window's edge) and on one line where it fits, above the colophon's row, in moss's UI face (on a phone the credit fills that row, so a theme that moves the caption down onto it with `inset` or `bottom` runs the two together: move it there only inside a media query for widths where both fit side by side); a theme sets `--moss-hero-credit-font` (for instance to `var(--moss-font-mono)`) to give it a face of its own and `--moss-hero-credit-size` (`0.75rem` by default, a positive px, rem or vw length in `:root`) to size it. moss measures the picture where the words and the foot sit: where dark or light ink clears 4.5:1 (3:1 for a heading of 24px or more, or 18.66px at weight 700) against the worst spot there, the words (and the colophon) are set in that ink straight on the picture with no panel, and where the picture is too busy for either they keep the tinted panel. The credit stays at the foot at every width and takes, per theme, whichever of the theme's secondary text colour (`--moss-color-text-secondary`, read from `:root` like the page colour, and painted as that token) and its page colour clears 4.5:1 over the foot (so a dark foot gives a near-white credit in light mode); where neither does it gets a small panel of its own. `panel=always` keeps the panel, `panel=none` drops it and uses the better ink whatever it measures (the author's call, below). The picture is never darkened, and on a phone it is given room below the words: at least half of its own height, never under 11rem, with nothing over it. Where the panel is kept, its edge fades into the picture as an ordinary hero's does (`--moss-hero-panel-feather`); the fade takes the panel's own colour, so it is absent where the words sit in ink. The scan keeps the picture's own luminance and reads it at the scale of the letters: a window about 0.08 em wide of the smallest type of each part slides over the pixels that part covers, and the darkest and the lightest window decide, so hatching finer than a stroke is averaged away and a dark shape a stroke wide is not. It reads once per layout where the words sit: on a phone, across the full width and the rows the words can reach; on a desktop (under and over 80rem), only the columns the 600px words box can reach at the `align` side, from where the text column starts (at its widest, a default-width page), under that layout's crop (the picture's own shape, or the `max-height=` box and its position). With `align=top` on a closing picture, the words are read where their glyphs sit: inside the box's padding, over the heading's lines, any running text and the row of links, as their text length and the default type scale set them (a theme that sets the heading or text size is read when the value is one `max-height=` takes, a length or `clamp()` of px, rem and vw, and with a heading weight of 400 or more; a `max-inline-size` or `max-width` on the heading in that grammar, or in `ch` (read as 0.5 to 0.6 em each), only narrows its lines, so it caps their measure, and its `line-height` is read as a number or in that grammar; a rule inside a media query or another condition is not read; any other size, cap or line height, a lighter weight, or a change to the words' padding or the text column keeps the panel, and the build says so in a note), so a short heading over a faded sky reads in ink where a long one that reaches the landscape keeps its panel; a paragraph of nothing but links in the words is a row of buttons of weight 500 in the text colour with their border, on the page colour at 80% (inverted on hover), so they read on any picture whatever ink the words take, and the measurement leaves that row out of what the words' ink is read over (a link inside a sentence is part of the text); the credit is read over its own text, at the end of the text column on every page's column, above the colophon's row, and not over the rest of the foot. On a closing picture each page is read in its own text column (`content_width:` default, `wide` or `full`, and with `contents: pictures` the lane it keeps), since the words start further out in a wider column. So a dark patch at the far end keeps the panel on a phone but not on a wide screen, and a layout that fails keeps the panel while the others get ink. The `dark=` picture is measured apart from the light one. Pages are taken as left-to-right; set `panel=always` on a right-to-left page. `panel=none` is for a picture you have looked at yourself, at every width, in both themes: the words and the credit get the better of the two inks at each layout and theme, with nothing behind them. It is never a problem, so `--strict` passes; where the ink cannot be shown to reach the contrast it needs, the build prints one line for the picture giving, for the words and for the credit, the worst ratio the ink reaches with what it needs, the widths and the themes, so you know what you have taken on: a few stroke-sized specks in a hatched foot can put the worst spot near 1:1 while the credit reads plainly over the rest, so look at those widths yourself. Content written above the hero in `footer.md` stays in the reading column over the picture, and a heading above it still starts a column; a block after the hero makes it an ordinary hero in the footer. Do not repaint `footer` with a CSS background to fake this: that needs the colophon hidden and re-created and a padding trick on a phone to keep the words on the picture.

`fade=top` makes the picture rise out of the page instead of starting at an edge: its top fades into the page colour over 38% of its box, in both themes. On a phone the box is 38rem tall, or the `max-height=` when the hero has one (so `max-height="clamp(400px, 30vw, 460px)"` is 400px tall on a phone), and grows only as far as its words and the room below them need; it fades over its top half, so the words sit on the faded top of the picture, never below or above it, and are measured there. Without it nothing changes, so a site that ends on a hard edge keeps it. The words' ink is then measured over what shows there, the picture composited over the page colour of each theme, so the light and dark themes are read apart even for one picture. That colour is moss's `--moss-color-bg` unless the theme sets it in `:root {}` or `:root[data-theme="dark"] {}`; set anywhere else, or to a value that is not a plain colour (`var()`, `color-mix()`), the build cannot read it and the words keep their panel. The fade is measured down the box, over the rows the box shows, so a `max-height=` crop is read as it is drawn. The credit stays at the foot either way. The colophon stays on the picture's bottom edge, so nothing follows the picture. `fade=` on any other hero does nothing and warns. Words in ink on a faded top are set in the theme's own colours, so they match the page's text: the dark ink is the darker of `--moss-color-text` and `--moss-color-bg` (the text in the light theme, the page colour in the dark one) and the light ink the other. `panel=none` draws no text shadow either. A closing picture needs no words: a fence holding only the picture (`:::hero {align=top fade=top caption="Etching of the harbour, 1643."}`, then `![](closing.jpg)` and `:::`) keeps its credit at the foot, its crop and its fade.

```
:::hero {dark=closing-night.jpg align=top fade=top caption="Etching of the harbour, 1643."}
![](closing.jpg)
## The shelf is open. What should stand on it next?

[Propose a collection](https://example.org/new)
:::
```

### A sign-up form

A sign-up form is a `:::subscribe` block on its own line, in a page or in `footer.md`, closed by `:::` on the next line:

```markdown
:::subscribe {button="Join"}
:::
```

`:::subscribe` takes three arguments and no others: `button="Join"` for the submit label, `placeholder="you@example.org"` for the field's hint, and `members="subscribers"` or `members="paid"`, which puts the line saying who the post is for above the form in the site's language (a members page gets it automatically), written `:::subscribe {button="Join"}` on its own line and closed by `:::` on the next, like every fenced block. The email field has no visible label and there is no option for one; put the visible words in the text directly above the block. A `:::subscribe` body is the same field list as a `:::form` body: each list item is a question asked beside the email. The footer's form answers to `#subscribe` on every page that shows it, so a button or a nav entry can link there.

A site whose readers sign up through a form on another service (a survey tool, a mailing-list provider's hosted page) writes a `:::buttons` block holding one link to that form, where the `:::subscribe` block would be:

```markdown
:::buttons
[Subscribe](https://forms.example/s/harbor-letter)
:::
```

moss draws it as the site's main button, in a page and in the footer (`body > footer > .moss-buttons > .moss-btn`). It is an ordinary link, so nothing loads from the other service until a reader follows it, and a button to another site opens in a new tab and tells a screen reader so, in the page's language. Do not embed the other service's form: its frame and scripts load for every reader of every page that carries it, and it takes none of the theme's look.

Each line of a `:::buttons` block is one link, written as a markdown link or a wikilink: `[[subscribe|Subscribe]]` is a button to the page `subscribe.md`, labelled Subscribe. A line that is neither is left out, and the build names it.

#### Seeing the form before publishing

The newsletter form that a footer or a `:::subscribe` block draws appears for a site that has not been published yet only when moss serves it: `moss build --serve` or the desktop app's preview. Opened from disk or through a static file server such as `python -m http.server`, it is hidden, because a form with no site to send to would only fail for a reader. Once the site is published the form is wired to it and shows on the published host. Check it with `moss build <folder> --serve`, never by opening the built files. Subscribing works only on a site published to mosspub.com: a site that publishes with a deploy plugin gets no subscribe form on its published pages, and the build says so.

#### How a screen reader names the field

When the block comes straight after a paragraph of at most 120 characters (not a heading, whose permalink link would be read as part of the name), a screen reader names the field from that text followed by "Email address" (the field gets `aria-labelledby` and a paragraph gets an `id` for it); with anything else above it, or nothing, the name is the `aria-label` ("Email address" in English) alone. A heading, a `---` or a long paragraph between the words and the block breaks the tie, and a `:::subscribe` inside a grid cell is never labelled this way. The field offers the reader's saved address (`autocomplete="email"`).

#### After a reader subscribes

After a subscribe the form keeps its "Check your email." message until the reader types in the field again or taps the check mark; nothing times it out, because it names a step the reader still has to take. The mailed link subscribes a new address, or tells one already subscribed so, and either way signs that browser in to the site; from then on the form shows a check circle and "Subscribed" in place of the field and button, on the line they held and ending where the button ended, a placement moss keeps against a theme's own widths on the footer form, and the page's root carries `data-moss-subscribed`, so a theme can show or hide its own parts with `:root[data-moss-subscribed]` and hear changes as the `moss:subscribed` event on `document` (`event.detail.subscribed`). There is no sign-out; unsubscribing from any newsletter email ends it.

### Copies on other sites

`syndicate:` names the networks a page's copies go to, by the ids of channels the site has set up (a channel plugin installed with `moss plugin install`, its settings under `[channels.<id>]` in `.moss/config.toml`, its keys stored with `moss plugin secret set`). It is usually written once, on a folder's home page, so every post in the folder is copied to the same networks (while a channel is in preview, installing its plugin needs **Preview features** on; see the plugins guide):

```yaml
---
title: Notes
cascade:
  syndicate: [bluesky, mastodon]
---
```

A page's own `syndicate:` replaces its folder's list, and `syndicate: false` posts no copy of that page. The order of the list means nothing; `email` in it names the site's newsletter, which is not a channel. After `moss publish` lands a publish, moss posts one copy of each new page on each network it names, at most ten new copies per network per run, the rest held for the next run, and updates a posted copy when its page changes, where the network can edit one. A post that was already live before its folder named a network is not copied there, so naming a network on a folder does not post the folder's whole history: name the network in that page's own `syndicate:` to post it. `moss publish --dry-run --json` lists each copy a publish would send, shaped for its network. A network name with no channel set up, or a copy a network refuses, is reported by the deploy and never stops the publish.

moss chooses the first form the network accepts and the page fits: the whole page as one short post, then a thread split at `---` between blank lines outside code blocks, then a whole article (within the network's article limit, where it states one), then a link post: the title, the page's `description:` and its link. A description that does not fit whole is left out, never cut, and the page's own text is never quoted, so write a `description:` for a long page you syndicate. A short post starts with the page's own title on its own line, when it has one; an untitled article uses its opening-word label. Every thread part must fit, including the title on the first part and the link on the last. An edited copy keeps its original form and a thread keeps its number of parts; if an edit no longer fits, moss reports that the network's prior version remains.

Copies link back by default. Set `link_back = false` under `[syndication]` in `.moss/config.toml` to turn this off globally, or under `[channels.<id>]` for one channel; a channel's setting overrides the global one. Short posts and the last part of a thread end with the page's address. An article ends with “Originally published on Site Name.”, or “本文首发于 Site Name。” for a Simplified Chinese page, with the name linking to that page. The name is the same home-page name the rendered site shows, including its localized name when available. When no rendered name is available, the site's hostname is used. Titles and links count toward text limits. A teaser always keeps its link, even with `link_back` off.

Pictures travel with copies for the channel to upload, with their alt text, up to the network's declared limit; the preview reports pictures left out. Math in articles uses the same PNG pictures as the newsletter, with TeX alt text. Short posts and threads keep the TeX in their text and carry formula PNGs among their pictures. Normal math-enabled builds emit these PNGs for pages, before copies are sent; with math disabled or a formula picture unavailable, the copy keeps the formula's text without advertising a missing picture.

`syndicated:` in a page's frontmatter is a list of the addresses of copies of the page on other sites (a Matters article, a Bluesky or Mastodon post). moss adds each copy's address after posting it; an author or another tool can write it by hand, and a network that already has an address listed there gets no second copy. The page adds no links to its copies, including hidden markup or comment reply links. The `syndicated:` field and `.moss/deploy/copies/` records remain available to prevent duplicates and track edits. Deleting a page leaves its copies where they are. A page imported before moss wrote `origin:` holds the address it was imported from in `syndicated:` and treats it as a copy: list those addresses in a JSON array and run `moss migrate --import-sources <list.json>`, which prints the change and, with `--apply`, saves a version of the site and moves each listed address on a page into its `origin:`, leaving the page's real copies in `syndicated:`. A page is left as written when it already names a different origin, holds two listed addresses, shares one with another page, or when moss itself posted a copy to that address.

### Request forms

A `:::form` block is a form written as a list, in the page where its words are. Each list item is a field: its text is the label, a trailing `*` makes it required (the star is not shown), and `{type=…}` at the end of the line sets the type. A nested list gives the choices of a `select`, `radio` or `checkbox`; a line continuing an item is its help text.

```markdown
:::form {#booking next=/booking/received/ button="Ask for a date"}
- Your name * {autocomplete=name}
- Email * {type=email}
- Phone {type=tel}
- Session * {type=radio}
  - Portrait
  - Family
  - Headshots
- Preferred day {type=date}
- Anything we should know {type=textarea}
  Who is coming, and any ideas for the session.
- Send me the studio's newsletter {type=checkbox}
:::
```

`#booking` names the form: 1 to 40 lowercase letters, digits and hyphens, unique in the site. `next=` is the path the reader lands on after sending, and must be a page of the site. `button=` is the submit label ("Send" in the page's language by default). The types are `text` (the default), `email`, `tel`, `textarea`, `select`, `radio`, `checkbox` and `date`; `select` and `radio` need at least two choices, and a `checkbox` with no nested list is one box, sent as `yes` when ticked. `email` and `tel` fields get the matching `autocomplete`, and `{autocomplete=…}` passes any other token through. A field with no `*` says "Optional" beside its label.

A field's name is its label in lowercase with words joined by `_`, letters of every script kept (`Your name` is `your_name`, `E-Mail für Rückfragen` is `e_mail_für_rückfragen`); it is the field's key in the entry's page (below). Set it with `{name=…}` when the label has no Latin letters, or when the label is long or starts with a digit. A name is a lowercase letter then up to 39 lowercase letters, digits or `_`, and `_next` and `_hp` are reserved for the form itself. Anything wrong with a form is a build warning, and `--strict` fails on it: a repeated form name, a bad name, an unknown type, too few choices, a nested list on a type that takes none, a `next=` that is not a path of the site.

#### Where entries go

On a site published to mosspub.com the form needs no setting: entries go to the host, and `moss data pull` (and every publish) brings them into the folder: every entry is kept whole in `.moss/data/forms/entries.jsonl`, and a person reads them in Settings › Forms. With `publish_fields` set, each new one also arrives as a page (below). Elsewhere, the form posts to `<endpoint>/<form name>`, where the endpoint is set in `.moss/config.toml`, and an endpoint set on a mosspub.com site wins over the host's:

```toml
[services.forms]
endpoint = "https://forms.example/f"
```

`enabled = false` under `[services.forms]` turns the site's forms off.

Only compatible clients enforce `publish_fields`. Older clients can still write unselected answers to pages during a pull or publish. Upgrade every client that pulls responses before relying on this setting, and review previously filed pages before moving them.

Request forms keep complete responses in `.moss/data/forms/entries.jsonl`. Restrict access to the archive and keep it out of shared repositories. To create a page from selected answers, set `publish_fields` under the form name in `.moss/config.toml`. Give each question a stable ID such as `- Organisation * {name=organisation}`. Keep the ID when rewording a question. Never reuse it for a different question.

```toml
[forms.melden]
publish_fields = ["organisation", "description"]
inbox = "Eingang"
key = ["organisation", "quelle"]
title = "organisation"
```

Here `quelle` helps detect duplicates and stays private. Use exact field IDs for the page. A new question stays private until you add it. An omitted, empty or invalid list leaves the entry in the archive, as do older records missing the selected fields' types. Every selected ID must occur once, keep its recorded type and use only letters, digits and underscores. Email, telephone, Other text boxes and page control fields cannot be selected. Check free text for personal details before moving a page.

The first eligible pull creates the inbox and its `On hold` and `Rejected` folders in the site's language if needed. The inbox stays unpublished. Held entries go to `On hold`. Review each page before moving it into a published folder. Changing the list affects future filing only. Existing pages keep their contents, and a moved or deleted page stays moved or deleted.

Pull from one computer at a time and let folder sync finish before switching computers.

Entries that arrived before the list was set are not filed later. They stay in the archive.

A form service other than moss’s must return each entry’s `fields` as `{name, label, type}`, with `other_of` on an Other box. moss files no page for an entry whose question types are missing.

One selected long answer becomes the body. Other selected answers appear in frontmatter, with checkbox picks as a list. The page's `entry` number identifies the archived response. A selected `title` source names the file. Without a title setting, selected key IDs can name it. Otherwise moss uses the entry number.

`key` accepts field IDs or question labels. Matching ignores surrounding spaces, letter case, link schemes, `www.` and trailing slashes. An entry whose key matches an earlier entry gets no page, even when the earlier one has none.

#### What the form sends

The post is `application/x-www-form-urlencoded`, with the fields plus `_next` (the `next=` path). With no script the browser checks `required` and each type, and the service answers with a redirect to `next`; with script the form stays on the page, goes to `next` when the post is accepted, marks each refused field and moves focus to the first, and keeps everything typed. A link can fill visible fields from the address (`/booking/?session=Family` selects that choice); it never sets `_next` or any hidden field. Off mosspub.com, with no endpoint the build prints a note naming `[services.forms] endpoint` (a note, so `--strict` still passes), published pages do not show the form, and the preview shows it with sending simulated. The build also writes `/_moss/commerce.json`, the site's forms (names, types, required, choices, `next`) for the service to read; labels and help text stay in the page, and who receives a form is set in the service, never in the folder.

For invitation-only forms, run `moss guide authoring "A form only the people on a list can send"`.

#### Bookings

A site that takes bookings describes what it offers in `[services.booking]`, and the build publishes it as the `booking` object of `/_moss/commerce.json` for a booking service to read. Amounts are integer cents; a service is hourly (`per_hour` and `hours = { min, max }`) or fixed (`minutes` and `price`, where `0` books with no payment); `fields` names what it asks beyond name, email and mobile, each `"required"` or `"optional"`, and `labels` gives a field the words to show for it:

```toml
[services.booking]
endpoint = "https://booking.example/sites/demo/booking"
timezone = "Europe/Berlin"
currency = "eur"
start_every = 30
notice_hours = 48
horizon_days = 90
open = { mon = ["10:00-18:00"], sat = ["18:00-24:00"] }
cancel = { full_before_hours = 72, late_percent = 20 }
pages = { book = "/reserve/", done = "/reserve/thanks/", manage = "/reserve/change/" }

[services.booking.services.tasting]
name = "Tea tasting"
minutes = 90
price = 2500
fields = { guests = "required" }
```

`open` lists, for each day, the windows a booking may start in. `timezone` is a time zone name such as `Europe/Berlin`, checked against the time zone list moss carries. `pages` are the site's own booking page, the page a client returns to after paying, and the page the emailed manage link opens, each a path on the site that the build must write. A paid service may take a share first: `deposit = { percent = 30, hold_hours = 24, balance_days_before = 14 }` takes 30 percent at booking, keeps it after 24 hours unless the booking is declined, and charges the rest 14 days before the start; a site with a deposit also names `pages.desk`, the page staff open from the link in each booking email to see a booking and decline it. `enabled = false` turns the table off. A misspelt key or a rule the offer breaks (an hourly service with no `hours`, a window such as `9:00-17:00`, a page such as `//elsewhere.example/`) is a build problem naming it, and the offer stays out of `commerce.json` until it is fixed, so the service never charges from a broken description; the site's forms and other services are not affected.

The hours, `timezone`, `start_every`, `notice_hours`, `horizon_days` and `enabled` are settings, not content: with the booking plugin, moss sends them to the booking service as soon as they are saved, in Settings or in `.moss/config.toml`, and no publish is needed. Travelling means changing `timezone` or `open`. The plugin's tab in Settings says whether they are live. `desk_email`, the address told about each booking, goes the same way and is never published. Services, prices and pages reach the service with the next publish.

### Newsletter service

A site on mosspub.com whose subscribers should also reach a mailing-list service names it under the email channel. Each new subscriber, with their answers to the subscribe form's questions, is sent on to that service, and an unsubscribe there reaches the site too (SendGrid support is in preview):

```toml
[channels.email]
provider = "sendgrid"
```

The list, the fields for the answers and the unsubscribe group are set up when the service is connected, never in the folder, and so is the service's API key. Without the line, or with it empty, subscribers go to no other service. The line names the service's plugin, which Settings › Newsletter services adds to the folder, as does `moss plugin install sendgrid`. When the folder has no such plugin, the build warns with that command and subscribers go to no other service until it is installed. The line on a site published elsewhere, a value that is not a name, or a plugin that is not a newsletter service, is a build problem; it is left out and the build goes on. Only `--strict` fails the build for any of these.

### Welcome email

A `welcome-email.md` at the top of the site is the email each new subscriber gets once, right after they confirm. It is not a page: it has no address and no nav item. Write it in `zh-hans/welcome-email.md` (or any other language folder) for subscribers of that language; a subscriber of a language without its own file gets the top-level letter.

```
---
subject: Welcome to Harbor Notes
preview: What to expect, and how to write back
from: hello@example.com
reply_to: me@example.com
---

Hi {{email}},

Thanks for joining {{site_name}}. New posts arrive at {{site_url}}.
```

`subject:` is required; a file without one sends nothing and the build warns. `preview:` is the line mail apps show beside the subject. `from:` and `reply_to:` are optional. The `from:` address is used only when the site's mosspub.com hosting has verified that sending domain; otherwise mail goes out from its default, and replies still reach the `reply_to:` address if you set one. The body is markdown; `%%comments%%` are removed, so notes to yourself do not reach subscribers. Three variables are filled in per subscriber: `{{site_name}}`, `{{site_url}}` and `{{email}}`. An unsubscribe line is always added at the end for you, so do not write one. The build keeps the letter beside the output, never in it. A publish sends it to moss, which sends the letter for a site on any host once the folder is signed in, and never to another host.

Mark the file `partial: true` so it is only a source: the pages that embed it show its content, but it is never built, so it gets no URL and is absent from nav, sitemap, feeds, search, `moss list` and the folder listings (a folder holding only partials gets no index page). Without it, the partial publishes as a page of its own. Example, `figures/map.md`: `---` / `partial: true` / `---` / `<svg>…</svg>`, embedded with `![[figures/map]]`.

### The footer

`footer.md` at the site root (or `<lang>/footer.md` for a language tree) fills the footer of every page. In it, each heading starts a column: the heading and everything under it, up to the next heading of the same or a higher level, are wrapped in one `<section>`, and content before the first heading is a section of its own. A deeper heading stays inside the section it falls in. The default theme lays sibling sections out as columns that fill the page width and stack on a narrow screen; style them as `footer.container > section`. Only headings written directly in the file split it: one inside a list or a quote stays with its parent, and raw HTML never changes where it splits. Anything after a `---` line on its own is the bottom row: a `<div class="footer-bottom">` after the columns (the line itself is not drawn), laid out as one row with space between its blocks that wraps on a narrow screen. With a `---` but no headings, what is above it is one column. A `footer.md` with no headings and no `---` is not sectioned and stays one flow of paragraphs in the reading column. Style a column by what it holds, never by its position: `footer.container > section:has(.moss-subscribe)` for the sign-up, `section:has(> ul)` for the links, `.footer-bottom` for the bottom row. A theme that has to tell paragraphs apart with `p:nth-of-type` needs a heading over each part instead, so give each column a heading that names it. A heading marker with no text (`## ` alone) starts no column. The divider above the footer is `footer.container::before`, the first row of that grid at full width; a theme that sets the footer's own grid rows or areas places it (`grid-row: 1`) or drops it (`content: none`).

```markdown
Short line about the site.

## Site

- [[Home]]
- [[About]]

## Contact

[hello@example.com](mailto:hello@example.com)

---

Copyright

[Privacy](/privacy)
```

A footer that opens with a band, then two link columns and a copyright row. The first block has no heading, so it is a full-width section of its own (here a signup band); each `##` after it is a column; the line after `---` is the bottom row.

```markdown
Get the newsletter. [Sign up](#subscribe)

## Site

- [[Home]]
- [[About]]

## Contact

[hello@example.com](mailto:hello@example.com)

---

© 2026 Example Studio
```

Footer headings written in markdown carry no `id` and no permalink link, so a footer `## Contact` cannot collide with a page's own `## Contact`. Do not link to a footer heading by `#fragment`. A heading you write as raw HTML, `<h2 id="mine">`, keeps the id you gave it.

### Term kinds

Use `[properties.<name>]` for a page property and `[types.<name>]` for a set of values with pages of their own. Older sites use `[fields]` and `[terms]`. Keep their spelling until the owner chooses to convert with `moss migrate . --properties --apply`. Preview the changes first by leaving off `--apply`.

A choice can be grouped in a listing without creating pages for the options. To publish a page per value, change the property’s type from `choice` to a declared type such as `stages` and retain the same `of` table.

A grouping a folder can hold is a folder, not a term kind ("Canonical project shape" in the guide's opening); declare a kind only for what folders cannot say.

Name-list fields are listable dimensions, not just metadata. Every value generates a page listing what carries it: `author: 趙雲` gives `/authors/趙雲/`, `tags: [城市]` gives `/tags/城市/`. Nothing to set up, and a link to a term page never 404s. A draft's names join the site when it is published. The kind's root page draws each term as a folder card, the way a listing draws a folder: the picture is the first page's picture in the term page's own order, and the count is how many pages carry the term. A claimed term keeps its claiming page's own card, with that page's own picture or none after `cover: false`, and gains the count (`children_count` does not reach that page, since it has no frontmatter of its own). Cards do not reorder the index: terms stay in one alphabetical list.

Any field a `[types.<key>]` block names in its `properties` list is a name-list field for that site, so you can invent the dimension you need. Five built-in fields need no declaration: `author:`, `tags:`, `editor:`, `jury:`, `location:`. Out of the box `author:` feeds `/authors/` and `tags:` feeds `/tags/`; `editor:`, `jury:` and `location:` feed nothing until a site says where they go.

A **term kind** is one namespace fed by one or more of those fields. Declare one in `.moss/config.toml`:

```toml
[types.people]
properties = ["author", "editor", "jury"]
title = "People"
```

Now all three fields feed one namespace: someone who wrote one piece and edited another has a single page at `/people/<name>/`, not two. That page lists their works in sections — "Author", then "Editor", then "Jury", in the order `properties` gives — so the listing says what each credit was. A person reached through only one of the fields gets a plain listing with no section headings.

A declared field takes its value the way `author:` does: one name as a string, or a list of names. For example, a concert site that credits people by role:

```toml
[types.performers]
properties = ["conductor", "soloist"]
title = "Performers"
```

```yaml
---
title: Spring Concert
conductor: Ada Example
soloist: [Ben Sample, Ada Example]
---
```

Here `/performers/ada-example/` lists the Spring Concert under "Conductor" and "Soloist", the label being the field's own name with its first letter capitalized. A declared field has no translated label, so it reads as written.

Add `cards = true` to the kind and its names show on listing cards, with their role: a card for the Spring Concert reads `Ada Example, conductor · Ben Sample, soloist`, the fields in `fields` order. A kind of one field shows the names alone: `fields = ["stage"]` reads `Approved`. The card and each credit are classed `moss-card-credits`, `moss-credit` and `moss-credit-role`, so a theme can style them. Each credit also carries `data-term` (the kind's key) and `data-value` (the slug its term page has), so a card is styled by what it credits: for a `marks` kind, `.moss-card:has(.moss-credit[data-term="marks"][data-value="wanted"])` selects the cards of records marked `Wanted`. The names are plain text, never links, because a card is already one link. Without `cards = true`, a card shows only its date and place, as before.

Add `line = true` to the kind and a page draws its names as links under the title, after the byline, one line per field: `Conductor: Ada Example`, the name linking to its term page in the page's own edition, or to the page that claims it. The label is the field's role, as above, translated for a built-in field. `[terms.tags]` and `[terms.authors]` may leave out `fields` and keep their built-in field, so `[terms.tags]` with `line = true` alone gives every tagged page a tags line. The default is `line = false` for every kind but a place-typed one. A page whose only name in the field is its own title draws no line. Each line is `<div class="moss-term-line" data-term="tags" data-field="tags">` with the label in `moss-term-line-label`; hide the label visually for a line that reads as a kicker. A site that wants one topic as a kicker declares it as its own field, `[terms.topics]` with `fields = ["topic"]`, `line = true` and `cards = true`; a kind of one field puts no role on the card, so it reads only the name. The line is page chrome: it is not in feeds or the email a page is sent as.

A declared field's role is its name as a label (`soloist` reads `Soloist`). To say it in the site's own words, give the field a label: `[fields.soloist]` with `label = "Solo"`, or one per language, `label = { de = "Solistin", en = "Soloist" }`. A field a kind lists takes only `label` and `of` under `[fields]`, with no `type`, since the kind already says what it holds. The label names the role on the card, written as given rather than lowercased, on the term line, and over the field's section on a term page.

Add `nav = true` to the kind and its root page (`/performers/`) joins the nav bar after the content entries, labelled with the kind's `title` or, with none, a built-in kind's translated title or the key with each `_` as a space and its first letter capitalised; several such kinds keep the order of their blocks in the config file. The root page is headed by the same name, nav entry or not, in its `<title>` and in the breadcrumb of every term page under it: `[types.performers]` with no `title` heads `/performers/` "Performers". Add `order = 2` (an integer) to place the entry among the pages, the way a page's own `order` does: lower first, ties alphabetical by label, and entries without one after those with one. The entry appears once the kind has at least one term, in each edition that has one: the site language's nav shows `/performers/`, a language tree's (`de/`) shows `/de/performers/`, and a page shows its own edition's entry only. A `title` can name the kind per language, the way a declared field's `label` does: with `title = { en = "Performers", de = "Mitwirkende" }` the German entry and the German root page read `Mitwirkende`, and an edition the table has no entry for reads the `en` one. A plain string is the title in every edition. A term index's cards count their pages in the wording the kind's `count` names, the way a folder listing's `children_count` words its folder cards (`count = "{n} photograph|{n} photographs"`), and `count = false` hides the count.

A kind's root lists its names alphabetically. When the names have an order of their own (sizes, a pipeline's stages), list it as `sort = ["one region", "two regions", "nationwide"]` in the kind: the root, bars of the kind, and a `by:` naming its field follow it, matching names whatever their case; names it leaves out follow alphabetically, and a value no page uses is ignored.

Naming a field in a declared kind takes it out of its built-in namespace: with the block above, `author:` no longer feeds `/authors/`. The old `/authors/<name>/` URLs keep working, and so does the bare `/authors/` root itself — moss emits a redirect to the new page for as long as the field belongs elsewhere. That redirect never lands on a real page: if you have hand-authored content living at the old address, moss leaves it alone rather than burying it under a meta-refresh.

#### A fixed set of names

When a field's names are a fixed set, publish them with `of` under `[properties]`, as a choice does:

```toml
[types.stages]

[properties.stage]
type = "stages"
of = { Open = { en = "Open for entries", de = "Offen" }, Judging = "Judging", "一審" = "First round" }
```

The editor then offers the field's values in a menu, each by its label, in place of a text box. The kind's root lists the values in the order `of` writes them, unless the kind has a `sort`, and each value's page is named by its label in the page's language. A page that gives a value outside `of` builds with a warning naming the file and the allowed values, and that value's page is still made. A list, `of = ["Open", "Judging"]`, gives the values without labels, and each value's page is named by the value itself. A name that is not plain Latin letters, digits, `-` or `_` is written in quotes, as `"一審"` is.

#### Term pages in each language

Term pages are per edition, as a language tree is. A page in `de/` that names `Ada Example` appears on `/de/performers/ada-example/`, which lists only German pages; the default edition's page for the same name, `/performers/ada-example/`, lists only its own. The two are translations of each other, so the language switcher and `hreflang` pair them, and a page's byline links, credits and a listing plugin's `ctx.terms` point at its own edition's page. A `<field>_page: true` claim is per edition too: the English page and its German translation can both claim `Ada Example` without a duplicate-claim warning, while two claims inside one edition still warn. The kind's root (`/performers/`, `/de/performers/`) is per edition as well. A tree for the site's own language (`en/` on an English site) is part of the default edition: its pages share the default edition's term pages, and the root home lists them. On a site whose root holds nothing but its home page, that tree is an edition like the others. Place-typed kinds (`location:`) are the exception and stay site-wide for now.

A name only a language tree uses has its page in that tree alone, and its address without the tree, `/performers/<name>/`, forwards to `/de/performers/<name>/`; so does the kind's root `/performers/` when only a tree uses the kind. A name the default edition also uses keeps its page at `/performers/<name>/`.

#### Your own page in place of a generated one

Any real page can take a generated one's place. A page written directly in the kind's folder does so by itself: with `[types.people]`, `people/ada.md` titled Ada Example is the page for every page that credits `Ada Example`. Its title must be the name as the credits give it, and a page in the folder that nobody credits stays a plain page; a page naming a place credits every place it lies in. The folder is where the page is served, so `url: /people/ada/` puts a page there and a `url:` elsewhere takes it out. A claim is for a page anywhere else, or for a folder page whose title is not the name; when a claim elsewhere and a folder page stand for one name, the claim wins and the build names both pages. `author_page: 趙雲` — or `true`, meaning "the name is my title" — makes that page the author's page: its body is the bio, its `url:` is wherever you want it, and the works listing attaches below. Every field has its claim: `tag_page:`, `editor_page:`, `jury_page:`, `place_page:`. A declared field claims with `<field>_page:` the same way, so `conductor_page: true` on a page called Ada Example makes that page the page for `conductor:` names. Any of a kind's claims takes over that kind's page, so in the `people` example above a bio page claims with whichever credit fits. Mentions of the term on the pages of the claiming page's own edition then link there instead of at the generated URL, and the generated URL forwards to the claiming page, so a link someone saved before the claim still arrives. Claiming adds that listing below the body, or just above it when the body closes on a sources section (a last `## Sources` or `## References`, `## Quellen` on a German page, `## 来源` on a Chinese one), and also gives the page's own `cover:` a visible place in the body — beside the title, the same layout a folder-index page claiming the same term already uses. An unclaimed leaf's `cover:` is its listing picture and share image, and is never drawn in its own body. A page at a term's address that claims another name keeps the address, and no page lists what names the term: the build warns and names the claim to add.

Two things that surprise people:

- **Inline `#hashtags` derive no pages** — only frontmatter `tags:` do. An inline tag still reaches `article:tag` metadata and JSON-LD keywords; it is prose, not cataloguing.
- **Namespace roots are not listed by their parent, and are not in nav unless the kind sets `nav = true`.** A folder holding every author name is wrong as a nav item on most sites, so `/authors/`, `/tags/` and any declared kind's root stay reachable through term links, sitemap and search instead.

A term page embeds as a listing anywhere, the way a folder does: `![[/boroughs/brooklyn/|style:grid]]` lists every page whose `borough:` names Brooklyn, so a home page can offer browsing by a field with one embed per value and no links to keep in step. The kind's own root embeds as its index: `![[/boroughs/|style:grid]]` draws one card per borough, with its cover and its count, each linking to the borough's page, so a home page offers every value with one embed that grows with the data.

To stop a dimension generating pages, either switch the built-in off — `[terms].author = false` or `[terms].tags = false` — or drop the field from the `fields` list of the kind that claims it.

### Declared fields

The built-in `date:` takes a calendar date (`1938-05-18`). A catalogue's date that is not one, such as `1935 - 1938 (Approximate)`, belongs in a declared text field that keeps it as written, never rewritten into a date moss can parse. Use that one field for every row of a collection, shown with `place = "facts"`: mixing `date:` on most pages with a text field on a few leaves the few without a visible date.

A site can declare its own frontmatter fields in `.moss/config.toml`, each with a type. moss checks every page's value against that type and warns, naming the file and the field, when the value does not fit; listing plugins receive the parsed value. A declaration cannot redefine one of moss's own fields, except that `description`, `publisher` and `tagline` can take a `place` (see below).

Quote field names that contain non-ASCII letters in TOML, as in `[properties."階段"]`.

A field's `place` draws it on the page itself, never on a listing row or card (those take a field only through `card = true`, below):

```toml
[properties.venue]
type  = "text"
place = "facts"   # shown on the page, not on its row in a listing
```

Every declared field takes `label`, the words drawn for it as a facts row or an `end` section heading: a string for every language, or a table per language (`label = { en = "Place", de = "Ort" }`), where a language the table has no entry for reads the `en` one. Without a label, the name is drawn with each `_` as a space and its first letter capitalised, so `angabe_ort` reads "Angabe ort".

Another type takes its own keys; a `choice` lists its values in `of`:

```toml
[properties.kind]
type = "choice"
of   = { Building = { en = "Built", de = "Errichtet" }, Service = "Founded" }

[properties.years]
type = "period"

[properties.architects]
type = "pages"
in   = ["Housing"]
```

A page then writes plain values, such as `kind: Building`, `years: 1927/1933` or `architects: ["[[Anna Weber]]"]`. Quote a page link, because unquoted `[[…]]` is read as a nested list. A link is checked as the author wrote it, so `[[Riverside Court]]` and `[[Housing/Riverside Court]]` both pass. A field a page does not carry is fine. A folder's home page can set a declared field for every page beneath it with `cascade:` (see Folder cascade).

Each type, what a page writes for it and what a plugin receives are listed in `moss describe --json | jq '.config_tables'`.

A `url` field can name the link text every value of it is drawn with, as `text = "View the item"` in its declaration (a table gives one per language, as `label` does); the link still goes to the address, and when `text` is set the address itself is not shown. A `text` on any other type is a build warning.

A choice's `of` gives one label for every language when it is a string. A table gives a label per language tag (`en`, `de`, `zh-hans`, `zh-hant`); a page in a language without its own label uses the `en` one, then the value itself. Choices keep the order the file writes them, in either form; plugins receive them in that order.

A count's digits follow the page's language. On a German page `.` groups digits and `,` is the decimal, so `1.250 Wohnungen` is 1250 and `48,1 km` is 48.1. Other pages read `,` as the grouping mark and `.` as the decimal.

`in` limits a field to some folders, and a language tree counts as inside its folder: `in = ["Housing"]` also checks `de/Housing/…`. `moss build --strict` turns a value that does not fit into a failure.

`place` makes moss draw the field on every page that carries a valid value, so the fact is written once in frontmatter and never repeated as a styled block. The value is read in the page's language, so a German page shows an open period as "ab 1923" and groups a count with ".". A folder index and a generated term page draw nothing.

The values `place` takes are listed there too, and the markup each one draws, with its class, in `moss describe --json | jq '.components'`. Every eyebrow field is drawn, in the order the file declares them; only the first subtitle field is, and a page's own `subtitle:` is drawn there too unless a declared field already shows the same text.

`end` ends a page with the pages its `page` or `pages` field links to, drawn as the cards a summary listing draws, so a case study can close on a hand-picked next project that a folder's order cannot say. The section sits inside the article after the body, before comments and series navigation, headed by the field's `label` as an `<h2>`, and carries `data-field`. Each card links to the page and shows its headline and its pictures. The headline is the opening `# Heading` of the linked page's body when that differs from its title (a case study's question), else its title. `pictures = 2` draws the first two pictures of the page as a strip (1 to 12; the default is the cover alone). A link that names no page of the site draws nothing, and a page with no value draws no section. `end` on any other type is a build warning. A theme styles the section by `.moss-field-end` and `[data-field="next"]`.

```toml
[properties.next]
type     = "page"
place    = "end"
label    = "next project"
pictures = 2
```

A page then writes `next: "[[harbour-pavilion]]"`.

Dates and periods are `<time datetime>` elements carrying the EDTF value (`1927/1933`, or `1923/..` when open). A count is a `<data value>` element with the number as displayed, then its noun. A choice shows its label. A `page` or `pages` value links to the page where moss can resolve it, and shows the link as written (the text after `|` if there is one, else the last part of the name); where it cannot resolve, it shows the same text without a link; several pages are joined with ", ". A field whose value is missing or does not fit is not drawn on that page.

`card = true` on a field draws its value on every listing card and row of a page that has one, in the card's meta line after the date and the term credits, in the order the fields are declared, on a `style:list` row as on a card, with dates shown or `dates:none`. It is never a link, except a `url` field with `text`, and a page without a value draws nothing. A `text` value keeps inline emphasis only (`*x*` or `_x_` italic, `**x**` bold, and a word between backticks as code), so `venue: "*Example Journal,* 4(35)"` italicises the journal alone; a markdown link keeps its words and drops its target, and the same text reads this way where the field is placed on its page. Any other markup is shown as written. Each value is a `<span class="moss-card-field" data-field="mark" data-value="wanted">`; for a choice `data-value` is the slug of its key in `of` (the same slug a placed choice and a term credit carry) and the text is its label, for any other type `data-value` is the text itself without its emphasis marks, formatted as the facts row formats it. A field with `card = true` and a `place` still draws that place on its own page. `card` takes `true`, `false` or `"kicker"` (below), and a group takes none. Style the span, or select a card by it, without a term kind: `.moss-card:has(.moss-card-field[data-field="mark"][data-value="wanted"])`.

`card = "kicker"` draws the value as the first child of the card's title instead of in the meta, on a grid or summary card (a minimal row has no slot for it): `<span class="moss-card-title"><span class="moss-card-kicker"><span class="moss-card-field" data-field="kind" data-value="essay">Essay</span></span>Title</span>`, the same `.moss-card-field` span, so a rule per value colours it the same way. moss draws it as a line above the title; a theme sets it in the title's first line with one rule, `.moss-card-title > .moss-card-kicker { display: inline; }`. It comes before the title link, never inside it, so the link's text and the card's name stay the title alone. A page's `publisher:` keeps its own kicker above the meta, and both can show. When several fields say `card = "kicker"`, the first declared one the page has a value for is drawn. A `url` field with `text` cannot be a kicker, because a card draws it as an action link; that is a build warning.

A `url` field with `card = true` and `text` is drawn on the card as its own link instead, an `<a class="moss-card-action">` labelled with the text, after the meta and beside the title link, as an event's Tickets link is: an "Apply" or "Register" button on every card from one frontmatter line. A value that is not an http or https address stays plain text. `until = "deadline"` names a declared `date` field: the link shows through that day and is gone from the first build after it, and a page with no value for that field keeps its link. `until` on any other field, or naming a field that is not a `date`, is a build warning.

```toml
[properties.signup]
type = "url"
card = true
text = "Apply now"
until = "deadline"

[properties.deadline]
type = "date"
```

```toml
[properties.holder]
type = "text"
card = true
```

`description`, `publisher` and `tagline` can take a place too, and their type is their own. `[properties.description]` with `place = "eyebrow"` draws the page's own `description:` as written, never the description moss derives from the body when the page has none. `[properties.tagline]` with `place = "eyebrow"` draws an article's own `tagline:` above its title. A built-in takes only `place` and `label`, except that `tagline` also accepts a redundant `type = "text"` for compatibility with existing declarations; no other type override is accepted, and no other moss field can take a place.

A group names other fields in `of` and places them as one element. A page does not write a value for the group. `of` lists declared fields, or the page's own `title` or `date`, in the order they are drawn:

```toml
[properties.credit]
type  = "group"
of    = ["title", "date", "credit_holder", "licence"]
place = "subtitle"
```

Each part is drawn exactly as its field is drawn alone, with its own `data-field`, so `[data-field="date"]` still styles the date. A part with no value on the page is left out with its separator, and the order of the rest is kept. The stylesheet draws the separator between parts from `--moss-field-group-separator`, which defaults to `" · "`. A group with `in = [...]` is drawn only on pages in those folders, as a field is. In a `key-figure` place only a number or count is set large, so a group of text there draws as a small line, and `subtitle`, `eyebrow` or `facts` suit a text group better. A declaration is a build warning and is skipped when it has no `place`, an empty `of`, a name repeated in `of`, an unknown name in `of`, its own name in `of`, or another group in `of`. A group named `title` or `date` is refused, because those are moss's own fields. A page that writes a value for a group gets a warning naming the field, and the group is not drawn on that page.

Every placed element carries `data-field` with the field's name, and `moss describe --json` lists it among the scope attributes, so it is a guaranteed hook. An element for a `choice` field also carries `data-value`, the slug of the choice's key as written in config, so `article:has([data-field="mark"][data-value="wanted"])` selects a page by its mark whatever language the label is in. Style one field with `[data-field="years"]` instead of a selector on the page's address.

A facts row is labelled with the field's `label` (see above). On a screen at least 76rem wide the facts hang in the right margin, in the space sidenotes use, when that margin is at least 15rem wide after the content column; a theme that widens `--moss-content-width` past that leaves them in the column under the title instead, so they never push the page sideways. The label column is as wide as the longest label, and a long label wraps. On a narrower screen, on a vertical or full-width page, beside a sidebar, and on a page with sidenotes (which use that margin) they stay in the column under the title. The eyebrow sits right before the title. After the title come the subtitle, the page's date and byline, the key figures and the facts, all before the page body.

A page whose design puts its picture first, with the title under it, says so in its frontmatter with `title_block: after-picture`. For every page in a folder, the folder's home page sets it once through cascade (see Folder cascade):

```yaml
cascade:
  title_block: after-picture
```

Such a page draws its whole title block (eyebrow, title, subtitle, date and byline, key figures, facts) right after the body's leading picture: the first picture on a line of its own, whatever its spelling (`![Caption](x.jpg)`, `![alt|](x.jpg)`, `![[x.jpg]]` or `![](x.jpg)`), when nothing but classed divs comes before it. A page whose body opens with text, a heading or a list, or has no picture, keeps the title block first, and the build warns naming the page, so `--strict` fails; folder index pages and pages that draw their own cover keep it first without a warning. `title_block: beside-picture` takes the same pages but sets the picture and the title block side by side in two columns on a wide screen (inside one `div.moss-title-beside`, picture first), stacked on a phone, for a page whose design pairs a portrait or poster with its title. Without the key the title block comes first. A theme that needs some other order still lays out `article` as a grid.

A dated page draws a text-size control (an "Aa" button) beside its date, so a reader can enlarge the text. A page that does not want it, such as a production page whose date is only a year, says `reader_controls: false`; a folder's home page sets it for the whole folder with `cascade: { reader_controls: false }`, and a page there can set `reader_controls: true` to keep it. An event page never draws the control. The date stays.

Choose `contents: pictures` for a page whose sections open with a picture (an index of collections, a catalogue), so a reader can find a section by sight; a section without one shows its title. `contents: open`, an earlier form that kept every title showing and reserved a column, is gone and `pictures` replaces it. A page made of several collections, each under its own heading, can put a picture in its contents list with `contents: pictures`. On a wide screen the list in the left margin (the nav island's contents ruler; the field brings the island with it, so `[site] floating_nav` need not be set) stays the ruler of short dashes at rest. Where it can stand in the margin (a window at least 64rem wide, a mouse or trackpad, a horizontal left-to-right page) the page keeps a lane free for it: the text column narrows to `min(column, window − 2 × 96px)`, set in CSS so nothing moves after load, and the list is the page's contents from the first section to the end: the floating bar still comes on a scroll up, without its sections button while the list is on screen. A narrower window or a touch screen keeps the column and uses the bar. Hovering it magnifies the list in place: every row shows its section's name on one line (up to about 34 characters, ended with an ellipsis beyond; the full title is the row's accessible name and tooltip), the row under the pointer grows tallest, is in the text colour and shows its picture after its name, and its neighbours grow less; names fade with distance from the pointer down to a floor the list works out when it opens from the text colour and the colour under it, the page or a coloured band (the mix that just reaches 4.6:1 on the fade behind the names over a black or white picture, `--moss-contents-faint`), so they stay readable in any palette; where the text colour itself falls short of 4.6:1 there, the floor is the secondary text colour. Moving the pointer moves the focus one row for every 34px it travels, and the list slides so the focused row stays under the pointer; past the first or last row it stops. Behind the names is a soft fade, not a panel, in the colour of the block under the list (a tinted band, or the page), and the names may reach over the page, so they need no room of their own in the margin. The picture is the first image between the section's heading and the next heading of the same or a higher level, shown at the narrowest width moss generated for it, with that image's focal point (`focus:`); a section with no image shows only its name. A click anywhere on the open list goes to the focused row. Tabbing into the list opens it on the focused link and Escape closes it; with reduced motion the rows resize without animating. On a phone the island's sections panel carries the same pictures. The list is the page's headings at the shallowest level it uses (`##`, or `###` if there is no `##`). On a right-to-left page the ruler does not show yet (its margin is on the other side), and the island's sections panel is the contents list. A full-width page (`content_width: full`) gets the lane too. (The plain ruler, without the field, needs room for readable titles as well, about 96px beyond its dashes, and stays away on a page narrower than that.) Without the field the ruler is unchanged. Unlike `title_block`, it does not cascade: set it on each page that wants it.

The eyebrow's fields are separated in the markup by one space only. The stylesheet draws the visible separator from `--moss-eyebrow-separator`, a CSS string defaulting to `" · "`, so a theme sets `--moss-eyebrow-separator: " "` or `" / "`. Give the string spaces on both sides: the space between fields merges with a leading one, and `"/"` alone would read "A /B".

To move a fact that pages already write as a classed div into a field, use `moss migrate --lift <class> --as <field> --place <place>`. Without `--apply` it prints the diff; with it, it saves a version of the site first, then writes. Each `::: {.class}` div holding one paragraph of plain text becomes a frontmatter line on its page, the div is removed, moss draws the value at `--place` instead (`none` keeps it in the frontmatter only, so it leaves the page; `--place` sets the field's place for the whole site, and the diff shows that change to `.moss/config.toml`), and the field is declared in `.moss/config.toml` as `text` if it is not declared yet. A paragraph wholly in italics or bold is lifted without them, so set that style on `[data-field="…"]`. A page whose div holds a link or other formatting, holds it twice, or whose frontmatter already gives the field another value is left as written and listed. `moss doctor --surface --all` then shows whether any of the class is left, and `moss doctor --surface` names theme rules still keyed on it.

### Places

`location:` is a name-list field like `author:`/`editor:`/`jury:`, feeding whichever kind's `properties` names it — but a kind that also sets `type = "place"` gets three things the others don't: a hand-edited gazetteer, a parent hierarchy, and an automatic place line.

```toml
[types.places]
type = "place"
properties = ["location"]
title = "Places"
```

Every name in `location:` is looked up by its display name in `.moss/places.toml`, a file you edit by hand — moss never writes it. One quoted-key table per place:

```toml
["Kyoto"]
lat = 35.0116
lng = 135.7681
precision = "city"
parent = "Japan"
```

Five fields, all optional (`slug` is the next paragraph): `lat`/`lng` place the pin (missing either one still keeps the place — its page, parent and precision all still work, just with nothing to put on a map, and the build notes it unless another place names it as `parent`, since a region its towns roll up to has no point on purpose); `parent` names another place by its display name, and that place rolls up into the parent's listing too — a page in Kyoto also appears on Japan's page, and Japan gets its own generated page even with no gazetteer row of its own, purely from being named as somebody's parent; `precision` is the privacy control, not a display preference — `exact`, `city`, `region` or `country`, and a missing or unrecognized value coarsens to `country`, the widest ring, rather than defaulting to the most precise one; an unrecognized value also prints a build diagnostic naming the file, the place, the value you wrote and the allowed set, so a typo (`"town"`) is visible rather than a silent privacy downgrade.

`slug` gives the place's page an address of your own: `["上海"]` with `slug = "shanghai"` is served at `/places/shanghai/` instead of `/places/上海/`, and every link to it follows, from article pages and breadcrumbs to the map's place list and the sitemap. The name stays what readers see and what `location:` matches. A slug is one segment of lowercase letters, digits and hyphens (`new-york`); one that is not, one shared by two rows, and one equal to the address another place's name gives are each a build problem (a failure under `--strict`) naming the row, and the place keeps the address its name gives. The address the name gave before keeps forwarding to the new one.

#### Place pages and their maps

A place page — claimed with `place_page:`, or generated like any other unclaimed term — gets a breadcrumb up its parent chain and a list of its own children, each with how many pages are under it (counting every page anywhere in that child's own subtree, not just its direct members). A page with `location:` set gets one more thing for free: an automatic line under its byline naming every place it declared, each linked to that place's page. There is no frontmatter key to write that line yourself, and no per-page opt-out — leave `location:` unset and the page gets none; to drop the line site-wide, set `line = false` (below). The same resolved place also shows next to that page's compact date wherever it's listed as a card (grid cards, summary cards, and the plain date-and-title rows alike) — so a folder of dated, located pages reads as a chronology of places, not just a column of dates.

Place pages draw an offline map automatically when at least one relevant gazetteer entry has coordinates. A real page of your own at a place term's root (`places/index.md`, say, with no `place_page:` claim) keeps its own title and content — the map still draws below them, not instead of them. The explorer (below) is the exception: it is the page, so it comes first, your words follow it, and the title stays as a heading only screen readers announce. Set `map: false` in that page's frontmatter to turn the map off; this `map:` is the geographic map on the page, unrelated to `cascade:`'s own key-value map. With `explorer = false`, such a page can place the map itself with `![[/places/|style:map]]`; while the page draws its own map, that embed adds nothing. `map:` is the one per-page switch for a page's own map, on a place page and on a located article alike (see the locator below).

#### Framing a region

A `region` place has no point, so its page frames the places under it. To frame the region's own outline, name a GeoJSON or TopoJSON file of regions with `shapes` under the place kind (`shapes = "maps/states.geojson"` under `[types.places]`, a path from the site's root, or a list), the same kind of file a country map's `within:` reads, such as Natural Earth's admin-1 states and provinces cut down to the countries you need. A region page then frames the feature of its name under its country, the nearest `country` place up its `parent` chain, or under any country when the file holds one country's regions. A region the file does not hold, or holds twice, is a build problem, and its page frames its places.

#### Maps closer than regional scale

The world map alone stops at regional scale: it zooms in to about 20 screen pixels per degree of longitude (web zoom 5), so places within one city merge into a single badge. For places that close, add a detail layer: a map drawn at street scale at build time into tiles inside the site, so it stays offline. Declare it in `.moss/config.toml`:

```toml
[map.layers.atlas-1956]
kind = "historical"          # "streets" is read and checked but not drawn yet
source = "maps/atlas-1956"   # a folder inside the site; drawn into tiles, never a page (a published source copy keeps it)
bbox = [-74.03, 40.68, -73.90, 40.88]   # west, south, east, north; optional, else taken from the places
max_zoom = 17                # 10 to 19, default 16
credit = "USGS, 1956"        # optional, else the plates' own credit
```

`moss map bbox` prints the frame your places need and a suggested `max_zoom`. The `source` folder holds each georeferenced scan (a plate) as three files named by one id: `<id>.annotation.json`, the Allmaps georeference annotation (IIIF Georeference Annotation) with `body.features`, at least three control points pairing image pixels with longitude and latitude, and a `target.selector` polygon masking the plate's printed area; `<id>.jpg`, the image, whole or cropped; and `<id>.region.json`, saying which part of the full image the jpg shows (`region` as `[x, y, w, h]` and `scale`) and the holder's `credit` and `rights`, which the build copies into `NOTICE.txt`. A plate that cannot be read is a build warning and the others still draw. `moss map --help` gives the rest.

#### Routes and locator maps

Set `route: true` on a page whose `location:` list is already in the order you travelled it, to draw that order as a route: a dashed line through the stops with numbered badges (1..N), on that page's own map and its locator alike. There is no second ordered-list field — `location:` already keeps its declared order, and `route:` just says "connect these". Precision is still the privacy control: every stop must resolve to at least region precision, since a country-precision stop is too coarse a point to draw a line through — such a stop blocks the whole route and prints a build diagnostic naming the page and the stop, rather than drawing a line that jumps past it. A region-precision stop still joins the route, at the centre of the same soft area marker it's already shown with, and its badge is drawn as an outline instead of filled, so it reads as an area rather than a point. A listing map — the `/places/` root, a folder's `style: map` card — never draws a route, regardless of `route:`, since there is no single page-ordered list behind it to draw one from. Known limitation: a route with two stops on opposite sides of the 180° meridian draws a straight line across the whole map rather than the short way around it.

#### A locator map beside each page

To add the smaller locator map after each authored page's place line, opt in site-wide:

```toml
[site]
locator = "align-right"
```

The default is no locator. `"none"` also disables it. On narrow screens the right-aligned locator collapses into the reading flow at full width.

A page can override the site setting with `map:` in its frontmatter: `map: false` hides that page's locator, and `map: true` shows it on a site whose `locator` is `none` (drawn right-aligned, the only placement there is). Unset follows the site. On a place page the key keeps its own meaning — that page's term map, on or off — and a place page never also gets a locator, even with `location:` and `map: true`, so `map` has exactly one meaning per page. A page with `map: true` but no `location:` that resolves to a place with coordinates draws nothing, with no error. `route: true` draws on whichever map the page shows.

#### A map of places in a page

A place namespace, parent, or leaf can also be embedded explicitly with `style:map`, for example `![[/places/kyoto/|style:map]]`. The map uses the same members and privacy precision as the place page. If the target is not a place term, or none of its entries has coordinates, moss warns and renders the ordinary listing instead.

A place's page — its own leaf (`/places/kyoto/`), or an ancestor reached only through roll-up (`/places/japan/`, with no page of its own naming it directly) — embeds as a listing anywhere in the body the same way a real folder does: `![[/places/kyoto/|style:grid]]`. Nothing on disk backs that path; it resolves through the same term membership the page itself is built from, member order included, whether the page underneath is generated or claimed with `place_page:`.

#### A places explorer

A place namespace's root page can also carry an interactive explorer layered over the same offline map — on by default, turned off with `explorer = false` in that kind's `[terms.<key>]` table (`places`, or whatever key you declared `type = "place"` on). The key is read only for a place-typed kind; setting it elsewhere is silently ignored rather than an error. It zooms with the same buttons and gestures as a country map (scroll, pinch, + and −, arrows); in a map embedded in another page only ctrl or ⌘ + scroll zooms, so a plain scroll moves the page.

#### The place line

The automatic place line is that kind's term line (see "Term kinds"), and keeps its own class `moss-place-line` beside `moss-term-line`. It can be dropped for the whole site with `line = false` in the same `[terms.<key>]` table; a place-typed kind's default is `true`. With it off, no page renders the "Location: …" line, while `location:` keeps feeding listing cards, the places root, each place's page and every map exactly as before. The dots of a static place map (the locator beside a page, and the places root or a `style:map` embed when `explorer = false`) are links to the place pages, named for the place, so a page keeps a way to its place page when the line is off; a place's own page does not link its own dot. A page whose title is its place (a page titled "Harbor" with `location: Harbor`) gets no line either, because it would only repeat the title; its cards and maps still name the place.

### Country maps

A page whose body is a markdown table can be drawn as a world map with each country coloured by one column. Mark the page with `country_map:`; the first column of the table names the country, `date:` is the day the values were last set, and `shapes:` names the site's own file of borders:

```markdown
---
title: Risk levels
date: 2026-11-03
country_map:
  by: Level
  levels:
    - Low
    - {name: Elevated, text: "Take extra care."}
    - High
  unrated: "No assessment yet."
  action: { label: "Ask us about this trip", link: "/ask/?to={country}" }
  shapes: maps/countries.geojson
---
| Country | Level | Note |
|---|---|---|
| Mexico | Elevated | Avoid border crossings at night. |
| Japan | Low | |
```

moss draws the land, coast and sea under every map but no border: which countries exist, where their lines run and whose view of a contested one they take is the site's choice, so each country comes from the GeoJSON or TopoJSON file `shapes:` names, a path from the site's root, or a list of them. Natural Earth's admin-0 countries (naturalearthdata.com, public domain) is a good start, and its point-of-view editions draw the borders as one country recognises them; mapshaper (mapshaper.org) simplifies a file and converts it to TopoJSON, which keeps it small. Put the file's credit in a file named `NOTICE` beside it: the build publishes that credit with the map. A page without `shapes:` draws no map, and the build says so once. For a page made when moss still drew its own borders, `moss migrate --apply` adds them: it downloads them once from moss's public repository into `.moss/maps/`, with their credit, and names them under `shapes:`.

`by` names the column whose value colours the country, and `levels` lists that column's values lowest first, which is both the colour ramp and the legend (at most seven; a page with more is a build problem). A level is a plain name or `{name, text}`; when a row has nothing in its other columns, the panel shows its level's `text`. A blank level cell lists the country without colouring it, and a country with no row is neither coloured nor listed.

The page draws the map, its legend and a stamp reading "As of" followed by the `date:`, then its own table. For a map that is current whenever it is read, such as where something is available now, write `as_of: today` under `country_map:`: the stamp and the panel then show the reader's own date, written in the page's language, and a reader without script sees the `date:`, or the day of the build when the page has none. Any other page embeds it by its file name, `![[Risk levels|style:map]]` for `Risk levels.md`, which draws the map, legend and stamp followed by the rows grouped by level as a list. The map shows its rows only as colour: the table on its own page and that list stay in the page for screen readers and for a reader without script, out of sight until keyboard focus enters them. To show the list, write `![[Risk levels|style:levels]]` where the page should have it, perhaps with something of the page's own, such as a sign-up form, between the map and the list: the map then leaves its list out, and the list is visible and keeps its colours, its rows and the search's link to it. Choosing a country (a tap on the map, a row of the list, or an address ending in the country's name from the file, its `name_long` or else its `name`, in lower case with hyphens, such as `#united-states`) opens a panel with its level and the row's other columns, the as-of date and the `action` link, whose `{country}` becomes the country's name, URL-encoded. A country with no row opens the panel with "Not rated", the `unrated` text and the same link. Esc, the panel's close button or a click on the sea or on land outside the file's countries clears it, and without script the list is shown and each row is an anchor.

Where a pointer hovers, a country previews with a small label (its name and level, or "Not rated") and a lifted colour, without choosing anything; hovering a legend item lifts every country at that level and dims the rest (the list kept for the keyboard and screen readers groups the same countries by level). Choosing a country zooms the map to it beside the panel (never beyond 2.5 times the whole-world view) and puts `#country` in the address, so a rating can be sent as a link; closing the panel returns to the view the reader had before, unless they zoomed or moved meanwhile. The map zooms up to 8 times the whole view with the + and − buttons at its bottom right, ctrl or ⌘ + scroll (a plain scroll scrolls the page), pinch, or the keyboard once the map has focus (+ and − zoom, 0 shows the whole map, the arrows move, Shift moves further); a button that shows the whole map appears once the view has moved, and a drag moves the map. Under 56rem the map is one squarer box that opens on the world's full height (a sideways drag moves it, a vertical one scrolls the page) and the panel is a sheet from the bottom of the screen. The levels fade in once, lowest first, the first time the map is in view, and not for a reader who asks for reduced motion.

Above the map a search field finds every country on the map, rated or not, by any of its names or its code in the file: at most six results, each with its level, chosen with the arrow keys and Enter or with a tap, exactly as a click on the map. The build writes the search index as one small file beside the map's notice, which the page fetches only when the field first gets focus. Without script the field is a link to the list. `search: false` under `country_map:` removes the field and the file.

The country column matches a feature of the file, ignoring case, accents and punctuation, by its code, then by its names, so "Côte d'Ivoire", "Cote d’Ivoire" and "CIV" all reach the same country. A feature's code is the first of its `iso_3166_2`, `adm1_code`, `adm0_a3`, `iso_a3`, `code` or `id` properties that has a value, and its names are its `name_long`, `name`, `name_en`, `name_local`, `formal_en`, `gn_name`, `woe_name`, the `|`-separated `name_alt` and a list under `names`, so a file of your own can give a country any name a reader may write. A name the file does not have, a name two features share, a value outside `levels` and a country listed twice are each a build problem naming the page, row and value, so `moss build --strict` fails on them, and so are a file that cannot be read or is not GeoJSON or TopoJSON, a feature with neither a code nor a name, and one code on two features.

To shade one country's regions instead of the world, give `shapes:` a file of those regions, such as Natural Earth's admin-1 states and provinces cut down to the country, and add `within:` with the country. A feature is a region of its `adm0_a3` when it has an `iso_3166_2` or `adm1_code`, and otherwise of its `parent`; `within` matches that parent by code or by the `admin` or `country` name the file gives it, or a country in another file of the `shapes:` list, so a file of one country's regions works on its own. The first column then names the regions, by code (`DE-BY`), that code without the country (`BY`), or any of the region's names (`Bayern`, `Bavaria`). Only those regions are drawn, framed to them in a conic equal-area projection, with no graticule. The legend, panel, search, list and addresses work as for countries, and a region's address is its name, such as `#baden-wurttemberg`. A `within` that is the parent of nothing in the files, and a cell that names no region under it, is a build problem.

For a column of counts, write `binned:` in place of `levels`. Each number starts a range that runs to the next one, and the last range has no top:

```markdown
country_map:
  by: Entries
  within: Germany
  binned: [1, 5, 10, 20]
```

This colours 1–4, 5–9, 10–19 and 20+, and those ranges are the legend (at most seven). A count below the first number, or a blank cell, is listed without colour. A cell that is not a whole number, and `binned` together with `levels`, is a build problem.

The map is drawn equal-area (Equal Earth), not in the Patterson projection of place maps, so area compares true. Style it with `--moss-country-land` (the land and every uncoloured country), `--moss-country-fill-low` and `--moss-country-fill-high` (the ends of the ramp, mixed in OKLCH; by default one warm hue, light to dark in light mode and dark to light in dark mode), `--moss-country-fill-1` to `-7` (one level's colour), `--moss-country-graticule` and `--moss-country-chosen`, all listed by `moss describe --json`. Keep each level at 3:1 against the land colour in light and dark if you change them.

### Events

A page becomes an event by carrying `start:`. `date:` stays the posted date; `start:` is the event time, so when porting from a generator where `date` is the event time, move that value to `start`.

- `start` — when it starts: `YYYY-MM-DD` (all-day) or `YYYY-MM-DD HH:MM`.
- `end` — when it ends, same forms; an all-day `end` is inclusive (`end: 2026-11-03` runs through the 3rd) and must not be before `start`.
- `timezone` — IANA zone the times are in, e.g. `Asia/Taipei`.
- `status` — `cancelled`, `postponed`, `moved-online` or `rescheduled`; absent means scheduled.
- `tickets`, `online` — URLs.

An event page's meta line shows these facts and has no reader text-size button; a dated article keeps the button.

Times are venue-local wall-clock time: write `14:00`, never an offset or `Z`, and name the zone in `timezone:`.

A folder of events can set its zone once with `cascade: {timezone: …}` on the folder's home page; an event that names its own zone keeps it.

#### What an event page shows

What an event page shows: the meta line under the title carries the event instead of the posted date. It reads the time in the page's language (`Sunday, Nov 1, 2026, 2:00–4:00 PM`; an all-day or multi-day event shows dates only), a label for `status` beside it (a cancelled event's time is struck through), the `location` as text when it is not a known place (a place with its own page keeps the linked "Location:" line below), and `Tickets` / `Online` links for `tickets` / `online` (http and https only). Once the event has ended, as of the build, its page, cards and rows drop the Tickets link and "Add to calendar" and keep Online, which after an event is often the recording. One that ends after the build turns past in the reader's browser at the minute it ends where it happens, in its `timezone:` (without one, in the reader's own zone), even on a page left open: its meta line, card and row become `data-when="past"` and lose Tickets, "Add to calendar" and the Upcoming word, so the page needs no rebuild to stop selling a finished event. Without JavaScript it reads as of the build. A theme script that redraws an event's markup keeps `data-when` and `data-ends` on the element it draws, and the `moss-event-tickets`, `moss-event-calendar` and `moss-event-upcoming` classes on what it keeps of those parts, or the redrawn event stays upcoming until the next build. The `<time datetime>` is the start as written, with no zone offset; `timezone:` is not shown on the page. The time carries the same `.moss-when-weekday` / `-month` / `-day` / `-year` / `-time` spans as a listing, so a theme can set the date and the time on separate lines. The separator between the date and its time (a comma in English) is a `.moss-when-sep` span, so a theme that sets `.moss-when-time` on its own line can hide it. Theme these through `.moss-event-meta` and its children (`moss describe --css .moss-event-meta`).

#### Events in a listing

In a listing (a folder's children or a `![[folder/|…]]` embed) an event is ordered and shown by its time, not its `date:`: `sort: date` and `sort: date-asc` put a page by `start` if it has one, else by `date`, so an event needs no `date:` to sit among posts. Its row, card or grid card shows the written time inside `<time class="moss-when" datetime="…">`, with the weekday, month, day, year and time of day each in a `.moss-when-weekday` / `-month` / `-day` / `-year` / `-time` span (a theme can lay these out as a large day numeral), followed by the place when the page has `location:`. An event card with `tickets:` carries its own Tickets link, and an event card with `online:` carries an Online link after it; a card with either one links its title to the event page.

#### Upcoming events first

`children_group: upcoming` (or `group:upcoming` on an embed) puts events that have not ended first, soonest first, in `<section class="moss-cards-group" data-group="upcoming">`, then the earlier run in `data-group="earlier"`. Pins apply only to that second group, ahead of its newest-first remainder. A limit counts from the start of the upcoming run, so `![[events/|group:upcoming|limit:1]]` is the next event. A standalone `when:upcoming` filter without an explicit sort also reads soonest first, without pins or hidden event dates. It is decided when the site is built, as of the start of that day in the site's time zone (the home page's `cascade:` `timezone:`, else UTC), so every machine that builds the site on the same day decides alike; `SOURCE_DATE_EPOCH` (seconds since 1970) sets the day a rebuild is as of. A long-lived site should be rebuilt as events pass. Each event page's meta line, card and row carries `data-when="upcoming"` or `data-when="past"` (an event that has not ended is upcoming, decided at build time like `children_group: upcoming`), and an upcoming one also `data-ends`, the minute it ends as `YYYY-MM-DDTHH:MM` followed by its zone's UTC offset when it has a `timezone:` (`2026-11-01T16:00-08:00`), so a theme colours a forward date with `[data-when="upcoming"]`; an upcoming card or row also shows a translated word after its time, "Upcoming" (`.moss-event-upcoming`), so never write that word in CSS. A page with neither `start` nor `date:` is undated and lists after every dated page. A theme can target that place as `.moss-event-place` after a `.moss-event-sep` separator, and the event page's links as `.moss-event-tickets` and `.moss-event-online`, each also `.moss-event-link`.

#### Calendar files

Calendar files come with the page, with nothing to configure:

- Every event page gets an `.ics` file for that event, served beside the page: `Events/talk.md` (page `/events/talk/`) → `/events/talk/event.ics`. Its meta line, after the Tickets and Online links, carries an "Add to calendar" link to it; an event page shown without a meta line (one with `nav: true`, say) carries the link at the end of its body instead.
- Every folder with a home page of its own gets `calendar.ics` listing exactly the events that folder's listing shows: its direct children, or nested ones when its `children_depth` reaches them (the site home page lists everything, so `/calendar.ics` holds every event). A folder moss indexes by itself, with no home page, gets none. The links (download, plus a `webcal://` subscribe link on a deployed site) follow the listing they describe: after an embedded `![[folder/]]` listing of that folder while the listing shown holds an event that has not ended (a `when:past` embed, or a `limit` that cuts every upcoming event, shows none), once per page, after the last embed of that folder; and at the end of a folder page that shows its own listing. A page with `children: false` prints no folder links at its end, so an embed is the way to place them. Embedding a past season shows none; that folder's own page still carries them. Event and calendar pages also declare the file in `<head>` as `rel="alternate" type="text/calendar"`. These addresses are published: people subscribe to them, so never rename them. A file you keep at the same address in the site folder replaces the generated one.

#### Time zone and status in calendar files

- With `timezone:` the file carries the zone (`TZID` plus a `VTIMEZONE`), so the time lands correctly in every calendar app. Without it a timed event is written as floating local time, which each app reads in the viewer's own zone, and the build warns once per site: put `timezone:` on every timed event page. A `timezone:` that is not a zone name is reported and not applied, whether the page sets it or a folder's `cascade:` does (a page's own is listed once per site, a cascaded one once per folder); an unreadable `start`/`end` and a bad `online` are each reported once per site rather than dropped silently. All-day events need no zone.
- An all-day `end` is inclusive on the page; the file stores the day after, as iCalendar requires. Nothing to adjust.
- `status: cancelled` writes `STATUS:CANCELLED`; `status: postponed` writes `STATUS:TENTATIVE`, because iCalendar has no "postponed" value and `TENTATIVE` (date not settled) is the closest. `moved-online` and `rescheduled` write no `STATUS` (the page's own `start`/`end` are the new time). `online` is written as `CONFERENCE`. The event `UID` is the page's `uid` at the site's domain (the address `--site-url` gives, or the deployed site's; a local build without either writes `localhost`). Calendar exports omit the optional `SEQUENCE` revision counter because a static build has no revision history; importing an edited file does not guarantee that a calendar client updates an earlier import. `online` is written only when it is an http(s) address.
- Drafts get no file; a `listed: false` event keeps its own file but stays out of every folder calendar; an unparseable `start` means no file.

#### Events for search engines

Any page with a parseable `start:`, whatever its layout, gets schema.org `Event` JSON-LD in its `<head>` in place of the `Article` block, built from these fields plus the cover and `tags`; `location:` is emitted as a name-only `Place` (full addresses wait for place data), and timed values carry the zone's UTC offset when the page sets `timezone:`, and are written without an offset otherwise.

### Long archives

moss has **no pagination**: no `paginate:`, no `offset`, no `/page/2/`. Do not
invent one — unknown frontmatter keys are silently ignored, and hand-built
`/page/N/` folders drift the moment an article is added or removed.

Split a long archive by folder instead — by year, by series, by section. Give each folder's home `sort: date` for a newest-first chronological stream, `sort: date-asc` for the same stream oldest-first — a sequence of lectures, say, read in the order they were given — or `sort` also accepts `order` and `title`. A subfolder in that stream sorts by its own `date:` the same way: a section of the series with a dated home page takes its place in the chronology instead of always leading the list, and its card shows that date (and its `location:`) ahead of its article count.

`date:` takes `YYYY-MM-DD`, `YYYY-MM`, or a bare year, so a work whose day or month is unknown can still sort and show what is known. A date shows in the page's language: English abbreviates the month ("Nov 13, 2026", "Feb 2026"), German and Chinese write it whole ("13. November 2026", "2026年2月"), and a bare year shows as the year. Quote a bare year — `date: "1695"` — because YAML reads an unquoted `1695` as an integer and the build rejects it. On a vertical CJK page every date, on the article and on its cards, renders in Chinese numerals (一六九五年·三月).

A card or listing row shows a full date to the month ("Nov 2026"). `date_style = "written-day"` under `[site]` keeps the day there too, as the page's own date line writes it ("Nov 13, 2026"); a month or a year date shows as written either way. Use it rather than a theme script that rewrites card dates, which a reader without script never sees.

Turn vertical typesetting on with `typesetting: vertical` in a page's frontmatter, or `typesetting = "vertical"` under `[site]` for the whole site.

Under `typesetting = "vertical"` the column is a page, not a scroll: its height is capped at 38em or the viewport minus margins, body type scales with viewport *height* (the `--moss-vertical-font-size` token, override it in `.moss/theme/style.css` if a site wants larger or smaller type), and the free space above it is 38.2% of the total, the golden-section head margin of a printed page. Do not centre or re-margin the column in a theme: a `margin` or `align-items` rule on `body` under vertical mode fights the default and reads as a bug on the next moss release. Added 2026-09-11 after a tall-screen round on a vertical site where the placement was nearly patched site-side.

`sort:` also accepts a list of child stems instead of an axis name, declaring an explicit order rather than a rule: children not named in the list follow after, sorted by the fallback axis (`order` if a page in the listed folder has one, else date when at least half the pages are dated, else title).

```yaml
sort: [intro, setup, advanced]
```

With no `sort:`, `order:` pins the numbered pages of the listed folder at the front, lowest first. The remaining pages take their own order: newest first (undated pages last) if at least half of them have dates, otherwise by title. The pins sit ahead of the first year heading. Pages with the same `order:` (or none) list dated pages first, newest first, then by filename. If at least half of all the listed pages, including subfolder cards, have their own `order` set in this folder, the listing reads as a sequence and shows no dates or year headings. A folder with no pins where some, but fewer than half, of the pages are dated lands on title order, and the build warns, naming the folder and the undated pages, and `--strict` fails; date them, or set `sort: title` on the folder's home page to keep title order. A folder without a home page or any pins keeps its usual newest-first archive with automatic year headings when the style uses them. A page brought in from a subfolder or by `also_in:` has no order in that listing, unless you explicitly set `sort: order`. In a `series: true` course, the numbered lessons lead and the remaining dated lessons read oldest first.

The order is the same whichever `children_style` draws it, so changing rows to cards moves nothing. Subfolders lead the pages, including one that holds only subfolders (a folder of pictures alone lists as a page); on a date order without year sections, a subfolder whose own page has a date takes its place by that date instead. A typed list is drawn as typed, subfolders where you put them, and draws no year sections unless the folder asks for them with `children_group: year`, which keeps its subfolders above the sections.

Ordering a folder, by `order:` or by a typed list, arranges its listing and nothing else. Previous and next links between its pages come only from `series:` on the folder's home page (below). A site made before moss 0.15.30, when that order alone drew them, keeps them with `moss migrate --apply`, which adds `series: true` to each such folder's home page. Every build and publish names the folders ordered by hand that set no `series:`, until the home page answers: `series: true` shows the links, `series: false` goes without them. `series: false` on an article-layout home page also takes that folder out of its parent folder's sequence.

A page's own `order:` is an integer that `sort: order` orders by — lower first, and pages without one follow after the others, tied among themselves by stem. Under `sort: date` or `date-asc`, `order:` also settles pages with the same date in their own folder, lower first and ordered before unordered, so two articles of one year stay in the order you number them; pages without one keep the order of their addresses. A feed keeps pure date order. `weight:` and `sort: weight` are older spellings moss still reads the same way; where a page sets both `order:` and `weight:`, `order:` wins, and `moss migrate` rewrites them.

### One-page sites: no header
 At the top of the page the controls stand at the end of the page title's first line, which keeps their room free, so a long title wraps before them. A title set with `text-wrap: balance` can then leave one short word alone on that first line, beside the controls' room; `text-wrap: pretty` on the title avoids it.
A one-page site (an index of collections, each a `##` section) usually wants `header = "none"` under `[site]`: with a single page, the header band holds only the site's name and the theme toggle. Under `none` there is no `<header>`; the floating nav island, which a site with no header shows on every page, takes its place. That island has no trail: it carries the site's name, then a button that opens the sections list, and it shows from the first section heading to the end of the page rather than on scroll-up. Where the window gives the contents ruler room, the island is not (on any site, with or without a header): the page offers one contents list, in one place, wherever the reader has scrolled. A page with fewer than two sections, or whose sections are too short to list (see `floating_nav` below), shows the controls alone, from the start. The controls (search, language links, theme toggle) are one group that moves with the page's navigation: at the top end of the page's first block, then, once that has scrolled out of view, in a column at the foot of the contents ruler where the ruler can show (the column goes with the list where it fades, over the opening, over the closing picture, past a `contents=end` marker and wherever a wide block covers the list, and returns with it, the top-of-page controls covering the opening), or at the end of the island's bar where it cannot. The skip link stays. With no header nothing else names the site, so the home page's own title (and its `subtitle:`) shows at the top of the page, which with a header is visually hidden; write a `# Heading` in the home page's body to replace it. The page's first element does not sit on the window's edge: `main` takes the header's own top space (`--moss-space-lg`) plus the safe-area inset, except on a page that opens with a hero, whose picture keeps the edge. Keep the default header on a multi-page site, and on a multilingual one, since without scripting the island, and so the language links, do not show.

`floating_nav = true` under `[site]` brings the header back as one row whenever the reader scrolls up. At the top of the page the header is as it is; once it has scrolled away, any scroll up returns it as a row 48 px high on the page's own ground, and any scroll down puts it away. The row keeps the header's own controls (the site's name or path, the menu words, search, the contents button) and its lower edge is a line that fills as the page is read. When it is too narrow, languages and the theme toggle leave the row first (they stay at the top of the page), then the menu words fold into the menu button, then the path's middle into `…`. The page never moves when it comes or goes, the row stays while a panel in it is open or a control in it has keyboard focus, and a heading reached by a link is parked below it. The slide takes `--moss-header-scroll-duration` (0.2s) along `--moss-header-scroll-ease` (ease-out); under a reduced-motion setting there is no slide, without JavaScript the header scrolls away with the page, and a vertical page has no row. A theme's own header keeps its colours and fonts in the row; its paddings, flex rules, blur and transforms give way to the row's frame, and a theme rule marked `!important` on the header's position keeps the header out of the row.

On a page with a path (`breadcrumb: true` on the home page, or a site with no nav links, and the default `header`) pressing a folder's word opens a panel with the folder's own page first and then its listing, in the listing's order, with the current page marked. A folder among the rows shows its own pages under it, unless that would come to more than 100 rows. A page left out of the listing (`listed: false`) is not in the panel, and neither is one kept from search engines. Cmd-click and middle click open the folder's page as any link does, and without script every word is a plain link. The first row is the page's title and the word is its `nav_label`, so a folder page with `title: Get started` and `nav_label: Docs` reads "Docs" in the path and "Get started" in the panel. `chrome: none` draws no row.

On a page whose sections are worth listing the row also has a button that opens them, and on a wide screen the contents ruler stands in the left margin. Where the window gives the ruler room it is the page's contents list from top to bottom, wherever the reader has scrolled, and the row has no contents button. Its titles stop short of a top-level block that reaches into the margin, whether `{wide}` or `{screen}` widened it or the theme's own CSS did, and the ruler steps aside while such a block leaves them too little room. Whether sections are worth listing is judged from the text: at least two sections at the shallowest heading level the page uses (`##`, or `###` without one, each with its subsections) hold 80 words of paragraphs, quotes, callouts and list items, a CJK character counting as half a word. Grids, card listings, buttons, tables and embeds do not count (a heading inside a grid cell titles that cell and is never listed as a section), so a page of two headings over a card grid and a few links has the row without the button. There is no per-page setting; `contents: pictures` brings the row with its sections on its own page either way.

`header_scroll = "sticky"` under `[site]` keeps the whole header at the top while the reader scrolls instead; with `floating_nav` it also carries the contents button, and there is no row. The default `"static"` lets the header scroll away with the page. `"hide"`, an earlier name for `floating_nav = true`, is read as it; `moss migrate` rewrites it. Neither does anything under `header = "none"`.

`contents=end` marks where a page's main sections stop, so the left contents ruler does not run over the end matter: `::: {screen contents=end}` on a fenced block, or `## Colophon {contents=end}` on a heading (a heading takes three attributes, in any order: `{#id}`, `contents=end` and `contents-label="Short name"`; the block comes out of the title, and the element gets `data-contents-end`). The ruler lists only the sections before the marker, steps aside once the marker passes the middle of the window and returns on scroll-up; the contents panel keeps every heading and ignores the marker. Without a marker, a page that ends on a closing picture (a `:::hero` at the end of `footer.md`) keeps the ruler until that picture comes into view. A long heading can give the contents list a shorter name with `{contents-label="Opening hours"}` (quoted when it has spaces): the ruler and the row's contents panel show it, and the heading keeps its text. Names too long for their row end in an ellipsis. Whatever the marker, the ruler also steps aside while a wide block's content reaches its margin (a `screen` picture or gallery); a band whose words keep the text column covers nothing, so the ruler stays over it. On a typed block such as `:::gallery` the marker is not read; wrap it in a `:::{.band contents=end}` div.

### One page without the site's frame

`chrome: none` in a page's frontmatter draws that page without the site's header, floating nav island, `footer.md` and skip link, for a landing page that stands alone while the rest of the site keeps its frame. The page keeps its title, the controls (search, language links, theme toggle) at the end of its first line, and the colophon unless `[site] colophon = false`. `<body>` carries `data-chrome="none"`, so a theme that wants the page bare takes the controls away with `body[data-chrome="none"] { --moss-controls-display: none; }` (the property also gives the title back the room it keeps for them, which hiding `.nav-icons` would leave empty); keep the language links on a translated site, or a reader has no way to the other language. It works on the home page and a folder's `index.md` too. The key is the page's own and does not cascade from a folder; listings, feeds and search treat the page as before. Any other value warns and keeps the frame.

### The nav bar

A section can show a shorter name in the site's navigation than its title: `nav_label: Reading` on a page titled "Course of Reading". The nav bar, the footer links (`footer: true`) and breadcrumbs use it; the page's own heading, the browser tab title, listing cards and feeds keep the title. A blank `nav_label` is ignored. The home page needs no nav entry for this: with `header = "nav"` under `[site]` in `.moss/config.toml`, the nav bar's link list always opens with a Home link, whatever the home page's `order:` is (the build inserts it at the front of the list). The Home link takes the home page's `nav_label` when it sets one. A page with no header at all is `header = "none"`; see "One-page sites: no header" above, which also covers ending the contents list with `contents=end`.

A page in the nav bar that sits inside a folder whose home page is also in the nav bar appears under that folder's entry, as a submenu, ordered by `order` then name and labelled by `nav_label`. The folder's entry stays a link; a button beside it opens the list. Two levels only: deeper nav pages join the same list. A folder's home page needs `nav: true` to be in the nav bar, and so does each page inside it to join the submenu: a folder is not added by its position. Without script the folder's entry is a plain link, so the folder's own page lists its pages (a folder home lists its direct pages by default). `cascade: {nav: true}` on the folder lists every page in it; `nav: false` removes one.

The nav entry for the page being read carries `aria-current="page"`, and the entry for the folder it sits under, at any depth, carries `aria-current="true"`; both also have `class="active"`. A theme that wants the section drawn apart from the page selects `.nav-links a[aria-current="true"]`.

A page with `nav: true` is a standing page of the site, like a folder's home page, not a dated piece: it has no meta line under its title and no series links, and its metadata calls it a page (`og:type` `website`, no Article JSON-LD). `layout: article` keeps a nav page an article, with all of those; `layout: page` makes any page a standing page without putting it in the nav.

#### Breadcrumbs

Breadcrumbs are switched on for the whole site by `breadcrumb: true` on the home page (left unset, they appear only when the site has no nav items), and on any other page `breadcrumb: false` hides them for that page while `true` does nothing. `breadcrumb: label` on the home page shows only the parent section, as a small link above each page's title, instead of the trail in the header.

#### A page's address

`url:` sets where a page is published, always inside the page's own folder: in `x/page.md`, `url: share/ID` publishes at `x/share/id/` and `url: a/b` at `x/a/b/`. A `/` is kept as a path separator, each part is cleaned up on its own (lowercased, for one), and `..` parts are dropped. A leading `/` is dropped too, not read as the site root: `url: /a/b` in `x/page.md` also publishes at `x/a/b/`, never at `/a/b/`. On a folder's `index.md`, `url:` names the folder itself: `url: river` in `河流/index.md` publishes the folder's page at `river/` and every page under it, at any depth, under `river/`, so a folder keeps its name on disk and gets the address you choose.

A page that lives on another site needs only a stub here: give it `external_url: https://…` and its cards link there, its canonical link names that address, it stays out of the sitemap, and `llms.txt` lists it with that address. The built page ends with a link there, named by the address's host (`<p class="moss-external-link">`), so the body needs no `[Open ↗](…)` line; a body that already links to that exact address gets no second one.

#### A nav link to another address

A nav bar entry can point somewhere other than its page: a page that is in the nav (`nav: true`) and sets `external_url:` makes its entry link to that value — `https://…`, `mailto:`, `tel:`, a section anchor `#services` or a site path `/#services` — and `nav_label` still names it. The page itself is still built at its own URL; give it `listed: false` if it should stay out of listings. To draw an entry as a button ("Donate", "Get involved"), give its page `nav_cta: true`: moss draws it filled, in the phone menu too, and a theme restyles it with `.nav-links a[data-nav-cta]`, which still holds when the page's address changes. Never select a nav entry by its address. This applies to the header nav only: the footer links keep the page's own URL, and cards, canonical links and the sitemap only honour an `https://` or `http://` value, so a `mailto:`, `tel:` or `#anchor` there is used by the nav entry alone.

```yaml
---
title: Contact
nav: true
order: 9
nav_label: Write to us
external_url: "mailto:hello@example.com"
---
```

A header link needs no page behind it. A file with `partial: true` is never a page; if it also has `nav: true` and `external_url`, it appears in the header nav as a link to that URL. It sorts with the other nav entries by `order` like pages do, is labelled by `nav_label` or `title`, and is absent everywhere else (sitemap, feeds, search, `llms.txt`, listings), as every partial is. It has no text to detect a language from, so it belongs to the site's language (`[site] lang`), or to the language tree it sits in, and shows in that language's header only. Use it for a link to a section of the home page or to a mail address:

```yaml
---
title: Menu
partial: true
nav: true
order: 2
external_url: "/#menu"
---
```

A partial with `nav: true` and no `external_url` adds nothing to the nav, and the build warns with the file's name. Write the header link's frontmatter between `---` lines, as above: `external_url` is read from fenced frontmatter only, so in the fence-less `key: value` form the link is not added.

#### Series: previous and next

`series:` on a folder index turns on prev/next chrome for its children: `true` follows the folder's own order, except that a folder sorted newest first by date is read forward in time, so Next opens the newer page and pages that share a date keep their order; a list of wikilinks declares an explicit sequence, `false` turns it off. Add `children_depth: all` and the order runs on through the subfolders, each read where it sits in its folder's order and in its own order inside, so the last page of one group leads to the first of the next; a subfolder whose own `series:` is on keeps its pages to itself. Set `series: false` on a page inside the folder instead, and that one page drops out of the reading order — no prev/next of its own, and it stops being any sibling's prev or next.

Under previous and next, a series page says where it sits ("2 of 4"). `series_position = false` under `[site]` leaves that line out on every page, for a site whose pages are read in any order, such as documentation.

#### A capped feed on the home page

Show a capped feed on the homepage by pointing at that folder:

```yaml
children: "[[2026]]"
children_limit: 10
```

The automatic "More" link only appears on a **cross-folder** feed that actually truncated something. A `children_limit` on a page listing its own children truncates silently with no "More" link, because linking back to the page you are already on is meaningless. So always name the target folder when you want the link to appear.

To link a capped homepage to a full archive, make an ordinary page for it with `children: "[[/]]"` and `children_depth: all`, which lists every page on the site, then name that page from the homepage with `children_more: "[[Archive]]"` next to its `children_limit`. The reference resolves like any wikilink, by the file's name even when the page sets its own `url:`. `[[/]]` lists every edition's pages, so on a multilingual site the archive shows pages of both languages. To list one edition only, name its home page instead (`children: "[[Field Notes]]"` for the root home, the English home's file name for `en/`): that lists what the home itself lists, only its own edition, with the archive page's own `children_depth`, `children_style` and `children_limit`. A piece that exists in two languages as linked translations appears once, in the archive page's own language when it has one, and a row in another language than the archive carries its `lang` and a small mark naming that language; the More link itself goes to the archive in the homepage's own edition, falling back to another edition's page only when none matches.

`children_listed: here` on a folder's home keeps every page under that folder (nested folders included) out of the listings that flatten the folders above it: the site home's whole-tree listing, an ancestor's `children_depth: all`, an archive page that lists what the home lists, and an embed of an ancestor with `depth:all`. The folder's own listing, its feed, the sitemap, search and an embed of the folder itself still have them, and a direct listing of the parent still shows the folder's own page as a card. Unset or `everywhere`, the pages appear in all of them. Use it for a folder of short posts that would otherwise flood the home.

#### How many pages a folder card counts

A listing's folder cards say how many pages they hold ("46 articles"). `children_count` on the listing page changes that text or hides it, on its own listing and on every listing its body embeds (`![[/stage/|style:grid]]`); `{n}` is the number, and the first `|` always splits the form used for 1 from the plural (there is no way to write a literal `|`); an empty form hides the count.

```yaml
children_count: "{n} production|{n} productions"   # or false to hide it
```

To say it once for the whole site, write it under `[site]` in `.moss/config.toml`: every listing whose page sets no `children_count` takes it, and so does a term card whose kind sets no `count`. A table gives one text per language (`children_count = { en = "{n} entry|{n} entries", de = "{n} Eintrag|{n} Einträge" }`).

```toml
[site]
children_count = "{n} entry|{n} entries"
```

In a grid listing, a folder card whose count is hidden shows its home page's `description:` under the title instead, as a page's card does.

### Moved and removed pages

Every published page carries a `uid:`, written into its frontmatter by the publish that first put it online (a build or preview never writes one; until then moss derives it from the page's path and text, the same on every machine). moss never changes a `uid:` already in a page: a duplicated note keeps the copied one in its file and is published under a uid of its own, which it keeps when renamed unedited. Each build compares that uid's current address against the one recorded at the last deploy — an address that changed gets an automatic redirect, a small page at the old address forwarding to the new one. Never hand-write one of these: it isn't tracked as a redirect, so moss cannot retire it later, and a stray one at the site root gets crawled and can leak into the sitemap. The comparison is against what was actually *deployed*, so a first port with no deploy on record yet gets no redirect for anything renamed before that first publish — only a move made after at least one deploy is caught automatically. To keep the old address of a page you move before the first deploy, as a port's restructure does, add the old address to `.moss/redirects.json` as the next paragraph describes; that is the hand-declared redirect this paragraph's warning does not cover.

`url:` cannot place a page outside its own folder (see above). To change a page's folder, move the file, then keep the old address with a `[redirects]` entry (below).

A page you removed, or merged into a section of another, leaves nothing for moss to compare uids against, so add the forwarding link yourself: edit `.moss/redirects.json`, a flat JSON object mapping the old address to the new one, neither with a leading slash — `{"old-page/": "new-page/#section"}` (a fragment on the target works). This takes effect on an ordinary local `moss build`; no deploy is required for a hand-written entry to start forwarding. If a real page now exists at the old address, moss leaves it alone — the redirect is dropped rather than overwriting it.

#### Redirects you write

For an address that is not a page moss tracks — a hand-made `.html` file you moved, or a link out to another site — declare it in `.moss/config.toml` instead: `[redirects]` maps the old address to the new one, both site-absolute (`"/scale-compare.html" = "/assets/scale-compare.html"`, `"/old-post/" = "/writings/new-post/"`, `"/shop/" = "https://example.com/shop"`). The new address is one the site serves or an `https://` URL. A page address or a `.html` file gets a forwarding page; any other file gets a copy of the file the site serves at the new address (for a picture, the picture moss processed, not the raw file in your folder), so both addresses give the same bytes. Its target must be a file on the site (an external or page target for a non-HTML file has no static form, so it is reported and does not redirect). An old address with capitals or spaces in a folder name cannot be a file path, so it is reported and does not redirect either. moss publishes no list of a site's redirects: each old address answers through its own forwarding page or copy, so an unlisted page you move does not have its address printed in a public file. An old address the site really serves is left alone and reported. When a `[redirects]` line and a `.moss/redirects.json` entry name the same old address, the `[redirects]` line is the one served; if that line is reported and does not redirect, the `redirects.json` entry keeps working. The table is optional and needs no `schema_version` change.

A line whose two sides both end in `/` also moves everything under the old folder: `"/review/old-name/" = "/review/client/2026-10-29/"` keeps every address under `/review/old-name/` answering, one line for the whole folder. Each page and `.html` file served under the new folder gets a forwarding page at the same path under the old one, and every other file (a picture, a PDF, a stylesheet) gets a copy of the file the new folder serves, so both addresses give the same bytes. A line naming the site root on either side (`"/blog/" = "/"`), or one whose new folder contains the old (`"/zh-hans/apply/" = "/zh-hans/"`), moves no folder, since it would copy that whole folder under itself; it redirects the page alone and is reported when the old side is a folder with pages or files in it, while a single page's address (`"/home/" = "/"`) is simply forwarded. An address the old folder still serves keeps what it serves (its listing too, while a page is left in it), and an address the new folder does not serve is not invented: a missing file stays missing, and the publish check names it. Moving a folder with no line at all is refused at publish: the check reads a file whose bytes now sit at another address as moved, not deleted, and prints the line to add.

#### A folder with no page

A folder gets a page only when a page sits somewhere beneath it. A folder of only pictures, downloads or other files is served file by file with no page of its own and no sitemap entry. A folder emptied by a move is not published: the build warns that it "holds nothing yet, so it is not on the site", and the folder appears once a page is in it. Git does not carry an empty folder into a copy either, so a warning can come and go between a working folder and a fresh checkout.

#### The redirect history

`.moss/redirects.json` is the site's whole redirect history, automatic renames and hand-added entries together, and git tracks it, so a fresh clone or another machine keeps every old address working. Commit it with the site. A site that still has the history at `.moss/data/redirects.json` is moved over by its next build; no edit is needed.

## Search

Turn on the site search with `search = true` under `[site]` in `.moss/config.toml`. The build then writes a client-side Pagefind index and shows the search button; it is off when the key is unset.

```toml
[site]
search = true
```

A link to `#search` in a page, such as `[Search every document](#search)`, opens the same search, unless the page has its own `#search` (a `## Search` heading), which the link then scrolls to. With search off the link does nothing.

## Quote cards from selected text

Turn on `selection_tools = true` under `[site]` in `.moss/config.toml` to give readers two buttons when they select text in a page: Share makes a picture of the passage, with the page's title, its listing picture and a QR code for the page, and Copy puts the passage on the clipboard with its title, author and address. On a phone the bar shows Share alone, since the phone's own menu copies. The build writes one QR code per public page under `qr/`, only for a site with a published address. It is off when the key is unset: the site then ships no QR codes, no share-card script and no selection script. A page with comments still offers Comment on selected text either way.

```toml
[site]
selection_tools = true
```

Turning it off stops every `qr/` address the site served. The publish check reads their absence as your choice, not as broken addresses.

## Search engines and AI

Three switches under `[site]` say what a site asks of the programs that read it, one use of its pages each. All three are requests: a crawler that ignores them can still read the site, and only a login keeps a page private.

```toml
[site]
search_engines = true   # search engines list the pages and link to them
ai_answers = true       # an AI assistant reads a page to answer someone's question
ai_training = false     # AI companies train models on the pages
```

- `search_engines = false` puts `noindex` on every page, asks the AI search crawlers (OAI-SearchBot, Claude-SearchBot, PerplexityBot) not to read the site, and drops robots.txt's `Sitemap:` line. Googlebot and Bingbot are never blocked, because a search engine has to read a page to see its `noindex`. Google's AI answers in Search come with Search: Google offers no separate switch for them.
- `ai_answers = false` asks ChatGPT-User, Claude-User and Perplexity-User not to fetch pages (and Google-Extended too when training is allowed, since it also covers Gemini's grounding), and stops publishing `llms.txt`. The publish check reads the file's absence as your choice, not a broken address. OpenAI says robots.txt may not apply when a person asks ChatGPT to open a page.
- `ai_training = false` asks the known training crawlers not to read the site, adds `noai, noimageai` to every page's robots tag, and reserves text-and-data mining in `/.well-known/tdmrep.json` (`tdm-reservation` 1; it is written with 0 when training is allowed).

One page can ask the same of search engines: `search_engines: false` in its frontmatter puts `noindex` on that page and leaves it off everything that names pages to the whole site: every listing, the feeds, the sitemap, `llms.txt`, tag pages, hover previews, the places map, the photography and video collection pages and the site's own search, and it posts no copies to your channels, even when a folder cascades `syndicate:`. On a folder's home page it covers the whole folder: every Markdown page in it, generated folder pages included, carries the same `noindex` and is left off all of those, and so are its page-less rows; only a listing of the folder itself (its home's, those of folders inside it, or an embed of it you place on another page) shows them. A folder above that holds nothing else gets no generated page, so nothing on the site leads into it. A raw `.html` page in the folder keeps the head you wrote: give it `noindex` too, which keeps it out of the sitemap and the site's search. A notebook is not covered: keep notebooks out of such a folder. On the site's home page the field marks that page alone (the whole site's switch is `search_engines` above); on a language edition's home (`fr/`) it covers the edition. The pages stay published at their addresses, with their share cards, for pages people reach only by a link, such as a review page sent to one client; `moss list` names each one as `search-engines` or `hidden-folder`. It is a request like the switches above; only a login keeps a page private.

Once a switch is set, robots.txt opens with two comment lines naming the three choices; it always carries `Content-Signal: search=…, ai-input=…, ai-train=…`. "Every page" means every page moss draws, generated folder and media pages included, and a draft keeps its own `noindex` in the same tag. Your own `.html` files keep the head you wrote, and the subscription confirmation pages keep their fixed `noindex, nofollow`, since they carry none of the site's text.

`ai_policy` is a name for a state of the three: `"standard"` (the default: search engines and AI answers allowed, training asked not to), `"unrestricted"` (all allowed) or `"restricted"` (all asked not to). A switch you set wins over it, and an unset switch follows it. A site that sets none of the three keeps the robots.txt its `ai_policy` has always written, with no robots tag and no `tdmrep.json`; `llms.txt` follows the AI answers use either way, so a `"restricted"` site does not publish it. Removing all three switches stops `tdmrep.json`, and the publish gate reads that as your choice. A `robots.txt` of your own at the site root replaces the generated one.

### A markdown copy of each page

Each listed page is also published as plain markdown: `posts/hello/index.md` beside `posts/hello/index.html`. The page's head names the copy (`<link rel="alternate" type="text/markdown" …>`), so a markdown browser given the page's ordinary address finds it. `markdown` under `[site]` turns the copies and the head line on or off. Unset, they are on when the site allows both search engines and AI answers.

```toml
[site]
markdown = false
```

A copy is the page's text with moss's own syntax resolved: a `[[link]]` becomes a link to the other page's copy, an embedded page's text stands in place, a listing becomes a list of links, and a form, a map or raw HTML becomes a link to the HTML page. Comments (`%%…%%`, `<!-- … -->`) are left out, and of the frontmatter only the title, description, author, date, address, picture and series neighbours are written.

Each copy opens with links to the home page, the menu's entries and the page's other languages, and a list the page cuts short ends with its link to the full one; you write nothing for either. An embedded web page is linked under the embed's caption (`![[sky.html|A moving sky]]`), else its `<title>`.

A members-only page's copy holds its public part alone. A draft, an unlisted page, a page with `search_engines: false` and a page in a hidden folder have no copy, also with `markdown = true`.

## Proving the site is yours

To show Mastodon that your site belongs to your profile there, list the profile addresses in the `[site]` table of `.moss/config.toml`: `me = ["https://social.example/@ana", "https://bsky.example/profile/ana.example"]`. The build writes one `<link rel="me" href="…">` into the head of every page, which is what Mastodon looks for when it marks a profile link as verified (the profile must link back to your site too); other tools that read `rel="me"` links see them as well. Only http and https addresses are used; any other entry is dropped with a build warning naming `me`.

To use your site's domain as your Bluesky handle, set `atproto_did = "did:plc:abcdefghijklmnopqrstuvwx"` in the same table, with the account identifier Bluesky shows you when you change your handle to a domain. The build writes it to `.well-known/atproto-did`, the address Bluesky fetches to check the domain. moss skips every folder whose name starts with a dot in your source, so the file cannot be shipped by hand. A value that does not start with `did:plc:` or `did:web:` is dropped with a build warning naming `atproto_did`.

A channel's plugin can write these for you: with the Bluesky plugin installed, `did = "did:plc:…"` under `[services.bluesky]` writes the same file, and with the Mastodon plugin, `account = "@ana@social.example"` under `[services.mastodon]` links every page to that profile and credits you on Mastodon's link previews of your pages (`<meta name="fediverse:creator">`; allow your domain under Mastodon's profile settings too). Where `[site]` and a plugin both name the Bluesky file, `[site]` wins and the build says so.

A Nostr address (NIP-05) is not followed through a redirect: a domain whose bare address forwards to `www.` can be named only at the address that answers.

## Publishing the source

Set `publish_source = true` under `[site]` in `.moss/config.toml` to publish the site's own source files beside the site, so a reader can copy the folder and open it in a Markdown editor or in moss. It is off when the key is unset, and a site without it builds exactly as before. The setting was called `archival`; a config that still says so keeps working, and `moss migrate` rewrites it.

```toml
[site]
publish_source = true
license = "CC BY 4.0"    # optional: stated in the source README
```

The build writes the Markdown pages and data files (`.csv`, `.tsv`, `.json`, `.yaml`, `.yml`, `.bib`) under `_moss/source/`, each in its own folder, without `.moss/`, hidden files, drafts, the welcome letter, guests' pages, pages out of search (`search_engines: false`, on the page or its folder), members-only text, private comments (`%%…%%`, `{>>…<<}` and `<!-- … -->` outside code), text marked as deleted (`{--…--}`) or the images and video already published elsewhere. A page's front matter keeps only the fields a reader sees: moss's own that a page shows (`title`, `date`, `tags` and the like, never `members`, `syndicate` or `cascade`), the site's `[fields]` that are placed or carded, and a term kind's name lists; comments in it go too. So a copied folder builds without the values a folder's `cascade` gave its pages. A map layer's folder is copied whole, scans included, so check that its scans are yours to share. `_moss/source/README.md` lists the files (a `listed: false` page's file is copied but not listed), the front matter fields kept and the licence when `license` is set; it changes only when a file does, and it is written in English whatever the site's language. Where the site writes markdown copies of its pages, each ends with a link to its source file. A page whose front matter cannot be read is left out, with a note, and its copy has no such link. With `publish_source = true` the files are open to search engines and AI crawlers too, even where the site is out of search.

## Templates

A template is a starting page that a person makes new pages from. It lives in `.moss/templates/` as a file named from the template's name: `production.md` for a template named Production. The file name is letters of any script, digits and hyphens, with no capitals (`open-call.md` for a template named Open Call, `新作品.md` for one named 新作品); a file with any other name is not listed, and the build reports it. The file is an ordinary page whose four `_template_` keys moss reads and does not copy into the pages it makes: `_template_name` (the name the create menu shows), `_template_kind` (`page` for one new file, or `folder` for a new folder with a home page inside it), `_template_folder` and `_template_created_at`.

`_template_folder` is optional and names a folder from the site root in the default language, such as `work/`. Every page made from the template goes into that folder, whatever folder the author was in. Without it, a page goes where it was asked for. If the folder does not exist, `moss new` refuses and creates nothing, and `moss build` warns.

A version of a template in another language sits beside it with the language code before `.md`: `production.zh-hans.md` is the Simplified Chinese version of `production.md`. A page made inside the `zh-hans/` folder starts from it, and from the default file when there is none. A language version names no folder of its own, so its pages go to the same folder inside the language folder (`zh-hans/work/`). A language version for a language with no folder in the site is never used, and `moss build` warns about it.

#### Making a page from a template

`moss new` makes pages from the command line:

```
moss new work/ --template production --title "Example Show"
moss new --translation "work/Example Show.md" --lang zh-hans
moss new --list --json
```

The first form prints the path it wrote (`work/Example Show.md`: the file is named after the title, and a second page with the same title gets ` 2` added, with no title it is `untitled.md`); add `--lang zh-hans` to make the page in that language's tree from the template's version for that language. The second makes the page's version in another language at the mirrored path (`zh-hans/work/Example Show.md`), with a `translationKey` shared by both pages. `--list --json` prints the site's templates, their folders and languages, and the site's language folders, so a script or an agent can check them before it makes a page.

The new page is the template's text: lines stay in the order written and a blank field such as `start:` stays blank for the author to fill. Only `title` (set from `--title`, otherwise removed), `date` (set to today when the template has one), `start` and `end` (emptied when the template has them), the `_template_` keys, and fields that name one page (`uid`, `url`, `translationKey`, `origin`, `syndicated`, a claim that names a term) change. A claim of the new page's own title, `<field>_page: true`, is kept, so a template for one person makes pages that claim their own name. A blank field (`start:` or `start: ""`) counts as not written, for built-in and declared fields: `--strict` does not complain about it and the page draws no row for it, so a draft made from a template builds clean before every field is filled.

A template saved from a folder's home page makes a folder named after the title with the page inside it (`work/Spring/Spring.md`), the same as the app does.

A translation made with `--translation` follows the same rule: it starts from the target language's template text (or, with no template, the original's own frontmatter lines), so the lines keep their order from one run to the next and a blank field stays blank. The original's facts (`date`, `start`, a cover, tags) are copied over, the words (`title`, `description`) are not, and a picture that opens the original's body opens the translation too unless the template's body already starts with one.

A listing reads its folder when the build runs, so a page made from a template appears in a listing that reads that folder without being named anywhere. A home page that should show new work lists the folder instead of naming pages: `![[work/|style:grid,group:upcoming,limit:3]]`, which also puts events that have not ended first.

## Multilingual sites

moss recognizes exactly two conventions for a translated file, and no others.
Invented names (`english/`, `EN/`, `article.english.md`) are recognized by
nothing and are just treated as ordinary content.

1. **A top-level directory named for a language code** — `zh-hant/about.md`.
2. **A filename suffix** — `about.zh-hans.md`.

In both cases the code must be on moss's allowlist. Check the name you intend
to use *before* creating the directory — an unrecognized one fails silently
(see below), so building first tells you nothing:

```
moss describe --json | jq -r '.languages[]'
```

There is no second allowlist to extend by hand.

**Being on that list is not the same as being an edition**, and the two
questions have different answers. `.languages` decides whether a directory name
is read as a language tree at all — ~50 codes. Whether that tree gets interface
strings of its own is a separate, much smaller ceiling, described under "moss
supports exactly four editions" below. `ja` is on the first list and not the
second: a `ja/` tree publishes correctly and is dressed in another language's
chrome. Neither answer is a bug, but reading the first as the second is the way
to be surprised by the result.

`translationKey:` links two files as translations when their filenames differ. Files with matching stems (`about.md` and `about.zh-hans.md`) pair automatically without it.

`[site] lang` in `.moss/config.toml` names the **default edition**: the one that publishes at `/`, while every other edition publishes under `/<code>/`.

Read that as naming the edition, not as choosing which files land at the root. Directory structure decides that — anything outside a language-code directory publishes at `/`, whatever language it is written in. And a page's own language comes from its frontmatter `lang:`, its filename suffix, its ancestor directory (a language directory, or a folder whose `index.md` sets `lang:`; a self-named note works in a subfolder, not in the site's root folder), and otherwise from the site: a declared `[site] lang` (or the home page's `lang:`) holds on every other page, so a Chinese page full of English names is still built as Chinese. Only a site that declares no language has its folders' languages guessed from their text, a whole folder at once, from the pages in it that carry prose. That guess recognises English, Simplified Chinese and Traditional Chinese only, so a German site that does not set `[site] lang = "de"` is built as English. If the two ever disagree, believe the page: `moss list` reports each page's own language, and that is the one that ships in `<html lang>`.

#### Interface languages

**moss has interface strings for exactly four languages: English, German, Simplified Chinese, and Traditional Chinese.** This is a hard ceiling, not a special case for a particular tree shape: moss's UI-language type has exactly four variants and resolves only `en`, `de` (also `de-de`, `de-at`, `de-ch`), `zh`/`zh-hans`/`zh-cn`, and `zh-hant`/`zh-tw`. A `de/` tree gets German interface strings (navigation, search, dates such as "15. Oktober 2026", comment and subscribe forms) and `<html lang="de">`, with `DE` as its switcher label (as English is `EN`). `en-us/` and `en-gb/` are accepted as directory names but have no interface strings of their own either.

**A language tree outside those four is still an edition, dressed in the site language's interface strings.** The ceiling is real, but it is a ceiling on *interface*, not on the page: a `ja/` tree gets its own term pages, nav entries and home listing like any edition. Measured on a `ja/` tree:

- `<html lang>` is **the document's own language** — a page in `ja/` is served as `lang="ja"`. moss recognizes far more codes as trees and filename suffixes (`.languages`) than it has interface strings for, and `<html lang>` describes the content, not the chrome. Screen readers and crawlers get the truth.
- The interface strings are the site language's. There are no Japanese ones, so this is the honest outcome rather than a bug — but a reader does land on Japanese body text inside another language's chrome, whichever `[site] lang` names.
- The `<title>` gets the site name appended as a suffix, which a home in an interface language (`/en/`) does not get.

So: for a fifth language, translate the body content and expect to supply the chrome yourself — an authored `ja/footer.md`, theme CSS, and your own nav if the default one is unacceptable. What you do *not* have to do any more is correct the `lang` attribute by hand.

#### Each language's home page

Give each language tree its own authored home page. Without one, moss generates a home that lists the tree, but an authored home is the reliable path to a switcher entry. (A switcher entry can also come from a translation pair or from an in-language subtree, but an authored home page is the one that always works.) The ordinary folder-home rule applies, so `en/index.md` and `en/en.md` are equally valid; match whatever the site already does rather than converting it.

An edition's home and top level behave like the root's. `de/index.md` lists the whole `de/` tree, subfolders included, and never a page of another edition or of the root. A page directly inside `de/` (`de/Über.md`) joins the German nav bar without `nav: true` and is left out of the German home's listing, the way `About.md` is at the root. A folder (`de/Partner/`, or `Partners/` at the root) does not join the nav by itself; give its home page `nav: true` to put it there. Set `children_depth: direct` on the edition's home for the narrow listing of its direct children, or `children_source` to list another folder. A tree for the site's own language is not an edition, and its pages belong to the default edition, unless the root holds nothing but its home page and every language has its own tree. Then the root is a language chooser: every tree is an edition, its site name leads to its own home, and the root lists none of their pages.

#### Links between languages

A `[[reference]]` written from a page inside a language tree prefers that reader's own language — bare stem or full path alike. `[[work/spring-show]]` written from a page under `zh-hans/` resolves to `zh-hans/work/spring-show.md` when that file exists, the same way the bare `[[spring-show]]` already prefers `zh-hans/spring-show.md` over a root one; either form only falls back to the un-prefixed path when no same-language copy exists. To link across languages on purpose — a Chinese page pointing at the English original, say — write the full path including the language folder: `[[en/work/spring-show]]`.

## The moss a site needs

A design that uses something a recent moss added (an image display word, a hero option) renders wrong in an older moss, and without an error: the older engine reads the new syntax as plain text. Say which moss the design needs with `min_moss_version` at the top of `.moss/config.toml`:

```toml
schema_version = 7
min_moss_version = "0.15.15"
```

The `schema_version = 7` line is what stops a moss from before this key (it would ignore the key) from publishing the site; a settings save in the app raises the line to 7 when it finds the key. moss writes both lines itself for members pages only: an import that writes one, or a publish of a site that has one, names the first moss that keeps their bodies private, unless the file names a later one. A moss older than that still builds and previews the site, with a notice that pages may look wrong, and refuses to publish it or change its settings until it is updated; `moss build --strict` fails on it. The moss app downloads the update and offers to restart into it. A plugin's own `min_moss_version` in its manifest counts the same way, and the notice names the plugin.

Set it when you hand a design over, to the release whose features the design uses, and check the number by building the site with that release and comparing its pages with yours. A development build such as `0.15.16-dev` meets a floor of its own release number, `0.15.16`. Apart from members pages, moss never writes or raises this key. `schema_version` beside it is otherwise moss's own and not for editing; the one time you type it is the `7` above.

## Live vocabulary: moss describe

`moss describe --json` is the single source of truth for:

- **Tokens** — every `--moss-*` name set in `:root {}`, its light value, its
  dark value (`dark_value`), and an optional description. Site-wide: set one
  and every component that reads it follows.
- **Custom properties** — every `--moss-*` name a *component* reads, with the
  `owner` class that reads it and its default. Scope-level: set one on a
  component or a page and you reconfigure that thing, not the site. These are
  the difference between configuring a component and fighting it — see rung 4
  above. Whole themes get built without touching the site-wide tokens at all.
- **Scope attributes** — the structural `data-*` attributes moss guarantees it
  sets, with the element they land on and their possible values. These are what
  a structural override scopes to, and one of them may already do what you were
  about to hand-write: check the list before building a mode from scratch.
- **Components** — every `moss-*` class moss emits, with `authorable: true`
  flagging the author-facing shortcodes.
- **Frontmatter** — every built-in frontmatter field moss recognizes, its type,
  and allowed enum values where applicable. Check this array before adding any
  new top-level frontmatter key of your own: a name that collides with one
  already here is read by moss and silently changes behaviour instead of
  staying the inert custom field you meant it to be.

Tokens and custom properties are both `--moss-*` names and are easy to confuse.
The test is where you set it: a token belongs in `:root {}` and cascades
site-wide; a custom property belongs on the component or the scope you are
reconfiguring. `moss describe --json` keeps them under separate keys for
exactly this reason — `.tokens` (an object, grouped: `.tokens[]` yields groups,
`.tokens[][]` yields tokens) and `.custom_properties` (a flat array).

`moss describe --css <selector>` answers the other question — not "what may I
set" but "what is already set." It prints every shipped rule mentioning that
selector across all of moss's stylesheets, with layers and comments intact.
For your own stylesheet, `moss doctor --surface` answers "does this rule style
anything?": it lists every rule in `.moss/theme/` whose selectors match no
element on any page of the last build. A rule that matches nothing but names a
class or attribute a script on the site mentions is listed apart, since the
script may add it when the page runs.

#### Every key moss describe answers

Never hardcode token names or shortcode classes from memory. They change between
releases. The output of `moss describe` always reflects the running binary. Prefer it, and `moss guide`, over anything you remember and over any documentation URL: you are likely offline, and a URL is a second source of truth that goes stale between releases.

From the project root, run:

```
moss describe --json          # everything; the .moss/config.toml [site] keys are under site_settings, [redirects] and [terms.<key>] under config_tables
moss describe --json | jq 'keys'   # what "everything" covers, right now
```

That key list is itself generated, so it is always complete and this file cannot
fall behind it. Treat the output as the source of truth for any `--moss-*` name,
`moss-*` class, built-in frontmatter key, language code, plugin hook, slot, or
CLI command.

Two of those keys answer questions whose failure mode is silence, so reach for
them *before* you act rather than after:

- `.languages` — the allowlist for a language directory or filename suffix. An
  unrecognized name is not an error; it is treated as ordinary content, so the
  build succeeds and nothing tells you the edition does not exist.
- `.cli_commands` — the commands and flags this binary has. `moss <cmd> --help`
  works too.

The project's `.moss/AGENTS.md` (if present) carries site-specific notes.

Before you override a rule, read the one you are displacing with
`moss describe --css <selector>`: overriding a rule you have not read is how a
stylesheet acquires declarations that fight each other.


## Members pages

Set `members: subscribers` or `members: paid` in frontmatter (or `access:`, below). The public page keeps its title, cover, description and any body before `<!--members-only-->`, followed by a subscribe box (`.moss-members`). Without that marker, none of the body is public. The full text stays in your source file.

| Field | Values | Public output |
|---|---|---|
| `members` | `public`, `subscribers`, `paid` | Public: whole body. Restricted: body before `<!--members-only-->`, or no body without a marker |

#### How a members page is served

A `members: subscribers` page is also written whole under `_gated/`, at the same path: a host that checks membership serves that version at the page's own address to subscribers and the public version to everyone else, so the page has one address. The preview shows the public version. A `members: paid` page has its public version only, and its notice offers no subscribe box: no host can let a paid reader in yet, and subscribing never opens it. If a page that was for members at the last publish would now be open to everyone, the publish is refused until you put the restriction back or accept the change with `moss publish --accept-removals`. Listings, search, feeds and transclusions use the same public version. `members: public` publishes the whole page and overrides inherited access.

#### A members folder

A folder home can set `cascade: {members: subscribers}` or `paid` for descendants; the declaring page is excluded. The nearest ancestor applies, and an explicit page value wins. A members cascade also covers the data files beneath it (a CSV, JSON, a PDF, any file that is not a page, picture, video, audio, notebook, stylesheet, script or font): such a file is published only as a members-only copy under `_gated/`, which a host that checks membership serves at the file's own address to subscribers and answers 401 for anyone else. The folder is the marker, so a renamed file stays gated and moving it out of the folder is what opens it. Pictures, video and audio in the folder stay public, because the public part of a members page may show them, and so do stylesheets, scripts (`.css`, `.js`, `.mjs`) and fonts, whatever they hold: a `.js` file of data under the cascade is public, and the build names it, so put members-only data in a CSV or JSON file. A file under `cascade: {members: paid}` is not published at all yet. To gate a data file beside a public page, put it in a folder of its own whose home page (a `partial: true` `index.md` is enough) declares the cascade. A page anyone can read cannot embed a gated file: the build stops and names the page and the embed. A host that cannot check membership (a deploy plugin's, a plain file host) is sent no gated file, and the publish says so. No folder in the site may be named `_gated`. A `cascade:` naming `members` on a page that is not its folder's home has no effect, and the build reports it. A bare `members` flag, blank or invalid value, or malformed frontmatter mentioning members falls back to subscribers and exposes only a safely parsed title; no cover, description, preview or body is public.

#### Readers on a list

`access:` is the same rule under a name that also takes a list: `everyone` (the default), `subscribers`, `paid`, or the name of a list of your own. Case and surrounding spaces do not matter. `members:` keeps reading as before and cannot name a list; a page that carries both spellings with different values shows only its title.

A list is a file in the site folder, `.moss/lists/<name>.csv`, with a first row that has an `email` column (a `;` delimiter and a leading byte-order mark are fine; other columns are yours and are never read). The name is the file name, in any language: 1 to 40 characters, not starting with a dot, not ending with a dot or a space, and without `/ \ : * ? " < > |` or control characters; not a Windows device name such as `con` or `lpt1`; and not `everyone`, `public`, `subscribers`, `paid`, `members`, `staff`, `team`, `admin`, `owner`, `all`, `null`, `true`, `false` or the label of a built-in audience such as `Subscribers` or `所有人`. Capitals and accents do not tell lists apart: `access: Applicants` finds `applicants.csv`, and two files that differ only that way are both refused. A file with no `email` column is read as one column of addresses, row 1 included, if its first cell is an address; a blank file is an empty list. A list holds at most 5,000 rows and 512 KB. Addresses are trimmed and lower-cased; a row that is not an address is left out, and the build names its row. A file moss cannot use (a name outside the rule, two files with one name, no `email` column and no address in the first cell, or over the caps) is skipped with a notice. The build stops only when a page names a list that has no file or one moss cannot use. moss sends the addresses from a referenced list to its hosting service for sign-in. The CSV stays out of the public site and the source copy. Keep `.moss/lists/` out of a public git repository.

A person not on the list sees the page's public part (the text before `<!--members-only-->`) and a sign-in box that answers the same whether or not the address is listed. When the mailed link is opened in another tab of the same browser, the page that asked reloads and shows the whole page. To keep the page quiet, write no public part and add `listed: false` (out of listings and the sitemap) and `search_engines: false`. A `:::form` on a page for a list or for subscribers takes that page's rule: only people it admits can send it, and it posts to the site's own address. To restrict one form and not its neighbours, give it a page of its own. A deploy plugin receives only the public part. A moss host that cannot enforce the list refuses publication. A moss release from before lists existed cannot read `access:` with a list name, so publishing such a page from it puts the whole page on the site: build and publish with a release that knows lists. moss checks for a removed restriction before publishing.

#### Subscribing opens subscriber pages

Subscribing opens subscriber pages. It does not grant access to a named list. In `.moss/config.toml`, `[members] join = "open"` (the default) lets any reader subscribe; `join = "invite"` admits only existing subscribers, imported or added. The build publishes this choice as `{"join":"open"}` or `{"join":"invite"}` at `_moss/members.json`, where the hosting service reads it.

A reader who answers the site's mail (the subscribe link, the welcome letter, a newsletter) reaches the owner's sign-in email. To send replies elsewhere, set `[members] reply_to = "desk@example.org"`: one plain address, or the build stops and names the key. The build keeps it beside the output, never in it, and a publish sends it to moss alone, so the address is in no file a host serves. A welcome letter's own `reply_to:` still wins for that letter.

### A form only the people on a list can send

Give the form its own page. Set `access` to the list name without `.csv`. Leave newsletter settings alone. For the editor steps, see [Members-only pages](https://mosspub.com/docs/your-readers/members/).

Check each language’s folder homes up to the site root. A page with `access: invitees` under `cascade: {members: subscribers}` denies everyone because the two audiences can differ. If subscribers should still have access to the other pages, use `cascade: {access: subscribers}` on the folder home and set `access: invitees` on each translation of the form page. Before switching, check sibling pages, nested overrides and protected data files for wider access. Build and publish only with versions that understand lists. Older versions can ignore `access` and expose private content.

Use only addresses the person supplied. Remove duplicates, report invalid rows and ask for corrections. Never guess an address. Keep the list out of Git and check who can read the synced folder.

`.moss/lists/invitees.csv`

```csv
email
ada@example.org
grace@example.org
```

`Sign up.md`

```markdown
---
access: invitees
listed: false
search_engines: false
---

Sign in with the address that received your invitation.

<!--members-only-->

:::form {#sign-up next=/ button="Sign me up"}
- Your name *
:::
```

The marker keeps the form below the public introduction. The visibility settings keep the page out of listings and search. The list controls who can open and submit a native `:::form`. For an external form, moss can hide the link only. Restrict submissions at the external service too.

Run `moss build <folder> --strict`. Report the distinct address count and skipped rows. Check that the public page omits the form. A successful static upload does not prove the form works. Never remove the restriction to make a publish succeed. After an authorized test publish, confirm that an unlisted address cannot open or submit the form. Sign in with a listed test address, submit once and verify receipt before inviting readers.

To change access, edit the CSV and republish. Leave just the header to admit nobody. Before renaming or deleting a list, check every page and folder cascade that references it. Update those references together. A missing list stops the build. Removing `access` can expose the page. `--accept-removals` approves all pending removals. Review the entire set and obtain explicit approval for every change before using it.
