---
name: moss
description: Author, style, extend, or migrate a moss static site the canonical way. Use when changing a site's theme, style, or CSS — colors, palette, typography, fonts, dark mode, spacing, layout — when writing or restructuring its content, when building a moss plugin, or when converting an existing website into a moss project, faithfully or as a redesign. Applies in any folder containing .moss/.
uid: "87da8da7"
---

# Working in moss

moss turns a folder of markdown into a portable, semantic website. Keep three
things legible forever: the **prose** (`.md` files), the **visual voice**
(`.moss/theme/`), and the **shipped HTML**. If any becomes illegible, you have
failed the user. Prefer the cheapest representation that works: prose over
markup, markup over code, shared rules over duplicated ones.

**Personalize, don't generate.** Find the closest existing pattern and adapt
it. Generation from scratch scatters one-off HTML and gradient-soup themes;
both erode legibility.

**Never ship less than the design needs.** moss has a low floor and a high ceiling: the simple parts of a site are plain markdown and folders, and anything a hand-built site can put on the web a moss site can put there too. When markdown cannot say something — an interactive drawing, a scroll-driven scene, a custom component — keep the words in markdown and take an escape hatch for the rest: raw `<svg>` or `<canvas>` in a partial, `.moss/theme/script.js`, a plugin. Do not cut the design down to what is easy in markdown. If moss blocks something the web can do, or forces a workaround, tell the user it is a moss gap and name the reproduction, rather than quietly shipping less.

## Start from a blank folder

1. Create a folder. Its name becomes the site title — choose it deliberately.
2. Add `.md` files (see naming convention below and the example in
   `moss guide example`).
3. `moss build <folder>` — auto-creates `.moss/` on first run. No init step.
   No wizard.
4. `moss preview <folder>` — opens the live preview in moss desktop for you to watch. An agent has no display: use `moss build --serve` below instead.
5. For every kind of page the owner will keep adding (an event, a news item, a work), add a template in `.moss/templates/` that names its folder, so a new page lands in the right place and shows in every listing without another file being edited: `moss guide authoring`, Templates.

**Set the site's language.** Write `[site]` / `lang = "de"` in `.moss/config.toml` (or whichever of `en`, `de`, `zh-hans`, `zh-hant` the site is written in) before anything else on a site that is not English. Once set, it holds on every page, however much of another language a page contains; only a page's own `lang:`, a folder index's `lang:`, a language folder (`en/`) or a filename suffix (`about.en.md`) says otherwise. Without `lang`, moss guesses each folder's language from its text, for English and Chinese (Simplified and Traditional) only, so a German site is built as English: `<html lang="en">`, English dates ("Thursday") and English interface strings. `moss list` shows the language each page was built as. Details: `moss guide authoring`, "Multilingual sites".

