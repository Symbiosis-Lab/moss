---
title: Folders and addresses
url: addresses
uid: 5d93a1b7
order: 3
description: "How folders, files and settings become addresses, navigation, the footer and languages."
translationKey: docs-reference-addresses
builds_on: ["[[Folders and pages]]"]
---

Every `.md` file in the folder becomes a page. Every subfolder becomes a section.

## Folders become addresses

A file at `work/farewell.md` publishes at `/work/farewell/`. Folders become site sections; navigation and breadcrumbs follow the folders.

**Example site tree and resulting addresses:**

```
work/
├── index.md            →  /work/
├── farewell.md         →  /work/farewell/
└── orchard/
    ├── index.md        →  /work/orchard/
    └── gallery.md      →  /work/orchard/gallery/
about.md                →  /about/
index.md                →  /
```

Set `breadcrumb: true` on the home page and every page gets an automatic trail (`Home / Work / Farewell`).

### Skipped folders

moss skips `node_modules/` and any folder whose name starts with `.` (such as `.git`): their Markdown never becomes pages and their files are not copied into the built site.

Every other folder is part of the site, whatever its name, including `assets/`, `images/` and `static/`. Markdown inside it becomes pages, other files are served at their path (`assets/portrait.jpg` stays at `/assets/portrait.jpg`), and a folder that holds no Markdown, such as `assets/`, still gets a page of its own at `/assets/`. Reference an image with `![](assets/filename.ext)` or the `![[filename.ext]]` wikilink; moss resolves it regardless of where the source page lives.

## Folder pages

`index.md` in any folder becomes that folder's page. moss also recognizes `readme.md`, `_index.md`, and `main.md` (checked in that order, case-insensitive). ^folder-page

A file named after its parent folder also works:

```
recipes/
├── recipes.md   ← folder page (same name as folder)
├── pasta.md
└── soup.md
```

When a folder has no `index.md`, moss generates a page that lists its children.

The root `index.md` is your **home page**.

## Choosing an address

A page's address follows its path. Override it with `url` in the page's settings:

```yaml
---
title: Hello World
url: /blog/2024/hello/
---
```

### When an address moves

Renaming a page that has a `uid` redirects its old address on its own. For anything else — a hand-made `.html` file you moved, a page you removed or merged, a link out to another site — say where the old address should go in `.moss/config.toml` (the table is in [[Configuration]]):

```toml
[redirects]
"/scale-compare.html" = "/assets/scale-compare.html"
"/old-post/" = "/writings/new-post/"
"/shop/" = "https://example.com/shop"
```

Each line is the old address on the left and the new one on the right, both starting with `/`. The new address is either something your site serves or a full `https://` link. A page address (`/old-post/`, or `/old-post`) and a `.html` file get a small page that forwards visitors, so it works on any host. Any other file, such as a PDF or a spreadsheet, is replaced by a copy of the new file, so the new address has to be a file on your site; pointing a file at a page or at another site cannot be done without a server's help, and moss tells you so. These forms work on any host. An old address whose folder names have capitals or spaces (`/Old Post/`) cannot be written as a file path, so it has no forwarding page: it is listed in the redirect table and works only on a host that reads it, and moss says so. If your site really serves the old address, that wins and the line is skipped with a note. The same list is published as `_moss/redirects.json` for hosts that can answer with a true permanent redirect.

## Visibility

| Setting | Built | In lists | In sitemap |
|---------|-------|----------|------------|
| _(default)_ | yes | yes | yes |
| `listed: false` | yes | no | no |
| `draft: true` | preview only | no | no |

A draft is never published: it shows in the preview, and publishing leaves it out, so its address does not work on the live site. Publishing stops while a published page links to a draft, and names each link. A page with `listed: false` is left out of lists, feeds and the sitemap but is still published and reachable by its link. To keep a file out of the site entirely, start its name, or the name of its folder, with a `.`. A leading `_` does not hide anything: `_drafts/` is built like any other folder, at `/drafts/`.

## Sort order

moss orders a folder's pages by `order` (lower first), by date or by title, whichever the pages carry; [[Page properties reference#Sort]] has the rule and the `sort` field. ^sort-order

## Navigation and footer

moss generates the site's header navigation and footer from page settings. Mark pages with `nav:` or `footer:`; there is no menu file. Every property is in [[Page properties reference]].

### Header nav

