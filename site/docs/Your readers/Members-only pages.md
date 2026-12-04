---
title: Members-only pages
url: members
translationKey: docs-members
uid: "16544c3b"
order: 19
description: "Pages for your subscribers."
builds_on:
  - "[[Subscribers]]"
  - "[[Page properties]]"
---

When a page is for [[Subscribers|subscribers]], readers who have signed in can see the full text at the same address. Everyone else sees the public preview.

## Make a page members-only

Open the page's Markdown file and add `members: subscribers` between the two `---` lines at the top. To reopen the whole page to everyone, change it to `members: public`.

## Leave a public preview

Put `<!--members-only-->` on a line by itself where the members' part begins. Only the text above the marker is public. Without the marker, none of the body is public.

Anyone who knows the address of an image, audio file or video used in the page can still open it. Don't use a members-only page to protect its media.

## How readers get in

On a site published through [[Hosting|moss hosting]], readers open the page and follow the prompt to subscribe or sign in. The link in their email opens the page and keeps the same address. If they unsubscribe, they lose access.

Other hosts show the public version. Search, feeds and lists also use the public preview.

Details: [[Writing syntax#Members-only pages|Writing syntax]].
