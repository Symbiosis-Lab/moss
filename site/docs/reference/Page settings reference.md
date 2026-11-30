---
title: Page settings reference
url: page-settings
uid: 83bb3585
weight: 1
description: "Every page setting, its values and the rules around it."
translationKey: docs-reference-page-settings
builds_on: ["[[Page settings]]"]
---

A page's settings are lines between two `---` lines at the top of its Markdown file, in YAML. Other tools call them frontmatter. The editor shows them as chips above the page. For the agent's procedure, run `moss guide authoring`.

```yaml
---
date: 2024-06-15
description: A short summary for lists and link previews.
---

The page starts here.
```

Every setting is optional. A file with none is still a page, titled by its name. moss ignores a setting it doesn't know, and the editor points it out, often with the one you meant. To keep a detail of your own, such as a venue or a catalogue number, declare it ([[#Settings of your own]]).

## All fields

<!-- auto:start:page-fields -->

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
| `weight` | Its place in navigation and lists; smaller comes first |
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
| `children_group` | `year`, `upcoming` or `none` |
| `children_depth` | `direct` for the folder's own pages, `all` for every page beneath it |
| `children_limit` | Show at most this many, with a "More →" link to the rest |
| `children_covers` | `only` lists only pages with a picture |
| `children_count` | What a folder's card says it counts: `"{n} productions"`, or `false` to hide it |

Without `children_style`, moss picks: `summary` when most pages have a picture or description, otherwise `list` when any has a date, otherwise `grid`. To place the list somewhere else, or another folder's list, see [[Writing syntax#Folder listings]].

#### Sort

`sort` sets the order of a folder's list:

| Value | Order |
|---|---|
| `date` | Newest first, each card showing year and month |
| `date-asc` | Oldest first |
| `weight` | By `weight`, smallest first; pages without one come last |
| `title` | A to Z |
| `[intro, setup]` | These pages first, in this order, then the rest |

When `sort` is missing, a folder where any page has a `weight` sorts by weight, one where at least half the pages have a date sorts by date, and the rest sort by title. A folder with its own `date:` sorts among the pages by that date. ^sort-order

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

A page then writes `venue: The Old Mill`. Other types are `number`, `date`, `period`, `choice` and `pages`. A setting can't replace one of moss's own. The table's keys are in [[Configuration]].