**Headless / agent self-check:** `moss build <folder> --serve` builds and
serves, printing the URL it bound — read that, do not assume a port. (8080 is
only the first one tried; a foreign dev server holding it means moss lands
elsewhere, and a hardcoded `localhost:8080` would audit someone else's site.)
Inspect built HTML in the folder `moss build <folder> --json` names as `output`;
the `.css` files under its `_moss/` are minified build output — use
`moss describe --css <selector>` instead of reading them.

**Check your work.** `moss build` exits 0 even when it reported problems; add `--strict` to make warnings fail the build. `--strict` fails on problems, which the author can fix in the folder; notes are advice and never fail it. A problem prints as `[WARN]` and counts; a note prints as `[NOTE]` (a dead root-relative link is one, since a proxy may serve the path; so is a file the build left out because it is still downloading from cloud storage, or a suspended process); environment, timing and cache notes log at INFO and are hidden unless `MOSS_LOG_LEVEL=info`. A build's last status line is `Built N pages (M skipped) · K problems`, plus ` · J notes` when there are any; `moss: K problems reported above` follows it only when K is not 0, and is the line to grep for. A build that finds nothing changed since the last one prints `Unchanged since the last build.` and no problems; `moss build --strict` renders every page and reports them. `moss list [--json]` is the inventory of what actually got published — url, kind, date (an event page with `start:` and no `date:` shows its start day), and the LANG column that confirms a new language tree registered; in `--json`, `translations` lists where a page's versions in other languages publish, so rows that are one piece can be grouped. Use `moss rename <old> <new>` for renames: it rewrites every `[[wikilink]]` and `[text](link)` project-wide, which hand-editing will not.

**A site in cloud storage.** A folder in Google Drive, iCloud Drive, Dropbox or OneDrive can hold files that are only in the cloud. `moss build` waits for them while they keep arriving, and exits 1 when the provider has stopped delivering, naming it and saying what to open. `moss fetch <folder>` downloads every cloud-only file in the folder and writes nothing there, so a tool that copies the folder (rsync, a backup) does not block on each file; it exits 1 the same way. It leaves moss's own cache (`.moss/cache/`) in the cloud, since a build downloads what it needs again, so exclude that from a copy.

**Before a restructure, save a version.** Moving pages, rewriting the theme, or deleting sections is safer with a named snapshot first: `moss history --save "before restructuring the nav"`. Both `--save` and `--restore` read the files currently on disk without running a build, so versions work before the site has ever been built. `moss history [--json]` lists what's saved, newest first — every landed publish gets one automatically, `--save` adds one on demand. `moss history <path> --restore --at <id> [--copy]` brings back one page (`--copy` writes it alongside the current file instead of overwriting it); `moss history --restore --at <id> --yes` brings back the whole site (`--yes` is required, since it can move pages added since that version to the Trash). A restore saves its own version of the current state first, so a restore is itself undoable the same way. `<id>` is a version's id from the timeline (or an unambiguous prefix), and `--json` includes it. This history lives in `.moss/history/` inside the site folder itself, gitignored and not part of the published output — being inside the folder, it travels along with whatever sync the site already uses, the same as `.moss/config.toml`. To try a restructure on a copy instead, copy the folder without `.moss/identity/`, `.moss/data/`, `.moss/state.toml` and `.moss/build.nosync/`: the site's identity and publish record stay with the original, and `moss deploy <copy> --dry-run` on the copy reports that it has no site and that a real deploy would create a new signing key and be refused until `moss env` names an environment.

**Version control.** Commit `.moss/config.toml`, `.moss/theme/`, `.moss/redirects.json` and `.moss/AGENTS.md`, and any assets or plugins folder there, with the site; moss's own `.moss/.gitignore` keeps identity, data, caches, history and build output out. A root `.gitignore` rule `.moss/*` (an older GitHub Pages deploy wrote it with `!.moss/site/`) hides those too, and `.moss/` cannot be undone by `!` lines at all: use `.moss/*` followed by a `!` line for each of those (the build prints the exact lines), and never delete the rule outright.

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

## Canonical project shape and naming convention

- **A folder is a site (or a section); its name is the title.** Name the
  folder as you want the title to appear — moss does not case it for you.
  Add `logo:` on a home page (the site root's, or a language edition's own)
  to put a mark before that name in the nav — on every page, every
  language; `logo:` anywhere else in the site is read by nothing.
- **A grouping a folder can hold is a folder.** A research stream, a series or a section is a folder with its pages inside, and its `color:` and `cover:` on the folder's `index.md`. A page in two groups lives in one folder and is listed in the other with `also_in:`. Declare a term kind only for what folders cannot say, such as the people named across many folders.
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
  at the top that holds words takes the title's place: a `# Heading` in it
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

## A collection from a spreadsheet

For a folder of items with a metadata file (pictures plus a CSV, as an archive or library hands it over). Never edit the CSV, the pictures or the source note; a script that writes pages runs from outside the site folder, since every file left in the folder is published.

1. **One page per row**, in a folder of its own (`photographs/<slug>.md`). Its body is one picture line embedding the file where it already is: `![Title|](../images/x.jpg)` (the trailing `|` keeps the title as alt text without repeating it as a caption).
2. **Every other column into frontmatter**, header unchanged as the key, value exactly as the CSV has it. A name for readers goes in the field's `label`, never in the key. Prefix a header that is a moss key with another meaning (`url` becomes `source_url`; `moss describe --json | jq '.frontmatter'` lists them).
3. **Dates.** `date:` must be a calendar date (`1938`, `1938-05`, `1938-05-18`). If any row's date is not, put every row's value, as written, in one declared text field (`catalogue_date`).
4. **Facts.** In `.moss/config.toml`, declare each column a visitor should see as a field with `place = "facts"`: every column whose values differ between rows, the identifiers, and the rights statement (even when every row has the same one; a collection for the general public shows it as the picture's one-line credit instead). Leave out the columns already used elsewhere: the file column is the picture line, and the title column is the page's `title:`.
5. **Credit and link back.** Declare the item-link column `type = "url"` with `text = "<the credit line the source asks for>"`.
6. **The creator, once.** If one creator made every item, set `author:` in `cascade:` on the items folder's home page (each page is cited to them) and show the name with a declared field set in the same `cascade:` (`photographer`, `place = "facts"`). `[site] author` is this edition's maker, not the items' creator.
7. **Citable, when its readers cite.** For a catalogue that researchers will cite, set `archival = true` under `[site]`: every page shows its edition and a citation, and the source travels with the site. For a collection made for the general public, an exhibition rather than a catalogue, leave it off: an edition line and a citation on every page serve a citing scholar, not a visitor (`moss guide import-and-redesign`, step 4: every element earns its place for its audience). (2026-11-05: a public-domain exhibition built from this recipe showed an edition line, a citation and a licence paragraph on every page, and its owner asked whether a visitor cared; none of it served one.) The site's name is the home page's `title:`; `moss describe --json | jq .site_settings` lists every `[site]` setting. Until the site has an address, the build prints one note that citations name no address; leave it, since it clears once `[site] url` is set to an https address.
8. **Browse.** Make the browse column a term kind (`[terms.boroughs] fields = ["borough"]`, with `count = "{n} photograph|{n} photographs"` so its cards name what they count): every value gets its own page (`/boroughs/brooklyn/`) listing its items. The home page is the way in, not the whole collection: a sentence on what the collection is, a few highlights, and the index. For the highlights, choose 3 to 9 items as a `:::grid {collage}`, one from each value where you can and the best known as the lead, each cell a picture linking to its page with its credit on the next line, title in bold, and a `+++` line between cells:

   ```
   :::grid {collage}
   [![Flatiron building|contain](images/flatiron.jpg)](/photographs/flatiron/)
   *__Flatiron building__ · Manhattan*
   +++
   [![Brooklyn Bridge|contain](images/bridge.jpg)](/photographs/bridge/)
   *__Brooklyn Bridge__ · Brooklyn*
   :::
   ```

   Each index card below already shows one picture of its value as its cover, so pick highlights the cards do not show (build once and look). Say in your report which you chose and why. Then embed the index once, `![[/boroughs/|style:grid]]`, and set `children: false` (otherwise every item is listed again below) and `content_width: wide`. Never list every item on the home page. Since the home page already shows the boroughs, leave the kind out of the nav: no `nav = true`.
9. **Pictures whole.** For prints that must not be cropped, set `--moss-card-cover-ratio: auto` in `.moss/theme/style.css` under `:root`: each card's cover takes its own picture's shape, uncropped, and the titles of a grid row still line up. It is for pictures: a video or an embedded page has no shape of its own until it loads, so give a listing of those a ratio. For one uniform box instead, keep an `aspect-ratio` value (the default is `4 / 3`, upright prints suit `4 / 5`) and set `--moss-card-cover-fit: contain`, which shows the whole picture inside the box with bands where the shapes differ. Give the pictures folder an `index.md` with `listed: false`. Each card with a picture cover also carries that picture's width over its height as `--item-cover-ratio` in its `style` (`3 / 2`), so a theme can size by it with no script: a row of covers at one height and their own widths is `.moss-cards { display: flex; }` with `.moss-card { display: block; flex: calc(var(--item-cover-ratio, 1)) 1 0; min-inline-size: 0; }`. The `display: block` is needed whenever a theme lays `.moss-cards` out as anything but moss's grid, because a card's cover and text are rows of that grid and collapse without it.
10. **The source note** becomes a page by adding frontmatter above its unchanged text.
11. `moss build --strict`, then read every warning and note.

## A look taken from the person's own material

A site built without a source of its own comes out as the generic template: a centred hero over a gradient, three feature cards with icons, rounded cards with soft shadows everywhere, a purple-blue palette, one sans serif (usually Inter) for everything, a stock "Get started" button, emoji as bullets. Choose the look before writing any CSS, and take it from the person.

1. Gather their material first: their own words and how they write them, their photographs, drawings and objects, the things they make, their old site, their logo and colour. Look at the pictures themselves, not at descriptions of them.
2. Choose one specific direction and write it in a sentence with its reason: "a printed programme, set in a serif, because they run a theatre and their posters are typeset". If the sentence would fit any other person, it is not a direction yet.
3. Take the parts from the material: type from their lettering or the tone of their words, the palette from their own pictures (two or three colours sampled from them, one of them the accent), the layout from how their own work is arranged. Their strongest picture or sentence carries the first screen at full size, instead of a stock hero.
4. Express it in moss's own terms: `--moss-*` tokens first, then selectors on moss's markup (`moss describe --css <selector>`), never a class the page or theme invents, and the pages stay plain markdown. A look that needs HTML in the pages is the wrong look or a gap in moss to report.
5. Check the result against the person. Would someone who knows them recognise the site as theirs with the name covered? Then name every part of the first screen and one inner page that could sit unchanged on another person's site, and replace or delete it. Keep what they already have when it is good (a logo, a colour, a way of setting dates).

## Styling: the one-sentence model

Edit `.moss/theme/style.css`: override any `--moss-*` token in `:root {}` (light)
and `:root[data-theme="dark"] {}` (dark), then write ordinary CSS selectors for
the rest. No `!important`, no `@layer`.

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

## Before styling: where a fact lives

A fact is a field, and moss places it. Before writing CSS, a classed div or HTML for something a page states (a date, a credit, a place, a role, a label), stop at the first of these that holds:

1. It is a fact about this page: declare a field with a `place` in `.moss/config.toml` (`moss guide authoring`, Declared fields), and write the value in frontmatter.
2. Every page in a folder shares the value: write it once in `cascade:` on the folder's home page; a page's own value wins, then the nearest folder's.
3. Several facts read as one line: a group field, `type = "group"` with `of = [...]`, draws the parts that have a value, in order.
4. A picture needs its crop or framing: display words on the embed, `![[photo.jpg|focus:30%,20%]]` keeps that point in view, `|contain` shows it whole (`moss guide authoring`, images).
5. A section a link must reach: a heading's own words already give a clean id (`## Opening hours` is `#opening-hours`, punctuation dropped); add `{#hours}` only to give it a different name, linked as `[[Page#hours]]`.

Only then style it, with the rungs below. Never write `{.class}` on an image, link or inline span: other markdown tools print it as text.

## The four styling rungs

The pages are what the site's owner keeps editing, so keep them plain. Of two routes to the same design, take the one that leaves less markup in the pages: a convention or a selector over a shortcode, a shortcode over HTML. Every `:::` fence, `{.class}`, `{#id}`, definition list (`: ` lines) or HTML block in a page is something the owner must keep intact on every edit and that other markdown tools show as clutter. When a design is done, list what the pages still carry (`grep -rn --include='*.md' --exclude-dir='.*' '^:::\|^: \|{[.#]' .`) and keep each one only if no field, convention or selector could replace it; `moss guide authoring`, "Style by what the content is", shows the selectors that replace buttons, fact tables and section anchors.

When a design call needs a visual treatment, stop at the first rung that reaches it:

1. **Token override.** Set `--moss-*` tokens in `:root {}`. Run
   `moss describe --json` for every current token name, its light value, and its
   `dark_value`. To keep nav/buttons neutral, set
   `--moss-color-ui-accent: var(--moss-color-text)`; to accent links in prose
   at rest, set `--moss-link-color` (and `--moss-link-hover-color`).
2. **Selector on semantic HTML.** Target the existing semantic structure (a
   heading, a blockquote, a list) with a plain CSS rule. No new markup. Select
   by what an element holds or where it sits (`:has()`, `~`) before adding a
   class: `moss guide authoring`, "Style by what the content is", has checked
   selectors for bands, columns, cards and anchors.
3. **A declared field with a `place`, or a shortcode option.** First ask
   whether the content is a fact about the page (a year, a count, a role, a
   place). If it is, declare it as a field and give it a `place` (see `moss guide authoring`, Declared fields),
   so moss draws it from frontmatter instead of a block repeated on every page.
   If it is a choice about the page's shape (how many per row, which column is
   wider, a band across the window), write it with the shortcode and option that
   say it (`:::grid 3`, `:::grid 2 1:2`, `{screen}`). If neither reaches it, it
   is a gap in moss (see "Pages stay plain"), not a place for `::: {.your-class}`.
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

Never write `@layer` in your `.moss/theme/style.css` — moss handles cascade order
for you. Never write `!important`.

For shortcodes and partials (content reuse, not styling tiers), see
`moss guide authoring`.

For a quotation and its source, and for footnotes that move into the margin on a wide window, see `moss guide authoring`, "Quotations and their sources" and "Footnotes and margin notes".

## Pages stay plain

The page holds every choice its writer makes: what groups together, how many sit in a row, their order, where a divider falls, which picture, the headings. Write those in Markdown and in moss's shortcodes with their documented options (`moss describe --json` lists them under `shortcodes`). A fact about the page goes in its frontmatter, where the theme reads it. The theme decides how that structure looks: type, colour, spacing, and how a cell that holds a picture and words arranges itself. It works through rules on the markup moss writes, the hooks `moss describe` documents, and site-wide tokens.

So a page carries nothing that only one stylesheet understands: no `::: {.team}` fence, no `{.class}` after text, a heading or a picture (moss prints those as text), no `<div class="…">`, no attribute of your own on a fence. And a theme rule never picks a layout by a page's address, a folder's name or one page's content (`body[data-path="/team/"]`, `body[data-section="work"]`, `img[alt*="Director"]`): the writer cannot see that choice in the page, and it breaks without a warning when the page is renamed or the theme changes. `body[data-page="home"]` is fine, since every site has a front page. A divider is Markdown's own `---`; a theme that wants a different mark styles `hr` once, for every page.

A choice the writer would want that Markdown and the shortcodes cannot say is a gap in moss, not something to patch in the page or the theme. It is closed with a general option that moss documents and `moss describe --json` lists, never with a class.

The test, for every page: reading only its `.md` file, could the writer predict the layout and change it? Does the page still make sense under another theme?

**Worked example: a lab's team page.** People sit in rows by role, the director in a row alone, each photo beside its person's name and bio. Written against the page's address, the layout lived only in the stylesheet, and the writer could not see why two people shared a row:

```css
body[data-path="/team/"] main > article { display: grid; grid-template-columns: 1fr 1fr; }
body[data-path="/team/"] .moss-grid:has(img[alt*="Director"]) { grid-column: 1 / -1; }
```

Written plainly, the page says it: one `:::grid` per role, its number the people per row, one person per cell.

```markdown
## Postdoctoral researchers

:::grid 2
![Portrait of Ana Ruiz|](ana.jpg)

### Ana Ruiz
Ana studies how rivers carry carbon to the sea.
+++
![Portrait of Ben Okafor|](ben.jpg)

### Ben Okafor
Ben builds the lab's field sensors.
:::
```

Changing `2` to `3` puts three in a row, a new cell adds a person, and the director's row is a `:::grid 1`. The theme keeps one rule for any cell that opens with a picture and has words after it, so it serves every page with that shape and names none:

```css
/* A cell that opens with a picture and has words after it: picture beside the words. */
.moss-grid-card:has(> p:first-child > picture):has(> :nth-child(2)) {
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
```

`moss doctor --surface` names, with its line, each thing in a page that breaks this: a classed div (`::: {.eyebrow}`), even on one page, a `{.class}` written after text, a heading or a picture, and a raw HTML block, which the theme and the editor cannot reach. It exits 1 when it finds any of these, or a theme rule that styles nothing or styles a block by its place among the page's blocks, a selector keyed on a page address or a class the theme invents, so a script or a hook can hold a site to plain pages. A classed div counts only once three pages carry it; `moss doctor --surface --all` reports one on any page, and is the check that holds a site to no classes at all.

## Keep the theme stylesheet readable

`.moss/theme/style.css` is read and edited by the person who owns the site long after you finish, so write it for them. Before handing it over, simplify and consolidate:

- Delete rules that restate a moss default or repeat another rule.
- Delete rules that match nothing (`moss doctor --surface` names them) only after a build that has every kind of content the site will carry, an upcoming and a past event included: a listing filtered by date or by drafts is empty on some days, and the rules for its entries match nothing on those days, and a rule for an empty listing matches nothing on the days it has entries. Doctor lists rules that name a listing's markup apart from the dead ones for that reason.
- Fold a value that appears more than twice (a colour, a gap, a width) into a `--moss-*` override or a custom property of your own in `:root {}`.
- Merge rules that differ in one property into one selector list; prefer one rule per component over the same selector reopened in several places.
- Group the file by what it styles: tokens first, then page-wide type and layout, then one block per component, then page-specific blocks, with each block's responsive and dark-mode overrides right after it.
- Head each group with a one-line comment, and comment a rule only for the reason the CSS cannot show (why this offset, which default it displaces). No commented-out code, no history.

A `---` is drawn as moss's three dots until the theme styles `hr`. Any rule whose selector ends at an `hr` counts, one that only sets its margin included, and from then on the theme draws the divider itself, so that rule must also give it a line or a mark.

A stylesheet that is longer than the design needs is a defect even when it renders correctly: build before and after and compare the pages.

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
- A button that sends or waits changes the moment it is pressed and shows moss's loading state until the answer comes; a form the theme writes itself uses moss's button for it. See `moss guide authoring`, "A press answers at once".
- Images and media use the standard form: `![](photo.jpg)`, written as a path relative to the page. Wikilinks (`![[photo.jpg]]`) work too and find the file by name. Either way moss resolves the file, so never write a site-absolute or `https://` address for a file in the folder.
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

## What are you doing?

- **Starting a new site** → read `moss guide example`
  for the canonical folder shape and file content to copy.
- **Authoring or styling a site** → read `moss guide authoring` (hero, gallery, captions, definition lists and listings are there too).
- **Building a plugin** (deploy, syndicate, comments — anything needing the
  network or an external API) → read `moss guide plugins`.
- **Converting an existing site** (a URL, or local files) into moss → read
  `moss guide importing`.
- **Importing an existing site and redesigning it**, so the moss site looks better than the original while the folder stays easy to edit → read `moss guide import-and-redesign`.
- **Debugging a build, plugin, or shortcode** → read
  `moss guide debugging`.
- **Reviewing or hiding a site's comments (spam) before publishing** → read
  `moss guide comments`.
- **Building a site in more than one language** →
  `moss guide authoring`, Multilingual sites.
- **Editing in a browser, from another device, or with moss on a server** → read `moss guide editing`.
- **Putting the site online** → Publishing below. moss publishes to mosspub.com, to other built-in targets, or anywhere a deploy plugin reaches.

## Publishing

- **First publish (mosspub.com hosting, provided by Symbiosis Lab):** `moss env production <folder>` (or
  `staging`) **then** `moss deploy <folder> --site-id=<name>` → publishes to
  `<name>.mosspub.com`. The order matters: without a prior explicit `moss env`,
  `deploy` will not register a site, and `--site-id` alone silently does
  nothing. The hosting service can also refuse a new site with a site limit, including a limit of 0 when it is taking no new sites.
- **Refused as "<folder> isn't signed in to <address>":** the folder's key is
  not signed in, on a first publish or when the key is gone (a fresh git clone,
  say). `moss deploy <folder> --email <address>` (plus `--site-id=<name>` on a
  first publish) emails a sign-in link, waits up to 15 minutes for it to be
  opened, then publishes. Ask the human which email the site belongs to first.
  Never pass `--email` unasked; it sends a real email.
- **Every publish after the first:** `moss deploy <folder>` — the site id
  already lives in `.moss/state.toml`.
- **Refused because the live site is newer:** `deploy` to mosspub.com hosting
  (`--prebuilt` included) refuses when the site was published from another
  copy of the folder after this copy's last publish. Bring this folder up to
  date with that copy (usually `git pull`) and deploy again. `--overwrite-newer`
  undoes the other publish — use it only when the human says to. A
  `[hooks] deploy` plugin's destination is not checked.
- **Before every real publish, dry-run it:** `moss deploy <folder> --dry-run`
  builds exactly as a deploy builds (the build may use the network as any
  build does: plugins the flags allow, link previews from third-party sites), prints the pages added, edited and deleted and
  the addresses that would go offline, and stops. It uploads nothing and
  records nothing, and exits 1 where a deploy would be refused by the checks it
  ran. It asks the server once, with the read a deploy starts with: whether
  this folder's key may publish its site (`Publishing:` in the text, `owner`
  in `--json`), and whether another copy published since. Not the owner
  refuses, with the `--email` fix; a newer publish from another copy refuses
  unless `--overwrite-newer`; no answer (offline, a skewed clock) says why and
  refuses nothing. The upload itself is not tried, so a passing dry run is not
  a promise the deploy goes ahead.
- **Refused because a page would go offline:** a page the human wrote (a markdown page, an HTML page, a notebook) that the site has served must not vanish unasked. When a build would stop serving one for a reason other than the human deleting its source (its address changed, an HTML page moved to another folder, an old address of a page stopped forwarding), `deploy` and `--dry-run` list each page with its cause and refuse. Generated files and the folder's other files (pictures, stylesheets, scripts, downloads) never hold a publish; a file that was for members and would be open to everyone does. Keep the page working (for a moved page, add the printed `"/old/" = "/new/"` line under `[redirects]` in `.moss/config.toml`; past 20 pages, `moss deploy <folder> --dry-run --json` lists every one, and its `redirects_to_add` holds the lines to paste; in that JSON, `refusal.kind` is one of `unresolved_inputs`, `missing_references`, `drafts_linked`, `links_in_cloud`, `links_in_flight`, `pending_derivations`, `build_unfinished`, `removals`, `stale_content`, `output_collision`, `no_environment`, `foreign_inputs`, `not_owner`, `stale_copy`; a setup failure prints `{"error"}` instead; an `output_path` is a file of the build output, an `address` is what a visitor asks for; with `--prebuilt`, which has no sources, every missing HTML page counts and the refused files are `transfer.removed_output_paths`), or pass `--accept-removals` — only when the human has said to lose those pages. When no page embeds a picture that is still in the folder any more, moss keeps its `.webp` derivative's address as a redirect to the picture by itself, listed under `kept` in the dry run's JSON. An entry of your own for that address in `[redirects]` wins.
- **Custom domain:** `moss domain link <folder> example.com` (`www.example.com`
  works too) links the bare domain and `www`, and for a domain registered elsewhere
  prints the DNS records to type at the registrar: leave MX and other TXT records
  alone. Where the domain's DNS provider supports one-step setup it also prints a
  link (`connect` in `--json`, else null): give it to the human, since only they can
  sign in at their DNS provider to approve it. `moss domain status <folder> example.com` reads live DNS and the
  certificate and says what is left; it exits 0 when live, 3 while waiting, 4 if it
  failed. All three take `--json`. Only a registered domain of two labels is
  supported, not `blog.example.com`. `moss domain list <folder>` shows what is linked.
  Linking records the address as `url` under `[site]` in `.moss/config.toml`; a folder from before `url` existed has `domain` there instead, which is still read, and the two naming different hosts stops the build.
- **Shown inside another site:** mosspub.com hosting lets only the site itself frame its pages. To let another site show it in an `<iframe>`, list that site's origins under `[site]` in `.moss/config.toml`: `embeddable_on = ["https://example.org", "https://www.example.org"]` (`https://` and a host, at most 10), then publish. Removing the key and publishing again takes the permission back. Inside the frame the site's cookies are third-party, so reader sign-in and subscribing do not work there; public pages do.
- **Handing a site to another account:** `moss site transfer <folder> --to <email>` mails that address one link; accepting it moves the site to their account (its address, files, subscribers and history stay), and this folder's key can no longer publish it. When this same folder should keep publishing as the new owner, add `--keep-publishing`: the receiver can then also take this folder's key, on its own button, and the folder publishes as them from then on; it is refused when the key has also published another site of the sender's. Run it with `--dry-run` first; `--cancel` withdraws a pending transfer. A site billed through Stripe, or with a domain bought through moss linked, is refused. Ask the human for the address first: it sends a real email.
- **The site's records come home:** every publish, and `moss data pull <folder>` at any time, copies what the hosted site collected into `.moss/data/`: subscribers and their consent (`email/events.jsonl`), form entries (`forms/<scope>.csv`), comments with commenters' emails (`social/comment.jsonl`), bookings (`booking/bookings.jsonl`) and analytics (`events.jsonl`). These files hold your contacts' details and travel wherever you share the folder; they are never published.
- **Site built by another generator:** `moss deploy <folder> --prebuilt=_site`
  skips `moss build` and uploads that directory as-is.
- **Any other host:** set the site's address under `[site]` in `.moss/config.toml` (`url = "https://example.com/"`; `--site-url=` overrides it for one build), run `moss build <folder> --json`, then upload the folder it names as `output` yourself, after deleting the pages marked `draft: true`, which are built there for the preview (`moss list` shows which they are). The address is required there because canonical URLs, `og:image`, the sitemap, and RSS are all absolute and otherwise derive from mosspub.com deployment state, which any other host never sets. A site served under a path gives the whole address (`url = "https://example.edu/~alice/"`): the build puts every link, picture, stylesheet and script it ships under `/~alice/`, so the output is uploaded as that folder's contents. A link starting with `/` is a page of this site; a page of another site on the same host (`/~bob/`) is linked by its full address. Flag details: `moss describe --json`.

## Harvest, don't unilaterally invent

If a pattern recurs across pages, tell the human — don't canonicalize a new
class yourself. Site-local classes with clear CSS are fine; minting a
contract-shaped name from one site's habit is not.
