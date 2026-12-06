# Counts from pages: a number, bars and a region map that follow the pages

**Status:** In progress. The numbers and the bars (1 and 2) come first; the region map (3) is not built.

A site that lists many things as pages (projects, members, grants, groups) usually states how many there are: "34 projects work nationwide, 12 of them funded", a bar per theme, a map of regions shaded by how many work there. Today every one of those numbers has to be typed, or written by a script outside the folder, so the moment someone edits or adds a page the numbers are wrong. moss already counts: a term index card shows how many pages carry its term, and a folder card how many pages it holds. This proposal lets an author put that same count in three more places, so a page edited or added changes every number on the next build, with nothing to run.

## One number underneath

Every address a listing can name (a folder, a term kind's root, one term) lists pages, and its card already shows how many. All three features read that count, and nothing else:

- the **count** of an address is the number of pages its listing holds (`depth:all` counts every level below, as the listing would);
- a **group** is one card of a listing whose cards are themselves listings: a term on a kind's root, a subfolder in a folder. Its count is the number its card already shows.

`where:<field>=<value>` narrows a count to the pages whose field holds that value. It is the option a CSV embed takes today (`![[books.csv|style:list,where:shelf=Poetry]]`), with the same rules (the whole value, ignoring case as term names do; several must all hold; no comma or `|` in a value), now read by a page listing too. That is a count by two fields: the pages of one term that also carry a value of another field.

## 1. A number in a sentence: `style:count`

```markdown
Of ![[/reach/nationwide/|style:count]] projects that work nationwide,
![[/reach/nationwide/|style:count,where:stage=funded]] are funded.
```

The embed is replaced by the number, as plain text in the sentence. It is the one listing embed that may stand inside a paragraph, since it draws no block; on a line of its own it is a paragraph holding the number. An address that lists nothing counts 0; an address that does not exist, and a `where:` naming a field no counted page has, are build problems, so `--strict` fails on a typo rather than printing 0.

## 2. Bars: `style:bars`

```markdown
![[/themes/|style:bars]]
![[/themes/|style:bars,by:stage]]
```

Drawn on an address whose cards are groups (a term kind's root, a folder of subfolders), one row per group: its name, a bar of its count against the largest row, and the count, the row a link to the group's page. On an address that lists pages only, it is a build problem naming the address, since a page has no count.

`by:<field>` splits each bar into one segment per value of that field among the group's pages. A page with two values of it is a build problem, since it would be drawn twice; a page with none is a grey end, so the bar keeps its length. The row then reads the first value's count of the whole ("12 of 34"), and a key under the list names each segment. The order of the values is the field's own: the `sort` list of the term kind it feeds (below), else largest overall first.

Rows are largest first, ties by name, unless the group's kind or folder declares an order (a folder's `sort:` list, or a kind's `sort` list); `limit:` keeps the first rows.

Markup is one `<ul class="moss-bars">`; each row `<li><a><span class="moss-bar-label">…</span><svg viewBox="0 0 <largest> 1" preserveAspectRatio="none" role="img" aria-label="12 funded, 22 not funded">…</svg><span class="moss-bar-count">…</span></a></li>`, one `<rect>` per segment with `data-value="<value slug>"`, so a theme colours a value by what it is. With no theme rule the segments take `--moss-bar-fill-1` to `-7`, the accent for the first value (whose count the row reads) down to its lightest mix. No script: the viewBox is the largest count, so a bar's length needs no width typed anywhere and prints and reads without JavaScript.

### A term kind's own order: `sort`

```toml
[terms.reach]
fields = ["reach"]
sort = ["nationwide", "three or more regions", "two regions", "one region", "not given"]
```

The kind's root lists its terms in this order (names it leaves out follow alphabetically), and so do its bars, a `by:` naming its field, and a region map from it. Today a kind's root is always alphabetical, so a set of bands with a meaning in their order (small to large, a pipeline's stages) can only be kept in order by hand. The values match term names as a page writes them, ignoring case; a value no page uses is ignored.

## 3. Regions shaded by a count: `country_map` from an address

The region map shades a country's first-level regions from a table today (`within: Germany`, `binned:`). With `from:` it takes its rows from an address's groups instead of the page's table:

```yaml
---
title: Where projects work
country_map:
  within: Germany
  from: /works-in/
  binned: [1, 3, 6, 11]
---
```

Each group whose name is a region of the `within` country (by the names, codes and accents the table's first column takes) becomes a row whose value is its count. The legend, panel, search, list and addresses are the region map's own; the panel shows the count in the kind's `count` wording and links to the group's page (a claiming page when the term is claimed), and so does each row of the list. The page needs no table; one it has is drawn below the map as ordinary text.

A group that names no region is left off the map: a work-area field rightly holds wider areas too ("nationwide", "the east"). The build lists those groups once as a note, not a problem, so a misspelt region shows up in the build output without failing `--strict` on the wider areas. `from:` takes `binned:` only (a count has no named levels); `levels:` with `from:`, and `by:` with `from:`, are build problems.

## What this replaces on a real site

A directory site of 172 projects kept every number in a script that read a table and wrote 172 pages plus six fragments: a lead sentence with five numbers, three bar lists (reach, region, theme) split by a two-value status, and a hand-drawn map of the regions coloured by count. With these three features the pages are the source: the lead is `style:count` embeds, each bar list one `style:bars,by:status` line, the map one `country_map` page with `from:`, and the region pages' "N work here, M funded" sentences two counts each. The script, its fragments and its copy of the region outlines are deleted.

The one thing the script computed that this does not is a derived field (the reach band from the regions named): after the conversion each page carries its own band, which the author sets when she edits the regions. A field computed from another field is a different feature and not part of this one.

## Where it goes in the code

- `where:` and `by:` join the folder embed's known keys (`moss_core::resolve::embed_renderer::folder_list::KNOWN_KEYS`); `members::select` applies `where:` after it selects, so every listing style gains it, not only the count.
- `style:count` and `style:bars` are two arms of `folder_embed::render_one`, whose chain of `if parsed.style == …` checks (`levels`, `map`, then the rest) becomes one `match`.
- An inline folder marker already passes through its paragraph as a comment and is replaced in place, so `style:count` needs no parser change: it is the one style whose output is text. Whether a style draws a block is one property beside the list of moss's styles (`listing_style::draws_block`); a style that does not has its marker lowered inside a `<span class="moss-count">`, so a count on a line of its own is a paragraph rather than raw HTML.
- A region map with `from:` is parsed as today, keeps no rows at parse time, and gets them in one pass before listing embeds expand (`folder_embed::maps::fill_country_rows`): the groups are written as the `(name, count)` rows the table path already resolves, through the same `country_map::resolve` matcher, so matching, problems and rendering stay one path.
- A kind's `sort` is read in `terms::kinds` and applied where a kind's root orders its cards, through the same helper as a folder's `sort:` list.
- Incremental builds need no new edge: every listing embed, and so every count, bar and region map, is spliced into its page's body before the page's fingerprint is taken, so a counted page's edit moves the reading page's fingerprint.

## Not in this proposal

- A value computed from other fields (a sum, a derived band).
- Charts other than horizontal bars (lines over time, pies).
- The borders themselves: a region map draws them from the site's own shapes file.
