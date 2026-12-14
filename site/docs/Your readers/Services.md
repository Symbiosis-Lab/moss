---
title: Services
url: services
translationKey: docs-services
uid: "53ad109f"
order: 14
description: "What your site needs beyond its pages, who provides it, and how to change who does."
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Your records]]"
  - "[[Plugins]]"
---

A service is something your site needs that its pages can't do alone, such as putting it online, sending letters or taking bookings. A provider runs it for you. Each service has its own provider, and changing one leaves the others as they are.

| Service | What it does |
|---|---|
| [[Hosting]] | Puts your site online |
| [[Subscribers]] | Sign-ups, and letters to your readers |
| [[Forms]] | Answers to the questions on your pages |
| [[Comments]] | Replies under your posts |
| [[Members-only pages]] | Pages only subscribers read in full |
| [[Analytics]] | Which pages people read |
| [[Bookings]] | Appointments and payment |

## Providers

- **moss's own.** A site published with moss has hosting, letters, forms, members-only pages and visit counts with nothing to set up, and comments once you turn them on.
- **Symbiosis Lab's plugins.** The makers of moss also run [Booking](https://www.symbiosis-lab.org/services/booking/), and make plugins for other providers, such as SendGrid for letters and GitHub Pages for hosting. Their [service docs](https://www.symbiosis-lab.org/services/) cover setup and pricing.
- **Anyone's plugin**, or one you write ([[Plugins]]).
- **Your own server**, for hosting, a comment server or a form receiver ([[Configuration]]).

Each service's page lists the providers you can choose.

## Kept in your folder

What a service gathers comes into your folder each time you publish: subscribers, form answers, comments, bookings and visits ([[Your records]]). What you offer stays there too, in `.moss/config.toml`, such as the prices and hours of your bookings. The folder, not the provider, holds your site.

## Change provider

In moss
: Settings (the gear) › Host › Add a host…
: Settings (the gear) › Subscribers › Newsletter service

A plugin's service, such as Booking, is chosen by installing its plugin; the others are set in [[Configuration#Services|the folder's settings file]]. Your next publish uses the new one. What is already in your folder stays. A new provider starts with what it is given: your list goes with you to a newsletter service, while a new comment server starts with no comments, and answers sent to the old form receiver stay there.

Details: [[Configuration#Services]], [[Data files]]
