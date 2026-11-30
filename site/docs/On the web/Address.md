---
title: Address
url: address
uid: "5bff0fab"
weight: 12
description: "Your own domain."
translationKey: docs-start-domain
builds_on:
  - "[[Hosting]]"
---

Every site published with moss has an address at name.mosspub.page. When you'd like your own, such as yourname.com, find it, buy it and connect it without leaving moss.

![[custom domain.mp4|loop]]

## With moss

In your site's Deployment settings, click the **Domain** box and type the name you want. The list shows the domains you already have, the exact name, others you can buy with their price, and the ones that are taken. Pick one you can buy, and a short checkout opens under it.

You need a moss hosting plan and a verified email to buy. Enter your contact details, which the domain registry requires; moss turns on privacy so they aren't published. Add a card, which is kept for renewals, and buy.

moss then registers the domain, sets its records and gets its certificate, and shows each step as it finishes. It's usually ready in a few minutes. If it takes longer, moss keeps trying, even after your connection drops, and offers **Recheck** if a step doesn't finish. When it's live, your name.mosspub.page address keeps working and sends visitors to the new one.

## A domain you already own

Type it in the same **Domain** box and moss offers to connect it. moss shows the records to add where your domain's DNS is kept, and checks them for you. Where that DNS host supports one-step setup, moss offers it instead: sign in there and approve.

| DNS host | Status | How |
|---|---|---|
| moss | Built in | Buy the domain in moss: nothing to set |
| Any DNS host | Any service | Add the records moss shows |

From the terminal:

```
moss domain link <folder> example.com
moss domain status <folder>
```

`link` connects both `example.com` and `www.example.com`, and is safe to run again. `status` checks the records and the certificate. A domain links to sites published with moss, and for now it has to be a whole domain like `example.com`, not `blog.example.com`.

## Switching

The domain is written in your folder as `[site] url` in `.moss/config.toml`, so it moves with the site. A domain you bought in moss can be moved to another of your sites from the same **Domain** box.
