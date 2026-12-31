---
name: moss
description: Author, style, design, extend, or migrate a moss static site the canonical way. Use when starting a website from an empty folder or a folder of notes, when deciding how a site should look, when changing a site's theme, style, or CSS — colors, palette, typography, fonts, dark mode, spacing, layout — when writing or restructuring its content, when building a moss plugin, when publishing a site, or when converting an existing website into a moss project, faithfully or as a redesign. Applies in any folder containing .moss/.
uid: "87da8da7"
---

# Working in moss

moss turns a folder of Markdown into a website. Read the one section that covers the task before changing anything.

## Which folder is this?

The first row that fits:

| What you find | Read |
| --- | --- |
| The home folder, Desktop, Documents, or a code repository | `moss guide "Not a site folder"` |
| `.moss/` | `moss guide "Already a moss site"` |
| The person names a website of theirs | `moss guide "A website to bring over"` |
| `.obsidian/`, or five or more `.md` files | `moss guide "A folder of notes"` |
| Anything else: the folder counts as empty | `moss guide "Start from a blank folder"` |

Ask at most two questions, in one message, before the first preview. End as `moss guide "The last message"` says.

## What did the person ask for?

- "Make it look better", "redesign it": `moss guide design "Designing a moss site"`
- "Redesign the website I have now": `moss guide "Importing and redesigning a site"`
- "Bring my old site or files over": `moss guide "Converting an existing site into moss"`
- "Make pages from my spreadsheet": `moss guide "A collection from a spreadsheet"`
- "Write or add a page": `moss guide "Canonical project shape and naming convention"`
- "Change the colours, fonts or layout": `moss guide "The four styling rungs"`
- "Fix dark mode": `moss guide "Dark mode"`
- "Change the site's name or icon": `moss guide "The site's name, icon and look as data"`
- "Change the menu": `moss guide "The nav bar"`
- "Add a footer": `moss guide "Footer"`
- "Let people sign up", "add a newsletter": `moss guide "A sign-up form"`
- "Show the latest posts", "list a folder on a page": `moss guide "A folder as a list"`
- "Show the same block on several pages": `moss guide "Partials"`
- "What's on, concerts, talks": `moss guide "Events"`
- "We keep posting the same kind of page": `moss guide "Templates"`
- "A booking or enquiry form": `moss guide "Request forms"`
- "Let readers search": `moss guide "Search"`
- "Show these places on a map": `moss guide "Places"`
- "Add another language": `moss guide "Multilingual sites"`
- "Only members or subscribers may read this": `moss guide "Members pages"`
- "Only people on my list may fill this in": `moss guide "A form only the people on a list can send"`
- "Move, rename or delete a page": `moss guide "Moved and removed pages"`
- "Show a video, a map or another site in a page": `moss guide "Embedding media and pages"`
- "Put it online", "use my domain": `moss guide "Publishing a moss site"`
- "The build fails", "something looks broken": `moss guide "Debugging a moss site"`
- "Hide a comment": `moss guide "Reviewing and hiding comments"`
- "Let me edit from a browser or another device": `moss guide "Editing in a browser"`
- "Connect it to another service", "write a plugin": `moss guide "Building a moss plugin"`

## Every task

- Take every class, token, field and command name from `moss describe --json`: `moss guide "Live vocabulary: moss describe"`
- Adapt the closest existing pattern: `moss guide "Adapt, and never ship less"`
- Pages hold Markdown and shortcodes, no class or `style=`: `moss guide "Pages stay plain"`
- Keep the author's words; change the CSS rule that already styles a thing: `moss guide "Rules every page and theme keeps"`
- Never hand-edit a path moss owns: `moss guide "Where you may write"`
- Save a version first, then check with `moss build --strict`: `moss guide "Build and check"`
- Publish and send nothing until the person says yes

## The guide's commands

If you ran this by full path, use it for every `moss`.

- `moss guide`: this page
- `moss guide "<heading>"`: one section, with the headings under it
- `moss guide <topic>`: a topic's headings (`--full` for all of it)
- `moss guide --find <word>`: the headings that hold a word
- `moss guide --list`: the topics

If your tool cuts an answer short, read the rest where it saved it; don't rerun.
