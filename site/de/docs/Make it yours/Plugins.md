---
title: "Plugins"
url: plugins
uid: "a1490f5c"
lang: de
order: 25
description: "Verbinde deine Website mit einem Hostinganbieter, einem Newsletterdienst oder einem sozialen Netzwerk."
translationKey: docs-extend
builds_on: ["[[So funktioniert moss]]"]
goes_on_to: ["[[Hosting]]", "[[Kanäle]]"]
---

Wenn du Beiträge beim Veröffentlichen an ein soziales Netzwerk senden möchtest, installiere dessen Plugin. Plugins können deine Website auch bei einem anderen Anbieter veröffentlichen oder Seiteneinstellungen ergänzen.

## Ein Plugin installieren

In moss
: Einstellungen (Zahnrad) › + Plugin installieren

Wähle einen Hostinganbieter, ein Netzwerk, einen Newsletterdienst oder ein Werkzeug.

Für ein eigenes Plugin beginne mit [[Plugin-Referenz#Ein einfaches Plugin|einem Manifest und einer JavaScript-Datei]] oder [[Mit einem KI-Agenten arbeiten|bitte einen KI-Agenten darum]].

## Vorschaufunktionen

Aktiviere **Vorschau-Funktionen** unter **Einstellungen › App-Einstellungen**, um Plugins zu sehen, die noch getestet werden.

## Ordner von anderen

In moss
: Entscheidung ändern unter Einstellungen › + Plugin installieren › Vertrauen oder Nicht mehr vertrauen

Ein Plugin führt Code auf deinem Computer aus. Wenn du einen Ordner mit Plugins öffnest, fragt moss deshalb **„Ordnername“ vertrauen?**. Vertraust du der Quelle nicht, wähle **Ohne Plugins öffnen**. Falls ein Plugin die Website veröffentlicht, wartet **Veröffentlichen**, bis du dem Ordner vertraust.

## Schlüssel und Passwörter

Manche Plugins signieren Veröffentlichungen mit einem privaten Schlüssel. IPFS braucht denselben Schlüssel, damit deine Website unter derselben Adresse erreichbar bleibt.

Sichere `.moss/keys/`. Verlorene Schlüssel lassen sich nicht wiederherstellen. Git ignoriert diesen Ordner. Ein Cloudspeicher kann ihn aber mit allen teilen, die Zugriff auf den Ordner deiner Website haben.

Passwörter und Anmeldedaten bleiben außerhalb des Ordners auf deinem Computer.

[[Plugin-Referenz]]

Dein Dienst fehlt? [Schlage ihn vor](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=service_request.yml).
