---
title: Privacy
url: privacy
uid: 9f2c7a10
order: 22
description: "What moss collects, why, and your choices."
lang: en
translationKey: privacy
---

Your folder stays on your computer, and wherever you sync it. This page lists what leaves it, what we keep, and for how long. There are no ads, and no one is followed from site to site.

## The app

**Publishing** sends your site to the host you chose.

**Crash reports.** When moss hits an error it sends us a report: the error, what moss was doing just before, the moss version, and your kind of computer and system. Email addresses, card numbers, keys and your computer's user name are taken out first, but the name of a file can be left in. Your IP address isn't stored.

In moss
: Settings, from the moss menu › Crash reporting

Turn it off and moss sends none.

**Send logs** sends us moss's recent log, only when you press it. The same details are taken out, and it's deleted after 30 days.

**Sites we look after.** If we've agreed with you to maintain your site, moss also tells us how it runs while that site is open: your kind of computer, how long things take, and where in moss's code a warning came from. That's deleted after 30 days.

**Downloads.** These carry your IP address, as any download does:

- moss looks for a new version on GitHub when it starts and about once a day, and downloads it. It's installed only when you say so.
- moss fetches the list of plugins from symbiosis-lab.org when it starts.
- A link shown as a card fetches the title and picture of the page it links to.
- A review of a book or film looks it up on NeoDB, a public catalogue, by the link you gave.
- The tool that prepares films is downloaded from GitHub, or on Windows from gyan.dev.

moss doesn't record which features you use.

## Your account

This is kept if you publish with moss:

- **You:** your email address, and a key moss makes for each folder.
- **Your folders and computers:** the folder's name, the kind of each computer that uses it, a random key for that computer, and when it was first and last used. Never the computer's name.
- **A security record:** each sign-in, publish, change of domain and payment, with the time, the country, and the app or browser used. Your email and IP addresses are in it only as codes. The IP code is deleted after 30 days and the rest after 180.
- **Mail we sent:** what kind, when, and a code for the address. Deleted after 180 days.
- **Payments:** Stripe holds your card. We keep your Stripe customer number.
- **Domains:** one bought in moss is registered with OpenSRS (Tucows, Canada), which needs your name, address, phone and country. They're hidden from the public, and we don't store them.
- **Threads:** if you connect it, the key Threads gives moss passes through our server, which holds it in memory for at most five minutes. We keep no Threads data. To disconnect, remove Threads in moss, or moss in Threads. Posts already made stay until you delete them. Threads sends deletion requests to `https://api.mosspub.com/connect/threads/deletion`.

## Your readers

On a site published with moss, our server holds these for you and moss copies them into your folder ([[Your records|your data]]). You're responsible for your readers' data.

- **[[Subscribers]]:** email address, status, when they signed up and confirmed, their answers if the box asks questions, and which letters they were sent and whether each arrived. Their IP address isn't stored.
- **[[Members-only pages]]:** a cookie that keeps the reader signed in for 180 days after their last visit, and when that was.
- **[[Forms]]:** the answers, the page and the time. They're also emailed to you. The reader's IP address isn't stored.
- **[[Comments]]:** name, email address, website, the comment, and the writer's IP address and browser, to catch abuse. If a comment is refused for linking to a site you blocked, we keep a short piece of it. The reader's browser remembers their name, email address and website for next time.

If someone sends a form or comment too often, Cloudflare may check that they're a person.

## Visits

Every site published with moss counts its visits ([[Analytics]]). The counter sets no cookie. It sends:

- the page, and the name of the site the reader came from
- country, browser, operating system, and whether the screen is a phone's, a tablet's or a computer's
- campaign tags in the link (`utm_source` and `utm_medium`)
- clicks on buttons the site marks for counting, on links to other sites and on downloads
- roughly how far the reader scrolled and how long the page was on screen

The reader's IP address is never stored with a visit. It's turned into a code that changes every day and differs from site to site. Browsers that send Global Privacy Control or Do Not Track aren't counted. Visits are deleted from our server after 400 days; the copy in your folder stays.

The server also keeps a log of every request: the page, the page before it, the browser, the time, and a shortened IP address. It's deleted after 14 days.

## If you publish somewhere else

On another host, our server gets nothing from your readers, unless the same folder also has a site on moss. Then its visit counter, subscribe box and forms still send there.

## Where it's kept

Our server is in the United States. So are the services it relies on: Stripe for payments, Resend for email, and Cloudflare, which carries visits to some sites and stores our backups. If you're in the EU or UK, your data may be processed outside your country.

## Your rights

Email **hi@symbiosis-lab.org** to see, correct or delete your data. Anything with no time given above is kept until you ask us to delete it. What we delete stays in our backups for about another month.

Details: [[Data files]]

*Last updated: 2026‑12‑02.*