Which pages appear in the header bar depends on your site's shape:

- **Organized sites** (at least one subfolder under the project root): every root-level non-index page auto-appears in the nav.
- **Flat sites** (no subfolders): only pages whose filename is a recognized "nav keyword" (`about`, `关于`, or `關於`) auto-appear.

In either mode, an explicit `nav` setting always wins:

| `nav` value | Effect |
|-------------|--------|
| `true` | Always show in header nav (works from any depth) |
| `false` | Never show in header nav |
| (unset) | Auto-rule above |

Sort order: pages with an `order` value come first, lowest → highest. Pages without `order` follow, sorted alphabetically by title.

```yaml
---
title: Services
nav: true
order: 10
---
```

### Header mode

`[site] header` in `.moss/config.toml` picks what leads the header, left to right. The default, `"brand"`, shows the site name (or a breadcrumb trail, on a page with no nav items around it) links home, with the nav items and the theme toggle to its right.

Set `[site] header = "nav"` and the brand drops out of the header entirely, on every page — home page included. The nav opens instead with a Home link, followed by the site's own nav items in their usual order, all left-aligned; the theme toggle (and search, if enabled) stay on the right. The Home link carries `aria-current="page"` while you're on the home page, the same signal any other nav item gets when it's the exact page you're viewing.

This mode has no breadcrumb trail — Home already gives every page a way back — so a page nested inside a section, deeper than that section's own nav item, has no other "where am I" cue in the header. The nav item for that section marks itself instead: `aria-current="true"` rather than `"page"`, using the same visual treatment as an exact match. Viewing `/essays/2024/some-post/`, for example, highlights the "Essays" nav item even though the page itself isn't `/essays/`.

Set `[site] header = "none"` and there is no header at all: no band, no site name, no nav links. A one-page site, an index of collections each under its own `##` heading, usually wants this, because the band would hold only the site's name (a link to the page you are already on) and the theme toggle. The theme toggle, the search button and the language switcher (whatever the header would have carried besides the name and the links) move into the floating nav island, which a site with no header shows on every page. The island has no breadcrumb trail and no site name: one button names the section you are reading and opens the list of sections, and the controls sit at its end. It stays hidden while the page's title is in view, appears once the first section heading reaches the top of the window, and then stays to the end of the page rather than hiding as you scroll down. A page with fewer than two sections shows the controls alone, from the start. The skip link stays. The page's first element keeps the top space the header would have given it, except on a page that opens with a hero. Without scripting there is no island, so a visitor who cannot run scripts gets neither the toggles nor the language links; keep `header = "brand"` for a multilingual site that serves them.

On a wide screen the page's contents ruler lists the sections in the left margin. Mark where the main sections stop with `contents=end` on a fenced block (`::: {screen contents=end}`) or on a heading (`## Colophon {contents=end}`): the ruler lists only the sections before the marker, steps aside once the marker passes the middle of the window, and comes back when the reader scrolls above it. Headings after the marker still appear in the island's sections panel. A long heading can give the contents a shorter name: `## Opening hours of the reading room and its annex {contents-label="Opening hours"}` shows "Opening hours" in the ruler, on the floating bar and in its sections panel, while the heading keeps its full text. The name is quoted when it has spaces, and it combines with `{#id}` and `contents=end` in any order. A name too long for its row ends in an ellipsis. Independently of the marker, the ruler steps aside while a wide block's content reaches its margin (a `screen` picture or gallery), and returns once the block has passed. A band whose words keep the text column covers nothing, so the ruler stays over it. On a page with `contents: pictures`, a wide window with a mouse or trackpad keeps a lane free for the list: the text column narrows so the list never sits on the text, and the floating bar does not show on that page.

### Breadcrumb

When a page has no nav items around it (e.g., an article deep inside a section), moss shows a breadcrumb trail in place of the site name so visitors can navigate back up the tree.

Breadcrumbs are generated from the folder tree. Do not hand-author a breadcrumb block (no `::: {.breadcrumb}` div) in markdown.

Force it on or off per page with `breadcrumb: true` / `breadcrumb: false` in the page's settings, or cascade it to a whole folder:

```yaml
# posts/index.md
---
title: Posts
cascade:
  breadcrumb: true
---
```

### Footer

Pages with `footer: true` appear as links in the site footer.

```yaml
# privacy.md
---
title: Privacy
footer: true
---
```

