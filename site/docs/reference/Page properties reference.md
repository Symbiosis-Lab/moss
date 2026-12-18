---
title: Page properties reference
url: page-properties
uid: 83bb3585
order: 1
description: "Every page property, its values and the rules around it."
translationKey: docs-reference-page-settings
builds_on: ["[[Page properties]]"]
---

A page's properties are lines between two `---` lines at the top of its Markdown file, in YAML. Other tools call them frontmatter. The editor shows them as chips above the page. For the agent's procedure, run `moss guide authoring`.

```yaml
---
date: 2024-06-15
description: A short summary for lists and link previews.
---

The page starts here.
```

Every property is optional. A file with none is still a page, titled by its name. moss ignores a setting it doesn't know, and the editor points it out, often with the one you meant. To keep a detail of your own, such as a venue or a catalogue number, declare it ([[#Settings of your own]]).

## All fields

<!-- auto:start:page-fields -->
| Field | Type | Group | Description |
|---|---|---|---|
| `title` | string | This Page | Title of the page. Drives the visible heading, `<title>`, og:title, RSS, nav, breadcrumb, and link cards. Filename is used when this field is missing — by convention, name files after the title in the page's own language and let it fall back. Set to an empty string to suppress the auto-injected page heading. |
| `description` | string | This Page | Page excerpt for SEO meta, og:description, and list previews |
| `subtitle` | string | This Page | A second line for the page's title, such as the title in another script. The page and its listing cards and rows draw it under the page's title |
| `date` | string | This Page | Publication date (YYYY-MM-DD) |
| `author` | one_of | This Page | Author name, or a list of names for co-authors. A single string is kept verbatim ('A and B' stays one entry). Each name gets a page in its term kind's namespace listing their works (default /authors/`<slug>`/, claimable with author_page:), and names repeated in byline: become links to it. Turn the built-in pages off with [terms].author = false, or move the field into a declared [terms.`<key>`] kind. Captured by moss import from JSON-LD / OpenGraph. |
| `byline` | one_of | This Page | Credit lines shown under the page title — articles and folder-index pages alike — one row per line (or per list entry). Rendered as inline markdown, so a row may carry links. A display string, not structured data — moss makes no machine claim about who did what, and this is independent of `author`. |
| `colophon` | one_of | This Page | Credit lines shown at the foot of the page — where the piece first ran, contributor biographies, production credits. Same shapes and inline-markdown rendering as `byline`; the difference is only where it lands. Everything a reader does not need before the piece belongs here. |
| `publisher` | string | This Page | Publishing outlet name. Captured by moss import from schema.org publisher (resolved via @id) or OpenGraph site_name. |
| `cover` | string | This Page | The page's listing picture: a path, or `false` for none. Listing and grid cards show it, and a folder home or a page that claims a name draws it beside its title; a leaf page does not draw it in its body. With no cover, listings use the page's own first picture (opening hero, else the first figure, gallery or grid-cell picture in the body) |
| `cover_type` | string |  | Cover type override: image, video, or iframe (auto-detected if omitted) |
| `tags` | array | This Page | Content tags. Every frontmatter tag gets a page in its term kind's namespace listing the pages that carry it (default /tags/`<slug>`/; a page anywhere can claim the tag with tag_page: and replace the generated one); turn the built-in pages off with [terms].tags = false, or move the field into a declared [terms.`<key>`] kind. Inline #hashtags written in the body merge into the emitted article:tag metadata and JSON-LD keywords but derive no pages - they are prose, not cataloguing. |
| `author_page` | one_of | This Page | This page IS the author page for a name: true claims the page's own title, a string claims that name. It hosts the author's works listing, replaces the generated page in the kind's own namespace, and author mentions site-wide link here. |
| `in_reply_to` | string | This Page | The page this one answers: "`[[name]]`" for a page of this site, or an http(s) address for a post elsewhere. |
| `tag_page` | one_of | This Page | This page IS the tag page for a tag: true claims the page's own title, a string claims that tag. It hosts the tag's listing, replaces the generated page in the kind's own namespace, and tag links site-wide point here. |
| `editor` | one_of | This Page | Editor name, or a list of names for co-editors, feeding whichever term kind's `fields` names "editor" ([terms.`<key>`] fields = ["editor", ...] in .moss/config.toml). Same shapes and behaviour as author:. |
| `location` | one_of | This Page | Place name, or a list of names, feeding whichever term kind's `fields` names "location" ([terms.`<key>`] fields = ["location", ...], type = "place" in .moss/config.toml). Each name is looked up in .moss/places.toml. Same shapes and behaviour as author:. |
| `route` | boolean | This Page | Draws this page's `location:` places as a route on its place map, in their listed order. No effect on listing maps. |
| `jury` | one_of | This Page | Jury member name, or a list of names, feeding whichever term kind's `fields` names "jury" ([terms.`<key>`] fields = ["jury", ...] in .moss/config.toml). Same shapes and behaviour as author:. |
| `editor_page` | one_of | This Page | This page IS the editor page for a name: true claims the page's own title, a string claims that name. It hosts the editor's works listing, replaces the generated page in the kind's own namespace, and editor mentions site-wide link here. |
| `jury_page` | one_of | This Page | This page IS the jury page for a name: true claims the page's own title, a string claims that name. It hosts the juror's works listing, replaces the generated page in the kind's own namespace, and jury mentions site-wide link here. |
| `place_page` | one_of | This Page | This page IS the place page for a name: true claims the page's own title, a string claims that name. It hosts the place's works listing, replaces the generated page in the kind's own namespace, and location mentions site-wide link here. |
| `url` | string | This Page | Custom URL slug (e.g. `links` → /links/). Pin a stable ASCII slug when the filename isn't one — moss's convention is to name files after the page title in their own language, then pin `url:` here (`隐私.md` + `url: privacy` → /privacy). Keeps `[[wikilinks]]` working across a rename. It is one path segment that renames the page inside its folder (a `/` becomes `-`); to change the folder, move the file and keep the old address with a `[redirects]` entry. |
| `external_url` | string | This Page | Linkblog target: when set, internal references to this page (cards, link rewrites, canonical, sitemap) point here instead of the local URL. The page is still built locally — direct visits to its slug still work, and the page ends with a link there named by its host unless its body already links there — but the canonical home is elsewhere on the web; `llms.txt` gives that address under the page's heading. Pattern from JSON Feed 1.1. A page that is in the nav bar links to this value there instead, and the value may also be `mailto:`, `tel:`, `#anchor` or `/path#anchor`. |
| `origin` | string | This Page | The address this page was imported from. Written automatically by `moss import` as provenance, not a claim that the content is also published there — unlike `external_url`, which points a linkblog post at its off-site home. A site that later declares its former domain(s) can use this field to keep that address's old links working. |
| `start` | string | Event | When the event starts, as local wall-clock time where it happens: YYYY-MM-DD for an all-day event, or YYYY-MM-DD HH:MM. No offset or Z; set `timezone` for the zone. A page with `start` is an event; `date` stays the posted date. |
| `end` | string | Event | When the event ends, same forms as `start`. For an all-day event the last day is included: `end: 2026-11-03` runs through the 3rd. Must not be before `start`. |
| `timezone` | string | Event | IANA time zone the event's `start`/`end` are in, e.g. Asia/Taipei. Only its Area/City shape is checked. |
| `status` | string | Event | Event status when it is not going ahead as planned: cancelled, postponed, moved-online or rescheduled. Absent means scheduled. |
| `tickets` | string | Event | URL where tickets or registration are available. |
| `online` | string | Event | URL to attend the event online. |
| `lang` | string | This Page | Language code (e.g. en, zh) |
| `order` | integer | This Page | The page's place among its siblings in the nav bar and its folder's listing, lower first. `weight` is the older name moss still reads. |
| `nav_label` | string | This Page | A shorter name for this page in the site's nav bar, footer links and breadcrumbs, when its title is too long for them (e.g. `nav_label: Reading` on a page titled "Course of Reading"). The page's own heading, `<title>`, listing cards and feeds keep the title. |
| `nav_cta` | boolean | This Page | Draw this page's link in the nav bar as a button, for a call to action such as Donate or Get involved. A theme restyles it with `[data-nav-cta]`. |
| `members` | string | This Page | Page access: public overrides inherited restrictions; subscribers and paid restrict the body. cascade.members applies to descendants, excluding its declaring page. Only text before <!--members-only--> is public; without the marker no body is published. Paid pages remain restricted. Invalid values fail closed. |
| `access` | string | This Page | Who can read the page: everyone, subscribers, or the name of a list kept in `.moss/lists/<name>.csv`. Without it the page takes what its folder's `cascade` gives, else everyone. A page that also has `members:` must agree with it or the build refuses the page. |
| `draft` | boolean | This Page | Shown in the preview only: never published, and hidden from all listings, feeds, and navigation |
| `listed` | boolean | This Page | When off, hidden from listings, feeds, and sitemap — but still indexed and reachable at its URL |
| `search_engines` | boolean | This Page | When off, the page asks search engines not to index it (noindex) and leaves every listing, feed, the sitemap, tag pages and the site's search, posting no copies; on a folder's home it does the same for everything in the folder, which then only the folder's own listings show. It stays published at its address, for a page reached only by its link |
| `partial` | boolean | This Page | Marks a page that exists only to be transcluded into other pages with `![[name]]`: it is never built, so it has no URL and is absent from nav, sitemap, feeds, search and listings (e.g. a reusable inline SVG or a repeated block). With `nav: true` and `external_url`, it is a header nav link to that address and nothing else; with `listed: true`, it is a row in its folder's listings with no page behind it |
| `slot` | string | This Page | Named slot to inject this page into (e.g. footer-left). Recognized values are validated at build time. |
| `comments` | boolean | This Page | Per-page comment opt-in/out |
| `syndicate` | one_of | This Page | The channels a copy of this page is posted to after it is published, by their ids under [channels.`<id>`] (bluesky, mastodon). Usually set once for a folder with cascade:. false posts no copy of this page. Each copy's address is then added to syndicated:. |
| `map` | boolean | This Page | This page's own map, on or off: the term map on a place page (shown by default), the locator on a located article (follows the site's `locator` setting). |
| `country_map` | object | This Page | Marks this page's markdown table as a country map: `shapes` names the site's GeoJSON or TopoJSON file of borders (or a list of them), since moss draws none of its own, `by` names the column whose value colours each country (the first column names the country), optional `within` draws only the features whose parent it names, `levels` lists that column's values lowest first (each a string or `{name, text}` with the advice shown when a row has no extra columns), optional `unrated` is the text shown for a country with no row, and optional `action: {label, link}` adds a link to the panel, with `{country}` in `link` replaced by the URL-encoded country name, and `search: false` turns off the search field above the map (on by default; it finds every place in the `shapes` file by its names or code). The page's `date` is the map's as-of stamp; `as_of: today` shows the visitor's date instead. Embed it elsewhere with `![[page\|style:map]]`. |
| `breadcrumb` | one_of | This Page | Breadcrumb style. Home page: true shows the trail in the header on every page, false hides it, and label hides the trail and shows each page's parent section as a small link above its title instead. Other pages: false hides the breadcrumb on this page only; true and label do nothing. |
| `typesetting` | string | This Page | Typesetting direction: horizontal (default) or vertical (right-to-left columns for CJK content) |
| `content_width` | string | This Page | Page width: default (42 reading sizes, 756px at 18px) for prose, wide (50 reading sizes, 900px at 18px) for grids/tables, full (the site max width) for dashboards, screen (the full column, with top-level grids and bands as wide as the window) |
| `block_width` | string | This Page | The width a top-level grid or fenced-div band takes when it has no width word of its own: body (the text column), wide, page (the site max width) or screen (the window). The text column and its margin notes stay as they are. A folder sets it for its pages with cascade. |
| `sections` | boolean | This Page | `true` wraps each `##` heading of the page and what follows it, up to the next, in a `<section>` as wide as the window, its text in the column; what comes before the first is a section of its own. A theme selects them with `article > section`. A folder sets it for its pages with cascade. |
| `title_block` | string | This Page | Where the title block (eyebrow, title, subtitle, date, byline, key figures, facts) goes: after-picture puts it under the body's leading picture, beside-picture next to it (two columns on a wide screen, stacked on a phone). Absent keeps it first. A folder sets it for its pages with cascade. |
| `chrome` | string | This Page | `none` draws this page without the site's header, floating nav island and footer, for a landing page that stands alone. The page keeps its title, the language, search and theme controls at its top, and the colophon. Absent or `site` keeps the site's frame. |
| `contents` | string | This Page | `pictures` puts a small picture of each section in the contents list in the left margin of a wide screen. At rest the list is the usual ruler of short dashes; hovering it (or tabbing into it) magnifies it in place, each name on one line, and the row under the pointer shows its section's picture after its name and is the one a click follows. Where the window is at least 64rem wide, the pointer is fine and the page is horizontal and left-to-right, the text column narrows to keep a lane free for the list and the floating bar stays away; elsewhere the column is unchanged and the bar is the contents. The nav island's sections panel carries the same pictures. Absent keeps the plain ruler. Independently of this field, `contents=end` on a fenced div (`::: {screen contents=end}`) or a heading (`## Proposals {contents=end}`) marks where the main sections stop: the ruler lists only the sections before it and steps aside once it passes the middle of the window |
| `reader_controls` | boolean | This Page | `false` removes the reader's text-size control (the "Aa" button beside the date) from a dated page; unset or `true` keeps it. Event pages never draw it. A folder sets it for its pages with cascade. |
| `color` | string | This Page | Section accent colour (`#rgb` or `#rrggbb`). On a folder's home page the colour applies to that page and every page under the folder, down to a nested folder that sets its own. On an ordinary page it applies to that page alone, over its folder's colour. Pages carry it as `--moss-section-color` on `<body>`, with the folder's name in `data-section` (an ordinary page in no coloured folder: its own name); no default style uses it |
| `layout` | string | This Page | Template layout override (page or article). On a folder-index page, "article" suppresses the auto-inserted cover entirely, even when "cover" is set — the body owns its own imagery |
| `translationKey` | string | This Page | Key to link translations of the same content |
| `also_in` | array | This Page | Cross-list this page in other folder listings |
| `inferred` | array |  | Fields this page takes from the files it embeds when it does not set them itself. `title` and `description` take the first embedded file's derived title and description; one written in the page always wins. |
| `review_of` | string | This Page | URL of item being reviewed (activates review feature) |
| `rating` | integer | This Page | Author's rating of the reviewed item (1-5) |
| `children` | one_of | Child Pages | Whether to render child pages below content. Accepts true/false or a wikilink like `[[News]]` to render a specific folder's articles. |
| `sort` | one_of | Child Pages | How to sort children in this folder's listing. Use date for newest-first chronological streams, date-asc for the same but oldest first, order for the order pages set with `order:`, title for alphabetical. A list of child stems (e.g. [intro, setup]) declares explicit order. Ordering arranges the listing only; previous and next links come from `series:`. |
| `series` | one_of | Child Pages | Declares children as a sequential series. On a folder index: true turns prev/next on for its children (ordering the folder with `sort:` or `order:` does not), a list of wikilinks declares their order, false turns the sequence off. With `children_depth: all` the order runs through the subfolders too, each in its own order, and a subfolder whose own `series:` is on keeps its pages. On a page inside such a folder, `series: false` takes that page out of the reading order entirely — it keeps its place in the folder listing, shows no prev/next of its own, and stops being any sibling's prev or next, so an appendix or an editor's note no longer follows the last chapter. Position ("2 / 3") counts only the pages still in the order, so a series still being published reads its own length, not its planned one. |
| `children_style` | string | Child Styles | How child pages are rendered. When absent, moss picks from the children: `summary` if most of them have a cover or a description (or all but three do), otherwise `list` if any child has a date, otherwise `grid`. `lead` is `summary` whose first item leads (large picture beside its date, title and opening line on a wide screen, stacked on a phone) and whose other items form a register of three columns with no pictures. `masonry` is `grid` with each card at its own height, packed into columns, for testimonials or pictures of mixed shapes (browsers without CSS grid lanes show the plain grid). `stream` draws each page whole, one column with a hairline between pages: its title as a heading when it has one of its own, its body, then its date as a link to the page; it suits short dated posts, a changelog or a page of quotes. An installed plugin can add styles of its own (its `contributes.listing_styles`); name one by its id |
| `children_group` | string | Child Styles | How children are grouped: a property name, year, none, or upcoming. Unset, a listing that is not summary-style and has dated pages groups by year |
| `children_depth` | string | Child Styles | Whether to include only immediate children or all descendants. Unset, the homepage lists all and every other page lists direct children. On a folder whose `series:` is on, `all` also carries its previous and next links through the subfolders |
| `children_listed` | string | Child Pages | Where this folder's pages are listed. `here` keeps every page under the folder out of the listings that flatten the folders above it (the home's whole-tree listing, a parent's `children_depth: all`); the folder's own listing, feed, sitemap and search still have them, and a direct listing of the parent still shows the folder's own page. Unset or `everywhere`, they appear in those listings |
| `children_in` | string | Child Styles | Where to render the children feed: body (after page content, default) or sidebar (right rail). |
| `children_limit` | integer | Child Styles | Cap the feed at N items. If truncated, a 'More →' link is added. Absent = no cap. |
| `children_count` | one_of | Child Styles | What this listing's folder cards say they count. false hides the count; text replaces "N articles", with {n} standing for the number, e.g. "{n} productions". Put a singular form first, split by \|, to use it when the number is 1 (the first \| always splits; an empty form hides the count): "{n} production\|{n} productions". Applies to the cards this page lists, not to the folder's own page. Unset, the cards say what `[site] children_count` says. |
| `children_more` | string | Child Styles | Wikilink to a page the 'More →' link should point at when children_limit truncates the feed. Fires even when the feed is listing this page's own folder. `none` draws no link. |
| `children_covers` | string | Child Styles | Keep only pages with a cover or a first picture. "only" — e.g. the home page of an artist's site lists the latest works that have a picture. Absent = no filter. |
| `children_when` | string | Child Styles | Keep only events that have ended ("past") or not ("upcoming"); a page with no start or date is past, and an event whose start is empty or unreadable is in neither. Applied before children_limit. Absent = no filter. |
| `children_motion` | string | Child Styles | With children_pictures on a summary listing, slide each row's strip of pictures sideways in a loop ("marquee"), rows alternating direction. Pauses on hover and focus, and stays still for readers who ask for less motion. Absent = a still strip. |
| `children_pictures` | integer | Child Styles | On a summary listing, draw up to N of each page's own pictures (2 to 12) as a strip, in place of its one cover: a work feed with a strip of each project's pictures. Absent = one cover. |
| `cascade` | object | Child Styles | Frontmatter values to push to all descendant pages; the page that declares it is not included, so set the value on it directly too |
| `logo` | string | Whole Site | Site logo image path (rendered before site name in nav) |
| `tagline` | string | Whole Site | A phrase that follows the site name in the home page's browser-tab title and its link-preview title ("Name - tagline"). Every other page's title, the nav and the feed keep the plain site name |
| `nav` | boolean | Whole Site | Whether to show in site navigation. When unset, a page at the site root that would otherwise be navigational still stays out if it has `listed: false` |
| `footer` | boolean | Whole Site | Show as a link in the site footer |
| `home` | boolean |  | Mark this file as its folder's home page (survives folder rename) |
| `analytics` | object |  | Analytics configuration (site-level, read from homepage only) |
| `uid` | string |  | Stable note identity: 8 hex chars derived from the page's path and bytes, the same on every machine, and written into the page's frontmatter by the publish that first puts it online (a build or preview never writes it). Once written it stays when the page moves or changes, so it cannot be recomputed from the current path or content, and is unrecoverable once lost (auto-generated) |
<!-- auto:end:page-fields -->

