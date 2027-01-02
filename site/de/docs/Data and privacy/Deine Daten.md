---
title: "Deine Daten"
url: records
translationKey: docs-records
uid: "4f5a4d51"
lang: de
order: 21
description: "Welche Daten moss in deinem Ordner speichert und wie du sie öffnest."
builds_on:
  - "[[So funktioniert moss]]"
---

Beim Hosting mit moss landen Besuchsstatistiken, Abolisten, Formularantworten und Kommentare in deinem Ordner.

## Wann werden die Daten aktualisiert?

moss aktualisiert die Daten, wenn du den Ordner öffnest oder veröffentlichst. Unter **Einstellungen** aktualisiert ein Klick auf **Statistiken** oder **Abonnierende** die jeweilige Liste.

## Daten öffnen

In moss
: Einstellungen (Zahnrad) › Abonnierende › CSV exportieren

Öffne die Aboliste in einer Tabellenkalkulation. Die übrigen Daten findest du in `.moss/data`, für jedes Anmeldeformular eine eigene Tabelle in `.moss/data/forms`.

Blendet der Finder `.moss` aus, drücke ⇧⌘. für die Anzeige. Unter [[Datendateien]] findest du alle Dateien.

## Ordner schützen

Die Daten enthalten Namen und E-Mail-Adressen. moss schließt sie von der Veröffentlichung und von Git aus. Wer Zugriff auf einen [[Zusammenarbeiten|geteilten Ordner]] hat, kann sie lesen.

[Datenschutzerklärung von Symbiosis Lab](https://www.symbiosis-lab.org/services/privacy/)

[[Datendateien]]
