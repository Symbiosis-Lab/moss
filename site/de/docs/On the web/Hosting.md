---
title: "Hosting"
url: hosting
uid: "9864a019"
lang: de
order: 11
description: "Veröffentliche deine Website mit moss, auf deinem eigenen Server oder bei einem anderen Anbieter."
translationKey: docs-deploy
builds_on:
  - "[[So funktioniert moss]]"
goes_on_to:
  - "[[Abonnenten]]"
  - "[[Kanäle]]"
cover: false
---

Standardmäßig hostet moss deine Website. Du kannst auch auf deinem eigenen Server oder bei einem anderen Anbieter veröffentlichen.

## Deine Website veröffentlichen

Klicke unten rechts auf **Veröffentlichen** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26">. Klicke für spätere Änderungen erneut auf **Veröffentlichen**.

## Hosting mit moss

Folge beim ersten Veröffentlichen dem Anmeldelink in deiner E-Mail und wähle eine Adresse für deine Website. Du kannst [[Adresse|deine eigene Domain verwenden]].

## Eigener Server

Wähle beim ersten Klick auf **Veröffentlichen** die Option **Stattdessen auf deinem eigenen Server veröffentlichen**.

Gib deine SSH-Anmeldedaten und den vollständigen Pfad zum Webverzeichnis an, etwa `deploy@example.org:/var/www/studio`.

Prüfe die Adresse deiner Website. Falls moss nach dem Fingerabdruck des Servers fragt, gleiche ihn vor dem Bestätigen mit deinem Anbieter ab. **Verbinden** hinterlegt den Veröffentlichungsschlüssel dieses Computers auf dem Server.

## Andere Anbieter

<!-- providers:hosting -->
<ul class="providers">
<li data-state="ready"><img class="on-light" src="/assets/providers/moss.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/moss-dark.svg" alt="" width="20" height="20"><a href="https://www.symbiosis-lab.org/services/hosting/">moss hosting</a><span class="state">Verfügbar</span></li>
<li data-state="ready"><img class="on-light" src="/assets/providers/own-server.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/own-server-dark.svg" alt="" width="20" height="20"><span>Eigener Server</span><span class="state">Verfügbar</span></li>
<li data-state="preview"><img class="on-light" src="/assets/providers/github.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/github-dark.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/github">GitHub Pages</a><span class="state">Vorschau</span></li>
<li data-state="preview"><img src="/assets/providers/ipfs.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/ipfs">IPFS</a><span class="state">Vorschau</span></li>
<li data-state="preview"><img src="/assets/providers/onionpress.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/onionpress">OnionPress (Tor)</a><span class="state">Vorschau</span></li>
</ul>

### In Vorbereitung

<ul class="providers">
<li data-state="building"><img src="/assets/providers/cloudflare.svg" alt="" width="20" height="20"><span class="what"><span>Cloudflare</span> <small>Auch für Domains und Besucherstatistiken</small></span><span class="state">In Arbeit</span></li>
<li data-state="planned"><img src="/assets/providers/netlify.svg" alt="" width="20" height="20"><span>Netlify</span><span class="state">Geplant</span></li>
</ul>
<!-- /providers -->

[Anbieter vorschlagen](https://www.symbiosis-lab.org/services/help/).

Klicke auf das Zahnrad <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, öffne **Host** und wähle über **Host hinzufügen…** einen Anbieter. Für Anbieter in der Vorschau aktiviere zuerst [[Plugins#Vorschaufunktionen|Vorschau-Funktionen]].

Beim nächsten Klick auf **Veröffentlichen** geht die Website an den neuen Anbieter. Die letzte Kopie beim bisherigen Anbieter bleibt, bis du sie löschst. Beim Hosting mit moss kannst du [uns um die Löschung bitten](https://www.symbiosis-lab.org/services/help/).

Mit [[Adresse|deiner eigenen Domain]] behältst du dieselbe Adresse.

[[Abonnenten|Newsletterversand]], [[Formulare]], [[Kommentare]] und [[Besucherstatistik]] richtest du separat ein. Für [[Geschützte Seiten|geschützte Seiten]] muss der Anbieter den Zugriff vor der Auslieferung prüfen.

[[Suche auf deiner Website]]
