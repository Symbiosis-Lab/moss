---
title: Who follows these requests
url: who-follows
translationKey: docs-who-follows
uid: "b7c40e92"
order: 15
description: "Which search engines and AI companies say they follow your choice."
builds_on:
  - "[[AI and search engines]]"
---

Each switch under **Search & AI** publishes a request with your site, and each company decides whether to follow it. This is what each company says it does, or what others have reported.

| Company | Search engines | AI answers | AI training |
|---|---|---|---|
| [Google](https://developers.google.com/crawling/docs/google-extended) | [Follows](https://developers.google.com/search/docs/crawling-indexing/block-indexing) | Follows, in Gemini | Follows |
| [Microsoft Bing](https://www.bing.com/webmasters/help/robots-meta-tags-and-attributes-that-bing-supports-5198d240) | Follows | | |
| [OpenAI, ChatGPT](https://developers.openai.com/api/docs/bots) | Follows | May not, when a person asks it to open a page | Follows |
| [Anthropic, Claude](https://support.claude.com/en/articles/8896518-does-anthropic-crawl-data-from-the-web-and-how-can-site-owners-block-the-crawler) | Follows | Follows | Follows |
| [Perplexity](https://docs.perplexity.ai/docs/resources/perplexity-crawlers) | [Reported ignoring it](https://blog.cloudflare.com/perplexity-is-using-stealth-undeclared-crawlers-to-evade-website-no-crawl-directives/) | Mostly doesn't, when a person asks | |
| [Apple](https://support.apple.com/en-us/119829) | Follows | | Follows |
| [Amazon](https://developer.amazon.com/amazonbot) | Follows | | Follows |
| [Meta](https://developers.facebook.com/docs/sharing/webmasters/web-crawlers) | | | Follows |
| [Common Crawl](https://commoncrawl.org/faq) | | | Follows |
| ByteDance | | | [Reported ignoring it](https://arxiv.org/abs/2505.21733) |

The links go to what each company says, or to the report. Read 2 and 3 December 2026. A blank means moss doesn't ask that company, or we found no answer from it.

The AI answers inside [Google's](https://developers.google.com/search/docs/fundamentals/ai-optimization-guide) and [Bing's](https://www.bing.com/webmasters/help/webmaster-guidelines-30fba23a) own search follow the **Search engines** switch. Google also lets you turn off its AI answers alone, [in Search Console](https://developers.google.com/crawling/docs/google-extended). Gemini takes one request for answers and training together, so turning off either switch covers both.

Details: [[Configuration]]
