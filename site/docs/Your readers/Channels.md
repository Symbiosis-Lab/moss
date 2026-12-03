---
title: Channels
url: channels
uid: "541650b9"
order: 16
description: "The networks each post goes to, and what you do on each."
translationKey: docs-start-syndicate
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Subscribers]]"
  - "[[Your records]]"
---

A channel is a network you post to, such as Bluesky or Mastodon. When you publish a post, moss sends it to the channels you choose, with a link back to the page on your site.

![[publish-fanout.html]]

## Add a channel

In moss
: Settings (the gear) › App Settings › Preview features
: Settings (the gear) › Channels › Add channel

Networks are unfinished, so moss lists them only with **Preview features** on. Click a network to add it, then sign in to it under **Channels**.

## Post to it

In moss
: The post, in the preview › the network's icon, below the gear › Publish

A post starts with no network chosen. Your site goes online first, then the copies go out. Nothing is sent twice.

On some networks moss posts for you. On others it fills in the network's own editor, inside moss, and you press the last button. The lengths count the post's title and the link back. Pictures go only with articles.

| Network | What moss does | What you do |
|---|---|---|
| Bluesky | Posts up to 300 characters, or a thread. Anything longer isn't sent. | Nothing |
| Mastodon | Posts up to 500 characters, or a thread. Longer: title, description and link. | Nothing |
| Threads | Posts up to 500 characters, or a thread. Longer: title, description and link. | Nothing |
| Matters | Posts up to 240 characters as a moment. Longer: publishes an article. | Nothing |
| LinkedIn | Opens LinkedIn with the post filled in, up to 3,000 characters. Longer: title, description and link.[^articles] | Press **Post** |
| X | Opens X with the post filled in, up to 280 characters. Longer: opens it as an article.[^x] | Press **Post**, or check the article and publish |
| Substack | Opens Substack's editor with the post filled in, as an article | Check it and publish |

To write a thread, put a line with only `---` between its parts, with an empty line above and below.

## When you change a post

moss updates the copy on Mastodon, and an article on Matters. Everywhere else the copy stays as it was: change it on the network yourself.

Deleting a post leaves its copies where they are.

## Posts you already have

Adding a network doesn't send the posts already on your site. To send one, open it and turn the network on. Each publish sends at most ten new posts to each network, and the rest go with the next.

## Replies

Comments on your Matters articles come back to your folder. Replies on the other networks stay there.

[^articles]: With **Articles** on in LinkedIn's settings under **Channels**, a longer post opens in LinkedIn's article editor instead, for you to check and publish.
[^x]: On X, a Chinese, Japanese or Korean character counts as two. If your X account has no Articles, the post goes out as its title, description and link. For a thread, X opens with the first part, and moss shows the rest for you to add as replies.

Details: [[Writing syntax]], [[Configuration]], [[Data files]]