Set `[site] rss_footer = true` in `.moss/config.toml` to add an RSS feed link to the left footer. It only appears once your site actually has a feed — a preview or otherwise undeployed build resolves no site URL and writes no `rss.xml`, so the toggle alone never links to a feed that isn't there. The feed lives at `/rss.xml`; the same feed is also served at `/feed.xml`, its address before it moved, so existing subscribers keep working.

A footer with nothing to show — no `footer.md`, no `footer: true` pages, no feed link, no subscribe form — doesn't render at all: no empty band, no divider, nothing between your content and moss's own colophon line at the foot of the page. That line is a small moss mark linking to mosspub.com; to leave it out, set `colophon = false` under `[site]` in `.moss/config.toml` and the build emits none.

#### Closing picture

End `footer.md` with a `:::hero` and the page closes with that picture, edge to edge, the last thing on the page. The words sit on the picture where `align` puts them (`align=top` is the top, for a sky) at every width, including a phone, and moss's own colophon moves onto the picture's bottom edge. `dark=` names the picture dark mode shows in place of the first line's. A `caption="…"` on the hero is the picture's credit, set small at its foot on the end side, in the theme's quieter text colour or its page colour, whichever reads there. Where the picture is quiet under the words, they are set in dark or light ink straight on it with no panel, and over a busy picture they keep the panel; `panel=always` or `panel=none` forces either. On a phone the words take the top and the picture keeps at least half of its own height below them. Add `fade=top` and the picture rises out of the page: its top fades into the page colour, and the words sit on the fade. `max-height="clamp(440px, 50vw, 680px)"` caps the picture's height (one length in px, rem or vw, or `clamp()` of px, rem and vw lengths), and `![|focus:50%,72%](closing.jpg)` says which part stays in view; moss measures the words over the part that shows.

```
:::hero {dark=closing-night.jpg align=top}
![](closing.jpg)
## The shelf is open. What should stand on it next?

[Propose a collection](https://example.org/new)

*Credit line for the picture.*
:::
```

The footer drops its column width, padding, divider and fill for this. Anything written above the hero stays in the reading column.

#### Footer slot

Plugins can emit HTML into the `footer-end` slot, the trailing position after the link list — used today for the auto-injected email subscribe form. Authors compose the leading position instead, with `footer.md` or a page's own `slot: footer-left` setting.

### Language-scoped navigation

Nav items are scoped to the current page's language tree. On a multilingual site, the header nav shows only pages in the current language. Visitors on the English home page see the English nav; visitors on the Chinese home page see the Chinese nav. The language toggle in the header lets them switch trees.

If `nav: true` is set on a page in one language tree, the corresponding page in another tree needs its own `nav: true`. `nav` is per-page, not global.

## Sites in several languages

One language per folder, named by its code (`fr`, `ja`, `zh-hans`, and about fifty more), and moss adds a language switch to the header. One language is the site default; the others sit behind the switch. The words moss itself puts on the page come in English, German, Simplified Chinese (`zh-hans` or `zh-cn`) and Traditional Chinese (`zh-hant` or `zh-tw`).

### One folder per language

Put each language in its own top-level folder, named by language code:

```
my-site/
├── index.md            ← English home page (site default)
├── about.md
├── posts/
│   └── hello.md
├── zh-hans/
│   ├── index.md        ← 中文简体 home page
│   ├── about.md
│   └── posts/
│       └── hello.md
└── zh-hant/
    ├── index.md
    └── about.md
```

Each language tree mirrors the site structure. URLs follow the same pattern: `/`, `/about/`, `/posts/hello/` for the default language; `/zh-hans/`, `/zh-hans/about/`, etc. for others.

### A suffix on each file

moss also accepts per-file language suffixes `.zh-hans.md`, `.zh-hant.md`, `.en.md`:

```
my-site/
├── index.md
├── index.zh-hans.md    ← Simplified Chinese home page
├── about.md
└── about.zh-hans.md
```

This works for small sites. Mixing it with folder-per-language in the same folder is ambiguous — stick to one style per site.

Bare `.zh` is accepted as shorthand for `.zh-hans`: `about.zh.md` resolves exactly like `about.zh-hans.md` (URL `/zh-hans/about/`, `lang="zh-hans"`). `.zh-hant` / `.zh-tw` remain distinct for Traditional Chinese.

### Using both

