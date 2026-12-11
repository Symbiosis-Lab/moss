---
title: Working together
url: working-together
uid: "6c1e94d7"
order: 5
description: "One site on two computers, or with someone else, through a cloud drive."
translationKey: docs-working-together
builds_on:
  - "[[How moss works]]"
goes_on_to: ["[[Your records]]"]
cover: false
---

Sharing your site folder means sharing the whole working site, including its drafts, settings and reader records. A cloud drive keeps that folder in sync, whether you work with someone else or switch between two computers of your own.

## Share the folder

1. Close the site in moss and move its folder into your drive. If it's in one already, leave it there.
2. At the drive, share the folder with the other person and let them edit. For a second computer of your own, sign in to the drive there instead.

   Share it only with people who may publish your site. Anyone who can open the folder, even just to view it, can publish, email your subscribers, and read your drafts and what readers sent you. So invite people by name, and never make a link that opens for anyone. A copy someone keeps still works after you stop sharing.
3. On the other computer, press **Open folder** in moss and choose the folder in the drive. If moss asks whether to trust it, press **Trust**, or the site's plugins stay off.

A change reaches the other computer when the drive has carried it there, and your readers when one of you publishes. For channels such as Mastodon, each of you signs in on your own computer.

## Publish

**Publish** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26"> puts the whole folder online, also what the other person is still writing. To hold a page back, press **+** above it and add **Draft**.

If the other person published something that hasn't reached your computer, moss publishes nothing and tells you when the other copy was published. Wait until the drive has finished, then publish again. moss checks this only for sites it hosts. On another host, let the drive finish before you publish.

## When you both change a page

If the page is open in moss when the other change arrives, moss adds it to your text. Where you both changed the same lines, yours stay. Right-click the page and choose **Versions…** to get theirs.

If you both changed it before the drive could pass anything on, because one of you was offline, the drive may leave two files: `About`, and another such as `About 2` or `About (conflicted copy)`. Both are now pages of your site. Copy what you need from the second into the first, then delete the second.

## When files haven't arrived

While the drive is sending the site, moss shows how many files have come, and opens it when the pages are there. It doesn't publish while a page is still missing. If it says the drive isn't sending files, quit the drive's app and open it again.

## Choose a drive

These are tested on a Mac. Have the drive keep the folder's files on each computer, so that moss doesn't wait for them.

<!-- providers:drives -->
<ul class="providers">
<li data-state="tested"><span class="mark" aria-hidden="true">i</span><a href="https://www.icloud.com">iCloud Drive</a><span class="state">Tested</span><span class="check">Share with <b>People you choose</b>, set to <b>Can edit</b>. Then right-click the folder and choose <b>Keep Downloaded</b>.</span></li>
<li data-state="tested"><span class="mark" aria-hidden="true">G</span><a href="https://drive.google.com">Google Drive</a><span class="state">Tested</span><span class="check">Share as <b>Editor</b>. The other person right-clicks the folder at drive.google.com and chooses <b>Organize</b>, then <b>Add shortcut</b>. Then each of you right-clicks it in Finder and chooses <b>Available offline</b>.</span></li>
<li data-state="tested"><span class="mark" aria-hidden="true">D</span><a href="https://dropbox.com">Dropbox</a><span class="state">Tested</span><span class="check">Share with <b>Can edit</b>. Then right-click the folder and choose <b>Make available offline</b>.</span></li>
<li data-state="tested"><span class="mark" aria-hidden="true">N</span><a href="https://nextcloud.com">Nextcloud</a><span class="state">Tested</span><span class="check">Share with the person's account and allow editing. When you add your account in the Mac app, choose <b>Synchronize everything</b>, not File Provider.</span></li>
</ul>

### On the way

<ul class="providers">
<li data-state="building"><span class="mark" aria-hidden="true">G</span><span class="what"><a href="https://github.com/Symbiosis-Lab/moss/blob/develop/crates/moss-core/src/frontmatter/plain_folders.rs">Guest folders</a> <small>Pages from people without an account</small></span><span class="state">Being built</span></li>
</ul>
<!-- /providers -->


Details: [[Data files]]

Yours isn't here? [Tell us which drive you use](mailto:hi@symbiosis-lab.org).

A shared cloud folder is for people who may edit and publish the site. Guest submissions without that access are still in development.
