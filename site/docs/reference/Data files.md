---
title: Data files
url: data-files
uid: 91c4e07a
order: 8
description: "Reader records in .moss/data/."
translationKey: docs-reference-data-files
builds_on: ["[[Your records]]"]
---

moss downloads visits, subscriber lists, form entries and comments to `.moss/data/`. Keep this folder private. Anyone with a copy can read the records.

## Files in `.moss/data/`

| File | Contents | When moss fetches it |
|---|---|---|
| `events.jsonl` | Every counted visit | When you publish or open **Analytics** |
| `email/subscribers.csv` | Your readers and their status | When you open **Subscribers** |
| `email/events.jsonl` | Every sign-up, confirmation and unsubscribe | When you publish |
| `forms/entries.jsonl` | Every form entry, in full | When you publish |
| `comments/comment.jsonl` | Every comment, with the writer's email | When you publish |

Open CSV files in a spreadsheet. Each line of a JSONL file holds one record.

Run `moss data pull .` in your site folder to fetch the latest records, or `moss data pull . forms` for form entries alone.

[[Your records]] · [[Privacy]]
