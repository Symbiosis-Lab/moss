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

A [[Hosting|host]] puts your site on the web. A domain is a name you own, like yourname.com. If you move your site to another host, you can point the same domain there. Readers can still use the same address.

[[Hosting|Publish]] your site once before you add a domain.

## Buy a domain

Press the gear <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, type the name you want in **Domain**, pick one and fill in the form.

To move it to another of your sites later, open that site and pick it in **Domain**.

## Connect a domain you own

Press the gear and type the whole name in **Domain**. Choose **Connect yourname.com** in the list, then **Connect**.

moss shows two records. Sign in where you bought the domain, open its DNS settings and add both. Press a value in moss to copy it.

<figure class="app-shot">
<img class="on-light" src="/assets/app/connect-records.en.light.png" width="956" height="700" loading="lazy" alt="Domain says Connecting, 0 of 2 records found. Below are the two records: type A, host @, and type A, host www, with the same value.">
<img class="on-dark" src="/assets/app/connect-records.en.dark.png" width="956" height="700" loading="lazy" alt="Domain says Connecting, 0 of 2 records found. Below are the two records: type A, host @, and type A, host www, with the same value.">
</figure>

Delete any other A, AAAA or CNAME record for @ and www. Leave the others: your email may need them.

DNS changes can take up to a day. Open the new address in a browser before sharing it.

<figure class="app-shot">
<img class="on-light" src="/assets/app/connect-live.en.light.png" width="956" height="164" loading="lazy" alt="Domain says Live.">
<img class="on-dark" src="/assets/app/connect-live.en.dark.png" width="956" height="164" loading="lazy" alt="Domain says Live.">
</figure>

On another host, set up the domain at that host.

Details: [[Configuration]], [[Command line]]
