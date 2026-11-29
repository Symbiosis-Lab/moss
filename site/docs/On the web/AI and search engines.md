---
title: AI and search engines
url: ai
uid: "e9941d1a"
weight: 13
description: "What crawlers are asked to do with your site."
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Search on your site]]"
---

Three questions, one switch each, in your site's **Search & AI** settings:

- **Search engines**: may search tools list your pages and link to them?
- **AI answers**: may an assistant read a page to answer someone's question?
- **AI training**: may companies copy your pages to build new models?

A new site says yes to the first two and asks AI companies not to train on it. Change a switch and publish again. Each one is a request: a crawler that ignores it can still read the site, and only a sign-in keeps a page private (see [[Members-only pages]]).

The same switches, in `.moss/config.toml`:

```toml
[site]
search_engines = true
ai_answers = true
ai_training = false
```

## What each switch writes

**`ai_training = false`** asks eight training crawlers, among them GPTBot, ClaudeBot and Google-Extended, not to read the site in `robots.txt`, adds `noai, noimageai` to every page, and reserves text and data mining in `/.well-known/tdmrep.json`.

**`search_engines = false`** adds `noindex` to every page, drops the sitemap line from `robots.txt`, and asks the AI search crawlers, such as OAI-SearchBot and PerplexityBot, to stay away. Google and Bing are never blocked, because they have to read a page to see its `noindex`.

**`ai_answers = false`** asks assistants such as ChatGPT-User and Claude-User not to fetch pages, and stops publishing `llms.txt`.

A site that sets none of the three gets only the `robots.txt` request against training. Setting any one of them turns on the full set: the page tags and `tdmrep.json` too.

## All three at once

`ai_policy` sets them together: `"standard"` (the default: search and AI answers allowed, training asked not to), `"unrestricted"` (everything allowed) or `"restricted"` (everything asked not to). A switch you set yourself wins over it.
