---
title: Your records
url: records
uid: "ead7128b"
weight: 21
description: "What moss keeps in .moss/data/, and how to open it."
builds_on:
  - "[[How moss works]]"
---

What your readers do on a site published with moss comes back to your folder: the visits, the people on your list, form entries, comments. moss writes them as plain files in `.moss/data/`, which open in a text editor or a spreadsheet, with or without moss.

| File in `.moss/data/` | What it holds | Comes in |
|---|---|---|
| `events.jsonl` | Every counted visit | When you publish or open **Analytics** |
| `email/subscribers.csv` | Your readers and their status | When you open **Subscribers** |
| `email/events.jsonl` | Every sign-up, confirmation and unsubscribe | When you publish[^v] |
| `forms/<form name>.csv` | One row per form entry | When you publish[^v] |
| `forms/entries.jsonl` | Every form entry, in full | When you publish[^v] |
| `comments/comment.jsonl` | Every comment, with the writer's email | When you publish[^v] |
| `booking/bookings.jsonl` | Every booking, for a site that takes them | When you publish[^v] |
| `social/` | The comments shown on your pages, and the ones you hid | When you build |

A `.jsonl` file has one record per line, each a small piece of JSON; a `.csv` opens in any spreadsheet. `moss data pull <folder>`[^v] brings them all in at any time, and `moss data pull <folder> forms` brings one kind (`newsletter`, `forms`, `comments`, `bookings` or `analytics`).

These files include your readers' emails. They're never published and are left out of git, but a folder synced with iCloud or Google Drive carries them along.

The records of where each post was sent on other networks live beside it, in `.moss/deploy/copies/`, and travel with the folder (see [[Channels]]).

[^v]: From moss 0.15.30.
