# A folder's hand-written page is a row in its parent's listing

Status: In progress

## The gap

A folder that holds its own `index.html` is a passthrough folder: moss copies it as written and gives it no listing page. Its parent's listing does not show it either, because a listing only knows markdown pages. A site that keeps one hand-made HTML page per folder (a set of slide decks, prototypes, reports exported as HTML, review pages) therefore gets an empty or partial index, and the author has to write a page-less row (`partial: true`, `listed: true`, `external_url:`) for every folder by hand, or with a script, and keep it in step. A row forgotten is a page missing from the index, with no warning.

Example site:

```
reports/
  index.md                 title: Reports, sort: date
  2026-03-02/index.html    <title>Spring survey</title>
  2026-06-14/index.html    <title>Summer survey</title>
```

Today `/reports/` lists nothing. With this change it lists both, newest first, with no row files.

## The design

1. **A passthrough folder's `index.html` is a row in its parent folder's listing**, like a markdown page there. Its card reads the page's own head: the title from `<title>` (the folder name when there is none), the line from `<meta name="description">`, the picture from `og:image`. Link previews need an absolute `og:image`, so one under the page's own `og:url` is read as that path inside the folder; a page moved to a new folder, whose head still names the old address, keeps its picture. A relative `og:image` resolves against the folder, and any other address gives no picture. Its date is the folder name's date stamp, read by the same rule as a markdown file name's (`2026-03-02`, `2026-03-02-spring`); a folder name without one gives no date, as a markdown page without one would have no explicit date. The link is the folder's address. Only a folder's `index.html` becomes a row; other `.html` files and a passthrough folder's nested files do not, so an app's inner pages never fill a listing.

2. **An `index.md` beside it is that page's settings**, as it already is at the site root and a language root when `[build].passthrough` names the file. Its front matter wins over the head, field by field: `title`, `description`, `date`, `cover`, `listed`, `search_engines`, `draft`, `weight`. Only `index.md` is settings (a `README.md` there stays a page), and it is settings whether or not the folder gets a row. Its body is never published, and a body is reported. Until now such an `index.md` was reported as a problem and published at its own address, `<folder>/index/`; no known site kept one, so that address gets no forwarding page.

3. **Leaving a page out on purpose uses the settings moss already has**: `listed: false` (or `draft: true`) in that `index.md`. A setting that keeps the whole folder out works on these rows unchanged.

4. **Visibility follows the markdown rules.** A head that declares `noindex` (the same reading the sitemap already does) counts as the page's own `search_engines: false`, so the row is in no listing, feed, sitemap or search, unless the page sits under a folder home with `search_engines: false`. There the noindex is what the folder already implies (a hand-written page cannot take moss's injected tag, so it has to carry its own), and the row is shown in that folder's own listings and nowhere else, like any page in a hidden folder. A row never enters a feed, `llms.txt` or search: moss does not read the HTML body, so it has no text to offer them.

5. **A folder another page shows is part of that page.** A folder that any page shows in an iframe, through a `![[folder/]]` embed or its own `<iframe src>`, gets no row, whether or not that page is listed: an app embedded in an article is the article's content. A plain link does not count, so a page linked from a newer one keeps its row.

## What it does not change

The page itself is still copied byte for byte. A folder named exactly in `[build].passthrough` with a leading `!` is not passthrough and keeps its generated listing page. Page-less rows keep working; a site that wrote one for a folder that now lists itself gets the row twice, so the build reports a row whose `external_url` is the address of a listed hand-written page, naming the row file to delete.

## Code

- Scan: the passthrough folders with an `index.html` are known already (`verbatim_index_dirs`); for each, parse the head with `lol_html` (the same pass as `head_declares_noindex`, so one read gives noindex, title, description and `og:image`) and pair an `index.md` in the same folder as its settings (generalising `page_settings_dirs`).
- Each becomes a `ParsedDocument` whose kind is a page-less entry linking to the folder's own address, so listings, sort, grouping and visibility (`SitePage::reaches`, `is_listed_in`) take it with no listing-side change. The folder candidate set in `build_shared.rs` does not count it: a row joins a listing that exists and never makes a folder publish one.
- Tests: a parent listing shows both folders newest first with head titles; `listed: false` in a beside `index.md` removes one; a noindex page appears in a hidden folder's listing and in no other; the warning for a page-less row that duplicates one.
