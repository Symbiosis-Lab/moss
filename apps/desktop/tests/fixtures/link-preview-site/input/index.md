---
title: Link Preview Site
uid: a1b2c3d4
---

# Link Preview Site

A grid of bare external URLs becomes a grid of link-preview cards. With no
metadata cached, each card collapses to a single `[favicon] domain.com` row.
The URL is never duplicated as a fake title.

The hosts are `.invalid` (RFC 6761): a one-shot build fetches metadata for
external grid links, and a reserved name that never resolves keeps this
snapshot cold and identical on every run, online or off.

:::grid 2
https://lanterns.invalid/
---
https://tidetables.invalid/
---
https://www.example.invalid/blog
---
[Manual Title](https://manual.example.invalid)
:::
