# Section bands, and one default width for a page's blocks

**Status:** In progress. Everything here lives in this repository: the build, the site stylesheet and the guide.

## The problem

Three things a theme cannot do today, all about the frame around a page's content.

1. **No band behind a section.** `## Hours`, two paragraphs, `## Prices`, a list build as flat siblings of `<article>`. No selector covers "this heading and what follows it", so a theme cannot give alternate sections a background or a width. The author has to wrap each section in `:::{.band screen}`, a class fence the theme invents, in every page.
2. **Wide bands cost the margin notes.** `content_width: screen` is the one way to make every top-level grid and band as wide as the window. It also sets the page's column to `full`, and margin notes are off on a `full` page, so a long read with wide bands shows its notes as endnotes.
3. **A site cannot widen its grids by default.** The width rule keys on `data-width`, which only a page's `{wide}` writes. A theme that sets the width in CSS gets the box but not the pictures: the build declared their `sizes` for the text column, so they are drawn enlarged.

## What it is

Two settings, each readable in a page's frontmatter, a folder's `cascade:` and `[site]`.

```toml
[site]
sections = true        # each `##` heading's run is a <section>
block_width = "wide"   # top-level grids and bands: body | wide | page | screen
```

**`sections`.** Every `h2` that is a direct child of the page's `article.container` opens a `<section class="moss-section" data-width="screen">` that runs to the next one. What comes before the first is the lead, a section of its own whenever it holds an element (the title, an opening paragraph), so `section:first-of-type` is the lead when there is one. Nothing deeper cuts: not an `h3`, and not an `h2` inside a list, a quote, a callout, a grid cell or a fenced div, so there are no sections inside a band. Each section is a `screen` band: as wide as the window, its children in the page's text column, as a `:::{.band screen}` div lays out today. A theme then writes `article > section:nth-of-type(even) { background: … }` and the pages stay plain.

The level is fixed because a page's own title is its `#`: the footer's rule (a heading opens a section unless it is deeper than the one already open) would make a page that starts with `# Title` one section.

**`block_width`.** The width a top-level grid or fenced-div band takes when it carries no width word. `content_width: screen` becomes shorthand for `content_width: full` with `block_width: screen`, so its pages build as they do now. A page that wants a reading column, margin notes and wide grids writes `block_width: wide` and leaves `content_width` alone. A page that writes its own `content_width` replaces the site's whole, so a page's `content_width: wide` on a `content_width = "screen"` site widens no blocks, and a page's `content_width: screen` takes `screen` blocks even where the site sets another `block_width`.

## Why opt in

Wrapping changes what `article > h2` and `article > p` match. The guide teaches themes to select moss's markup by exactly such selectors, so sectioning every site would restyle sites whose authors changed nothing. Docutils, Asciidoctor and Org export section wrappers and always have; the tools that added them later made them a switch (Pandoc's `--section-divs`, the header-sections plugins for markdown-it and rehype). moss is in the second group. Whether it later becomes the default is a separate decision, made after the switch has been tried on real sites.

## How it is built

**Where.** `sections`, like `block_width`, is known only after the folder cascade has run, which is after a page's body is parsed, rendered and cached. So sections are made by the pass over the finished body that already sets `data-width` (`build/page/default_width.rs`), not on the parsed blocks. The footer keeps its own wrapper, which works on `footer.md`'s parsed blocks. The two share one rule, stated here once: a run of top-level blocks from a heading to the next is one `<section>`. They differ in which heading counts as the next: the footer's level rule above, and the page's `h2`.

**What is inside, what is outside.** The body the pass sees starts with what the render puts before the author's blocks: the folder title, the moved title block (`title_block`), the parent label, the date line and byline. These are elements before the first `h2`, so they are inside the lead. What moss appends after the author's blocks stays outside the sections, after the last one:

- the endnotes, `section.moss-footnotes`, rendered with the body;
- the link to an external home page, `p.moss-external-link`;
- on a folder, term or `children_source` page, the place map and the children listing;
- the colophon rows, `.moss-article-colophon`;
- the end cards, the event's "Add to calendar" link and a folder's calendar links (`a.moss-calendar-link`), appended after the pass has run;
- on a term page whose body ends with a sources heading, the listing and map go before that heading (`terms::insert_before_sources`), inside the body and so inside the section before it: the one exception;
- what the template places after the content: the `before-article-end` slot inside `<article>`, and the series navigation after it.

The endnotes are recognised by their class. For everything after them, the end of the author's blocks is marked with one element, `<moss-sections-end>`, which the pass removes.

