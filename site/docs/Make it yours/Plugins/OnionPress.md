---
title: OnionPress
url: onionpress
description: "Your site on Tor, served by your own Mac."
translationKey: docs-plugin-onionpress
builds_on: ["[[Hosting]]"]
cover: false
---

Your own Mac puts your site on Tor, where people read it with [Tor Browser](https://www.torproject.org/download/).

## Turn it on

OnionPress is in preview. To see it in moss, press the gear <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">, then **App Settings**, and turn on **Preview features**.

You need a Mac with Apple silicon. You don't need an account.

Press the gear, open **Host** under **Publishing**, press **Add a host…**, then **OnionPress**. moss downloads OnionPress and starts it. When that's done, press **Publish** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">. Type an onion name and press **Claim & Publish**, or press **Publish without a name**.

Your site is online while your Mac is awake and OnionPress is running.

## Your address

Your site gets a long address that ends in `.onion`. With a name, you also get a short link that leads to it, such as `onionpress.org/yourname`. To add a name later, press the gear and then **Claim a name**, beside **Onion address**.

Your own domain doesn't work on Tor.

## What doesn't work there

[[Subscribers|Subscribing]], [[Forms]], [[Comments]], [[Analytics|visit counts]] and [[Members-only pages]] don't work on a Tor site.

## When you stop using it

Your site stays on Tor as long as OnionPress runs on your Mac. To take it down, quit OnionPress from its icon in the menu bar. Visitors may then see a copy kept by the Internet Archive.

Something else doesn't work? [Tell us](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=OnionPress).
