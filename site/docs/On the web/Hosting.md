---
title: Hosting
url: hosting
uid: 36d59578
order: 11
description: "Where your site is published."
translationKey: docs-deploy
builds_on:
  - "[[How moss works]]"
goes_on_to:
  - "[[Address]]"
  - "[[Search on your site]]"
  - "[[AI and search engines]]"
  - "[[Subscribers]]"
---

Press **Publish**, at the bottom right of the window. moss builds the site on your computer and sends only the finished pages.

![[first time publish.mp4|loop|100%|First publish: verify your email and pick a name]]

## Your first publish

moss asks for your email and sends you a sign-in link. Open it and pick a name, and your site is at name.mosspub.page. If the email doesn't come, look in your spam folder, then press **Resend** or **Use a different address**.

You can add [[Address|your own domain]]. What hosting costs is under [Pricing](/pricing/).

## When a publish stops

- A page links to a missing file, a draft or an empty page. moss lists each one, with a button that goes to the line.
- A page you didn't delete would go offline. moss lists it, with **Cancel** and **Publish anyway**.

## Another host

In moss
: Settings (the gear) › Publishing › Host

The host is **seta**, moss's own, until you pick another. Your next **Publish** goes to the new one, and the old one keeps the last copy you sent until you take it down.

- **Add a host…** has GitHub Pages, IPFS and OnionPress, which puts a site on the Tor network.[^onion]
- **Your own server** is one you sign in to over SSH. Type the sign-in, such as deploy@example.com, and moss checks it.

[[Members-only pages]] work only on moss's hosting. The [[Subscribers|subscribe box]] and [[Forms]] go with your site to another host if you published it with moss first. Visits are counted only at your moss address and a domain connected to it ([[Analytics]]).

[^onion]: OnionPress runs on Macs with Apple silicon only.

Details: [[Configuration]], [[Command line]]
