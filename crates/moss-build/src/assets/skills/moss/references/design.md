# Designing a moss site

Read `moss guide` first: it holds the rules every task shares. This is the one loop for "redesign this site with moss", "make this site look better" and a new site's look. A site that is not a moss folder yet is imported and measured first (`moss guide import-and-redesign`, steps 1 and 2), then comes here; after the pick it goes back to that guide's step 4, and sections 5 and 6 here are its build and review checks. Work in this order:

1. **Mood board and local references** (section 1). Look in the folder, then ask the person what else they have. Stop for their answer unless no one can be asked: when a person gave you the task in a conversation, end your turn with the question, and choose for yourself only in a run no one is watching.
2. **Prior art** (section 2). Dispatch the research to subagents, one per angle, and write down the patterns worth taking.
3. **Two or three visionary versions** (section 3), each shown as pictures of the site's key pages with one line on what it is for.
4. **The person picks** one, or a mix. Stop here: nothing is built in moss before the answer. A redesign that went straight to the theme, with no research and no versions, has skipped the steps that keep it from looking like any other site.
5. **Build** the chosen version in moss (section 5) and **review** it in a real browser (section 6).

This page decides what the site should look like and checks the result; `moss guide authoring` says how to build that look in moss. A site designed without a source of its own comes out as the generic template, so say which source you used at each step. The fallback taste (section 4) is for when nothing else gives a direction; what has held up in practice is in section 8.

## 1. Mood board and local references

First look in the folder itself: the pictures it holds, a references or mood-board folder, the existing theme (`.moss/theme/`) and the old site, imported or live. Then ask the person, in one message that names what you found: do they keep a mood board, a reference library or a design system, and where? Which sites do they admire, and which do they dislike? Wait for the answer. What they name outranks everything below, because it records choices they have already made. Sites they name go into the prior-art table (section 2) first, through the same rubric.

When they name no library, or no one can be asked (an unattended run), look further on disk, in this order, and stop at the first hit:

1. The site's own `.moss/AGENTS.md`, and a `DESIGN.md` or `design/` folder beside the site.
2. A library at the repository root or one level above it: a folder named `design-library`, `design`, `.design`, `mood-board`, `mood-boards`, `moodboard` or `references`.
3. A skill whose name contains design, taste or brand in your harness's skills or plugins folder.
4. A folder of the person's own named `Mood Board`, `Moodboard`, `Inspiration` or `Brand`, in the site folder or its parent.

What to do with what you find:

- Read its entry file first (`AGENTS.md`, `README.md` or `INDEX.md`), then a taste file if it has one. Follow its own instructions over these.
- Search its index for words from the job (the subject, the mood, the kind of site) rather than reading it whole. Open six to ten of the pictures it points to, including two it marks as disliked near the job, and look at the pictures themselves, not their descriptions.
- Take what each entry says to take from it (a manner, a palette, a way of setting type), never the picture itself. Only a work marked as openly licensed may appear on a published site; everything else is reference.

Say in your report what the person named, which library you used and which entries you drew on, or that there was none. With none, the online research in section 2 is where the design's sources come from.

## 2. Research before the first line of CSS

**The case.** Write down who visits, how each arrives, the one thing each must do, and where they go next. Then the owner: what kinds of page they will add after launch, and how often. Each kind they add more than about once a year needs a template (`moss guide authoring`, Templates), and the design must hold up as that kind grows from three pages to three hundred.

**The original, measured.** For a redesign, measure the site you are replacing before judging it: `moss guide import-and-redesign`, step 2.

**Prior art.** Go online for projects worth learning from, along four angles: the best sites of the same kind (eight to twelve), sites made for the same audience, the best at this job's hardest part, and sites in the aesthetic you are considering, from any field, with one or two from outside the category (five to eight). Start with the sites the person named. Choose about a third more than you need, since many sites refuse automated browsers; a refused candidate is skipped, never worked around. If you can run subagents, dispatch them in parallel, one per angle or per candidate, each with its own browser and the same rubric, so the answers line up in one table; then check each row against its first-screen screenshot yourself.

