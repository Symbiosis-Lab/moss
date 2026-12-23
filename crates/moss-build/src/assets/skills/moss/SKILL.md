---
name: moss
description: Author, style, design, extend, or migrate a moss static site the canonical way. Use when deciding how a site should look, when changing a site's theme, style, or CSS — colors, palette, typography, fonts, dark mode, spacing, layout — when writing or restructuring its content, when building a moss plugin, when publishing a site, or when converting an existing website into a moss project, faithfully or as a redesign. Applies in any folder containing .moss/.
uid: "87da8da7"
---

# Working in moss

moss turns a folder of markdown into a portable, semantic website, and your job is to keep three things legible forever: the **prose** (`.md` files), the **visual voice** (`.moss/theme/`) and the **shipped HTML**, preferring the cheapest representation that works (prose over markup, markup over code, shared rules over duplicated ones). Find your task below and read its topic before you change anything; take every class, token, field and command name from `moss describe --json`, never from memory.

## What are you doing?

- **Starting a site in an empty folder** → `moss guide example`: the first steps, the folder shape and the files to copy.
- **Redesigning a site or deciding how one should look** ("redesign this site with moss", "make this site look better"), whether or not it is a moss folder yet → `moss guide design`. One loop: the mood board and local references, prior-art research by subagents, two or three visionary versions for the person to pick from, then the build; it also names collections of public-domain pictures to fetch from. A site not in moss yet is imported first, as that topic's opening says.
- **Writing pages or styling a site**, in one language or several → `moss guide authoring`.
- **Bringing an existing website, a folder of files or a spreadsheet of items into moss** → `moss guide importing`.
- **The import half of a redesign**: importing the site, measuring the original, the prototype and the handover → `moss guide import-and-redesign`. Its look comes from the design loop above.
- **Restricting a page or form to an email list** → `moss guide authoring`, under “A form only the people on a list can send”.
- **Building a plugin** (deploy, syndicate, comments, anything needing the network or an external API) → `moss guide plugins`.
- **Putting the site online**, on mosspub.com, another host or a custom domain → `moss guide publishing`.
- **Fixing a build, plugin or shortcode that misbehaves** → `moss guide debugging`.
- **Reviewing or hiding a site's comments before publishing** → `moss guide comments`.
- **Editing in a browser, from another device, or with moss on a server** → `moss guide editing`.

The rest of this page holds for every task.

## Every task

**Personalize, don't generate.** Find the closest existing pattern and adapt it. Generation from scratch scatters one-off HTML and gradient-soup themes; both erode legibility.

**Never ship less than the design needs.** moss has a low floor and a high ceiling: the simple parts of a site are plain markdown and folders, and anything a hand-built site can put on the web a moss site can put there too. When markdown cannot say something — an interactive drawing, a scroll-driven scene, a custom component — keep the words in markdown and take an escape hatch for the rest: raw `<svg>` or `<canvas>` in a partial, `.moss/theme/script.js`, a plugin. Do not cut the design down to what is easy in markdown. If moss blocks something the web can do, or forces a workaround, tell the user it is a moss gap and name the reproduction, rather than quietly shipping less.

## First, get the live vocabulary

Class names, tokens, shortcodes, and frontmatter fields change between moss
releases. Never hardcode them from memory. From the project root, run:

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

Before you override a rule, read the one you are displacing:

```
moss describe --css <selector>
```

It prints every shipped rule that mentions that selector, across all of moss's
stylesheets. Overriding a rule you have not read is how a stylesheet acquires
declarations that fight each other.

## Build and check

