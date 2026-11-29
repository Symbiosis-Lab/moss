---
title: Analytics
url: analytics
uid: "4ed359aa"
weight: 20
description: "Which pages people read."
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Your records]]"
  - "[[Privacy]]"
---

See which pages people read and how they found them.

## With moss

When your site is published with moss, each page counts its visits, with no cookies and nothing stored in the visitor's browser. Each visitor gets a code that changes every day and differs from site to site. A browser that sends Global Privacy Control or Do Not Track isn't counted at all. [[Privacy]] lists everything that's kept, and for how long.

The counts are in your site's **Analytics** settings: pages, where readers came from, countries. moss also copies every visit into your folder (see [[Your records]]).

moss counts visits on sites it hosts. On another host, use one of the services below.

## Other providers

| Provider | Status | What it takes |
|---|---|---|
| moss | Built in | Nothing to set |
| GoatCounter | Any service | Your GoatCounter address |
| Another analytics script | Any service | The script's address |

For GoatCounter:

```toml
[services.analytics]
provider = "goatcounter"
script = "https://yoursite.goatcounter.com/count"
```

For another service, `script` alone adds its script to every page. This works for a script that needs only its address.

## Switching

Write the provider in `.moss/config.toml` as above; the **Analytics** switch in your site's Site settings turns counting on or off. Visits already in your folder stay there, and the new service counts from the day you switch.
