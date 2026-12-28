---
title: Address
url: address
uid: "5bff0fab"
order: 12
description: "Buy a domain or connect one you already own."
translationKey: docs-start-domain
builds_on:
  - "[[Hosting]]"
cover: false
---

A domain such as `yourname.com` keeps your address the same when you change [[Hosting|hosts]].

[[Hosting|Publish]] once before adding a domain. On another host, set up the domain there.

## Buy a domain

Press the gear <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, type the name you want in **Domain**, pick one and fill in the form.

To move the domain, open your other site and select it in **Domain**.

## Connect a domain you own

Press the gear and type the whole name in **Domain**. Choose **Connect yourname.com** in the list, then **Connect**.

moss shows two records. Sign in where you bought the domain, open its DNS settings and add both. Press a value in moss to copy it.

Remove only conflicting A, AAAA or CNAME records for `@` and `www`. Keep all other records. Your email may need them.

DNS changes can take a day. Your moss address works while **Domain** says **Connecting**. When it says **Live**, test the new address.

Details: [[Configuration]], [[Command line]]
