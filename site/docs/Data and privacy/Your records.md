---
title: Your data
url: records
translationKey: docs-records
uid: "ead7128b"
order: 21
description: "What moss keeps in your folder, and how to open it."
builds_on:
  - "[[How moss works]]"
---

On a site published with moss, your readers leave visits, sign-ups, answers to forms and comments. moss copies them all into your folder.

## When they arrive

moss brings in what's new when you open the folder and each time you publish. Opening **Analytics** or **Subscribers** in settings brings in that list.

## Open them

In moss
: Settings (the gear) › Subscribers › Export CSV

The file opens as a spreadsheet. The rest is in your folder, in `.moss/data`, and the answers to each form are a spreadsheet in `forms` there. Your computer may hide `.moss`: on a Mac, press ⇧⌘. in Finder to show it. [[Data files]] lists every file.

## Keep the folder private

These files hold your readers' names and email addresses. moss never publishes them and keeps them out of git, but a folder in iCloud or Google Drive carries them along: anyone you share it with can read them.

[[Privacy]] says what moss keeps on its own server.

Details: [[Data files]]
