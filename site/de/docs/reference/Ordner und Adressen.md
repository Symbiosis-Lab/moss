---
title: Ordner und Adressen
lang: de
uid: "ead9922d"
description: "Ordnerseiten, Adressen und Weiterleitungen."
url: addresses
order: 3
translationKey: docs-reference-addresses
builds_on: ["[[Ordner und Seiten]]"]
---

Die Adresse einer Seite ergibt sich aus dem Dateipfad. Wenn du eine Datei verschiebst, kann sich ihre Adresse ändern.

## Vom Ordner zur Adresse

```
work/
├── index.md            →  /work/
├── farewell.md         →  /work/farewell/
└── orchard/
    ├── index.md        →  /work/orchard/
    └── gallery.md      →  /work/orchard/gallery/
about.md                →  /about/
index.md                →  /
```

## Ordnerseiten

`index.md` ist die Startseite des Ordners. ^folder-page

Lege für jede weitere Sprache einen Ordner mit dem Sprachkürzel an, etwa `fr/`. Gib den Übersetzungen denselben `translationKey`. Siehe [[Mehrsprachige Websites]].

## Eine Adresse festlegen

Soll die Adresse beim Verschieben gleich bleiben, lege sie mit `url` fest.

```yaml
---
title: Hello World
url: /blog/2024/hello/
---
```

Eine Weiterleitung in der [[Konfiguration]] hält die alte Adresse erreichbar.