| Field | What it records |
|---|---|
| `url`, `loaded` | the address, and whether it loaded |
| `first_impression` | what the first screen does, concretely |
| `best_pattern` | the one pattern it does best, the maker's reason for it where they give one, and how it would apply here |
| `shows_own_work` | how the site presents the thing it exists for |
| `hard_part` | how it solves the hardest part of this job (a long archive, a timetable, a map, vertical text) |
| `spacing` | how it paces sections down the scroll: which gaps are large, which small |
| `aesthetic` | the aesthetic in a phrase |
| `avoid` | one thing not to copy |

Then write the patterns down as a short list, each with the row it came from: the versions in section 3 start from this list. Take a pattern only where its reason holds for this site's readers, and never copy one site's design. A hard part that belongs to a print or craft tradition (vertical Chinese or Japanese setting, a manuscript and its transcription, a mounted scroll) takes its prior art from that tradition: its written standards, its books and editions, and the sites that practise it. A site that only shares the subject does not count.

**Facts at their source.** A number you will design around (a measurement, a ratio, a deadline) is checked at its primary source before you use it. So is every claim the site makes: a date, a price, a step in an app and the name of its button are checked against the real thing, and a thing keeps one name everywhere it appears.

### Design references

Search for a local copy first, and fetch the URL only when there is none. A local copy is an agent skill installed under the name given (in your harness's skills or plugins folder), a checkout of the repository, or the npm package. Grep its text for the question at hand rather than reading it whole. Prefer the machine-readable entries (a skill, a guideline in markdown, an `llms.txt`) over galleries. Galleries are for direction, structure and type; take patterns from them and never copy a site. A gallery that refuses automated requests is skipped, not routed around. Fonts must carry a licence that allows self-hosting (OFL, or terms you have read).

**Agent design skills and guidelines**

| Reference | Local name | Use it for |
|---|---|---|
| [frontend-design](https://github.com/anthropics/skills/tree/main/skills/frontend-design) | skill `frontend-design` | Committing to a bold, specific direction instead of the generic template look |
| [Impeccable](https://github.com/pbakaus/impeccable) ([docs](https://impeccable.style)) | skill `impeccable` | Critique and audit passes on a draft (`critique`, `audit`, `distill`, `bolder`, `quieter`), with detectors for machine-made tells |
| [Web Interface Guidelines](https://github.com/vercel-labs/web-interface-guidelines) | repo `web-interface-guidelines` | A checklist for focus, forms, motion and content, to review finished pages against |
| [UI Skills](https://github.com/ibelick/ui-skills) ([registry](https://www.ui-skills.com)) | skill `baseline-ui` | Small focused skills for baseline polish and motion |
| [DESIGN.md](https://github.com/google-labs-code/design.md) | npm `@google/design.md` | The format for a design system: tokens in front matter, rationale in prose. `npx @google/design.md lint DESIGN.md` checks contrast |
| [awesome-design-md](https://github.com/VoltAgent/awesome-design-md) | repo `awesome-design-md` | DESIGN.md write-ups of real brand sites, to learn how a direction becomes tokens |
| [Anthropic skills](https://github.com/anthropics/skills) | skill `theme-factory` | Palette and type presets to start a system from |

**AI design tools with something to browse**

| Reference | Use it for |
|---|---|
| [Google Stitch](https://stitch.withgoogle.com) | Generating alternative directions and exporting their tokens as DESIGN.md |
| [v0 templates](https://v0.app/templates) | Layout patterns for common page kinds |
| [Framer templates](https://www.framer.com/marketplace/templates/) | Well-made marketing and portfolio layouts to study |
| [Relume components](https://www.relume.ai/components) | A taxonomy of page sections, to check nothing a visitor expects is missing |

**Galleries**

| Reference | Use it for |
|---|---|
| [Minimal Gallery](https://minimal.gallery) | Restrained, typographic sites |
| [Typewolf](https://www.typewolf.com) | Real font pairings, named per site |
| [Fonts In Use](https://fontsinuse.com) | Type in context, in print and on the web |
| [Awwwards](https://www.awwwards.com/websites/) | The current edge of motion and interaction |
| [Hoverstat.es](https://hoverstat.es), [Httpster](https://httpster.net) | Interaction ideas and a broad current sample |

**Type and colour**

| Reference | Use it for |
|---|---|
| [Google Fonts](https://fonts.google.com) | Open-licence families to download and self-host |
| [Velvetyne](https://www.velvetyne.fr), [Collletttivo](https://www.collletttivo.it) | Open-source display faces with character; confirm each family's licence |
| [Fontshare](https://www.fontshare.com) | Free commercial faces under their own licence, which you read first |
| [OKLCH picker](https://oklch.com) | Picking colours in a perceptually even space for light and dark pairs |
| [Radix Colors](https://www.radix-ui.com/colors) | Twelve-step scales with matched light and dark values |
| [W3C clreq](https://www.w3.org/TR/clreq/), [jlreq](https://www.w3.org/TR/jlreq/) | Chinese and Japanese text layout: measure, leading, punctuation, vertical setting |

**Quality**

| Reference | Use it for |
|---|---|
| [WCAG 2.2 quick reference](https://www.w3.org/WAI/WCAG22/quickref/) | The accessibility criteria the review checks |
| [APCA in a nutshell](https://git.apcacontrast.com/documentation/APCA_in_a_Nutshell.html) | A second opinion on contrast, especially for large display type |
| [Core Web Vitals](https://web.dev/articles/vitals) | Performance targets |

## 3. Two or three visionary versions, and the person's pick

**Start from the reader's task, not a template.** Each row of the case says what one reader must do. The structure follows from those rows: what the first screen must answer, what each page must lead to, which pages a reader never needs. A section, a page or an element with no reader behind it is cut, moss's own defaults included.

**Take the look from the person's material.** Each version below is a direction written this way; steps 4 and 5 apply to the one chosen.

1. Gather their material first: their own words and how they write them, their photographs, drawings and objects, the things they make, their old site, their logo and colour. Look at the pictures themselves, not at descriptions of them.
2. Choose one specific direction and write it in a sentence with its reason: "a printed programme, set in a serif, because they run a theatre and their posters are typeset". If the sentence would fit any other person, it is not a direction yet.
3. Take the parts from the material: type from their lettering or the tone of their words, the palette from their own pictures (two or three colours sampled from them, one of them the accent), the layout from how their own work is arranged. Their strongest picture or sentence carries the first screen at full size, instead of a stock hero.
4. Express it in moss's own terms: `--moss-*` tokens first, then selectors on moss's markup (`moss describe --css <selector>`), never a class the page or theme invents, and the pages stay plain markdown. A look that needs HTML in the pages is the wrong look or a gap in moss to report.
5. Check the result against the person. Would someone who knows them recognise the site as theirs with the name covered? Then name every part of the first screen and one inner page that could sit unchanged on another person's site, and replace or delete it. Keep what they already have when it is good (a logo, a colour, a way of setting dates).

**Two or three core ideas.** Name the ideas a visitor could repeat after leaving ("every story is a place on the map"). The first screen carries at least one at full strength: one move done boldly and well, never several effects competing. Then remove one ornament and ask whether anything was lost.

**When there is no material.** A person with no pictures, no old site and no mark still has words: the way they describe their work. Take the type and the tone from those, keep the colour quiet with one accent, and let the words carry the first screen. Say in your report that the look rests on the fallback taste below, so the person knows a picture of their own would change it.

**Propose two or three visionary versions.** Each starts from the pattern list, pushes one core idea from the case as far as it goes, and is limited only by what the web can do, never by what is easy in moss. Show each as pictures of the site's key pages (the first screen, one listing or inner page, one item page, and a surface the person already uses, such as a share card or a poster) on the person's real words and pictures, drawn as a static page outside the site folder, never described in paragraphs. Give each one line on what it is for ("for the returning reader who wants this week's programme"). With subagents, draw the versions in parallel, each with the case, the references, the pattern list and a folder of its own. Refining the first idea that came to mind is how a site ends up generic.

**Ask the person to pick.** Show the versions side by side, with the one you would choose and why and at most a few questions, and ask them to pick one or a mix. Stop until they answer: nothing is built in moss before it. With no one to ask, choose yourself and say why. The practical version is then cut from the chosen one: each part kept, simplified or dropped, with a reason. A part moss cannot express is a gap to report (section 5), not a reason to shrink the vision.

### Pictures in the public domain

When the person's own pictures run short, these open-access collections hold public-domain pictures with the most character; pick the one whose eye fits the site. With none fit for it, design without pictures (section 4).

| Collection | Best for |
|---|---|
| [Rijksmuseum](https://www.rijksmuseum.nl/en/collection) | Japanese prints, Dutch drawings and early photographs, besides the Golden Age paintings; even, high-resolution scans on a neutral ground, for a quiet, gallery-like site |
| [The Met Open Access](https://www.metmuseum.org/hubs/open-access) | One exact object from almost any culture and century, photographed studio-clean on white or grey; for a site that needs the thing itself rather than a mood |
| [Cleveland Museum of Art](https://www.clevelandart.org/open-access) | Medieval treasury objects, Chinese and Japanese painting and Indian miniatures, colour-true and evenly lit; for a site built on close, rich detail |
| [Biodiversity Heritage Library](https://www.biodiversitylibrary.org) | Hand-coloured botanical and zoological plates from the 18th to the early 20th century, scanned with the paper's tone and foxing; for a garden, food, science or craft site that wants warmth and precision |
| [Library of Congress, Free to Use and Reuse](https://www.loc.gov/free-to-use/) | American posters, documentary photographs, maps and 19th-century portraits, in themed sets; for a civic, historical or editorial site |
| [Old Book Illustrations](https://www.oldbookillustrations.com) | Engravings and wood-engravings from 18th- to early-20th-century books, chosen by hand and found by artist and subject, cleaned to black line on white; for a literary or text-led site that wants a picture with the weight of a printed page |

## 4. Fallback taste

Use this when neither the person's references nor the research gives a direction, and to check a design that came from them.

### Principles

- Form follows function: every feature on a page (a floating bar, a popover, a footnote, an animation) serves a reader's task there, never shows off what the site can do.
- One idea at full strength on the first screen, the rest quiet.
- One type family per role, one accent colour, one scale of spacing used everywhere.
- A picture with one strong shape against open ground reads better at every size than a busy scene. Choose the person's pictures that have one.
- Mood comes from tone (light and dark, warm and cool) before it comes from ornament.
- Colour stays quiet, and the one strong colour goes on one thing.
- Type alone is not a picture: a page of lettering set as decoration reads as empty.
- When good pictures cannot be had, design without them: type, rules and space carry the page, and a weak or generated picture costs more than none.
- Content before decoration, and every top task one step from the home page.

### Type

Running text at 18px or more, on a line height near 1.7, and never smaller than the site it replaces. A measure near 38em on a wide screen, and 30 to 45 characters a line on a phone. A serif for titles and a sans for running text is a safe pairing; one family in two weights is safer still. Self-host the fonts, and only the weights the theme uses. Chinese and Japanese text takes its leading and spacing from W3C clreq and jlreq. Set display sizes with `--moss-title-size` and moss's type tokens, not per-page rules.

### Colour and dark mode

Two or three colours from the person's own pictures, one of them the accent; links and focus share it. Pick light and dark pairs in a perceptually even space (OKLCH). Dark mode is designed, not inverted: its own grounds, the same accent tuned to pass contrast, and pictures left as they are (`moss guide authoring`, Dark mode). Keep the chrome (nav, buttons) quieter than the content (`moss guide authoring`, Quiet chrome).

### Layout and rhythm

A few steps of one spacing scale, each named in `:root` for what it separates. Every label and heading sits nearer to what it labels than to what came before it, and separate things are separated by a larger step. One left edge, at least 16px from the screen's edge on a phone. Change the arrangement from section to section so no list repeats twice running: a strip, a grid, a ruled list, a single picture. A figure (a picture, a clip, a demo) takes the full width of the text, or one side with words beside it that belong with it; never a small figure beside empty space.

### Show, don't tell

A heading is the plain name of what follows, in the visitor's own word: no slogan, no invented name for a service, no small label over a heading. Cut every heading or line that describes the page's own shape ("Below you will find", "Part 3 of 10"); numbering, order, grouping and pictures carry that. Cut every note that explains the interface or reassures. A list that names what a map or picture already shows repeats it: the words belong to screen readers and the page without script, not under the picture. When a page explains software, show the real interface, captured from the running product and cropped to the part in question, live and usable where it can be; a staged mock-up drifts from the product. Film only what cannot be captured, such as the operating system's own menus.

### Patterns moss already supports

Each is built with fields, folders and selectors (`moss guide authoring`), never a class in a page:

- Facts at the head of a page, as ruled label and value rows, from declared fields with `place = "facts"`.
- A dated listing as ruled rows: the date in words in a left column, the title, the facts at the end, one hairline between rows.
- A closing picture that ends every page, with the footer's words on its quiet area and nothing below it.
- Cards with no hover shadow or lift.
- People grouped by role, with equal portraits, one file per person.
- A front page where the newest piece leads and a few more follow as a list.
- An event that reads as upcoming until it ends, then becomes a dated record with no edit.

### What reads as generic

A centred hero over a gradient; three feature cards with icons; rounded cards with soft shadows everywhere; a purple-blue palette; one sans serif (usually Inter) for everything; a stock "Get started" button; emoji as bullets. And its second generation, which reads as designed but is just as interchangeable: a cream ground with a serif and one red-orange accent, chosen because it looks tasteful rather than because the material asked for it. A grey panel or scrim over a hero picture, generated imagery in place of the person's own, and hand-typed counts that go stale are generic too.

## 5. Build it in moss

Take the look into moss through the styling rungs, cheapest first: tokens, then selectors on moss's markup, then a declared field or a shortcode option, then a structural override (`moss guide authoring`, "The four styling rungs"). A redesign changes the theme, not how the pages are written: the writer keeps standard Markdown, with wikilinks for pages and pictures, and a shortcode only where those cannot say the choice, so the folder still reads in any Markdown editor (`moss guide`, "Pages stay plain"). Keep the stylesheet readable (`moss guide authoring`, "Keep the theme stylesheet readable"). A choice the design needs that moss cannot express is a gap in moss: report it with a reproduction, never ship less. Before deleting styling, the site's own or moss's default, screenshot the page with it and without it side by side, and keep the better one.

Style each block by what it is (its shortcode, its own class and attributes, its content), never by where it sits (`:first-child`, `:nth-child`, the block after another): the person will move sections, and the look must move with them (`moss guide authoring`, "Style by what the content is, before adding a class"). And give every kind of page the person will add again (posts, events, notices, productions) a template in `.moss/templates/` whose `_template_folder` names its folder (`moss guide authoring Templates`), so a new one starts right from the app's new-page menu and lands where its listing reads it; `moss new --list` shows what that menu will offer. A redesign that leaves a kind of page without its template is not finished.

## 6. Review the result

Review a clean build served as a visitor gets it (`moss build <folder> --serve`, reading the address it prints), in a real browser, on every kind of page and in every language the site has. Look at it yourself, at phone and desktop widths, in light and dark, before showing anyone: a passing test or a search of the HTML is not a look.

**Machine checks.** Zero failures, or each one kept on purpose named with its page, element, width and reason:

- Check contrast in three modes, light, dark by the system setting and dark by the site's own toggle, on every page, with zero failures below WCAG AA. A page checked in one dark mode can fail in the other. A site with a fixed `color_scheme` has one mode; a dark mode is something the design has, not something the check implies, so a site whose original has none gets none unless the owner asks.
- Check every page at 1440, 1024, 768, 430, 390, 360 and 320 px in chromium and webkit for text that meets other text and for sideways scroll. A desktop rule that places a paragraph in a grid column can outrank the phone reset and run a heading into it, which a check of scroll and broken images does not see. Look yourself at one laptop width between 1024 and 1280, where side-by-side columns are narrowest before they stack.
- Count the marks on every link: one underline, or one rule, never both. The current page's nav link is where they stack, since moss already marks it with a rule; a screenshot shows the two only as a heavier line (2026-11-07: a review accepted "heavier", and the owner found two underlines on a phone). Read each link's computed `text-decoration-line`, bottom border, box shadow and `::after` rather than judging it by eye, and check that the current link's text sits on its siblings' line.
- At 390px, read the spacing as a whole. The gaps come from a few steps of one scale (moss's `--moss-space-*` sizes, under names in `:root` that say what each step separates); every label and heading sits nearer to what it labels than to what came before it; the parts of one item (a year, a title, a journal) sit closer together than one item does to the next; no stretch of empty page appears that the design did not mean; and a link or control standing on its own is at least 44px tall (vertical padding on an inline link grows the target without moving the line). A site can match its prototype and still fail this, when the prototype does.
- Render and look at every state a reader can reach, not only the page as it loads: a form submitted, waiting, succeeded and failed, a list that is empty, a menu open. Drive each one in the browser (answer the form's request with a stub, never a real service), screenshot it at 390 and 1280px, and measure what a state draws: a mark meant to be round has equal width and height, and a mark set beside a line of text is no taller than that line (2026-11-07: a subscribe form's success check showed as an oval twice its message's height on a live site, because every check looked only at the loaded page and asked whether the mark had `border-radius: 50%`).
- Scroll the page to the bottom, or wait for it to load, before a screenshot: pictures below the fold load lazily, so an unscrolled full-page shot shows them as empty frames that look like missing content.
- Every standalone link and control at least 44px tall at 390px, with touch emulated. A press answers at once (`moss guide authoring`).
- The words in the HTML with JavaScript off, and `moss doctor --surface` clean.

A redesign adds the rest of the handover checks in `moss guide import-and-redesign`, step 7.

**The phone review.** Someone who did not build the design, or you in a fresh context, opens the 390px screenshot of every kind of page one screen at a time at full resolution, in light and dark, and answers each question yes or no, with the crop that shows it:

1. Does any text touch or crowd other text: captions, credits, labels, words on a picture?
2. Is every link drawn with one mark, and does the current page's nav link look like its siblings apart from that mark? Count the lines; do not describe them as "heavier".
3. Is each label or heading visibly nearer to what it labels than to what came before it? Do the parts of one thing read as one group, and are separate things separated by a larger step?
4. Are the steps between blocks few and repeated? Is there any stretch of empty page the design did not mean?
5. Do the margins hold one left edge, at least 16px from the screen's edge?
6. Is body text 17px or more, and running text 30 to 45 characters a line?
7. Can a thumb hit every standalone link and control?
8. Does the first screen say the one thing the design says it should?
9. Does the footer read in order: its words, then any picture's caption, then any credit, each clearly apart?
10. Has every state a reader can reach been looked at, not only the loaded page?
11. Does every line of words the site's design adds (a label, a section name, a note, a hint) say something the layout does not already show, and that the reader needs?

A "no" is fixed before anyone is shown the site. A list of known issues holds only what moss cannot yet do.

**Review as someone who did not build it.** Cover the name and ask whether someone who knows the person would recognise the site as theirs. Put the first screen beside the strongest prior-art rows and ask whether it would be remembered among them. Open three page sources at random: someone who is not a developer could edit each without touching the theme.

## 7. When the design misses

A miss says which step failed. A look that could belong to anyone skipped the person's references, their material or the versions; a page that crowds on a phone skipped the review; a design held back by what moss could do is a moss gap to report. Fix the design, and when the miss came from following this guide, say which sentence led you there, so the guide can be corrected.

## 8. What has worked

These habits made the strongest designs built with moss so far:

- **Ask how the best would do it.** Name who makes this kind of site best, what they would ask for first and how they would judge the result, and turn their measures into checks you can run.
- **Vision first, practical second.** Two or three visionary versions shown before any build, one picked by the person and then cut down with reasons, have worked better than starting from what was easy (section 3).
- **The rest, set out where each acts:** patterns with their sources and reasons (section 2); versions shown to the person as pictures (section 3); form follows function, show don't tell, the real interface over staged pictures, a figure at full width or beside words that earn the other side, and no pictures rather than weak ones (section 4); every claim checked against the real thing (section 2); screenshots side by side before deleting styling (section 5); a look in a real browser at every width, mode and language before anyone else sees it (section 6).
