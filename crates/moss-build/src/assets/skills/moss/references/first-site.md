# Canonical site example

Read `moss guide` first: it holds the rules every task shares.

A minimal moss site the agent can copy and adapt. Personalize the content;
keep the file-shape intact.

## Not a site folder

The home folder, Desktop, Documents and a code repository are not site folders. Make a new folder inside, named for the site, say where it is, and go on as for an empty folder (`moss guide first-site "Start from a blank folder"`).

## Already a moss site

The folder holds `.moss/`. Ask what they would like to change, and show the site as it stands at once: `moss build <folder> --serve`, then give them the address it prints as a link. `.moss/AGENTS.md`, if present, holds this site's own notes.

## A website to bring over

Ask for its address if you were not given it. Import it (`moss guide "Converting an existing site into moss"`), say how many pages the import found, and show the preview when it ends. Then ask whether to keep this look or make a new one; for a new one, follow `moss guide "Importing and redesigning a site"`.

## A folder of notes

Show the notes as a site before asking anything, without editing a note: `moss build <folder> --serve`, and say the preview is on their computer only. Then ask which of the folders is for the public. Notes can be private: the site is the folder they name as public, never the whole notes folder, and nothing private is built into a published site. That folder is your site folder from here on.

## Start from a blank folder

Ask first, in one message: what the site is for and who it is by, and what they have that you can use (an address where their work is, pictures, text, a site they like). Never ask which system, theme, colour, font, host or domain, or anything the folder already answers.

1. Create a folder. Its name becomes the site title — choose it deliberately.
2. Add `.md` files, named as `moss guide` says and shaped like the example below.
3. `moss build <folder>` — auto-creates `.moss/` on first run. No init step.
   No wizard. After this first build, run `moss agents init` in the folder, so
   the next agent that opens it finds moss.
4. `moss build <folder> --serve` — keeps running and serves a live preview: give the person the address it prints as a link (`moss guide "Build and check"`). `moss preview` opens a window in the moss app, which the person may not have.
5. Decide how the site should look before writing any CSS: `moss guide design`.
6. For every kind of page the owner will keep adding (an event, a news item, a work), add a template in `.moss/templates/` that names its folder, so a new page lands in the right place and shows in every listing without another file being edited: `moss guide authoring "Templates"`.

**Set the site's language.** Write `[site]` / `lang = "de"` in `.moss/config.toml` (or whichever of `en`, `de`, `zh-hans`, `zh-hant` the site is written in) before anything else on a site that is not English. Once set, it holds on every page, however much of another language a page contains; only a page's own `lang:`, a folder index's `lang:`, a language folder (`en/`) or a filename suffix (`about.en.md`) says otherwise. Without `lang`, moss guesses each folder's language from its text, for English and Chinese (Simplified and Traditional) only, so a German site is built as English: `<html lang="en">`, English dates ("Thursday") and English interface strings. `moss list` shows the language each page was built as. Details: `moss guide authoring`, "Multilingual sites".

## On-disk shape

```
My Site/
  index.md
  About.md
  posts/
    posts.md
    My First Post.md
    A Second Post.md
```

No `.moss/` needed before the first build — moss creates it automatically.

## File contents

### `My Site/index.md`

```markdown
> The one-line summary of what this site is about.

Welcome. This is the home of My Site.
```

No `# Heading` — the **filename** (`My Site`) is the title. No `title:`
frontmatter — it would be redundant. The `>` blockquote immediately after the
implied title is the deck.

---

### `My Site/About.md`

```markdown
> A short author bio or mission statement.

Write the body here. Link to the home page with [[index]] if you need to.
Use `![](photo.jpg)` for images — keep the file in this folder's `assets/` subfolder.
```

---

### `My Site/posts/posts.md`

```markdown
> Recent writing.
```

This file is the section home for `posts/`. Its filename matches the folder
name, so moss treats it as the folder's index. Add an intro deck; the rest of
the section is listed automatically.

---

### `My Site/posts/My First Post.md`

```markdown
---
date: 2026-01-15
---

> A one-sentence summary of the post.

The article body starts here. Use standard markdown — headings, lists, code
fences. Link to another post with [[A Second Post]]. Embed an image with
`![](banner.jpg)`.
```

---

### `My Site/posts/A Second Post.md`

```markdown
---
date: 2026-01-20
---

> Another summary.

Body text.
```

## Rules this example demonstrates

- Filename = title. No body `# Heading`, no `title:` frontmatter.
- Deck = `> blockquote` at the top of the body.
- Folder home = file whose stem matches the folder (`posts/posts.md`).
- Images use `![](photo.jpg)`; links between pages use `[[Page Name]]` wikilinks. Both are resolved by moss, so no absolute paths.
- No `.moss/` setup before first build — run `moss build "My Site"` and it
  appears.
- `date:` is the one frontmatter field a post usually needs. moss picks a
  folder's sort axis from its contents: any child carrying `order:` switches
  the whole folder to manual order, otherwise it sorts newest-first only if
  most children are dated, and falls back to ordering by title — which reads
  as arbitrary for non-ASCII titles. Date a whole folder or none of it; a
  half-dated folder does not sort the way it looks like it should.

## Adapting it

1. Replace "My Site" with the actual site name (folder name = site title).
2. Add sections by creating subfolders; add a matching `<folder>.md` home
   file in each.
3. Add `.moss/theme/style.css` only when you need visual customization —
   not before.
4. Add `cover: banner.jpg` for the picture a page's card, its feed entry
   and a folder's home draw; a post shows only the pictures its body places,
   so a picture above its text goes in the body. You do not need
   `children_style:` — moss picks the listing style from the content (summary
   when children have covers or decks, compact dated index otherwise), so set
   it only to override that choice.

## The last message

End by telling the person, in five lines: where the folder is; how to see the site again; how to change it alone (every page is a text file there, and the moss app opens the same folder); how to ask again (open the folder in the agent and say what to change); and what publishing needs from them, a name for the address and their yes. Publish nothing unless they say yes in this conversation.