**Which step writes the marker.** A page is built in two steps. Its markdown is parsed and its body rendered before the folder cascade runs, and that body is what an editing session keeps to replay for a page whose file did not change. Then, once per page and after the cascade, the page is assembled: the body is copied, the locator, the eyebrow and the external link are added to the copy, the listing, map and colophon follow, and the width pass runs over the result. The marker is written in that second step, onto the copy, and removed by the pass before the step returns. Both ask one function (`default_width::of_page`) whether the page is sectioned, with the same page and settings, so the one cannot write what the other does not remove.

A kept body therefore never holds the marker and is the same whatever `sections` says: no cache key needs the setting, and flipping it re-renders no body. What a flip must redo is the assembly of the pages it reaches, and the existing rules for carrying a finished page forward already cover it: a page's fingerprint is taken after the cascade over every field of the page, `sections` among them, so a flip in frontmatter or in a folder's `cascade:` moves it; a flip under `[site]` is a settings edit, which carries no page forward. The marker cannot be served: a render test asserts that no page holds it with the setting on, off, or overridden, and a fingerprint test that a page differing only in `sections` is not carried.

**A places-explorer root is not sectioned.** On that page the map is the page: it is the article's first child, the title follows it, and the explorer's stylesheet and the header and footer rules that react to it select exactly that (`article.container > figure[data-moss-places-explorer]`, and the `h1` directly after it). Wrapping the lead would break all of them, and keeping only the map outside would still part it from its title. So `of_page` answers "not sectioned" for an explorer root whatever the settings say, which also means the marker is not written there. The page has no prose sections to band.

**A cover page.** A folder page with a `cover:` draws its lede in a column beside the cover and the rest of the body after that row. The cover row is one top-level element, so it is the lead, and an `h2` inside the lede column does not cut. The `h2`s in the rest of the body cut as on any page. Each wrapper opens and closes around whole top-level elements, so the markup stays balanced however the body was split.

**One pass.** Sections and `data-width` are set in the same rewrite of the body. The rewriter matches its selectors against the body as it arrives and does not parse what a handler inserts, so a top-level grid is still a direct child of `article.container` to the `block_width` rule while the section handler wraps it. Inside the rewrite the width handlers are registered first, then the section handler, then the pass that restates pictures for the page's column.

## The stylesheet, selector by selector

Each rule that selects a direct child of the article must also select it under a section, without gaining specificity: a theme rule that wins today by order alone must keep winning. `:is()` takes the specificity of its heaviest argument, so the second parent goes inside `:where()`.

The second parent is the section moss wraps a page's runs in and no other: a hero, the endnotes and a field's end section carry a class, so no rule reaches under them that did not before, and a site with neither setting draws as it did. `vertical.css` undoes the escape on a vertical page with `article.container > [data-width]`, and takes the same form. The places explorer's direct-child rules (`site/places-explorer.css`) are left as they are, because an explorer root is never sectioned.

The 14 rules on a bare `article.container > X` take `:is(article.container, :where(article.container > section.moss-section)) > X`. The parent part stays (0,1,1).

| Rule | Selector `X` |
|---|---|
| place locator before a quote | `.moss-place-locator:has(+ blockquote)` |
| quote after a floated map | `.moss-place-map-frame:is(.moss-align-left, .moss-align-right) + blockquote` |
| escape widths | `[data-width="wide"]`, `[data-width="page"]`, `[data-width="screen"]` |
| the width escape | `[data-width]` |
| the window's far edge | `[data-width="screen"]` |
| phone collapse | `[data-width]:not(:is(…))` |
| band's child column | `div[data-width]:not([class^="moss-"]):not([class*=" moss-"]) > *` |
| band's gutter | `div[data-width="screen"]:not([class^="moss-"]):not([class*=" moss-"])` |
| screen grid's gutter on a phone | `.moss-grid[data-width="screen"]` |
| float clears | `h2`, `h3`, `hr` |

The 7 immersive rules on `main > article.container > X` keep `main >` inside both arguments: `:is(main > article.container, :where(main > article.container > section.moss-section)) > X`, whose parent part stays (0,1,2).

