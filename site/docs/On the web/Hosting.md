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
- A page you didn't delete would go offline, or a members-only page would open to everyone. moss lists it, with **Cancel** and **Publish anyway**.

## Another host

In moss
: Settings (the gear) › Publishing › Host

The host is **seta**, moss's own, until you pick another. Your next **Publish** goes to the new one, and the old one keeps the last copy you sent. Delete that copy there; for one on **seta**, write to hi@symbiosis-lab.org ([[Privacy]]).

- **Add a host…** has GitHub Pages, IPFS and OnionPress, which puts a site on the Tor network.[^onion] It's there once **Preview features** is on, under **App Settings** at the side of Settings ([[Plugins#Add one|where it is]]).
- **Your own server** is one you sign in to over SSH. Type the sign-in, such as deploy@example.com, and moss checks it. Press **Trust** if it asks about a server it hasn't seen, and **Connect** to add moss's key to the server.

On another host, the [[Subscribers|subscribe box]], [[Members-only pages]] and [[Analytics|visit counts]] don't work, and [[Forms]] need a service of their own.

[^onion]: OnionPress runs on Macs with Apple silicon only.

Details: [[Configuration]], [[Command line]]
