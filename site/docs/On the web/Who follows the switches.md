---
title: Who follows the switches
url: who-follows
uid: "b7c40e92"
weight: 15
description: "Which search engines and AI companies say they follow your choice."
builds_on:
  - "[[AI and search engines]]"
---

Each switch under **Search & AI** is a request, not a lock. This is who is known to follow each one, by what they say or what was reported.

| Switch | Says it follows | Known exceptions |
|---|---|---|
| **Search engines** | Google, Bing, ChatGPT search, Claude search | Perplexity was reported ignoring it. |
| **AI answers** | Gemini, Claude | OpenAI says it may not apply when a person asks ChatGPT to open a page. Perplexity was reported ignoring it. |
| **AI training** | OpenAI, Anthropic, Google, Apple | Common Crawl follows it, but others pretend to be Common Crawl. ByteDance, Meta and Amazon: not checked. |

The AI answers in Google's search follow the **Search engines** switch. Google takes one request for Gemini's answers and training together, so either switch turned off covers both. For everyone else, it's unknown.

Only a sign-in keeps a page private ([[Members-only pages]]). What each switch writes to your site is in [[Configuration]].