| Old | New |
|---|---|
| `main > article.container > .immersive-iframe-wrapper` | `:is(main > article.container, :where(main > article.container > section.moss-section)) > .immersive-iframe-wrapper` |
| `main > article.container > iframe.moss-embed[data-type="iframe"]` | `:is(main > article.container, :where(main > article.container > section.moss-section)) > iframe.moss-embed[data-type="iframe"]` |
| `main > article.container > .immersive-iframe-wrapper > iframe` | `:is(main > article.container, :where(main > article.container > section.moss-section)) > .immersive-iframe-wrapper > iframe` |
| `.immersive-fs-active main > article.container > *:not(.immersive-iframe-wrapper):not(:has(.immersive-iframe-wrapper))` | `.immersive-fs-active :is(main > article.container, :where(main > article.container > section.moss-section)) > *:not(.immersive-iframe-wrapper):not(:has(.immersive-iframe-wrapper))` |
| `body:not(.immersive-fs-active) main > article.container > *:not(…):not(:has(…))` | `body:not(.immersive-fs-active) :is(main > article.container, :where(main > article.container > section.moss-section)) > *:not(…):not(:has(…))` |
| `.immersive-fs-active main > article.container > *:not(…):not(:has(…))` (reduced motion) | the same form as the first `.immersive-fs-active` row |
| `main > article.container > .immersive-iframe-wrapper > iframe` (print) | the same form as the third row |

For the three `> *:not(.immersive-iframe-wrapper):not(:has(.immersive-iframe-wrapper))` rules the form is also right as it stands: a section without the wrapper is hidden whole, the section holding it stays, and that section's other children are hidden by the second argument.

**The section takes the band's layout.** The band rules above name `div`, and a section is not a `div`, so the selector rewrite alone gives a section the screen escape but neither the child column, nor the phone exemption, nor the gutter. Three rules therefore also name the section, each without gaining specificity: the phone collapse exempts `section.moss-section` beside the fenced-div band (inside its existing `:is()`, whose heaviest argument stays the `div` one); the gutter rule gains the selector `article.container > section.moss-section`; the child column gains `:where(article.container > section.moss-section) > :not([data-width])`. The `moss-section` class keeps an in-body hero, the endnotes and a `<section>` the author wrote by hand out of the band rules. That last one leaves out a child with a width of its own, so a grid that `block_width` or its own width word widened escapes from the section as it does from the article: a fenced-div band keeps the child column for every child, as today, because a band's nested grid has always stayed in the column.

**A float in a section.** A band centres each child in the text column one by one, while a float (an aligned picture, a place locator) is placed against its containing block, which for a section is the band, not the column. A margin note is not affected: the sidenotes script puts it in the paragraph, and the paragraph sits where it sits on an unsectioned page. An aligned picture in a sectioned page therefore sits at the band's edge, which is the column's edge only at narrow widths, and the guide's "Page width" says so. A render gate measures the paragraphs and the notes; whether a float should instead follow the column is left for when the switch is tried on real sites.

## One list of top-level children

Which elements count as a page's top-level blocks was written in the stylesheet, in `default_width.rs` and in the immersive-mode script. `default_width.rs` owns the two parents, `article.container` and `article.container > section.moss-section` (the class moss gives the sections it writes, and no other), and the stylesheet's rules name the same two. Its own pass selects under the article alone: the rewriter does not parse the sections it inserts, so a top-level block is still the article's child when the width rule meets it, and a block inside a `<section>` the author wrote by hand is not top-level. Site scripts take build-owned values per page from attributes on the page's markup, and there is no route for a constant like this one, so `immersive-mode.ts` states its selector (`:scope > iframe, :scope > section.moss-section > iframe`) with a comment naming the owner, and Rust unit tests read the script's source and the stylesheet and check that each covers both parents, so they cannot drift.

## Margin notes

The notes' scope-out stays on `data-content-width="full"`. A `block_width` page does not carry it, so its notes are in the margin. On a sectioned page they stay there too: a `screen` band already pads its far side by the page gutter plus the notes' reserve, so the text column inside a section sits where it sits outside one, and a note floats from its paragraph into that padding, on the section's own background. A render gate pins this at a width where notes are in the margin: a note inside a section has the same box as the same note on the unsectioned page.

## The guide

It gains both settings in "Page width" and the section selector in "Style by what the content is".

## What it does not do

A section takes no id, class or attribute from the page: the heading keeps its id, so links and the contents list are unchanged. There is no per-section option in markdown. A section that needs its own treatment is selected by its position or by what it holds (`section:has(> .moss-grid)`).

## Not decided here

Whether sections become the default. It would change what every theme's `article > h2` matches, so it is a separate decision with its own release note, and nothing here is built toward it.

## Landing condition

With both settings absent, every existing site renders as before: the stylesheet change reaches all of them even though the markup does not.
