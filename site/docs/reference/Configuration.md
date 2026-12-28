---
title: Configuration
url: configuration
order: 4
description: "Every setting in `.moss/config.toml`, services included."
builds_on: ["[[How moss works]]"]
---

A site's settings live in one plain text file, `.moss/config.toml`, in [TOML](https://toml.io). The moss app's Settings write the same file, so you can change a setting in either place.

```toml
min_moss_version = "0.15.28"

[site]
url = "https://example.com/"
header = "nav"
search = true

[redirects]
"/old-post/" = "/writings/new-post/"
```

moss reads the file on every build. A misspelt key or a value of the wrong type in `[site]` is reported as a problem that says what to write instead. A misspelt key in `[fields]`, `[map]`, `[members]` or `[services.booking]` is reported as a problem too, and in `[members]` and `[services.booking]` it is an error; in the other tables it is ignored without a word.

## The top of the file

| Key | Meaning |
|---|---|
| `min_moss_version` | The oldest moss allowed to build or publish the site, such as `"0.15.28"`. An older moss refuses rather than build it wrongly. |
| `schema_version` | The shape of this file. moss writes it and moves an older file forward on its own; a version newer than the moss you run is refused. |
| `environment` | Which moss service the site publishes to: `"production"` (the default), `"staging"` or `"local"`. Set it with `moss env`. |

## `[site]`

How the site looks and behaves as a whole. The site's name is not here: it is the title of the front page.

