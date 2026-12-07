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
| Google[^google] | Follows | Follows, in Gemini | Follows |
| Microsoft Bing[^bing] | Follows | | |
| OpenAI, ChatGPT[^openai] | Follows | May not, when a person asks it to open a page | Follows |
| Anthropic, Claude[^anthropic] | Follows | Follows | Follows |
| Perplexity[^perplexity] | Reported ignoring it | Mostly doesn't, when a person asks | |
| Apple[^apple] | Follows | | Follows |
| Amazon[^amazon] | Follows | | Follows |
| Meta[^meta] | | | Follows |
| Common Crawl[^ccbot] | | | Follows |
| ByteDance[^bytedance] | | | Reported ignoring it |

A blank means moss doesn't ask that company, or we found no answer from it.

The AI answers inside Google's and Bing's own search follow the **Search engines** switch.[^in-search] Gemini takes one request for answers and training together, so turning off either switch covers both.

[^google]: Google's pages on [staying out of its search](https://developers.google.com/search/docs/crawling-indexing/block-indexing) and on [Gemini](https://developers.google.com/crawling/docs/google-extended). Read 2 December 2026.
[^bing]: Bing's page on [staying out of its search](https://www.bing.com/webmasters/help/robots-meta-tags-and-attributes-that-bing-supports-5198d240). Read 2 December 2026.
[^openai]: OpenAI's page on [its crawlers](https://developers.openai.com/api/docs/bots). A site left out of ChatGPT's search answers can still appear there as a plain link. Read 2 December 2026.
[^anthropic]: Anthropic's page on [its crawlers](https://support.claude.com/en/articles/8896518-does-anthropic-crawl-data-from-the-web-and-how-can-site-owners-block-the-crawler). Read 2 December 2026.
[^perplexity]: Search: [a report by Cloudflare](https://blog.cloudflare.com/perplexity-is-using-stealth-undeclared-crawlers-to-evade-website-no-crawl-directives/), August 2025. Answers: Perplexity's page on [its crawlers](https://docs.perplexity.ai/docs/resources/perplexity-crawlers). Read 2 December 2026.
[^apple]: Apple's page on [its crawler](https://support.apple.com/en-us/119829). Read 2 December 2026.
[^amazon]: Amazon's page on [its crawlers](https://developer.amazon.com/amazonbot). Read 3 December 2026.
[^meta]: Meta's page on [its crawlers](https://developers.facebook.com/docs/sharing/webmasters/web-crawlers). Read 2 December 2026.
[^ccbot]: Common Crawl's [questions and answers](https://commoncrawl.org/faq). Other programs [pretend to be its crawler](https://commoncrawl.org/ccbot). Read 2 December 2026.
[^bytedance]: A study cited in [a 2025 paper on crawlers](https://arxiv.org/abs/2505.21733) found that ByteDance's crawler made no promise to follow such requests, and didn't. Read 2 December 2026.
[^in-search]: Google's page on [AI in its search](https://developers.google.com/search/docs/fundamentals/ai-optimization-guide) and Bing's [guidelines](https://www.bing.com/webmasters/help/webmaster-guidelines-30fba23a). Google also lets you leave its AI answers alone, [in Search Console](https://developers.google.com/crawling/docs/google-extended). Read 3 December 2026.

Details: [[Configuration]]
