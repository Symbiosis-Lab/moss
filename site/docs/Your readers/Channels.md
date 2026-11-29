---
title: Channels
url: channels
uid: "541650b9"
weight: 16
description: "Send each post to the networks you're on."
translationKey: docs-start-syndicate
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Subscribers]]"
  - "[[Your records]]"
---

Write once in your folder, then send each post to the networks you're on. Every copy links back to the page on your site.

![[publish-fanout.html]]

## Send a post

Add a network with **+** in settings and sign in to it once. Then open a post, switch the network on in the publish panel, and press **Publish**. Your site goes online first, then moss sends the copy. Switching a network on sends nothing by itself, and a post that's already been sent isn't sent twice.

When a post changes, moss updates its copy too, where the network lets a post be edited.

| Network | Status |
|---|---|
| Email to your subscribers | Built in (see [[Subscribers]]) |
| Bluesky | Plugin |
| Mastodon | Plugin |
| X | Plugin |
| LinkedIn | Plugin |
| Threads | Plugin |
| Matters | Plugin |

**Bluesky, as an example.** Sign in with your handle and an app password. moss sends a short post whole, a longer one as a thread where you've split it with `---`, or else the title, the page's description and its link. It can also make your domain your Bluesky handle.

**Matters** works a little differently: a short post goes to Matters as a moment, and an article becomes a draft that opens in your browser, for you to publish there. Once it's up, moss adds the link back to your site.

## A whole folder at once

To send every post in a folder to the same networks, write the list once on the folder's home page:

```yaml
---
title: Notes
cascade:
  syndicate: [bluesky, mastodon]
---
```

A post's own `syndicate:` replaces its folder's list, and `syndicate: false` keeps a post to your site. Posts that were online before you named a network aren't sent. moss sends at most ten new posts per network each time you publish, and the rest go next time.

Copies link back on their own. To leave the link off, set `link_back = false` under `[syndication]` in `.moss/config.toml`, or under `[channels.<name>]` for one network.

## Switching

moss keeps one small record for each copy in your folder, in `.moss/deploy/copies/`: where it went, its address there, and whether it was sent. That's how it finds a copy to update, from any computer your folder is on. A network you add later starts with no copies, and earlier posts stay on your site until you send them. Replies on Matters come back to your folder; replies on the other networks stay there for now.
