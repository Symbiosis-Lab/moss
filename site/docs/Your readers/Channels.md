---
title: Channels
url: channels
uid: "541650b9"
order: 16
description: "Where a post goes when you publish it: your site, email, and the networks you add."
translationKey: docs-start-syndicate
builds_on:
  - "[[Hosting]]"
goes_on_to: ["[[Your records]]"]
cover: false
---

Press **Publish**, and a post goes to your site and to the channels turned on for it: your subscribers by email, and the networks you added.

<!-- figure:fan-out -->
<figure class="fan-out" data-width data-cues="2.25 3.83 4.63 4.63">
<div class="fan-out__stage"><img class="on-light" src="/assets/app/fan-out.light.webp" data-clip="/assets/app/fan-out.en.light.mp4" alt="The channel bar in moss as Publish is pressed" width="460" height="400" loading="lazy"><img class="on-dark" src="/assets/app/fan-out.dark.webp" data-clip="/assets/app/fan-out.en.dark.mp4" alt="The channel bar in moss as Publish is pressed" width="460" height="400" loading="lazy">
<svg class="fan-out__wide" viewBox="0 0 750 400" role="img" aria-label="One post, published once, goes to your site, to your subscribers’ inboxes when you press Send, then to Mastodon and Bluesky."><path class="wire at-site" pathLength="1" d="M466 111C512.8 111 504.3 40 551 40"/><g class="place at-site"><path d="M546 36l5 4-5 4"/><g transform="translate(560 2)"><rect x=".6" y=".6" width="188.8" height="74.8" rx="6"/><path d="M.6 14h188.8"/><rect class="t" x="9" y="4.5" width="84" height="5.5" rx="2.75"/><text x="14" y="35">The Sick Rose</text><path class="t" d="M14 46h62"/><path class="t" d="M14 53h56"/><path class="t" d="M14 60h68"/><path class="t" d="M14 67h64"/></g><text class="name" x="561" y="91">Your site</text></g><path class="wire at-email" pathLength="1" d="M466 147C512.8 147 504.3 140 551 140"/><g class="place at-email"><path d="M546 136l5 4-5 4"/><g transform="translate(560 102)"><path d="M12 34 95 9l83 25"/><rect class="bg" x="34" y="1" width="122" height="60" rx="2"/><text x="46" y="21">The Sick Rose</text><path class="t" d="M46 31h62"/><path class="t" d="M46 38h56"/><path class="bg" d="M12 34 95 61l83-27v41H12z"/></g><text class="name" x="561" y="191">Inboxes, when you press Send</text></g><path class="wire at-mastodon" pathLength="1" d="M466 183C512.8 183 504.3 240 551 240"/><g class="place at-mastodon"><path d="M546 236l5 4-5 4"/><g transform="translate(560 202)"><rect x=".6" y=".6" width="188.8" height="74.8" rx="11"/><circle cx="21" cy="17" r="6.5"/><path class="b" d="M34 14h44"/><path class="t" d="M34 21h28"/><text x="14" y="40">The Sick Rose</text><path class="t" d="M14 49h62"/><path class="t" d="M14 56h56"/><text class="link" x="14" y="68">williamblake.art/…/the-sick-rose</text></g><text class="name" x="561" y="291">Mastodon</text></g><path class="wire at-bluesky" pathLength="1" d="M466 219C512.8 219 504.3 340 551 340"/><g class="place at-bluesky"><path d="M546 336l5 4-5 4"/><g transform="translate(560 302)"><rect x=".6" y=".6" width="188.8" height="74.8" rx="11"/><circle cx="21" cy="17" r="6.5"/><path class="b" d="M34 14h44"/><path class="t" d="M34 21h28"/><text x="14" y="40">The Sick Rose</text><path class="t" d="M14 49h62"/><path class="t" d="M14 56h56"/><text class="link" x="14" y="68">williamblake.art/…/the-sick-rose</text></g><text class="name" x="561" y="391">Bluesky</text></g></svg>
<svg class="fan-out__narrow" viewBox="0 0 342 400" role="img" aria-label="One post, published once, goes to your site, to your subscribers’ inboxes when you press Send, then to Mastodon and Bluesky."><path class="wire at-site" pathLength="1" d="M54 111C103.0 111 94.0 40 143 40"/><g class="place at-site"><path d="M138 36l5 4-5 4"/><g transform="translate(152 2)"><rect x=".6" y=".6" width="188.8" height="74.8" rx="6"/><path d="M.6 14h188.8"/><rect class="t" x="9" y="4.5" width="84" height="5.5" rx="2.75"/><text x="14" y="35">The Sick Rose</text><path class="t" d="M14 46h62"/><path class="t" d="M14 53h56"/><path class="t" d="M14 60h68"/><path class="t" d="M14 67h64"/></g><text class="name" x="153" y="91">Your site</text></g><path class="wire at-email" pathLength="1" d="M54 147C103.0 147 94.0 140 143 140"/><g class="place at-email"><path d="M138 136l5 4-5 4"/><g transform="translate(152 102)"><path d="M12 34 95 9l83 25"/><rect class="bg" x="34" y="1" width="122" height="60" rx="2"/><text x="46" y="21">The Sick Rose</text><path class="t" d="M46 31h62"/><path class="t" d="M46 38h56"/><path class="bg" d="M12 34 95 61l83-27v41H12z"/></g><text class="name" x="153" y="191">Inboxes, when you press Send</text></g><path class="wire at-mastodon" pathLength="1" d="M54 183C103.0 183 94.0 240 143 240"/><g class="place at-mastodon"><path d="M138 236l5 4-5 4"/><g transform="translate(152 202)"><rect x=".6" y=".6" width="188.8" height="74.8" rx="11"/><circle cx="21" cy="17" r="6.5"/><path class="b" d="M34 14h44"/><path class="t" d="M34 21h28"/><text x="14" y="40">The Sick Rose</text><path class="t" d="M14 49h62"/><path class="t" d="M14 56h56"/><text class="link" x="14" y="68">williamblake.art/…/the-sick-rose</text></g><text class="name" x="153" y="291">Mastodon</text></g><path class="wire at-bluesky" pathLength="1" d="M54 219C103.0 219 94.0 340 143 340"/><g class="place at-bluesky"><path d="M138 336l5 4-5 4"/><g transform="translate(152 302)"><rect x=".6" y=".6" width="188.8" height="74.8" rx="11"/><circle cx="21" cy="17" r="6.5"/><path class="b" d="M34 14h44"/><path class="t" d="M34 21h28"/><text x="14" y="40">The Sick Rose</text><path class="t" d="M14 49h62"/><path class="t" d="M14 56h56"/><text class="link" x="14" y="68">williamblake.art/…/the-sick-rose</text></g><text class="name" x="153" y="391">Bluesky</text></g></svg>
</div>
<button class="fan-out__again" type="button" hidden>Play again</button>
</figure>
<!-- /figure -->

