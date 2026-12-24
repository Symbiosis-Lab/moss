---
title: Data files
url: data-files
uid: 91c4e07a
order: 8
description: "The files moss keeps in .moss/data/ and what each holds, and what moss collects."
translationKey: docs-reference-data-files
builds_on: ["[[Your records]]"]
---

What readers do on a site published with moss comes back to the folder as plain files in `.moss/data/`, which open in a text editor or a spreadsheet, with or without moss. `.moss/` is a hidden folder where moss keeps what it makes; nothing else in the folder changes.

## Files in `.moss/data/`

| File in `.moss/data/` | What it holds | Comes in |
|---|---|---|
| `events.jsonl` | Every counted visit | When you publish or open **Analytics** |
| `email/subscribers.csv` | Your readers and their status | When you open **Subscribers** |
| `email/events.jsonl` | Every sign-up, confirmation and unsubscribe | When you publish |
| `forms/entries.jsonl` | Every form entry, in full | When you publish |
| `comments/comment.jsonl` | Every comment, with the writer's email | When you publish |
| `booking/bookings.jsonl` | Every booking, for a site that takes them | When you publish |
| `social/` | The comments shown on your pages, and the ones you hid | When you build |

A `.jsonl` file has one record per line, each a small piece of JSON; a `.csv` opens in any spreadsheet. `moss data pull <folder>` brings them all in at any time, and `moss data pull <folder> forms` brings one kind (`newsletter`, `forms`, `comments`, `bookings` or `analytics`).

These files include readers' emails. They're never published and are left out of git, but a folder synced with iCloud or Google Drive carries them along.

The records of where each post was sent on other networks live beside it, in `.moss/deploy/copies/`, and travel with the folder ([[#Channels]]).

## Analytics

moss copies every counted visit into `.moss/data/events.jsonl`. Counts for a site hosted elsewhere come from the provider configured under `[services.analytics]` ([[Configuration]]).

## Subscribers

The list is copied into the folder, with every sign-up and unsubscribe (`email/subscribers.csv`, `email/events.jsonl`), and **Export CSV**, under the list in **Subscribers**, saves everyone with their status. moss is the only service that sends letters today, so to move readers to another service, take that file with you.

## Forms

Entries arrive at moss, and each publish copies them into the folder: every entry stays whole in `forms/entries.jsonl`, and when the form lists its [[Configuration#Redirects, terms, forms and readers|`publish_fields`]], each new one also becomes a page with those answers in the form's inbox folder (`Inbox`, never published; move a page out to publish it). Entries stay where they were sent: those already in the folder stay there when the endpoint changes, and entries sent to another service stay with that service.

## Comments

Hiding is signed with the site's own key in `.moss/identity`, so a hide applies on any computer the folder is on, and fails on a folder without the key. Comments live with the server that received them, and moss copies them into the folder. A new server starts with no comments, and the copies already in the folder stay there.

## Channels

moss keeps one small record for each copy in the folder, in `.moss/deploy/copies/`: where it went, its address there, and whether it was sent. That's how it finds a copy to update, from any computer the folder is on. A network added later starts with no copies, and earlier posts stay on the site until sent. Replies on Matters come back to the folder; replies on the other networks stay there for now.

## Import report

What didn't come across from an import is listed in `.moss/data/import/report.md`. Keep the export outside the folder you import into.

## What moss collects

### What the analytics keeps

Page views, the referring site (its name only, not the full address), country, browser and OS family, a screen-size bucket (phone, tablet, or desktop), campaign tags in the link (`utm_source` and `utm_medium`), and named clicks on buttons a site marks for counting, such as a download button. Pages also send clicks on links to other sites and to file downloads, how far readers scroll and how long the page is visible; the server doesn't keep these. To count unique visitors without cookies, the server turns each visitor's IP address and browser details into a short code, using a secret replaced every day and never written to disk. The same visitor gets the same code on one site for one day, and an unrelated code on another site or day. Kept 400 days, then deleted. Basis: legitimate interest. If you turn on the analytics dashboard, the stats sync from the server to your device and are kept locally.

### Server access log

The page asked for (without anything after a `?`), the referring page, the browser, the time, and a shortened IP address (IPv4 cut to its first three numbers, IPv6 to its first two groups). Used to watch traffic and bandwidth. Deleted after 14 days.

### Crash reports, log streaming and support logs

The answer to moss's one question is kept on that computer, in the app's own settings, not in the site's folder. `[support] stream_logs = false` in a folder's `.moss/config.toml` keeps that folder's log from being sent whatever the answer; `true` there turns nothing on.

A crash report goes to our own server, and the IP address is masked before it reaches the error tracker. It holds the kind of error and its place in moss's code, an error message only when it is fixed text in that code, the warnings and timings just before, the moss version, and the computer's model and system. The log holds how long it took to build, preview and publish, how busy the computer was and its free disk space, the cloud drive's name, each plugin sign-in, sign-out or sync with its outcome, and the time and place in moss's code of each warning or error. It is signed with the site's key, and the server keeps it only for a site with a moss account. Deleted after 30 days.

Send logs uploads the recent app log with a log number. Email addresses, keys and the user name are taken out; the folder's name and place on the computer stay in. Deleted after 30 days.

### Sign-in and computer records

A sign-in link request tells the server which app asked (the moss app or the command line, its version, the operating system) and the kind of device, never the computer's name; kept 180 days. Signing in or publishing also sends a random key made on that computer, different for each folder, with the kind of computer; it identifies no hardware. It is kept with when the computer first used the folder, when you confirmed it by email and the day it last used the folder, for as long as the folder stays signed in.

### Threads

The permissions asked are `threads_basic`, `threads_content_publish` and `threads_delete`. A one-time code goes to our server, which swaps it for an access token; the server holds the token in memory for up to five minutes, hands it once to the app, and forgets it; it is never written to disk or a log. The app keeps it in the plugin's secret store on your computer and refreshes it there. Remove moss in Threads under Settings → Account → Website permissions.
