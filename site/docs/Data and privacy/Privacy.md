---
title: Privacy
url: privacy
uid: 9f2c7a10
order: 22
description: "What moss collects, why, and your choices."
lang: en
translationKey: privacy
---

moss is a local-first tool: **your folder and everything in it stays on your own computer**. We collect as little as we can, with no ads and no tracking of individuals. This is an early policy and will grow with moss. Questions, or want your data deleted? Email **hi@symbiosis-lab.org**.

## What leaves your computer

- **When you publish**, your site goes to the host you picked. On another host, moss's servers collect nothing about you.
- **When moss starts**, it checks GitHub for a newer version and downloads it, but installs only when you say so. It also fetches the plugin list from symbiosis-lab.org. These requests carry what any download does: your IP address and the moss version.
- **A link card** fetches the title and picture of the page it shows.
- **Nothing else is tracked.** moss doesn't record which features you use.

During the beta, moss asks once whether it may send crash reports and stream a trimmed log. If you say no, it sends neither. You can change your answer in **moss → Settings**, and **Send logs** uploads your recent log only when you press it. Personal data is scrubbed before anything leaves.

## If you publish with moss

We keep your email address and an anonymous key moss makes for you, to know which sites are yours. Sign-in records, with the kind of computer you used but never its name, are kept 180 days.

Payments go through Stripe, which holds your card; we keep only a customer ID and your email. A domain bought in moss goes through the registrar OpenSRS (Tucows, Canada), whose required contact details are hidden by WHOIS privacy and not stored by us. Email to your readers goes out through Resend.

Your [[Subscribers|email list]], form entries ([[Forms]]) and [[Comments]] are held for your site on our server, and copied into your folder ([[Your records]]). You are responsible for your readers' data; we hold it on your behalf. Newsletters use confirmed sign-up. For 30 days after a sign-up, reader sign-in or bot check, we keep a record to tell bots from readers: the site, the time, what came of the request, the country, the browser version, which common headers it carried, what the bot check said, and a keyed code made from the IP address, not the address itself. During the 30 days we can match this record to the sign-up, to the email we sent, and to other requests from the same IP address. For 180 days, our mail log keeps when we sent each email, whether it was accepted, and a keyed code made from the address it went to. The codes can't be read back, but we could look up an address we already know. The bot check is Cloudflare's Turnstile: it runs in the reader's browser and shows Cloudflare their IP address and browser. A comment also keeps the writer's IP address and browser, to catch abuse, in our own comment system.

[[Analytics]] keeps page views, the referring site's name, country, browser, screen size and clicks, with no cookies and no cross-site tracking. A visitor's IP address is never stored; it becomes a code that changes every day and differs from site to site. These are kept 400 days. Our server's request log, with a shortened IP address, is kept 14 days.

If you connect Threads, we keep no Threads data: the access token passes through our server for minutes and is never stored. To disconnect, remove Threads in moss or moss in Threads. Posts already made stay until you delete them. A deletion request from Threads is answered at `https://api.mosspub.com/connect/threads/deletion`.

## How long, where, and your rights

Crash reports are kept 90 days. Support logs, streamed logs and the activity logs of sites we maintain for you are kept 30 days. Account, payment, subscriber and form records are kept while your account or site is active.

Our server is in the United States, and Stripe, Resend and Cloudflare are US-based, so if you're in the EU or UK your data may be processed outside your country.

You can ask us to see, correct or delete your data at any time, and we'll remove it sooner than these periods on request. We'll update this page when our practices change.

Details: [[Data files]]

*Last updated: 2026‑12‑03.*
