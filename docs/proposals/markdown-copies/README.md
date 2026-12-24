# Markdown copies: every page readable as markdown

**Status:** Proposed. All of it lives in this repository, except the content type a host sends for `.md` files.

## What it is

Beside each listed page's `index.html`, the build writes `index.md`: the same page as plain markdown. The HTML names it in its head, the way it names the feed:

```html
<link rel="alternate" type="text/markdown" href="/posts/hello/index.md">
```

A markdown browser such as [BonBon](https://github.com/scripting/BonBon) that is given the page's ordinary address follows that line and shows the markdown. Nothing is asked of the server, so it works on any static host. Feed readers get the same text inside the feed (below).

## The copy

The copy is the author's text, printed from the page moss has already resolved. It isn't the author's file byte for byte: every copy uses one spelling of markdown, so `*` and `-` bullets come out the same. The copy of a page of plain markdown, parsed again, gives the same page, apart from the title line and the link addresses.

| In the page | In the copy |
|---|---|
| `[[Page]]`, `[words](Page.md)` | a link to that page's `index.md` |
| A link to a page that does not exist | its words |
| `![[photo.jpg]]`, `![](photo.jpg)` | a picture at its published address |
| `![[film.mp4]]`, a sound, a PDF, a notebook | a link to the file |
| `![[Page]]`, `![[Page#Heading]]` | that text, in place |
| `![[folder/]]` and a folder page's own listing | a list of links, with dates where the listing shows them |
| A callout | a quote with its title in bold |
| A gallery, a hero, a grid, any other `:::` block that holds content | its pictures, captions and text in order, without the fence lines |
| `:::buttons` | a list of links |
| `:::recent` | the list of links the page shows |
| Footnotes, definition lists, task lists, tables | themselves |
| Math | its source, not its picture |
| A diagram | its fenced source |
| A form, a map, a subscribe box, a plugin's block, raw HTML | a link to the HTML page where the reader can use it, or nothing when it is only decoration |
| `==highlight==` | bold |
| `%%comment%%`, `<!-- comment -->`, text marked as deleted, `^block` marks | left out |

**The title is in the text.** BonBon draws no title, author or date from front matter, so the copy opens with `# Title` when the body has no level-1 heading of its own, and with the date line the page shows.

**Front matter is a closed list**, written by moss and never copied through: `title`, `description`, `author`, `pubDate` (the RSS 2.0 date format), `link` (the HTML page), `image`, and `urlPrev` and `urlNext` when the folder sets `series:`. These are the names BonBon reads. `title`, `description` and `image` are also the names Cloudflare's markdown copies use. `link` and `image` are absolute addresses, and are left out when the site has no address yet. A field an author invented, or one of moss's own settings, stays private.

## Finding your way

The copies together are the whole site in markdown. A reader who lands on any copy can reach the rest of the site, change language and go home without leaving markdown. Authors write nothing for this: moss takes it from the menu, translations and listings the HTML page already has.

Every copy opens with one line of plain links, above the title:

```markdown
[Liu Guo](../../index.md) · [Writing](../../writing/index.md) · Interactive · [简体中文](../../../interactive/living-space/index.md)

# Space that is alive
```

| Part of the line | Rule |
|---|---|
| Site name | Links to the home copy in the page's language. Left out on the home page, whose title says it, and under `header = "nav"`, whose menu has its own Home entry |
| Menu | The top-level entries of the page's nav bar, with the same names and order. An entry with a submenu links to its own page, which lists what is below it |
| The page you are on | Its name, without a link |
| Languages | The nav bar's language links, each in its own language's name. When only that language's home page exists, the link says so: `简体中文 (首页)` |
| A destination without a copy | Links to its HTML page |
| `header = "none"` | The site name and the languages, as the header keeps its language toggle but has no menu. On a home page, the languages alone |
| A page with `chrome: none` | As under `header = "none"`, since the language toggle stays at the top of the page |
| Nothing to link to | No line |

The line is made from the same list the nav bar is drawn from, so the two can't disagree. It belongs to the copy alone and never enters a feed, an email or a post sent elsewhere.

Two more gaps close with it:

- **A shortened list says where the rest is.** When the HTML listing links to the full list, the copy's list ends with the same link.
- **An embedded web page has a readable name.** `![[particle-universe.html]]` becomes a link with the embed's caption or, without one, the page's title, never the file name when either exists. A cover that isn't a picture is left out of `image`.

A menu at the end of each article, with only the home page carrying it in full, was the other layout considered. It keeps the raw text cleaner. The top was chosen because a reader arriving from a shared link sees at once which site they are on (owner, 2026-12-24).

## Pages that get no copy

A copy is a second file with the page's words in it, and no host can be trusted to hide it. So what must stay private is never written into one, whatever the host, and no publish step has to filter it out.

| Page | Its copy |
|---|---|
| Members-only | The public part only, read through `MemberCascade::public_source`. The members' version has no copy, and its HTML has no head line, on any host |
| A draft | None, in the preview as well, so a built folder copied by hand holds none |
| From a folder that guests can write to | None. Such pages must stay out of search engines, and a `.md` file cannot carry `noindex` |
| `listed: false`, `search_engines: false`, in a hidden folder | None, for the same reason, and `markdown = true` doesn't change it |
| Published elsewhere (`external_url`), or owned by an author's own HTML file | None |

The rule is one predicate, `is_listable`, which `llms.txt` and the feeds already use. Guest pages join it when open folders are built. A link from a copy to a page without one goes to the HTML page. Text that a public page embeds from another page is in the copy exactly when it is in the HTML.

## Address

The copy's address is the HTML file's with `.html` replaced by `.md`: `/posts/hello/index.html` gives `/posts/hello/index.md`, and `/scales.html` gives `/scales.md`. The two files share a folder, so a relative link or picture means the same thing in both.

| Form | For | Against |
|---|---|---|
| `/posts/hello/index.md` (proposed) | One rule. Same base for relative addresses. Cloudflare's documentation and a Hugo site read in BonBon use it, and llmstxt.org allows it | Longer than the page's own address |
| `/posts/hello/index.html.md` | Also one rule, also allowed by llmstxt.org | No site we looked at uses it, and it reads as a mistake |
| `/posts/hello.md` | The shortest. WordPress's Praline plugin uses it | Moves the base of every relative address, and needs a special case for the home page |

Addresses inside a copy are relative, so a site read from IPFS or an onion address stays inside itself. When a page is renamed, the old copy's address answers with the new copy, as a page's QR code does today. When a page is deleted, its copy goes with it.

## In the feed

Each RSS item gains `<source:markdown>`, from the [source namespace](https://source.scripting.com/), holding the copy's body without its title line. Its addresses are absolute, because a feed is read away from the site. micro.blog and WordLand feeds carry it already. Readers that know it show the author's markdown instead of converting HTML, and BonBon's feed reader leaves out any item that lacks it.

## The setting

`markdown` under `[site]`: `true` writes the copies, the head line and the feed element, and `false` writes none of them. Unset, it is on when the site allows both search engines and AI answers, and off otherwise.

Each half of that default has its reason. A site that has said no to AI answers (`ai_answers = false`) does not start handing out an easier text to read. A site that is out of search (`search_engines = false`) relies on `noindex` in its pages, which a `.md` file cannot carry, so search engines would list the copies. `ai_policy = "restricted"` says no to both. The owner of such a site can still write `markdown = true` for human readers.

Per-page markdown was put off once, until a site's owner could choose how open the site is to AI. The three switches under Search & AI are that choice now, and the default follows it. AI training, asked not to by default, changes nothing here: robots.txt and `tdmrep.json` cover every address on the site, `.md` files included. `llms.txt` goes on linking the HTML pages, and there is no file holding the whole site's text.

In the app the setting is one line under Search & AI, next to the switches it follows. When it is not set, the line shows what is in force.

## How it is built

One printer turns the resolved page into markdown. It has one case for each kind of block, inline and `:::` block that moss knows, and no case for "anything else". A new kind does not compile until someone says what its copy is, and comments and raw HTML have no way through. Editing the source text in place was considered instead. It would let through whatever the edits did not know, a private comment included, and it would still need a printer for listings and `:::` blocks.

- **Where the page is read.** Later in the build, an embedded film, sound, PDF or notebook becomes the same kind of block as an author's raw HTML. The printer needs each of those while it still has a name. A second parse of every page is not the way.
- **Listings.** A folder's listing is filled in once every page is known. The copy is handed the selection the HTML listing made and does not make its own.
- **Addresses.** The feed element is the same printer with another address rule, the one that already makes addresses absolute for posts to other networks.
- **Memory.** Copies are written as they are made, not held until the end.

The host sends `.md` files as `text/markdown; charset=utf-8`, and that is live before the release that writes the first copy. Without it, an ordinary browser may show Chinese text as garbage. moss's own preview shows a copy as plain text.

**GitHub Pages.** The GitHub plugin adds `.nojekyll` to the branch it publishes, so its sites are served as built. A folder pushed to a Pages branch by hand has no such file, and GitHub runs Jekyll over it. We built a small site with the `github-pages` gem (version 232) to see what that does. The HTML pages stayed. A copy with front matter was not published, so its head line pointed at nothing, and a copy whose text held an unknown `{% … %}` tag stopped the whole Jekyll build, where the same text in the HTML page did not. Jekyll also left out the `_moss/` folder, so such a site already has no stylesheet today. The build therefore writes an empty `.nojekyll` beside the copies.

## What it costs

An earlier count on a site of 361 listed pages put copies at about 5% more files and 4 MB, sent once, then about 4.5 KB for each edited page. Adding the head line re-uploads every page once, as many releases do. After that a copy changes when its page does, and publishing a one-page edit sends that page, its copy and the feed, and nothing else new. A copy also changes when the menu, the site name or its set of translations changes: renaming a menu entry rewrites every copy, as it already does every HTML page, so that publish uploads about twice the files and, on the site counted above, about 4 MB more.

Measured before it lands: the size of the command-line program, a full build and a one-page edit on a large site, the build's memory, and `rss.xml` with 20 items, each before and after.

Measured for the menu line with release builds on macOS, before and after it, on an invented site of 1,011 listed pages with eight menu sections, renaming one menu entry. Before, publishing sends the 1,010 HTML pages that hold the menu, 13.7 MB. With the line it also sends their 1,010 copies, 4.4 MB: 2,020 files and 18.1 MB in all. All copies together grew from 3.98 to 4.36 MB, under 400 bytes each. A one-page edit still sends the page and its copy. The rebuild after the rename took a median of 2.8 s before and 2.9 s after (three runs each on a busy machine, single runs from 2.7 to 4.5 s). The command-line program grew by 33 KB, from 70.34 to 70.37 MB.

## Not in this change

- **The files as the author wrote them.** A copy is for reading. Publishing the originals, for people who want to share their source, is a setting of its own, off by default, with a design of its own.
- **The footer, subscription, comments and RSS.** They need the web page, which `link` names.
- **`/.well-known/toc.opml`.** It gives BonBon arrows and a calendar. `series:` already gives the arrows through front matter. Worth adding if readers ask for it.
- **`/.well-known/bonbon.json`.** Its search address needs a server program.
- **Answering `Accept: text/markdown` at the page's own address.** The head line does the same job on every host.

## Tests

Private text comes first. These tests are written, and seen to fail, before the code they guard. Each case holds a word that appears nowhere else, and the test searches the folder a publish sends, the copies and `source:markdown` alike:

- a members' page, a page under a folder's members rule, and a members' section inside a public page;
- a draft, an unlisted page, a `search_engines: false` page, a page in a hidden folder, and a page from a folder that guests can write to;
- a public page that embeds a members' page, a draft and a guest's page, where the copy holds what the HTML holds;
- `%%`, `<!-- -->` and a deleted passage, at top level and inside a callout, a list, a table cell and a `:::` block;
- a front matter field outside the list.

Then the rest:

- The copy of a page of plain markdown, parsed again, gives the same tree, over the fixtures and two public Obsidian vaults.
- One fixture per row of the table, read back by a CommonMark parser with HTML dropped, leaving no `[[`, `:::`, `%%` or `==` outside code.
- Every link and picture in every copy of a built site resolves to a file the build wrote. Every address in the feed element is absolute.
- The set of copies equals the set of listed pages moss rendered at their own address, and exactly those pages carry the head line.
- `ai_answers = false`, `search_engines = false` and `ai_policy = "restricted"` each write no copies. `markdown = true` beside any of them does, except for a page that is out of search by itself.
- `markdown = false` writes no copy, no head line and no feed element.
- A body edit changes that page's copy and no other page's, apart from pages that embed it.
- On a site in two languages with a menu, an article's copy opens with the site name, the menu and the other language, in the nav bar's order. Starting from any copy and following only links to copies, every listed page is reached.
- A draft or members-only page that the menu leaves out is absent from the line, and a menu page without a copy is linked as HTML.
- Renaming a menu entry changes the line in every copy. The feed and a post sent elsewhere never hold it.
- A listing cut to four pages ends with the link its HTML ends with. An embedded web page is linked by its caption or title.
- A renamed page's old copy address answers with the new copy.
- A folder with copies holds `.nojekyll`, and moss's own publish sends it.
- The two vaults, Obsidian's own help and its author's template vault, build with nothing of Obsidian's syntax left in the copies. BonBon's vault reader uses the same two.
