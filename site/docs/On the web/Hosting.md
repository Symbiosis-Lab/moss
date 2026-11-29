---
title: Hosting
url: hosting
uid: 36d59578
weight: 11
description: "Where your site is published."
translationKey: docs-deploy
builds_on:
  - "[[How moss works]]"
goes_on_to:
  - "[[Address]]"
  - "[[Search on your site]]"
  - "[[Subscribers]]"
---

Press **Publish**, the green button at the bottom right of the moss window, and your folder goes online. moss builds the site on your computer and sends only the finished pages, so your folder stays where it is.

![[first time publish.mp4|loop|100%|First publish: verify your email and pick a subdomain]]

## With moss

The first time you publish, moss asks for your email and sends you a sign-in link. Open it, then pick a name, and your site is at name.mosspub.com, free during the beta. After that, Publish just publishes. To use your own domain instead, see [[Address]].

## Other hosts

| Host | Status | What it takes |
|---|---|---|
| moss | Built in | An email address |
| GitHub Pages | Plugin | A GitHub account |
| IPFS | Plugin | A Pinata account, or your own IPFS node |
| OnionPress | Plugin | Nothing: the site gets a `.onion` address on the Tor network |
| Your own server | Coming soon | A server you can reach over SSH or SFTP |
| Any other host | Any service | Upload the folder `moss build` writes |

**GitHub Pages.** Open your site's settings with the globe button at the right edge of the window, and add it with the **+** under the tabs. moss shows a code; enter it on GitHub to sign in. moss creates the repository if it doesn't exist, turns on Pages and pushes the built site to it.

**Any other host.** `moss build <folder>` writes the finished site into a folder of plain files and prints where it is. Upload that folder to any web host. Subscribers, comments, forms and visit counts need a host that runs them, so they work only on moss for now.

## Switching

Choose a host in your site's settings under **Deployment**, or write it in `.moss/config.toml`:

```toml
[hooks]
deploy = "github"   # or "ipfs", "onionpress"; leave it out to publish with moss
```

Your folder keeps everything, and the next Publish goes to the new host. The old host keeps the last copy you sent it until you take it down there.

## When a publish would take an address offline

Other sites link to your pages and readers subscribe to your feed, so moss won't quietly break an address. If a publish would stop serving one, and not because you deleted the page behind it, moss stops and lists each address with what happened to it, such as a page that now lives somewhere else.

Keep the address working with the redirect moss prints (see [[Folders and pages#When an address moves]]), then publish again. Or let those addresses go: `moss deploy <folder> --accept-removals` accepts exactly the ones listed, so a different address that goes offline later asks again. Pages you deleted never ask.

## Try a publish first

`moss deploy <folder> --dry-run` builds the site exactly as a publish would and lists the pages that would be added, changed and deleted, the addresses that would go offline, and how many files would be uploaded. It uploads nothing. It doesn't ask the server, so it can't tell whether another copy of your folder has published since.

## Review comments before you publish

Nothing reviews a comment before it goes live: everything that has arrived appears at the next publish, spam included. In the preview, hover a comment and click **Hide**. From the terminal:

```
moss comments list <folder>
moss comments hide <folder> <id>
moss comments unhide <folder> <id>
```

`list` shows every comment, newest first, with its page, its writer, the start of its text and whether it's hidden. A hidden comment and the replies under it leave the site at the next publish. Nothing is erased and nothing is sent to a server, so `unhide` brings it back. Hiding is signed with your site's own key in `.moss/identity`, so it fails on a folder without the key.
