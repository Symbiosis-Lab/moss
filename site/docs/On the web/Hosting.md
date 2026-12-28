---
title: Hosting
url: hosting
uid: 36d59578
order: 11
description: "Press Publish to put your site online, or publish to your own server or another host."
translationKey: docs-deploy
builds_on:
  - "[[How moss works]]"
goes_on_to:
  - "[[Subscribers]]"
  - "[[Channels]]"
cover: false
---

moss hosts your site by default. You can also publish to your own server or another host.

## Put your site online

Press **Publish** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26"> at the bottom right. Press **Publish** again to post changes.

## moss hosting

The first time you publish, follow the sign-in link in your email and choose a site address. You can [[Address|use your own domain]].

## Your own server

On your first **Publish**, choose **Publish to your own server instead**. No moss hosting account is required.

Enter your SSH login and the full path to your web root, for example `deploy@example.org:/var/www/studio`.

Check the site address. If asked, confirm the server fingerprint with your host before trusting it. **Connect** adds this computer’s publishing key to the server.

### Hand the site to a client

Review private drafts, history and reader data before sharing. Include the site files, theme and `.moss/config.toml`, which stores the destination.

On the client’s computer, open the folder in moss and check **Host**. Give that computer permission to publish to the same server. Each computer keeps its own private key.

## Other hosts

Check that the host supports the services you use.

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

[Request a host](https://www.symbiosis-lab.org/services/help/).

Press the gear <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, open **Host**, press **Add a host…** and pick one. For those in preview, first turn on [[Preview features]].

For hosts with an upload API, you can write a deploy plugin ([[Plugins]]). To upload the static files yourself, see [[Command line]].

Your next **Publish** goes to the new host. The old host keeps its last copy until you delete it. For moss hosting, [ask us to remove it](https://www.symbiosis-lab.org/services/help/).

Keep the same address by using [[Address|your own domain]].

Choose [[Subscribers|newsletter delivery]], [[Forms]], [[Comments]] and [[Analytics|visit counts]] separately. Some services need their own sign-in. [[Members-only pages]] need a host that checks access before serving the page.

Details: [[Configuration]], [[Command line]]
