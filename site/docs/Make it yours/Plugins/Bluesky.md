---
title: Bluesky
url: bluesky
description: "Copies of your posts on your Bluesky account."
translationKey: docs-plugin-bluesky
builds_on: ["[[Channels]]"]
cover: false
---

moss copies the posts you choose to your Bluesky account, each with a link back to your site.

## Turn it on

Bluesky is in preview. To see it in moss, press the gear <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">, then **App Settings**, and turn on **Preview features**.

Press <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36"> at the foot of the [[How moss works#The channel bar|channel bar]], then **Bluesky**. Press the **Channels** tab, then **Sign in**. Bluesky's page opens in your browser: sign in and approve moss there. **Account ID** can stay empty.

Then, for each post you want there: open it, press Bluesky's icon <img class="app-ico is-logo" src="/assets/providers/bluesky.svg" alt="" width="20" height="20"> in the channel bar, and press **Publish** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">. Once your site is online, moss sends the post by itself.

## What a post looks like

- **Up to 300 characters with title and link:** the whole post.
- **Longer:** it isn't sent, unless you write it as a thread.

To send a long post as a thread, put <code class="whole">---</code> on a line of its own between the parts, with an empty line above and below. Each part can have up to 300 characters.

Of a members-only page, only the part everyone can read is sent.

## When you change or delete a page

Change the page, and the copy stays as it was: moss can't edit posts on Bluesky.

Delete the page, and the copy stays until you delete it on Bluesky.

## Use your domain as your handle

In Bluesky, go to Settings, Account, Handle, I have my own domain, and copy your account ID, which starts with `did:plc:`. In moss, press the gear, then **Channels**, paste it into **Account ID**, and press **Publish**. Then choose your domain as your handle in Bluesky.

## What it can't do

- Pictures aren't sent.
- An account on a server of your own can't sign in.
- Replies on Bluesky don't come back to your site.

Something else doesn't work? [Tell us](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=Bluesky).