Before the email goes out, moss shows it to you: press **Send**.

## Add a channel

Press <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36"> at the foot of the [[How moss works#The channel bar|channel bar]], then the channel: **Email Newsletter** ([[Subscribers]]) or a network. Sign in to a network under **Channels**.

<!-- providers:channels -->
<ul class="providers">
<li data-state="preview"><img src="/assets/providers/matters.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/matters">Matters</a><span class="state">In preview</span></li>
<li data-state="preview"><img src="/assets/providers/mastodon.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/mastodon">Mastodon</a><span class="state">In preview</span></li>
<li data-state="preview"><img src="/assets/providers/bluesky.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/bluesky">Bluesky</a><span class="state">In preview</span></li>
<li data-state="preview"><span class="mark" aria-hidden="true">T</span><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/threads">Threads</a><span class="state">In preview</span></li>
<li data-state="preview"><span class="mark" aria-hidden="true">L</span><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/linkedin">LinkedIn</a><span class="state">In preview</span></li>
<li data-state="preview"><img class="on-light" src="/assets/providers/x.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/x-dark.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/xcom">X</a><span class="state">In preview</span></li>
<li data-state="preview"><span class="mark" aria-hidden="true">S</span><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/substack">Substack</a><span class="state">In preview</span></li>
</ul>

### On the way

<ul class="providers">
<li data-state="building"><span class="mark" aria-hidden="true">D</span><span>Douban</span><span class="state">Being built</span></li>
<li data-state="building"><span class="mark" aria-hidden="true">W</span><span>WeChat Official Account</span><span class="state">Being built</span></li>
<li data-state="building"><span class="mark" aria-hidden="true">R</span><span>RedNote</span><span class="state">Being built</span></li>
</ul>
<!-- /providers -->

Yours isn't here? [Ask for it](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=service_request.yml&use=Posts).

A channel in preview is listed once **Preview features** is on: press the gear, then **App Settings**.

What each network does with a changed or deleted post is in its plugin's README, linked above.

## Choose where a post goes

Open the post in the preview and press a channel's icon. A ring beside the icon means the post goes there at the next **Publish**; a dot means it is there.

A post starts with no network chosen.

## Posts you already have

Adding a network doesn't send the posts already on your site. To send one, open it and turn the network on. Each publish sends at most ten new posts to each network, and the rest go with the next.

## Let readers share a quote

Press the gear, then **Site**, and turn on **Quote cards**. After your next publish, a reader who selects a passage can press **Share** and get it as a picture, with the page's title, your address and a code that opens the page.

<figure class="app-shot" style="max-inline-size: 23.5rem">
<img class="on-light" src="/assets/app/quote-card.en.light.png" width="750" height="811" loading="lazy" alt="A quote card: the sentence “Your website is a folder on your computer.”, the words around it faded, and below it the title How moss works, mosspub.com and a square code.">
<img class="on-dark" src="/assets/app/quote-card.en.dark.png" width="750" height="811" loading="lazy" alt="A quote card: the sentence “Your website is a folder on your computer.”, the words around it faded, and below it the title How moss works, mosspub.com and a square code.">
</figure>

It's on in these pages: select a sentence to try it.
