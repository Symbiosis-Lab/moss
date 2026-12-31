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

On your first **Publish**, choose **Publish to your own server instead**.

Enter your SSH login and the full path to your web root, for example `deploy@example.org:/var/www/studio`.

Check the site address. If asked, confirm the server fingerprint with your host before trusting it. **Connect** adds this computer’s publishing key to the server.

## Other hosts

<!-- providers:hosting -->
<ul class="providers">
<li data-state="ready"><img class="on-light" src="/assets/providers/moss.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/moss-dark.svg" alt="" width="20" height="20"><a href="https://www.symbiosis-lab.org/services/hosting/">moss hosting</a><span class="state">Ready</span></li>
<li data-state="ready"><img class="on-light" src="/assets/providers/own-server.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/own-server-dark.svg" alt="" width="20" height="20"><span>Your own server</span><span class="state">Ready</span></li>
<li data-state="preview"><img class="on-light" src="/assets/providers/github.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/github-dark.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/github">GitHub Pages</a><span class="state">In preview</span></li>
<li data-state="preview"><img src="/assets/providers/ipfs.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/ipfs">IPFS</a><span class="state">In preview</span></li>
<li data-state="preview"><img src="/assets/providers/onionpress.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/onionpress">OnionPress (Tor)</a><span class="state">In preview</span></li>
</ul>

### On the way

<ul class="providers">
<li data-state="building"><img src="/assets/providers/cloudflare.svg" alt="" width="20" height="20"><span class="what"><span>Cloudflare</span> <small>Also your domain and visit counts</small></span><span class="state">Being built</span></li>
<li data-state="planned"><img src="/assets/providers/netlify.svg" alt="" width="20" height="20"><span>Netlify</span><span class="state">Planned</span></li>
</ul>
<!-- /providers -->

[Request a host](https://www.symbiosis-lab.org/services/help/).

Press the gear <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, open **Host**, press **Add a host…** and pick one. For those in preview, first turn on [[Plugins#Preview features|Preview features]].

Your next **Publish** goes to the new host. The old host keeps its last copy until you delete it. For moss hosting, [ask us to remove it](https://www.symbiosis-lab.org/services/help/).

Keep the same address by using [[Address|your own domain]].

Choose [[Subscribers|newsletter delivery]], [[Forms]], [[Comments]] and [[Analytics|visit counts]] separately. [[Members-only pages]] need a host that checks access before serving the page.

[[Search on your site]]
