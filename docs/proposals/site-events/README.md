# Site events: one way to count anything, and less sent by default

**Status:** In progress.

A site published with moss counts its visits. Its owner may want to count more: how many people pressed Donate, opened a form or played a film to the end. This proposal keeps the one way that already does this, explains it in the guide, and removes the special cases beside it. It adds no setting and no new kind of data.

## What works today

An element with `data-track="name"` is one named event each time it is clicked. We tried each case on 2026-12-24 on a page built with moss 0.15.35, in Chromium, and compared each name with the server's rule.

| What a site wants to count | How | Result |
|---|---|---|
| A button | `:::buttons` marks it by itself | counted as `give-now` |
| A link written in markdown | `::: {track=donate}` around it | counted, as is a click on anything else inside the fence |
| A link, a form button, anything in raw HTML | `data-track="donate"` on it | counted |
| Every link of one sort | the theme's `script.js` sets `data-track` on them | counted |
| A download | the same | counted |
| Something that is not a click: a film that ended, half the page read | the theme's `script.js` clicks a hidden element with that name | counted |
| An amount or a language | in the name: `donate-25`, `form-de` | counted |
| A name with a space, a dot or `@` | | refused, and nothing says so |
| A link to another site or a download that nobody marked | | sent by every site, and never kept |

Two things are wrong, and both are in the last rows: a wrong name disappears without a word, and every page sends three things that no server keeps (clicks on links to other sites, clicks on downloads, and how far and how long a page was read).

## First principles

1. **An event answers a question the site's owner already has.** So nothing is collected by default in case it becomes useful, and nothing is sent that is not kept.
2. **A count needs categories that are known beforehand.** `donate-25` is useful because amounts are few. A value nobody could have listed appears once and cannot be counted: it is what a reader typed, or something that points to the reader.
3. **A name is such a category.** One short name, written by the site's author, holds the action and its detail. A second mechanism for details adds text fields, and a text field is where a reader's name or message ends up by mistake.
4. **A name that cannot be counted is refused aloud.** Silence hides the mistake from the only person who can correct it.

## What others do

[Google Analytics](https://support.google.com/analytics/answer/6366371?hl=en), [Plausible](https://plausible.io/docs/custom-props/introduction), [Simple Analytics](https://docs.simpleanalytics.com/metadata) and [Umami](https://umami.is/docs/track-events) give an event a name and text details. The first three tell the owner to keep personal data out of them; Google also redacts email addresses, "on a [best-effort basis](https://support.google.com/analytics/answer/13544947?hl=en)". [GoatCounter](https://www.goatcounter.com/help/events) is closest to moss: an attribute on the element, with a name. [Glean](https://mozilla.github.io/glean/book/reference/metrics/labeled_counters.html), used in Firefox, can count by labels declared beforehand and counts an unknown label as `__other__`, without its text.

An earlier draft of this proposal took Glean's way: details, each with a list of allowed values in the site's settings. It is a sound design for details, but nothing we tried needs details. The name does the work, and there is nothing to configure.

## The design

**One path.** An event is a name. Everything a site counts beyond visits goes this way, whether it is a click, a download or half a page read.

**Remove:**

- the three things the page script sends unasked. A site that wants them marks them, with the few lines of script the guide gives;
- the event kinds and the second address (`/beacon/v2`) that exist only for those three;
- the tables for them in the Analytics tab, which have never had a row;
- the sentences about them in the privacy pages, which become shorter.

**Say when a name is wrong.** The page script checks the name before sending. A badly formed one is not sent, and the browser's console says which characters a name may have. The text never leaves the browser. moss leaves the script out of the preview, so this shows on the published site.

**List every name.** The Events table shows the ten most clicked names. A page that lists eighty organisations has eighty, so the table shows them all.

**Write it down.** The guide does not mention `data-track` today. It gets one section with the table above, the rule for names, and a script for links, downloads and reading depth. That script waits until the page has loaded, because a theme's script runs before the one that counts.

## Privacy

The baseline does not change: no cookie, nothing stored in the reader's browser, no recognising a reader on another day or another site, nothing counted for a browser that sends Global Privacy Control or Do Not Track, and rows deleted after 400 days. An event carries what a visit carries, including the code that tells one day's readers apart, so the events of one reader on one day can be told to belong together.

A name starts with a letter or digit, then has letters, digits, `-` and `_`; what comes after 64 characters is cut. That refuses sentences and email addresses. It does not stop a script that builds a name from what a reader typed, such as `hello-anna`; the guide says not to.

Whether a site that adds events needs its readers' consent depends on what it counts and why, and regulators in Europe do not all agree. The guide says so, and does not promise an answer.

## What this leaves out

Open text, time spent on a page, a total over names such as `donate-25` and `donate-50`, and a report that follows one reader. A site that needs a report by amount and by language at once would need details; the declared lists of the earlier draft are the design to return to if a real site asks.

## What lives where

In this repository: the page script `crates/moss-build/src/assets/js/beacon.js`, the guide, the privacy pages, and the Analytics tab in `apps/desktop`. The server does not change. Pages published earlier keep sending the three things until they are published again; the server goes on refusing them.