If a single language uses **both** styles, say `zh-hans/index.md` (folder-per-language) and `index.zh-hans.md` (sibling suffix), moss warns when you build: "Mixed multilingual structure detected for language 'zh-hans'".

Both styles still build. To clear the warning, pick one style per language and move the other files over.

### Different filenames

| Field | Type | Purpose |
|-------|------|---------|
| `lang` | string | Explicit language code (`"en"`, `"zh-hans"`, `"zh-hant"`). Overrides filename/content detection. |
| `translationKey` | string | Links files as translations of each other when filenames differ. |

Use `translationKey` when translated versions have different filenames (e.g., `posts/hello.md` and `posts/ni-hao.md`):

```yaml
# posts/hello.md
---
translationKey: post-hello
---

# zh-hans/posts/ni-hao.md
---
translationKey: post-hello
lang: zh-hans
---
```

### How moss tells the language

For each file, moss determines the language by checking (in order):

1. The `lang` setting
2. The filename suffix (`.zh-hans.md`)
3. Content auto-detection (script and character analysis)
4. The site default language

The first step that yields a recognized language wins.

### Setting the site default

To publish another language at `/`, set `lang` in the root `index.md`.

```yaml
---
title: 我的网站
lang: zh-hans
---
```

### The language switch

When two or more language versions of a page are linked (via matching paths in folder-per-language, matching filenames in sibling-suffix, or matching `translationKey`), moss emits a language toggle in the site header. The toggle shows the current language and links to each available translation. It appears automatically as soon as a second language file exists.

### A shared footer or other part

You can extract shared markdown (like a footer) into a file and transclude it into pages across languages:

```markdown
# zh-hans/about.md
Some about copy.

![[./footer]]
```

From `zh-hans/about.md`, `![[./footer]]` uses `zh-hans/footer.md`. Use `![[/zh-hans/footer]]` anywhere in the site for that same file, or `![[/footer]]` for the shared file at the site root.

## Where an agent may write

Pages, pictures and folders outside `.moss/` are written by the author or an agent. Inside `.moss/`, these paths are theirs too:

- `.moss/theme/`, the look ([[Theme reference]]);
- `.moss/config.toml`, the settings ([[Configuration]]);
- `.moss/templates/`, the templates `moss new` starts a page from;
- `.moss/places.toml`, the places your pages name;
- `.moss/assets/`;
- `.moss/AGENTS.md`, this site's own conventions.

The rest of `.moss/` is moss's, changed only by its commands, such as `moss build`, `moss publish`, `moss versions` and `moss plugin`. `moss describe --json` lists every path and who writes it under `paths`, so an agent can check before it writes.

An agent: `moss guide authoring`.

## What travels with the folder

These lists assume the default rules in `.moss/.gitignore`. Git copies files you commit. Ignore rules leave already tracked files alone, and custom rules can change which new files Git sees. A synced folder can also carry private records and signing keys. Check what your provider syncs before sharing it.

### With git and with a synced folder

- `.moss/config.toml`, `.moss/theme/`, `.moss/templates/`, `.moss/assets/`, `.moss/places.toml` and `.moss/AGENTS.md`, the author's;
- `.moss/plugins/`, the site's plugins;
- `.moss/state.toml`, which site the folder publishes to;
- `.moss/redirects.json`, the addresses that forward;
- `.moss/deploy/`, the record of what was published.

### Only with a synced folder

- `.moss/identity/`, the folder's sign-in key: whoever has a copy of the folder can publish it. A folder other people write in can keep it outside: set `MOSS_IDENTITY_DIR` to the folder that holds it, and moss reads the key there and never writes one into the site;
- `.moss/keys/`, the other keys a publish signs with;
- `.moss/data/`, the visits, subscribers, form answers and other records ([[Data files]]);
- `.moss/data/social/` and `.moss/data/comment-sync-state.json`, comments and their sync state, both covered by `data/*`;
- `.moss/lists/`, the lists of readers a page can be for, one address per row;
- `.moss/history/`, the earlier versions of pages;
- `.moss/agents/`, `.moss/maps/`, `.moss/logs/` and `.moss/cache/`.

### Stays on this computer

- `.moss/build.nosync/`, with `.moss/build.nosync/cache/`, `.moss/build.nosync/staging/` and `.moss/build.nosync/generations/`: build output from older versions of moss. Leave it in place if another computer still uses an older version. Current versions store build output outside the site folder.