## Titles and addresses

A file's name is its title: `About me.md` is titled "About me", and `隐私.md` is titled "隐私". Name each file after its title, in its own language, and most pages need no `title:`.

When the name has spaces or isn't in Latin letters, give the page a short address with `url:`. `About me.md` with `url: about` is published at `/about/`. Renaming the file in moss updates every link to it, and so does `moss rename <old> <new>` in a terminal. More on addresses: [[Folders and addresses#Choosing an address]].

The title is drawn at the top of the page. If the page opens with a `# Heading` that says the same, it is shown once. `title: ""` leaves the title off, for a page that makes its own opening; a folder's home page never draws one.

## The description

`description:` is the line under a page's title in lists, and its summary when the link is shared or found in a search. Without one, moss takes the page's first paragraph. It can hold *emphasis* and links, and isn't shown on the page itself. For a line under the title on the page, start the page with a `> quote` right after the `# Title`.

## Field values

### About the page

| Field | What it does |
|---|---|
| `title` | The title, when it should differ from the file's name |
| `description` | The summary in lists and link previews |
| `subtitle` | A second line under the title, such as the title in another script |
| `date` | When it was published: `2024-06-15`, or a year or year and month alone, or a full time such as `2024-06-15T09:30:00Z` |
| `author` | A name, or a list of names; each gets a page listing their work |
| `byline` | Credit lines under the title, one per line; links allowed |
| `tags` | Tags; each gets a page listing the pages that carry it |
| `lang` | The page's language when moss can't tell (`en`, `zh-hans`, `zh-hant`); see [[Folders and addresses#How moss tells the language]] |

### Where it shows

| Field | What it does |
|---|---|
| `nav` | `true` puts the page in the top navigation; pages at the site's top level are in it unless `nav: false` or `listed: false` |
| `nav_label` | A shorter name for the navigation and footer |
| `order` | Its place in navigation and lists; smaller comes first |
| `breadcrumb` | On the home page, `true` shows the trail of sections on every page and `label` shows each page's section as a small link above its title; on any other page, `false` hides it there |
| `footer` | `true` adds the page to the footer's links |
| `draft` | `true`: only in your preview, never published |
| `listed` | `false`: published, but left out of lists, feeds and the sitemap |
| `search_engines` | `false` asks search engines not to index it, and keeps it out of every list and the site's search |
| `members` | `subscribers` or `paid` keeps the page for your readers; see [[Data files#Subscribers]] |

How these decide what is built and listed: [[Folders and addresses#Visibility]] and [[Folders and addresses#Navigation and footer]].

### Children

These are set on a [[Folders and addresses#Folder pages|folder's home page]] and shape the list of pages under it.

| Field | What it does |
|---|---|
| `children` | `false` leaves the list off; `"[[news]]"` lists another folder's pages instead |
| `children_style` | `list`, a compact index by year · `summary`, rows with a picture and description · `lead`, a summary whose first page leads · `grid`, cards · `stream`, each page whole, one after another |
| `children_group` | A property name, `year`, `upcoming` or `none`. Use `property:year` for a property named `year`. |
| `children_depth` | `direct` for the folder's own pages, `all` for every page beneath it |
| `children_limit` | Show at most this many, with a "More →" link to the rest |
| `children_covers` | `only` lists only pages with a picture |
| `children_count` | What a folder's card says it counts: `"{n} productions"`, or `false` to hide it |

Without `children_style`, moss picks: `summary` when more than half the pages have a picture or description, or all but three do, otherwise `list` when any has a date, otherwise `grid`. To place the list somewhere else, or another folder's list, see [[Writing syntax#Folder listings]].

#### Sort

`sort` sets the order of a folder's list:

| Value | Order |
|---|---|
| `date` | Newest first, each card showing year and month |
| `date-asc` | Oldest first |
| `order` | By `order`, smallest first; pages without one come last |
| `title` | A to Z |
| `[intro, setup]` | These pages first, in this order, then the rest |

When `sort` is missing, pages with an `order` in the listed folder come first, lowest number first. If at least half of the remaining pages have dates, those pages sort newest first with undated pages last. Otherwise the remaining pages sort by title. If half or more of all the listed pages, including subfolder cards, have their own `order` set in this folder, the listing hides dates and year headings. When fewer than half are pinned, the pins sit above the first year heading.

Pages with the same `order` (or none) list dated pages first, newest first, then by filename. `order` belongs to the folder the page lives in. A page pulled up from a subfolder or included with `also_in` doesn't bring its number into another folder's listing, even to break a tie on the same date. Explicit `sort: order` uses those numbers too. A dated subfolder's own card can sit among the pages by date when there are no year sections. ^sort-order

### Events

A page with `start:` is an event. `date:` stays the day you posted it.

| Field | What it does |
|---|---|
| `start` | When it begins: `2026-11-01` for all day, or `2026-11-01 14:00` |
| `end` | When it ends, in the same form; an all-day `end` includes that day |
| `timezone` | Where the times are, such as `Asia/Taipei` |
| `status` | `cancelled`, `postponed`, `moved-online` or `rescheduled` |
| `tickets` | The address for tickets or sign-up |
| `online` | The address to attend online |

Write the time as the clock reads where it happens (`14:00`, no offset), and name the zone in `timezone:`. moss warns when `end` comes before `start`.

Without an explicit sort, `children_when: upcoming` (or `when:upcoming` in an embed) lists only upcoming events, soonest first. Numbering those events does not pin them or hide their dates.

With `children_group: upcoming` (or `group:upcoming`) and no explicit sort, the upcoming run is shown first, soonest first. Pins apply only to the rest of the list, after the upcoming events. A limit counts from the start of the upcoming run, so a single slot shows the next event if there is one.

### Places

`location:` names one or more places from `.moss/places.toml`, and the page shows them on a small map. `route: true` joins them, in the order written, as a route with numbered stops. A country is too wide a point for a route, so it stops the route and the build says which stop. `map: false` hides the page's map, and `map: true` shows one even where the site shows none.

A place with no `lat` and `lng` still works: the build notes it and leaves it off the maps. To drop the "Location:" line from every page, set `line = false` in the place kind's `[terms.<key>]` table in `.moss/config.toml`. A map anywhere in the writing is in [[Writing syntax#Maps]].

### Media

| Field | What it does |
|---|---|
| `cover` | The picture that stands for the page in lists and cards; `false` for none |
| `cover_type` | `image`, `video` or `iframe`, when moss can't tell from the file |
| `logo` | The site's logo, shown before its name at the top |

Without a cover, lists use the page's first picture. More in [[Writing syntax#Cover images]].

### Layout

| Field | What it does |
|---|---|
| `content_width` | `wide` for grids and tables, `full` for the site's full width, `screen` to let grids and bands reach the window's edges |
| `typesetting` | `vertical` sets the page in columns from right to left, for Chinese and Japanese |
| `title_block` | `after-picture` puts the title under the page's first picture; `beside-picture` beside it |
| `chrome` | `none` draws the page without the site's header and footer, for a page that stands alone |
| `contents` | `pictures` shows a small picture of each section in the contents beside the page |
| `reader_controls` | `false` removes the text-size button beside a dated page's date |
| `color` | An accent colour (`#3a6`) for this page, or on a folder's home page for the whole folder |

To set any of these for a whole folder, use `cascade` (below).

### Series and cross-listing

| Field | What it does |
|---|---|
| `series` | On a folder's home page, `true` adds previous and next links to its pages, and a list of `[[pages]]` sets their order; on one page, `false` takes it out |
| `also_in` | Other folders whose lists also show this page |

Ordering a folder doesn't make it a series; only `series:` does.

```yaml
---
title: Building a Trellis
also_in:
  - projects
  - featured
---
```

### Advanced

| Field | What it does |
|---|---|
| `cascade` | Settings passed to every page beneath this one |
| `url` | The page's address, when it should differ from the file's name |
| `translationKey` | Joins translations whose file names differ; see [[Folders and addresses#Different filenames]] |
| `uid` | The page's lasting identity, written by moss the first time it is published |
| `layout` | `page` or `article`, when moss's choice isn't the one you want |
| `partial` | `true` for a piece that only appears inside other pages; it has no address of its own |
| `comments` | `false` turns comments off on this page |
| `external_url` | The page's real home elsewhere on the web; links and cards point there |
| `review_of`, `rating` | The address of what the page reviews, and a rating from 1 to 5 |

`cascade` saves writing the same lines on every page. The page that sets it isn't included, so set the value there too if it needs it:

```yaml
---
title: Dashboards
cascade:
  content_width: full
  comments: false
---
```

`uid` is rarely written by hand. If you do, put it in quotes (`uid: "12345"`): a bare number can be read as a number and lost.

## Settings of your own

A site can add its own settings in `.moss/config.toml`, each with a type that moss checks on every page. `place = "facts"` shows the value beside the page:

```toml
[fields.venue]
type  = "text"
place = "facts"
label = "Venue"
```

A page then writes `venue: The Old Mill`. Other types are `number`, `date`, `period`, `choice` and `pages`. Quote non-ASCII field names in TOML, as in `[fields."階段"]`. A setting can't replace one of moss's own. The table's keys are in [[Configuration]].
