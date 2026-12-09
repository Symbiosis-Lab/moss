---
title: IPFS
url: ipfs
description: "Your site on a network where anyone can keep a copy."
translationKey: docs-plugin-ipfs
builds_on: ["[[Hosting]]"]
cover: false
---

moss puts your site on IPFS, a network where anyone can keep a copy of it and pass it on.

## Turn it on

IPFS is in preview. To see it in moss, press the gear <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">, then **App Settings**, and turn on **Preview features**.

You need an account at [Pinata](https://pinata.cloud), which keeps your site online.

Press the gear, open **Host** under **Publishing**, press **Add a host…**, then **IPFS**. Press **Publish** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">. moss asks for a key: at Pinata, open **API Keys**, press **New Key**, and copy the JWT. Paste it in moss and press **Save & Deploy**.

## Use your own computer instead

Install [IPFS Desktop](https://docs.ipfs.tech/install/ipfs-desktop/) and open it. In moss, press the gear and type `local` in **IPFS Provider**, under **Host**. Your site is then online only while your computer is on and IPFS is running.

## Your address

After the first publish, moss lists the links to your site. Share the one at **dweb.link**.

Every publish that changes something gives your site a new address. The old address goes on showing the old version.

Your own domain doesn't work with IPFS yet.

## What doesn't work there

- [[Subscribers|Subscribing]], [[Forms]], [[Comments]] and [[Analytics|visit counts]].
- [[Members-only pages]]: everyone sees only the public part.

## When you stop using it

Your site stays on IPFS. Delete its files at Pinata, one for each time you published. If someone else has kept a copy, it stays online.

Something else doesn't work? [Tell us](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=IPFS).
