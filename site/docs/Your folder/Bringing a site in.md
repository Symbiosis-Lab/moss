---
title: Bringing a site in
url: import
uid: "5a07cf1b"
order: 4
description: "Bring public pages into a folder, or import more from Ghost or a WordPress export."
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Hosting]]"]
translationKey: docs-start-from-matters
---

To work on an existing site in moss, import its pages and pictures into a folder. The original site stays unchanged.

## From an address

1. Press **New site…** and choose **From an existing site**.
2. Type the address in **Website address** and press **Continue**.
3. Press **Bring it in**.
4. Replace **Untitled site** with a folder name, choose a location and confirm.

The preview fills in as moss imports pages, titles, dates, covers and pictures.

## With more than the public pages

- **Ghost** opens a sign-in page after you name the folder. Sign in to include your readers, drafts and the full text of members’ posts, or choose **Public site only**. On Windows there is no Ghost sign-in yet: moss brings over what any visitor can read, or the posts in an export file, but no readers.
- **WordPress, Ghost or Douban**. At step 2, press **Choose file…** and select a WordPress or Ghost export or a Douban backup. In WordPress, you get the export under **Tools › Export**. Drafts come with it; comments don’t.

Your Ghost readers are added to your newsletter when you publish to [[Hosting|moss hosting]], where they can sign in to subscribers’ posts with their email address. Readers who unsubscribed stay out. If you use an export file on a Mac instead of signing in, its readers wait in Settings › **Subscribers** until you add them. On Linux, bringing readers over is little tested.

Paying readers can open paid posts on moss hosting the same way. moss records who is paying on the day you import. When someone joins or cancels, open a paid post, edit its list under [[Members-only pages|**Who can read**]] and publish again. Add readers with a gift membership by hand. Payments still go through your own Stripe account, so keep your Ghost site running for now.
