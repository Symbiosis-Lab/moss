# A site-wide date style

**Status:** In progress. `written` and `written-day` ship: `written-day` keeps a full date's day on cards and listing rows. `iso`, the per-page value that carries the style to every date, and the row in the app's site settings are still proposed; each comes in later as one more value of the same setting.

## What it is

One setting that chooses how every visible date on a site is written, beside `typesetting` under `[site]`:

```toml
[site]
date_style = "written-day"
```

| Value | A full date | A month | A year | On a card, a full date |
|---|---|---|---|---|
| `written` (default) | Apr 10, 1919 · 10. April 1919 · 1919年4月10日 | Apr 1919 · April 1919 · 1919年4月 | 1919 | Apr 1919 |
| `written-day` (built) | as `written` | as `written` | 1919 | Apr 10, 1919 |
| `iso` (proposed) | 1919-04-10 | 1919-04 | 1919 | 1919-04-10 |

`written-day` writes everything as `written` does and keeps the day on cards and listing rows, in the form the article's own date line uses. A month or a year date on a card keeps its own precision and never gains a day.

`iso` writes a date to the precision the page gave it and never invents a day or a month. It reads the same in English, German, Simplified and Traditional Chinese: digits and hyphens, no month name, no 年月日.

## Why a site setting

A site that wants ISO dates today copies each `<time datetime>` value into its text with a theme script, so the dates change after the page paints and a reader without script sees the other form. A per-listing option would have to be repeated on every embed and would still leave the article's own date line, the series links and the comments in the written form. The choice is a matter of the site's voice, like its typesetting, so it is made once.

## What it changes

The places moss writes a date for a reader go through the formatters in `moss-core`'s `i18n/dates.rs`, which already take the page's language and typesetting. Comments are the exception: they format their dates with a copy of their own, which this change folds into the same formatters.

Two dates are written in the browser: a comment that arrives after the build, and a country map's stamp showing the reader's own day. Both scripts read one attribute, `data-date-style="iso"` on `<html>`, which the page carries only under `iso`, so the rule has one copy in the build and one in script.

| Place | `written` | `written-day` | `iso` |
|---|---|---|---|
| An article's date line, a field of kind `date` | Apr 10, 1919 | Apr 10, 1919 | 1919-04-10 |
| Listing cards and rows, a folder's own listing included | Apr 1919 | Apr 10, 1919 | 1919-04-10 |
| A row under a year heading (the same card date) | Apr 1919 | Apr 10, 1919 | 1919-04-10 |
| A row that shows only its month under the year | 04 | 04 | 04-10 |
| A stream entry, an event's day and time | Apr 10, 1919, 19:30 | Apr 10, 1919, 19:30 | 1919-04-10 19:30 |
| A comment's date | Apr 10, 1919 | Apr 10, 1919 | 1919-04-10 |
| A country map's "As of" stamp, the reader's own date included | Apr 10, 1919 | Apr 10, 1919 | 1919-04-10 |

Whether a listing drops the day is one answer the style gives (`DateStyle::drops_day`, true only for `written`), read by the one card date formatter; no listing, row or year-group code matches on the style. A listing under `iso` shows the day too: the written month reads as a date, and `1919-04` beside `1919-04-10` in one list reads as missing data.

It never changes a machine-readable date: `datetime` attributes, feeds, the sitemap and structured data keep their own formats.

## Vertical Chinese pages

On a `typesetting = "vertical"` page in Chinese, dates are written in Chinese numerals (一九一九年·四月十日) because Arabic digits lie on their side in a vertical line. That rule wins over `iso`: such a page keeps its numerals, and the build prints one note saying so. A site that mixes horizontal and vertical pages gets ISO dates on the horizontal ones.

## The four languages

The setting's name and values are the same in every language, and its output is too. Only its row in the app's site settings is translated:

| | Label | `written` | `written-day` | `iso` |
|---|---|---|---|---|
| English | Date style | Written out | Written, with the day | ISO (1919-04-10) |
| German | Datumsformat | Ausgeschrieben | Ausgeschrieben, mit Tag | ISO (1919-04-10) |
| Simplified Chinese | 日期样式 | 文字 | 文字，含日 | ISO（1919-04-10） |
| Traditional Chinese | 日期樣式 | 文字 | 文字，含日 | ISO（1919-04-10） |

The labels wait for the app row; the wording is still to be judged.

## How it is built

Built now: `[site] date_style` is read once with the rest of the site config into `DateStyle`, and the card host carries it to the card date formatter in `moss-core`'s `page/card.rs`. An unknown value warns and builds as `written`. The app's preview of a listing still draws `written`.

Still proposed: the formatters take the language and the typesetting as two arguments today, threaded through five functions. They become one small value (language, typesetting, date style) resolved once per page where the typesetting already is, so the new choice adds no parameter to any caller and the rule "vertical Chinese keeps its numerals" stays in the one predicate that owns it. The values are a closed list, so a later style (a numeric local form such as 10.04.1919) is one more row. There is no page-level key and no cascade until a site needs one.

A moss from before this setting reads a config that has it, warns that `[site]` has an unknown key it does not read, and builds the written form. The site still builds and publishes.

## Tests

Built: under `written-day` a full date on a card, a plain list, a year-grouped list, a grid and a folder's own listing keeps its day; a month or year date keeps its precision; `datetime` attributes and the feed are byte-identical to `written`; an unknown value warns and falls back. Proposed, with `iso`:

- Each formatter, in the four languages, at full, month and year precision, under both values.
- A vertical Chinese page under `iso` keeps its numerals and the build notes it once.
- A built site under `iso`: the article line, a listing, a year-grouped list, a comment and an event read as the table says, and every `datetime` attribute and the feed are byte-identical to the `written` build.
- An unknown value warns and falls back to `written`.
- A comment added in the browser and the reader's-own-day stamp follow the page's `data-date-style`.
