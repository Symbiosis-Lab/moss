---
title: X
url: x
description: "Your posts and articles written into X, for you to send."
translationKey: docs-plugin-x
builds_on: ["[[Channels]]"]
cover: false
---

moss writes the posts you choose into X, each with a link back to your site, and you press **Post** there.

## Turn it on

X is in preview. To see it in moss, press the gear <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">, then **App Settings**, and turn on **Preview features**.

Press <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36"> at the foot of the [[How moss works#The channel bar|channel bar]], then **X**. Press the **Channels** tab, then **Sign in**. X's sign-in page opens in moss, and closes when you are signed in.

Then, for each post you want there: open it, press X's icon <img class="app-ico is-logo on-light" src="/assets/providers/x.svg" alt="" width="20" height="20"><img class="app-ico is-logo on-dark" src="/assets/providers/x-dark.svg" alt="" width="20" height="20"> in the channel bar, and press **Publish** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">. Once your site is online, X opens in moss with the post written. **Nothing is sent until you press X's own Post button.** Then close X.

## What a post looks like

- **Up to 280 characters with title and link:** the whole post. A link counts as 23, an emoji or a Chinese character as 2.
- **Longer:** an article in X's article editor, if your account has one (X Premium), and you publish it there. Otherwise a post with the title, the description and the link.

You write the description in [[Page properties]]. Of a members-only page, only the part everyone can read is sent.

To send a long post as a thread, put <code class="whole">---</code> on a line of its own between the parts, with an empty line above and below. Each part can have up to 280 characters. Only the first part is written into X. Post it and close X, then press **Copy text** in moss, and paste the other parts as replies.

Before you publish an article, check that the pictures are all there. If you close X first, the draft stays there.

If moss can't fill the editor, it shows you the article instead: press **Copy and open X**, and paste it there.

## When you change or delete a page

Change the page and press **Publish**, and the draft of an article is filled again with the new text. A post or a thread opens in X once more, as a new one: close X to keep only the first.

Delete the page, and the copy stays until you delete it on X.

## What it can't do

- Pictures in a post or a thread aren't sent, only those in an article, and no AVIF or SVG.
- The page's cover isn't sent.
- Replies on X don't come back to your site.

Something else doesn't work? [Tell us](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=X).
