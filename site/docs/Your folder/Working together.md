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

A shared cloud folder lets two people edit the same site or one person work on two computers. It includes drafts, settings and reader records.

## Share the folder

1. Close the site in moss and move its folder into your drive. If it's in one already, leave it there.
2. Invite the other person by name and give them edit access. On a second computer of your own, sign in to the same drive.

   Never share the folder through a public link. Even someone with view access can publish, email subscribers and read drafts and reader submissions. A copy they keep still works after you stop sharing.
3. On the other computer, press **Open folder** in moss and choose the folder in the drive. If moss asks whether to trust it, press **Trust**, or the site's plugins stay off.

Wait for the drive to sync before you publish. Sign in to [[Channels]] separately on each computer.

## Publish

**Publish** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26"> includes changes by both writers, even unfinished work. To hold a page back, press **+** above it and add **Draft**.

moss hosting blocks a publish if your copy is behind. Wait for the drive to sync, then publish again. Other hosts skip this check.

## When you both change a page

If the page is open, moss merges incoming edits. Where both of you edited the same lines, moss keeps yours. Right-click the page and choose **Versions…** to see theirs.

If your drive creates a second file such as `About (conflicted copy)`, both files become pages. Merge the changes before deleting the extra file.

## When files haven't arrived

moss shows how many files have arrived and waits for all pages before publishing. If the drive stops sending files, quit and reopen its app.

## Choose a drive

These are tested on a Mac. Have the drive keep the folder's files on each computer, so that moss doesn't wait for them.

<!-- providers:drives -->
<ul class="providers">
<li data-state="tested"><span class="mark" aria-hidden="true">i</span><a href="https://www.icloud.com">iCloud Drive</a><span class="state">Tested</span><span class="check">Share with <b>People you choose</b>, set to <b>Can edit</b>. Then right-click the folder and choose <b>Keep Downloaded</b>.</span></li>
<li data-state="tested"><span class="mark" aria-hidden="true">G</span><a href="https://drive.google.com">Google Drive</a><span class="state">Tested</span><span class="check">Share as <b>Editor</b>. The other person right-clicks the folder at drive.google.com and chooses <b>Organize</b>, then <b>Add shortcut</b>. Then each of you right-clicks it in Finder and chooses <b>Available offline</b>.</span></li>
<li data-state="tested"><span class="mark" aria-hidden="true">D</span><a href="https://dropbox.com">Dropbox</a><span class="state">Tested</span><span class="check">Share with <b>Can edit</b>. Then right-click the folder and choose <b>Make available offline</b>.</span></li>
<li data-state="tested"><span class="mark" aria-hidden="true">N</span><a href="https://nextcloud.com">Nextcloud</a><span class="state">Tested</span><span class="check">Share with the person's account and allow editing. When you add your account in the Mac app, choose <b>Synchronize everything</b>, not File Provider.</span></li>
</ul>
<!-- /providers -->

Details: [[Data files]]

Yours isn't here? [Tell us which drive you use](https://www.symbiosis-lab.org/services/help/).
