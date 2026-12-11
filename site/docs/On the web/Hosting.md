---
title: Hosting
url: hosting
uid: 36d59578
order: 11
description: "Press Publish, sign in by email, and choose a name for your site."
translationKey: docs-deploy
builds_on:
  - "[[How moss works]]"
goes_on_to:
  - "[[Subscribers]]"
  - "[[Channels]]"
cover: false
---

moss makes your site on your computer, and a host puts it on the web.

## Put your site online

Press **Publish** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26">, at the bottom right of the window.

<figure class="app-shot">
<video class="app-clip on-light" src="/assets/app/first-publish.en.light.mp4" poster="/assets/app/first-publish.en.light.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses Publish. An email address is typed, moss waits for the link in the email to be opened, an address is picked, and moss says: Your site is live."></video>
<video class="app-clip on-dark" src="/assets/app/first-publish.en.dark.mp4" poster="/assets/app/first-publish.en.dark.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses Publish. An email address is typed, moss waits for the link in the email to be opened, an address is picked, and moss says: Your site is live."></video>
</figure>

The first time, moss emails you a link to sign in. Open it, then pick your site's address. When you change something, press **Publish** again.

What moss hosting costs is under [Pricing](/pricing/).

## Change the host

Your site, and everything your readers send, is kept in your folder. The host only shows the site, so you can change it and keep everything.

<!-- providers:hosting -->
<ul class="providers">
<li data-state="ready"><img class="on-light" src="/assets/providers/moss.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/moss-dark.svg" alt="" width="20" height="20"><a href="/pricing/">moss</a><span class="state">Ready</span></li>
<li data-state="preview"><img class="on-light" src="/assets/providers/github.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/github-dark.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/github">GitHub Pages</a><span class="state">In preview</span></li>
<li data-state="preview"><img src="/assets/providers/ipfs.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/ipfs">IPFS</a><span class="state">In preview</span></li>
<li data-state="preview"><span class="mark" aria-hidden="true">O</span><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/onionpress">OnionPress (Tor)</a><span class="state">In preview</span></li>
</ul>

### On the way

<ul class="providers">
<li data-state="building"><img src="/assets/providers/cloudflare.svg" alt="" width="20" height="20"><span class="what"><span>Cloudflare</span> <small>Also your domain and visit counts</small></span><span class="state">Being built</span></li>
<li data-state="planned"><span class="mark" aria-hidden="true">N</span><span>Netlify</span><span class="state">Planned</span></li>
</ul>
<!-- /providers -->

Yours isn't here? [Ask for it](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=service_request.yml&use=Hosting).

Press the gear <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, open **Host**, press **Add a host…** and pick one. For those in preview, first turn on **Preview features** in **App Settings**.

<figure class="app-shot">
<video class="app-clip on-light" src="/assets/app/change-host.en.light.mp4" poster="/assets/app/change-host.en.light.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses the gear, opens Host, presses Add a host…, then GitHub. Host now says GitHub Pages."></video>
<video class="app-clip on-dark" src="/assets/app/change-host.en.dark.mp4" poster="/assets/app/change-host.en.dark.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses the gear, opens Host, presses Add a host…, then GitHub. Host now says GitHub Pages."></video>
</figure>

**Your own server** publishes to a server you sign in to over SSH.

Your next **Publish** goes to the new host. The old one keeps its last copy until you delete it there. For a copy on moss, write to hi@symbiosis-lab.org.

A new host gives your site a new address, unless you use [[Address|your own domain]].

With moss hosting, the [[Subscribers|subscribe box]] and [[Members-only pages]] work on your site. For other hosting, check the setup for [[Forms]], [[Comments]] and [[Analytics|visit counts]] separately.

Details: [[Configuration]], [[Command line]]
