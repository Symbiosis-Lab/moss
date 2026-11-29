---
title: Comments
url: comments
uid: "ccb7542d"
weight: 17
description: "Readers reply on the page."
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Your records]]"
---

Turn on **Comments** in your site's Site settings, and readers can reply under each post with a name, and an email or website if they like. No account needed. Comments are off until you turn them on.

```toml
[services.comments]
enabled = true
```

## With moss

On a site published with moss, moss runs the comments for you. Each time you build or publish, moss brings in the comments that have arrived, so they show on your pages from the next publish on.

## Review before you publish

Nothing reviews a comment before it goes live: everything that has arrived appears at the next publish, spam included. In the preview, hover a comment and click **Hide**. From the terminal:

```
moss comments list <folder>
moss comments hide <folder> <id>
moss comments unhide <folder> <id>
```

`list` shows every comment, newest first, with its page, its writer, the start of its text and whether it's hidden. A hidden comment and the replies under it leave the site at the next publish, and `unhide` brings it back.

Hiding is signed with your site's own key in `.moss/identity`, so a hide applies on any computer your folder is on, and fails on a folder without the key.

## Other providers

| Provider | Status | What it takes |
|---|---|---|
| moss | Built in | Nothing to set |
| Your own Artalk server | Any service | Its address |

To use your own [Artalk](https://artalk.js.org/) server, on any host, give its address:

```toml
[services.comments]
enabled = true
server_url = "https://comments.example.com"
```

## Switching

Comments live with the server that received them, and moss copies them into your folder (see [[Your records]]). A new server starts with no comments, and the copies already in your folder stay there.
