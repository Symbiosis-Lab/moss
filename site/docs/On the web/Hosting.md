---
title: Hosting
url: hosting
uid: 36d59578
order: 11
description: "Publish to moss hosting, your own server or another host."
translationKey: docs-deploy
builds_on:
  - "[[How moss works]]"
goes_on_to:
  - "[[Subscribers]]"
  - "[[Channels]]"
cover: false
---

moss builds your site on your computer. Choose where to publish it. The default host is moss hosting. You can use your own server without a moss hosting account.

## Your own server

On your first **Publish**, choose **Publish to your own server instead**. Enter the SSH login and the full path to the folder your web server serves, for example `deploy@example.org:/var/www/studio`. Check the site address. If asked, confirm the server fingerprint with your host before trusting it. **Connect** adds this computer’s publishing key to the server.

### Hand the site to a client

Include `.moss/config.toml` with the site files and theme. It keeps the destination. Review private drafts, history and reader data before sharing. On the client’s computer, open the folder in moss and check **Host**. Give that computer permission to publish to the same server. Each computer keeps its own private key.

## Publish with moss hosting

Press **Publish** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26">, at the bottom right of the window.

<figure class="app-shot">
<video class="app-clip on-light" src="/assets/app/first-publish.en.light.mp4" poster="/assets/app/first-publish.en.light.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses Publish. An email address is typed, moss waits for the link in the email to be opened, an address is picked, and moss says: Your site is live."></video>
<video class="app-clip on-dark" src="/assets/app/first-publish.en.dark.mp4" poster="/assets/app/first-publish.en.dark.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses Publish. An email address is typed, moss waits for the link in the email to be opened, an address is picked, and moss says: Your site is live."></video>
</figure>

The first time, moss emails you a link to sign in. Open it, then pick your site's address. When you change something, press **Publish** again.

## Change the host

Your pages stay in the folder. Before switching, check which services the new host supports.

<!-- providers:hosting -->
<ul class="providers">
<li data-state="ready"><span class="mark" aria-hidden="true">m</span><a href="https://www.symbiosis-lab.org/services/hosting/">moss hosting</a><span class="state">Ready</span></li>
<li data-state="ready"><span class="mark" aria-hidden="true">Y</span><span>Your own server</span><span class="state">Ready</span></li>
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

For a host with its own upload API, a developer can add a deploy plugin ([[Plugins]]). To upload the static files yourself, see [[Command line]].

Your next **Publish** goes to the new host. The old one keeps its last copy until you delete it there. For a copy on moss hosting, write to hi@symbiosis-lab.org.

A new host gives your site a new address, unless you use [[Address|your own domain]].

Choose [[Subscribers|newsletter delivery]], [[Forms]], [[Comments]] and [[Analytics|visit counts]] separately. Some services need their own sign-in. [[Members-only pages]] need a host that checks access before serving the page.

Details: [[Configuration]], [[Command line]]