**Headless / agent self-check:** `moss build <folder> --serve` builds and
serves, printing the URL it bound — read that, do not assume a port. (8080 is
only the first one tried; a foreign dev server holding it means moss lands
elsewhere, and a hardcoded `localhost:8080` would audit someone else's site.)
Inspect built HTML in the folder `moss build <folder> --json` names as `output`;
the `.css` files under its `_moss/` are minified build output — use
`moss describe --css <selector>` instead of reading them.

**Check your work.** `moss build` exits 0 even when it reported problems; add `--strict` to make warnings fail the build. `--strict` fails on problems, which the author can fix in the folder; notes are advice and never fail it. A problem prints as `[WARN]` and counts; a note prints as `[NOTE]` (a dead root-relative link is one, since a proxy may serve the path; so is a file the build left out because it is still downloading from cloud storage, or a suspended process); environment, timing and cache notes log at INFO and are hidden unless `MOSS_LOG_LEVEL=info`. A build's last status line is `Built N pages (M skipped) · K problems`, plus ` · J notes` when there are any; `moss: K problems reported above` follows it only when K is not 0, and is the line to grep for. A build that finds nothing changed since the last one prints `Unchanged since the last build.` and no problems; `moss build --strict` renders every page and reports them. `moss list [--json]` is the inventory of what actually got published — url, kind, date (an event page with `start:` and no `date:` shows its start day), and the LANG column that confirms a new language tree registered; in `--json`, `translations` lists where a page's versions in other languages publish, so rows that are one piece can be grouped. Use `moss rename <old> <new>` for renames: it rewrites every `[[wikilink]]` and `[text](link)` project-wide, which hand-editing will not.

**A site in cloud storage.** A folder in Google Drive, iCloud Drive, Dropbox or OneDrive can hold files that are only in the cloud. `moss build` waits for them while they keep arriving, and exits 1 when the provider has stopped delivering, naming it and saying what to open. `moss fetch <folder>` downloads every cloud-only file in the folder and writes nothing there, so a tool that copies the folder (rsync, a backup) does not block on each file; it exits 1 the same way. It leaves moss's own cache (`.moss/cache/`) in the cloud, since a build downloads what it needs again, so exclude that from a copy.

**Before a restructure, save a version.** Moving pages, rewriting the theme, or deleting sections is safer with a named snapshot first: `moss versions --save "before restructuring the nav"`. Both `--save` and `--restore` read the files currently on disk without running a build, so versions work before the site has ever been built. `moss versions [--json]` lists what's saved, newest first — every landed publish gets one automatically, `--save` adds one on demand. `moss versions <path> --restore --at <id> [--copy]` brings back one page (`--copy` writes it alongside the current file instead of overwriting it); `moss versions --restore --at <id> --yes` brings back the whole site (`--yes` is required, since it can move pages added since that version to the Trash). A restore saves its own version of the current state first, so a restore is itself undoable the same way. `<id>` is a version's id from the timeline (or an unambiguous prefix), and `--json` includes it. This history lives in `.moss/history/` inside the site folder itself, gitignored and not part of the published output — being inside the folder, it travels along with whatever sync the site already uses, the same as `.moss/config.toml`. To try a restructure on a copy instead, copy the folder without `.moss/identity/`, `.moss/data/`, `.moss/state.toml` and `.moss/build.nosync/`: the site's identity and publish record stay with the original, and `moss publish <copy> --dry-run` on the copy reports that it has no site and that a real deploy would create a new signing key and be refused until `moss env` names an environment.

**Version control.** Commit `.moss/config.toml`, `.moss/theme/`, `.moss/redirects.json` and `.moss/AGENTS.md`, and any assets or plugins folder there, with the site; moss's own `.moss/.gitignore` keeps identity, data, caches, history and build output out. A root `.gitignore` rule `.moss/*` (an older GitHub Pages deploy wrote it with `!.moss/site/`) hides those too, and `.moss/` cannot be undone by `!` lines at all: use `.moss/*` followed by a `!` line for each of those (the build prints the exact lines), and never delete the rule outright.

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
  matches the filename's derived title character for character. A body
  that opens with a `# Heading` whose text is the title is the page's one
  title, and moss adds none above it; so is the first `# Heading` of a
  `:::grid` at the top of the body, when its text is the title. A `:::hero`
  at the top (its picture an embed on its own line, first in the block)
  that holds words takes the title's place: a `# Heading` in it
  is the page's title, and without one the title is kept for screen readers
  only. A wide picture (wider than tall, at least 1200 pixels) alone above
  the page's only `# Heading` is that page's banner with no fence: write the
  picture, then the title. A logo, a portrait or a smaller picture stays in
  the column with its caption, and so does one with a width word (`|body`),
  a caption line under it or a second `# Heading` on the page. A page in the
  navigation takes any `# Heading` it opens with as its title, after a
  leading picture too. Anywhere else the page shows its
  title above the body, so a heading whose text differs follows it.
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

## Pages stay plain

The page holds every choice its writer makes: what groups together, how many sit in a row, their order, where a divider falls, which picture, the headings. Write those in Markdown and in moss's shortcodes with their documented options (`moss describe --json` lists them under `shortcodes`). A fact about the page goes in its frontmatter, where the theme reads it. The theme decides how that structure looks: type, colour, spacing, and how a cell that holds a picture and words arranges itself. It works through rules on the markup moss writes, the hooks `moss describe` documents, and site-wide tokens.

So a page carries nothing that only one stylesheet understands: no `::: {.team}` fence, no `{.class}` after text, a heading or a picture (moss prints those as text), no `<div class="…">`, no attribute of your own on a fence. And a theme rule never picks a layout by a page's address, a folder's name or one page's content (`body[data-path="/team/"]`, `body[data-section="work"]`, `img[alt*="Director"]`): the writer cannot see that choice in the page, and it breaks without a warning when the page is renamed or the theme changes. `body[data-page="home"]` is fine, since every site has a front page. A divider is Markdown's own `---`; a theme that wants a different mark styles `hr` once, for every page.

A choice the writer would want that Markdown and the shortcodes cannot say is a gap in moss, not something to patch in the page or the theme. It is closed with a general option that moss documents and `moss describe --json` lists, never with a class.

Reach for the plainest form that says it: Markdown first, then a wikilink or an embed, then a callout, and a fence last, for a layout words cannot state, such as words beside a picture (`:::grid 2`, or `:::grid 2 1:2`) or a sideways strip of pictures (`:::grid 3 {scroll}`). Questions and answers are headings or folded callouts (`> [!faq]- Question`) before they are an `::: {accordion}`, which adds only that one opens at a time. A footer's columns are the headings in `footer.md`, not grids. A link target needs no heading of its own: a block id names the block itself, so a paragraph or list item that ends in ` ^mission` gets `id="mission"`, and a line that is only `^mission` after a list, quote, callout or table names that whole block; a heading with the same id keeps it (authoring: "Before styling: where a fact lives"). A one-line lede under the title is `subtitle:`; a paragraph-long one is a title-less `> [!abstract]` callout, which moss draws without a label, not a `>` quote, which says someone else said it.

The theme styles a block by what it is, never by where it sits or what else is on the page: the lede is `.callout[data-type="abstract"]`, not the quote on the page that also has a logo gallery. A kind of page the site adds again and again (posts, events, news) gets a template whose `_template_folder` names its folder, so each new one starts the same way (`moss guide authoring Templates`).

The test, for every page: reading only its `.md` file, could the writer predict the layout and change it? Does the page still make sense under another theme?

**Worked example: a lab's team page.** People sit in rows by role, the director in a row alone, each photo beside its person's name and bio. Written against the page's address, the layout lived only in the stylesheet, and the writer could not see why two people shared a row:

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

`moss doctor --surface` names, with its line, each thing in a page that breaks this: a classed div (`::: {.eyebrow}`), even on one page, a `{.class}` written after text, a heading or a picture, and a raw HTML block, which the theme and the editor cannot reach. It exits 1 when it finds any of these, or a theme rule that styles nothing or styles a block by its place among the page's blocks, a selector keyed on a page address or a class the theme invents, so a script or a hook can hold a site to plain pages. Bare `moss doctor` builds the site and runs this with the math, simplify and templates checks in one report (`--json` prints it as one object), and each finding names the guide section it enforces; `moss doctor --templates` names a folder of dated pages with no template, without failing; `moss doctor --simplify` names a setting that changes nothing in the build, a value every page of a folder repeats that `cascade:` can hold once, and a setting equal to its default, each as a line to delete or move.

## Style a building block once

moss draws a card, a list and a divider the same way wherever they appear: a folder's listing, a folder embedded in a page, a grid. Each card says its shape (`data-shape="grid"`, `"list"` or `"minimal"`), and each part has one class (`.moss-card-title`, `.moss-card-body`, `.moss-card-meta`, `.moss-card-cover`). Write the theme's rules on those, so that one rule reaches every page that shows the block.

- Select a block by its own class and attributes, never by what it sits in. `.moss-card[data-shape=list] .moss-card-title` reaches every list card; `.moss-cards[data-layout=list] .moss-card-title` misses the same card in an embed or a grid. `moss doctor --surface` names a card rule that reaches only some of its cards. The same holds for room made for a part: put it on the card that has the part, `.moss-card:has(.moss-card-meta) { grid-template-columns: … }`, so a row without a date gets no empty column, and draw nothing in place of a missing part: no placeholder image, icon or tile.
- When the theme styles an element, it draws all of it. moss's own decoration of that element steps aside: a `---` is drawn as moss's three dots until the theme styles `hr`, and a card keeps moss's fill, cover band, ink and hover lift until the theme styles `.moss-card`. Any rule whose selector ends at the element counts, one that only sets a margin or styles a variant (`.moss-card[data-when=past]`) included, so that rule must also give the element what it should still show: a line or a mark for the divider, a hover and focus state for the card.
- Before handing the theme over, build a page that shows the same block through each route the site uses (a listing, a folder embed, a grid, a link card) and compare them side by side.
- A `:hover` rule that changes how a link or a card reads also names `:focus-visible` in its selector list, so that a keyboard reader sees the same change. Check each hit of `grep -n ':hover' .moss/theme/*.css`.
- A rule that stands in for something moss lacks says in its comment which moss version ends it, and is deleted when `min_moss_version` reaches that version. Check each hit of `grep -n -i 'shim\|stand-in' .moss/theme/*.css` against `min_moss_version`.

## Where you may write

Outside `.moss/`, paths are the author's by default; inside `.moss/`, paths are moss's by default. `moss describe --json` is the authoritative list of exceptions under `.paths`: write paths marked `author`, and leave paths marked `moss` to the command in `changed_by` (`null` for output moss regenerates). The theme, assets, templates, settings and this site's own notes for agents are authoring surfaces. Build output, version history, publish records and the site's keys belong to moss; a hand edit there is overwritten or breaks publishing.

Never hand-apply a rewrite `moss migrate` offers: run it, so it saves a version first. Never lower `min_moss_version` or `schema_version`. Never add a class to pages to make a theme rule match again.

## Hard rules

- Show a destination once. What the home page already shows (a set of listings, a map) is not also a nav item, and a nav item's page is not repeated on the home page; the same holds for a footer link that repeats the nav.
- No class or attribute of your own in a page, as `::: {.class}` or as
  `<div class="...">`: the layout is in Markdown and moss's shortcodes ("Pages
  stay plain"). Literal HTML earns its place only for semantics markdown cannot
  express — a `<nav>` or `<section>` landmark with an `aria-label`. Say so, in a
  comment, at the point of use. A hook that tells your own script which drawing
  goes here is the one exception, since it names content, not a layout: write
  it as `::: {fig=teapot}` (which emits `data-fig="teapot"`), or as a raw
  `<svg data-figure="…">`/`<canvas>` where the element itself is the drawing.
  Drawings and your own JavaScript: `moss guide authoring`.
- Words live in the page's HTML, readable with JavaScript off; a script never supplies text. See "Pages read without JavaScript" in `moss guide authoring`.
- Never write inline `style="..."` — put the rule in `.moss/theme/style.css`.
- Leave the author's words as they wrote them: change layout, styling and structure around their sentences, never the sentences, unless they ask.
- To change how something looks, edit the stylesheet rule that already styles it; do not add a second rule after it that overrides it. Two rules fighting over one element leave the next reader guessing which one wins.
- A button that sends or waits changes the moment it is pressed and shows moss's loading state until the answer comes; a form the theme writes itself uses moss's button for it. See `moss guide authoring`, "A press answers at once".
- A refused press says why: each missing field's reason beside it, focus on the first, the status line naming the rest; never a disabled button or the browser's bubble alone. A form a theme or plugin draws adds `data-moss-check`. See `moss guide authoring`, "A refused press says why".
- Images and media use the standard form: `![](photo.jpg)`, written as a path relative to the page (or its bare name when it is in `assets/`). Wikilinks (`![[photo.jpg]]`) work too and find the file by name. Either way moss resolves the file, so never write a site-absolute or `https://` address for a file in the folder.
- Links to pages keep the form you wrote: a relative path or a wikilink, which moss resolves to each page's own relative address. Never rewrite them as site-absolute or `https://` addresses, and select a body link by that relative form (`principles/`, `../about/`), not by a leading slash. Links in slot files such as `footer.md` build site-absolute (`/collections/`).
- A deck (standfirst) is a `> blockquote` as the first thing in the body. moss
  injects the title itself, so the deck sits directly under it — do not write a
  `# Title` above the blockquote to position it.
- Repeated blocks become a partial, transcluded with `![[partial-name]]`; give the file `partial: true` so it is not also published as a page.
- In `footer.md`, each heading starts a column: the heading and what follows it, up to the next heading of the same or higher level, become one `<section>`, and the default theme lays the sections side by side. A `footer.md` with no headings stays one flow of paragraphs. See `moss guide authoring`.
- Frontmatter is for metadata and declared controls, never prose. Some of those
  controls *are* visual — layout, cover, children rendering, content width — so
  check `.frontmatter[]` before reaching for CSS to do something a declared
  field already does.

These are the essentials. Everything else is in the binary you are already
running: `moss describe --json` for any name, `moss guide --list` for the rest.
Prefer both over anything you remember, and over any documentation URL — you are likely
offline, and a URL is a second source of truth that goes stale between
releases, which is the whole reason `describe` exists. For the full styling
model (dark mode, quiet chrome, `@layer` rules), see
`moss guide authoring`.

## Harvest, don't unilaterally invent

If a pattern recurs across pages, tell the human — don't canonicalize a new
class yourself. Site-local classes with clear CSS are fine; minting a
contract-shaped name from one site's habit is not.