<!-- auto:start:site-settings -->
| Key | Type | Default | Description |
|---|---|---|---|
| `ai_answers` | bool | unset | Whether AI assistants may read pages to answer a person's question. false asks them not to in robots.txt and stops publishing llms.txt. Unset follows `ai_policy`. |
| `publish_source` | bool | `false` | Publish the site's Markdown pages and data files, in their original folders, under `_moss/source/` with a README that says what they are. Drafts, members-only text, private comments, pages out of search and front matter fields no page shows are left out. Replaces `archival`. |
| `ai_policy` | string | `standard` | A name for a state of the three switches: "standard" (search engines and AI answers allowed, AI training asked not to), "unrestricted" (all allowed) or "restricted" (all asked not to). A site that sets none of `search_engines`, `ai_answers` and `ai_training` keeps the robots.txt this name has always written; "restricted" also stops llms.txt. |
| `ai_training` | bool | unset | Whether AI companies may train models on the site. false asks the known training crawlers not to in robots.txt, adds `noai, noimageai` to every page and reserves text-and-data mining in /.well-known/tdmrep.json. Unset follows `ai_policy`. |
| `atproto_did` | string | unset | The account identifier (`did:plc:…` or `did:web:…`) that lets the site's domain serve as a Bluesky handle. The build writes it to `.well-known/atproto-did`. |
| `children_count` | string | unset | What every listing's folder cards, and term cards whose kind sets no `count`, say they count, as a listing page's own `children_count:` takes it: text with {n} for the number and an optional singular form first, split by \|, a table of text per language, or false to hide the count. A page's own `children_count:` overrides it. |
| `block_width` | string | unset | The width every top-level grid and fenced-div band takes when it has no width word of its own: "body", "wide", "page" or "screen". The text column and its margin notes stay as they are. A page's own `block_width:` overrides it. |
| `colophon` | bool | `true` | Show moss's one-line colophon as the footer's last line; false leaves it out of every page. |
| `color_scheme` | string | `auto` | Colour scheme: "auto" follows the reader's saved choice or OS preference; "light" and "dark" fix the palette and omit the theme toggle, keeping search and language controls. |
| `comments` | bool | unset | false hides comments on every page; true shows them on pages that do not set `comments:` themselves. Unset follows each page's plugin default. |
| `content_width` | string | unset | Width preset of the reading column, "wide", "full", or "screen" (the full column with `block_width = "screen"`). A page's own `content_width:` overrides it. |
| `credit` | string | unset | The site's own one-line credit, inline Markdown, shown before moss's mark in the colophon: `Designed by [Example Studio](https://example.org) · (mark)`. Not shown when `colophon` is false. |
| `date_style` | string | `written` | How cards and listing rows write a full date. "written" shows the month (Dec 2026); "written-day" keeps the day, as the page's own date line writes it (Dec 3, 2026). A month or a year date shows as written either way, and `datetime` attributes and feeds do not change. |
| `embeddable_on` | string[] | unset | Other sites that may show this one in an `<iframe>`, as origins, e.g. `["https://example.org"]`; at most 10. Sent with each publish to mosspub.com hosting, which otherwise lets only the site itself frame its pages. A value that is not a list of origins stops the publish. |
| `floating_nav` | bool | `false` | Let readers move around the site from a page's path (`breadcrumb: true` on the home page): pressing a folder's word opens the folder's pages, and the path comes back as a bar on scroll-up, on every page that has one. Where the page's sections are worth listing (at least two, each holding 80 words of paragraphs, quotes or list items) the bar also opens them, and on wide screens they stand in the left margin. `contents: pictures` brings both on its own page without this. |
| `hard_line_breaks` | bool | `true` | A single line break in Markdown renders as a line break, as in Obsidian. false restores CommonMark's soft wrap. |
| `heading_anchors` | bool | `true` | `false` leaves the permalink mark off every heading on every page. By default every section heading carries it; a `:::grid` cell's heading only when its id is named (`### Setup {#setup}`). Heading ids are written either way. |
| `header` | string | `brand` | Header layout: "brand" shows the site name first; "nav" shows the link list first, opening with a Home link. |
| `header_scroll` | string | `static` | Whether the whole header stays at the top while the reader scrolls: "static" scrolls away with the page; "sticky" stays. For a header that returns as a row on scroll up, set `floating_nav = true`. Ignored when `header` is "none". |
| `implicit_figure` | bool | `true` | A paragraph holding only an image becomes a figure, as in Pandoc. false keeps it a plain paragraph. |
| `lang` | string | unset | Language of the default edition, published at `/`. Unset, it is detected from the pages. |
| `license` | string | unset | The licence of the site, stated in the README of the published source files (see `publish_source`). |
| `selection_tools` | bool | `false` | When a reader selects text, offer Share (a picture of the passage with the page's QR code) and Copy (the passage with its source). false ships neither, and no QR codes. |
| `link_preview` | bool | `true` | Show a preview popup when a reader hovers a link. false ships no preview script. |
| `locator` | string | `none` | Small locator map after each place line: "align-right", or "none" to leave it off. |
| `markdown` | bool | unset | Whether each listed page is also published as plain markdown, `index.md` beside its `index.html`, named in the page's head. Unset, it is on when the site allows both search engines and AI answers. A page that is unlisted, a draft or out of search by itself never has one. |
| `math` | bool | `true` | Typeset math in pages. false turns math rendering off. |
| `me` | string[] | unset | Profile addresses on other sites, e.g. `["https://social.example/@ana"]`. Each is written as `<link rel="me">` in the head of every page but media and notebook viewer pages, which is how Mastodon marks the site as verified on that profile. http and https only. |
| `rss_footer` | bool | `false` | Show a link to the RSS feed in the footer, when the site has a feed. Unset is off. |
| `search` | bool | `false` | Build the client-side search index and show the search button. |
| `search_engines` | bool | unset | Whether search engines may list the site. false adds `noindex` to every page (search engines stay free to read pages, so they see it), asks AI search crawlers not to in robots.txt and drops its Sitemap line. Unset follows `ai_policy`. |
| `sections` | bool | `false` | true wraps each `##` heading of every page, and what follows it up to the next, in a `<section>` as wide as the window, its text in the column, for a theme to style with `article > section`. A page's own `sections:` overrides it. |
| `series_position` | bool | `true` | Show where a page sits in its series ("2 of 4") under previous and next. false leaves the arrows and the series link. |
| `share_cover` | string | `auto` | Which picture a page's link preview shows when its cover is not landscape. "auto" shares a landscape cover as it is and a portrait or square one inside moss's generated card. "as-is" shares a page's own cover, or its first usable body picture, whatever its shape; only a page with no picture gets the generated card. Any other value stops the build. |
| `sharing_cards` | bool | `true` | Draw a card for the link preview of a page with no picture, and of one whose cover is not landscape. false draws no card: a page with a picture shares it whatever its shape, a page with none shares no picture, and the next publish removes the cards already online. |
| `typesetting` | string | unset | "vertical" sets the text in vertical columns, for CJK sites. Unset is horizontal. |
| `url` | string | unset | The address the site is published at, path included when it is served under one: "https://example.org/" or "https://example.edu/~alice/". Canonical links, feeds and the sitemap start with it, and every link the site makes is put under its path. Replaces `domain`, which is still read when `url` is absent. |
<!-- auto:end:site-settings -->

### Search and AI switches

`search_engines`, `ai_answers` and `ai_training` are the same switches as **Search & AI** in the app:

```toml
[site]
search_engines = true
ai_answers = true
ai_training = false
```

- `ai_training = false` asks eight training crawlers, among them GPTBot, ClaudeBot and Google-Extended, not to read the site in `robots.txt`, adds `noai, noimageai` to every page, and reserves text and data mining in `/.well-known/tdmrep.json`.
- `search_engines = false` adds `noindex` to every page, drops the sitemap line from `robots.txt`, and asks the AI search crawlers, such as OAI-SearchBot and PerplexityBot, to stay away. Google and Bing are never blocked, because they have to read a page to see its `noindex`.
- `ai_answers = false` asks assistants such as ChatGPT-User and Claude-User not to fetch pages, and stops publishing `llms.txt`.

A site that sets none of the three gets only the `robots.txt` request against training. Setting any one of them turns on the full set: the page tags and `tdmrep.json` too. `ai_policy` sets all three together (`"standard"`, `"unrestricted"`, `"restricted"`); a switch set on its own wins over it.

### Search box

`search = true` gives every page a search box at the next build (off by default; the app's **Search box** switch in Site settings writes it). The search runs in the visitor's browser. It finds every published page; Chinese text is split into words; the members-only part of a page and the not-found page are left out; a site that asks search engines to stay away keeps its own search whole.

### Domain

The domain is `[site] url`, kept in the folder so it moves with the site; `moss domain link` writes it. A domain bought in moss can be moved to another of the owner's sites from the app's **Domain** box.

| DNS host | Status | How |
|---|---|---|
| moss | Built in | Buy the domain in moss: nothing to set |
| Any DNS host | Any service | Add the records moss shows |

If a purchase takes longer than a few minutes, moss keeps trying, even after the connection drops. moss sets the records and gets the certificate for a domain bought through it; for a domain you own, it shows the records to add and checks them.

## Redirects, terms, forms and readers

The newsletter's provider is `[channels.email]`, below; its API key is in `[services.email]` under Services.

<!-- auto:start:config-tables -->
### `[redirects]`

Keep an old address answering after a move: old address = new address, both site-absolute. Once the site has been published, a page renamed under the same uid is redirected without an entry.

```toml
[redirects]
"/old-post/" = "/writings/new-post/"
```

- Both sides are site-absolute; the new side is an address this site serves or an https:// URL.
- A page address (/old/ or /old) or an .html file gets a forwarding page.
- Any other file can only be sent to another non-HTML file of the site, and gets a copy of the file the site serves there (for a picture, the processed one), so both addresses give the same bytes; any other target is reported and does not redirect.
- When both sides are folders of this site (ending in /, with no # or ?), the line also moves everything under the old folder: each page and .html file served under the new folder gets a forwarding page at the same path under the old one, and every other file a copy of the served file. A folder line naming the site root, or a new folder that contains the old one, moves no folder.
- An old address the site still serves keeps what it serves; a line that changes nothing is reported.
- A line here is served over a .moss/redirects.json entry for the same old address; a line that is reported and does not redirect leaves that entry working.
- An old address with capitals or spaces in a folder name cannot be a file path, so it is reported and does not redirect.
- No list of redirects is published: each old address answers through its own forwarding page or copy.

### `[properties.stage]`

Declare a property by its frontmatter key. A choice gives the editor a menu. A named type collects pages by value.

```toml
[properties.stage]
type = "choice"
of = ["Open", "Closed"]
```

- Use a built-in type or the key of a table under `[types]`.
- `of` accepts a list of values or a table mapping stored values to labels.
- Existing `[fields]` declarations still work. A property with the same key takes precedence.

### `[types.people]`

Collect pages by name at `/people/<name>/`. A name shared by several properties gets a single page with a section per role.

```toml
[types.people]
properties = ["author", "editor"]
```

- `properties` gives the roles in display order. Omit it to use the order of properties with `type = "people"`.
- The display settings below for `[terms.<key>]` also apply here. Use `properties` in place of `fields`.

### `[terms.<key>]`

One term kind: a namespace of generated pages (`/<key>/<name>/`) fed by frontmatter name-list fields. `[terms.tags]` and `[terms.authors]` adjust the two built-in kinds; `[terms] tags = false` turns one off.

```toml
[terms.authors]
fields = ["author", "editor"]
```

- `fields`: the frontmatter name-list fields that feed the kind. `[terms.tags]` and `[terms.authors]` may leave it out and keep their built-in field.
- `title`: the kind's name, text or a table of text per language.
- `count`: a term card's count wording with `{n}`, text, a table per language, or false to hide it.
- `type`: `"place"` makes a place-typed kind.
- `explorer`: false turns off a place-typed kind's interactive map.
- `line`: true draws the kind's names on a page as links, one line per field, false draws none. Defaults to true for a place-typed kind and false for any other.
- `cards`: true shows the kind's names on listing cards.
- `nav`: true adds the kind's root page to the nav bar.
- `order`: an integer placing the kind's nav entry among the pages by their `order:` (`weight` is its older name).
- `landscape`: `"detail"` makes a place-typed kind draw from the pack in `.moss/maps/`.
- `shapes`: a GeoJSON or TopoJSON file in the site, or a list of them, whose regions frame a place-typed kind's region pages.
- `sort`: a list of term names, the order of the kind's root and of its bars; names left out follow by title. Without it, the order of its fields' `of`.

### `[forms.<name>]`

One request form, by its ID. Only the listed answers can enter new Markdown pages. The complete response stays in the private archive.

```toml
[forms.<name>]
publish_fields = ["organisation", "description"]
inbox = "Inbox"
title = "organisation"
```

- Use stable field IDs. Never reuse an ID for a different question.
- An absent, empty or invalid list creates no page. Missing or changed field types keep the response in the archive. Email, telephone and Other text boxes stay private.
- The inbox stays unpublished. Review each page before moving it out. Changing the selection leaves existing pages untouched.

### `[services.forms]`

Where the site's `:::form` blocks post: a form named `booking` posts to `<endpoint>/booking`. With no endpoint the build notes it (a note, so `--strict` still passes), published pages do not show the forms, and the preview shows them with sending simulated.

```toml
[services.forms]
endpoint = "https://forms.example/f"
```

- A post is application/x-www-form-urlencoded, with `_next` (the form's next= path).
- The build writes the site's forms to /_moss/commerce.json whenever the site has a form or this table.
- `enabled = false` turns the table off.

### `[members]`

Who may subscribe, which is what opens members pages. Published at /_moss/members.json for the host.

```toml
[members]
join = "open"
```

- `join` is open (default) or invite. Invalid values stop the build.
- `reply_to` is where readers' replies to the site's mail go; unset, the owner's sign-in email. One plain address, or the build stops. Kept beside the build output, never in it, and sent to moss alone; never in members.json.
- Members pages publish only the preview before <!--members-only-->; without a marker no body is public. Paid pages remain restricted.
- `access:` also takes the name of a list kept in `.moss/lists/<name>.csv` (an `email` column, at most 5,000 rows and 512 KB). The file is sent to the host and never published; a page naming a list with no file stops the build.

### `[services.booking]`

What the site offers for booking, published as the `booking` object of /_moss/commerce.json for a booking service to read: `endpoint`, `timezone`, `currency`, `services.<id>` (hourly: `per_hour`, `hours.min`, `hours.max`; fixed: `minutes`, `price`; then `fields`, `labels` and an optional `deposit` of `percent`, `hold_hours` and `balance_days_before`), `open.<day>` start windows, `start_every`, `notice_hours`, `horizon_days`, `cancel.full_before_hours`, `cancel.late_percent`, and `pages.book`, `pages.done`, `pages.manage`, with `pages.desk` when a service takes a deposit.

```toml
[services.booking]
timezone = "America/Los_Angeles"
```

- Amounts are integer cents in `currency`, a lowercase ISO code.
- A key moss does not know, or an offer that breaks a rule, is a build problem, and the offer is left out of commerce.json until it is fixed; the site's forms and other services are not affected.
- Each page is a path on the site, starting with a single `/`, that the build must write.
- When an installed plugin named `booking` declares `public_data`, the table is the plugin's: moss writes no `booking` object and checks none of these rules.
- `enabled = false` turns the table off.

### `[channels.email]`

The newsletter. `provider` names a mailing-list service the site's subscribers and their answers to the subscribe form also go to, published as `subscribe.newsletter` of /_moss/commerce.json for seta to deliver; unset or empty, subscribers go to no other service.

```toml
[channels.email]
provider = "sendgrid"
```

- A name with no plugin in the folder warns with `moss plugin install <name>`. A value that is not a name, a plugin that is not a newsletter provider, or the line on a site seta does not serve, is a build problem. Each is left out of commerce.json until it is fixed, and the build goes on; only --strict fails it.
- The service's API key never goes in the folder: it is given to seta.
<!-- auto:end:config-tables -->

## Services

Each part of the site that talks to an outside service has a `[services.<part>]` table; forms, booking and the newsletter's provider are above, under Redirects, terms, forms and readers. A table that is present counts as on, unless it says `enabled = false`. On a site published with moss, analytics, the newsletter and forms are on without a table; comments always need one.

| Table | Keys |
|---|---|
| `[services.analytics]` | `provider` (`"goatcounter"`, or the name of an analytics plugin in the folder), `script` (the counter's script address) and `site_id` (for a plugin). With no `script`, moss uses the front page's `analytics:` setting. |
| `[services.comments]` | `provider` (`"artalk"`) and `server_url`, to use your own comments server instead of moss's. |
| `[services.email]` | `provider` (`"buttondown"`) and `api_key`. |
| `[services.<plugin>]` | A plugin's own site settings, with the keys its manifest declares under `contributes.site_settings` ([[Plugin reference]]). |

`moss provider connect` and `disconnect` write these for you.

## Providers

Each part of a site can be served by moss, by another service, or by a plugin. "Built in" means nothing to set on a site published with moss.

### Hosting

| Host | Status | What it takes |
|---|---|---|
| moss | Built in | An email address |
| GitHub Pages | Plugin | A GitHub account |
| IPFS | Plugin | A Pinata account, or your own IPFS node |
| OnionPress | Plugin | Nothing: the site gets a `.onion` address on the Tor network |
| Your own server | Built in | A server you can reach over SSH or SFTP |
| Any other host | Any service | Upload the folder `moss build` writes |

The host is chosen under **Publishing** in the site's settings, or by `[hooks] deploy`:

```toml
[hooks]
deploy = "github"   # or "ipfs", "onionpress"; leave it out to publish with moss
```

Your own server is set with `moss publish <folder> --to deploy@example.com:/var/www/html`, which writes `[deploy.server]` and `deploy = "server"`.

The next publish goes to the new host; the old host keeps the last copy sent to it until taken down there. For GitHub Pages, the gear button at the right edge of the window opens the site's settings, and **+** under the tabs adds the host: moss shows a code to enter on GitHub to sign in, creates the repository if it does not exist, turns on Pages and pushes the built site. On any other host, the subscribe box, visit counts and members-only pages don't work, and forms need a service of their own.

### Analytics

| Provider | Status | What it takes |
|---|---|---|
| moss | Built in | Nothing to set |
| GoatCounter | Any service | Your GoatCounter address |
| Another analytics script | Any service | The script's address |

```toml
[services.analytics]
provider = "goatcounter"
script = "https://yoursite.goatcounter.com/count"
```

For another service, `script` alone adds its script to every page, which works for a script that needs only its address. A site hosted by moss is counted without any setting; a site published elsewhere is counted only with a `script` or an analytics plugin. Visits already in the folder stay, and a new service counts from the day of the switch.

### Comments

| Provider | Status | What it takes |
|---|---|---|
| moss | Built in | Nothing to set |
| Your own Artalk server | Any service | Its address |

```toml
[services.comments]
enabled = true
```

Comments are off until enabled. On a site published with moss, moss runs them, and each build or publish brings in the comments that have arrived. To use your own [Artalk](https://artalk.js.org/) server on any host, add its address:

```toml
[services.comments]
enabled = true
server_url = "https://comments.example.com"
```

### Forms

A form needs no setting when the folder has a site on moss's service. To send entries to another service, give its address; each form posts to that address followed by `/` and the form's name (see `[services.forms]` above). Without a site on moss's service a form shows only once an endpoint is set. `enabled = false` turns every form off.

| Provider | Status | What it takes |
|---|---|---|
| moss | Built in | Nothing to set |
| Any form service | Any service | The address it takes entries at |

### Subscribers

| Provider | Status | What it takes |
|---|---|---|
| moss | Built in | Nothing to set |
| A list from Substack, Kit or Ghost | Coming soon | The export file from that service |
| Another newsletter service | Any service | A link to its own sign-up page |

The newsletter sends from sites published with moss; a site on another host cannot send from moss yet. A sign-up page elsewhere is a link on the site, in a button block if wanted; that service keeps the list and nothing of it comes back to the folder. People added with **+ Add** get no confirmation email. On a site in several languages the language is picked first, so each reader hears from the site in theirs. Replies to a letter go to the email in settings (**Reply-to**, `[members] reply_to`).

### Members-only pages

Anyone can subscribe and read, unless `join = "invite"`: then only readers already on the list, added or imported, can open members-only pages.

```toml
[members]
join = "invite"
```

Members-only pages need a host that checks who is subscribed, so they work on sites published with moss; on another host everyone sees the public version. If a publish would open a page that was members-only to everyone, moss asks first.

### Channels

Copies link back on their own. `link_back = false` under `[syndication]`, or under `[channels.<name>]` for one network, leaves the link off.

| Network | Status |
|---|---|
| Email to your subscribers | Built in |
| Bluesky | Plugin |
| Mastodon | Plugin |
| X | Plugin |
| LinkedIn | Plugin |
| Threads | Plugin |
| Matters | Plugin |

## `[channels.<id>]`

One table per channel, the networks each post is copied to (see Channels under Providers). The table being there is what turns the channel on; it can be empty.

| Key | Meaning |
|---|---|
| `link_back` | `false` leaves the line linking back to your page out of this channel's copies. |

`[syndication] link_back = false` sets the same for every channel; a channel's own `link_back` wins.

## `[properties.<name>]` and `[fields.<name>]`

The two spellings accept the same built-in types. A property may also name a type defined in `[types]`. For example, `[properties.editor]` with `type = "people"` adds that role to `[types.people]`. Give a named property a label or an `of` list to customize its menu. A property takes precedence over a field with the same key. A type takes precedence over a matching `[terms]` entry. Both conflicts produce a warning.

Existing folders keep working. To preview a conversion, run `moss migrate . --properties`. Review the diff before adding `--apply`. The conversion updates the minimum moss version and leaves Markdown untouched. If the file mixes the two formats, resolve the declarations by hand first.

Declares a page setting of your own, such as a year, a role or a place, so moss checks its value and draws it on the page ([[Page properties reference]]). In the app, typing a new name into the + search of a page's settings and choosing New setting writes one of these with `place = "facts"`, for a `text`, `number`, `date`, `url` or `page`.

| Key | Meaning |
|---|---|
| `type` | Required. `text`, `number`, `date`, `url`, `choice`, `period`, `count`, `page`, `pages` or `group`. |
| `of` | For a `choice`, or a name-list field a `[terms]` kind reads, the allowed values (a list, or a table of value = label); a name list's values set its kind's root order and name its term pages. For a `group`, its parts in order: declared fields, `title` or `date`. |
| `place` | Where moss draws it: `eyebrow`, `subtitle`, `facts`, `key-figure`, `end` (for `page` and `pages` only) or `none`. A `group` needs one. |
| `label` | The name shown beside the value; a string, or a table with one per language. |
| `text` | For a `url`, the link's text. |
| `in` | The folders whose pages take the field. |
| `card` | `true` also shows it on the page's card in listings. Not on a `group`. A `url` with `text` is drawn there as its own link (`.moss-card-action`). |
| `until` | For a `url` with `card = true` and `text`, a `date` field: the card's link is gone after that day. |
| `pictures` | With `place = "end"`, how many pictures each linked page shows, 1 to 12. |

What a page writes for each type, and what plugins receive:

| Type | A page writes | Plugins receive |
|---|---|---|
| `text` | any text | the text |
| `number` | `48.1` | the number |
| `date` | `1930-10-12`, `1930-10` or `1930`; `1923?` uncertain, `~1930` approximate, `1930%` both | `{ value, precision, qualifier }` |
| `url` | `https://…` or `/path/` | the address |
| `choice` | one of the values in `of` | `{ value, label }`, the label in the page's language |
| `period` | `1927/1933` or `1927–1933`, `1927/..` for an open end, or one date | `{ start, end, open, text }`, each date as `{ value, precision, qualifier }`; `open` is true only for an interval with no end |
| `count` | `1,250 flats` | `{ number, noun, text }`, or `{ text }` when the value is not a number followed by a noun |
| `page`, `pages` | `"[[Page name]]"` or `"[[Page name\|text]]"`, or an `https://` address for a page elsewhere | `{ target, alias? }` per page of the site, `{ url }` per address |
| `group` | no value of its own: it names other fields in `of` and is drawn as one element (see below) | nothing; a page that writes a value for it gets a warning |

Quote a page link in frontmatter, since unquoted `[[…]]` reads as a nested list.

moss's own page settings can't be declared again, apart from `description`, `publisher` and `tagline`, which take a `place` and a `label`.

## Map layers

Detail layers show a historical map or today's streets under a site's places. A historical layer is drawn at build time from georeferenced scans kept in the site's folder, into static raster tiles, so the published site needs no map service. Streets layers are not drawn yet: moss reads and checks the declaration and tells the places explorer about it.

Declare a layer as a `[map.layers.<name>]` table:

```toml
[map.layers.atlas-1930]
kind = "historical"          # or "streets"
source = "maps/atlas-1930"   # a folder inside the site; for a historical layer, its plates
bbox = [-74.03, 40.68, -73.90, 40.88]   # west, south, east, north, in degrees
max_zoom = 17                # 10 to 19, default 16
budget = "40 MB"             # a warning when the tiles total more; an error under --strict
credit = "Atlas of the City, 1930. Example Public Library"   # else the plates' own credit
annotations = ["https://annotations.allmaps.org/maps/<id>"]  # optional: the plates' order, first drawn first
```

`kind` and `source` are required. `bbox` is optional: without it the frame is taken from the places in `.moss/places.toml` that have coordinates. A wrong value, a `source` that is missing or outside the site, or a `max_zoom` outside 10 to 19 stops the build and names the table and key. When a site declares a layer, every map figure gets an empty credit line in its corner, and the build writes a small `layers.json` beside the map data for the explorer.

The `source` folder is read by the build and not published: its pages and files are left out of the site, so no `/maps/` page appears and a link into it is a broken link. A `source` that is the whole site is refused. A site with `[site] archival = true` keeps the whole folder, scans included, in its source copy, with a README section naming where each plate came from: the published site holds a scan only as warped tiles, so the edition does not depend on the library's server staying up.

### Layers over each other

Atlas plates usually cover a few blocks each, so a layer made of plates alone gives separate patches with the moss landscape between them. A good setup is two layers: a whole-city, small-scale sheet as the base, and the plates as the detail. Declare them in that order. Layers are drawn in the order they are declared and a later layer covers an earlier one, so the plates sit over the city sheet and the city sheet fills everything the plates leave.

```toml
[map.layers.city-sheet]
kind = "historical"
source = "maps/city-sheet"       # one plate: the whole city, at a small scale
max_zoom = 14

[map.layers.block-plates]
kind = "historical"
source = "maps/block-plates"     # many plates, a few blocks each
max_zoom = 17
```

Where no layer draws, the moss landscape is not enlarged past the depth its data supports: its relief, sea floor and urban areas fade out as the map zooms deeper, and what is left is the theme's land tone.

The small maps that are drawn without scripts (a page's locator, a `style:map` embed, the map before the explorer loads) use the layers too. When every place on one of those maps has `precision = "exact"` and lies on a layer's plates, the map frames just those places, about a kilometre across at the closest, and shows the plates over the land tone, clipped to their printed edges and credited in the corner. The build writes one JPEG of the layer for each distinct frame beside the tiles, and it counts toward the layer's `budget`. A map with a city, region or country place keeps its wide frame, and so does a map with a place off the plates.

### What a historical layer's folder holds

Each plate (one georeferenced map sheet) is three files in the layer's `source` folder, named by one id, usually an Allmaps map id. The build reads only these files and never the network, so it makes no difference how they got there: a fetch plugin, or the recipe below.

- `<id>.annotation.json` is the georeference annotation as Allmaps publishes it (IIIF Georeference Annotation). The build uses `target.selector`, an SvgSelector whose `<polygon points="x,y x,y ...">` outlines the plate's printed area in full-image pixels; `body.features`, the control points, each with `properties.resourceCoords` as `[x, y]` in full-image pixels and `geometry.coordinates` as `[longitude, latitude]`; and `body.transformation`, a polynomial of order 1, 2 or 3 (a `thinPlateSpline` is drawn as a first-order polynomial, with a note). `target.source.id` is the image service's address, and `target.source.provider` may name the holder.
- `<id>.jpg` is the image, whole or a region of it, at any size.
- `<id>.region.json` says which part of the full image the jpg shows. Its fields: `region` (required) is `[x, y, w, h]`, the part the jpg shows, in full-image pixels, where the full image is the size `target.source` gives, so the whole image is `[0, 0, width, height]`; `scale` (required) is the jpg's pixels per full-image pixel, so the jpg is `w * scale` pixels wide; `credit` is the holder's name, shown in the map's corner (when empty, the annotation's provider is used); `rights` is the rights statement or its address, copied into the site's notice; `georeferenced_by` is optional, who made the georeference (a person or a project; write it for an annotation you made yourself) and appears in the notice when given; `source` is the image service's address (default: `target.source.id`); `annotation` and `image` name the other two files (default: `<id>.annotation.json` and `<id>.jpg`); `version` is `1`; `fetched` is a date for your own records.

A full-image pixel `(u, v)` is the pixel `((u - x) * scale, (v - y) * scale)` of the jpg. The control points, the outline and `region` are all in full-image pixels, so cropping or shrinking the jpg only means changing `region` and `scale` to match.

A plate that cannot be read (a file missing, invalid JSON, an outline or fewer than three control points that cannot be used, an image whose size is not the `region` at `scale` give, or a `region` outside the image size the annotation names) is a build warning naming the plate, and the other plates still draw. Plates are drawn in the order of `annotations` (matched by the id at the end of each address), then by id; where two overlap, the later one covers the earlier.

To make the three files by hand with only a shell and `curl`:

1. Find the plate's Allmaps annotation address, `https://annotations.allmaps.org/maps/<id>`, on the map's page at allmaps.org.
2. `curl -o <id>.annotation.json https://annotations.allmaps.org/maps/<id>`
3. Read `target.source.id` (the image service), `width` and `height` from it.
4. Before fetching, `curl <service>/info.json` and check its `width` and `height` equal the annotation's `target.source` `width` and `height`. If they differ, the library has changed its image since the annotation was made and the control points no longer fit it: redo the annotation (in the Allmaps Editor) before going on. The build refuses such a plate, with a warning that counts under `--strict`, rather than draw it in the wrong place.
5. Choose a region (the whole image is fine: `[0, 0, width, height]`) and a scale. Pick the scale so the jpg is no larger than the deepest zoom needs; about 0.25 is a good start for a sheet 9000 pixels wide.
6. `curl -o <id>.jpg "<service>/<x>,<y>,<w>,<h>/<round(w*scale)>,/0/default.jpg"` (for a IIIF Image API 3 service; use `full` in place of the region for the whole image, and `/0/default.jpg` in the path for version 2 as well).
7. Write `<id>.region.json` yourself. The values come from the steps above: `source` and the sizes from the annotation, `region` and `scale` from the choice you made, and `credit` and `rights` from the holder's catalogue page.

```json
{
  "version": 1,
  "annotation": "95abed283977b2cc.annotation.json",
  "image": "95abed283977b2cc.jpg",
  "source": "https://iiif.example.org/iiif/3/5222333",
  "region": [0, 0, 8873, 6224],
  "scale": 0.25,
  "credit": "Example Public Library",
  "rights": "No known copyright restrictions",
  "fetched": "2026-10-22"
}
```

The rights statement belongs to the holder, not to Allmaps. Copy it from the holder's catalogue page for the sheet, and read the holder's terms on that live page before publishing: moss records what you give it and cannot check it.

The build writes the tiles under `_moss/map.<hash>/layers/<name>/`, and only within 300 m of a place at the two deepest levels, so `max_zoom` costs space only where places are. The credit, each plate's source and rights, who georeferenced it and how well its control points fit (in metres) go into `NOTICE.txt`. Tiles over `budget` are a warning, an error under `--strict`. A rebuild draws again only when a plate, the layer's settings or a place's coordinates change. Notes, never failures, point out a place outside every plate, a plate outside `bbox`, a plate no page's places touch (with what its tiles cost), and a plate whose control points stray from their fit by more than 30 m.

`moss map bbox` prints the frame and a `max_zoom` for your places ([[Command line]]).

## `[build]`, `[history]` and `[editor]`

| Key | Meaning |
|---|---|
| `[build] passthrough` | Paths copied into the site as they are, such as a folder of HTML; a leading `!` leaves one out. |
| `[build] guest` | Folders anyone may write in, such as a shared cloud folder: `guest = ["Gifts/New"]`. A page there is its name, its text and its http and https links, and stays out of search engines; a folder inside one publishes only when it is named too. |
| `[build] plain` | Folders whose pages hold text, links and pictures only: `plain = ["Gifts"]`. They are the site's own otherwise, with index pages and a place in search engines. |
| `[build] keep_generations` | How many past builds moss keeps on this computer; 3 if unset, never fewer than 2; on a disk that cannot copy files cheaply, 2. |
| `[build] prune_orphaned_images` | `false` keeps processed pictures no page uses any more. |
| `[history] enabled` | `false` stops each publish from saving a version in `.moss/history/`. |
| `[editor] attachment_folder` | The folder, inside the site, where pictures you paste into the editor go. Unset, they go beside the page. |

## `[hooks]`

| Key | Meaning |
|---|---|
| `deploy` | Where `moss publish` sends the site: `"moss"`, `"server"` (your own server over SSH, which `moss publish --to` sets up) or the name of a deploy plugin (see Hosting under Providers). |
| `process` | The plugins whose `process` hook runs before each build, in order. |

## Written by moss

Some tables are kept by moss commands. Leave them to the command:

- `[deploy]` and `[deploy.server]`: written by `moss publish`.
- `[site] url`: written by `moss domain link`.
- `environment`: written by `moss env`.
- `[channels.email] provider` and the `[services.*]` providers: written by `moss provider connect`.
- `[redirects]`: `moss import` adds lines for the old addresses of the pages it brings in, and keeps the ones you wrote.

`[plugins.<name>]` is read for a plugin whose folder has no `config.json` or `config.toml`, and is never shown to plugins.

## What plugins see

A plugin's `process` hook is given this file as `site_config`, without the `[plugins]` table and without any key whose name looks like a secret (`token`, `secret`, `password`, `api_key` and the like). Keep keys and passwords out of the rest of the file all the same: it is in your folder, and in git if the folder is.
