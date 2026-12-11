---
title: Mastodon
url: mastodon
description: "Copies of your posts on your Mastodon account."
translationKey: docs-plugin-mastodon
builds_on: ["[[Channels]]"]
cover: false
---

moss copies the posts you choose to your Mastodon account, each with a link back to your site.

## Turn it on

Mastodon is in preview. To see it in moss, press the gear <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">, then **App Settings**, and turn on **Preview features**.

Press <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36"> at the foot of the [[How moss works#The channel bar|channel bar]], then **Mastodon**. Press the **Channels** tab, then **Sign in**. Type your server and press **Sign in** again. Your server's page opens in your browser: approve moss there. **Account** can stay empty.

<figure class="app-shot">
<video class="app-clip on-light" src="/assets/app/add-mastodon.en.light.mp4" poster="/assets/app/add-mastodon.en.light.webp" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses + in the channel bar, then Mastodon, then the Channels tab and Sign in. mastodon.social is typed, Sign in is pressed, and the account’s name appears."></video>
<video class="app-clip on-dark" src="/assets/app/add-mastodon.en.dark.mp4" poster="/assets/app/add-mastodon.en.dark.webp" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses + in the channel bar, then Mastodon, then the Channels tab and Sign in. mastodon.social is typed, Sign in is pressed, and the account’s name appears."></video>
</figure>

Then, for each post you want there: open it, press Mastodon's icon <img class="app-ico is-logo" src="/assets/providers/mastodon.svg" alt="" width="20" height="20"> in the channel bar, and press **Publish** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">.

## What a post looks like

<!-- figure:mastodon-posts -->
<figure class="fan-out" data-width>
<div class="fan-out__posts"><svg viewBox="0 0 342 298" role="img" aria-label="Up to 500 characters with title and link: the whole post"><rect x=".6" y=".6" width="340.8" height="276.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Sick Rose</text><text x="18" y="80">O Rose thou art sick.</text><text x="18" y="98">The invisible worm,</text><text x="18" y="116">That flies in the night</text><text x="18" y="134">In the howling storm:</text><text x="18" y="170">Has found out thy bed</text><text x="18" y="188">Of crimson joy:</text><text x="18" y="206">And his dark secret love</text><text x="18" y="224">Does thy life destroy.</text><text class="link" style="font-size:11px" x="18" y="260">williamblake.art/…/the-sick-rose</text><text class="name" x="1" y="293">Up to 500 characters with title and link: the whole post</text></svg><svg viewBox="0 0 342 190" role="img" aria-label="Longer: the title, the description and the link"><rect x=".6" y=".6" width="340.8" height="168.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Tyger</text><text x="18" y="98">Tyger Tyger, burning bright, / In the forests</text><text x="18" y="116">of the night.</text><text class="link" style="font-size:11px" x="18" y="152">williamblake.art/…/the-tyger</text><text class="name" x="1" y="185">Longer: the title, the description and the link</text></svg></div>
</figure>
<!-- /figure -->

You write the description in [[Page properties]]. Of a members-only page, only the part everyone can read is sent.

To send a long post as a thread, put <code class="whole">---</code> on a line of its own between the parts, with an empty line above and below. Each part can have up to 500 characters.

## When you change or delete a page

Change the page and press **Publish**, and the copy changes too. It stays as it was if a short post has grown past 500 characters, or a thread has more or fewer parts than before.

Delete the page, and the copy stays until you delete it on Mastodon.

## What it can't do

- Pictures aren't sent.
- A copy is always public.
- Replies on Mastodon don't come back to your site.

Something else doesn't work? [Tell us](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=Mastodon).
