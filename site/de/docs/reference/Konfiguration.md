---
translationKey: docs-configuration
title: Konfiguration
lang: de
uid: "b9b77b9b"
description: "Einstellungen für die Website, Weiterleitungen und Dienste."
url: configuration
order: 4
builds_on: ["[[So funktioniert moss]]"]
---

Die Einstellungen in `.moss/config.toml` gelten für die ganze Website. Für einzelne Seiten gibt es [[Seiteneigenschaften]].

## Website und Weiterleitungen

Diese Website hat ein [[Suche auf deiner Website|Suchfeld]]. Wer dem alten Link `/old-post/` folgt, landet auf `/writings/new-post/`.

```toml
[site]
url = "https://example.com/"
search = true

[redirects]
"/old-post/" = "/writings/new-post/"
```

## Dienste

### Kommentare

Gib die Adresse deines Artalk-Servers an, um Kommentare selbst zu hosten.

```toml
[services.comments]
enabled = true
server_url = "https://comments.example.com"
```

### Formulare

Standardmäßig empfängt [[Hosting|moss Hosting]] die [[Formulare|Formulareinträge]]. Für einen anderen Dienst gibst du dessen Endpunkt an.

```toml
[services.forms]
endpoint = "https://forms.example/f"
```

Ein Formular namens `enquiry` sendet Einträge an `https://forms.example/f/enquiry`. Mit `enabled = false` schaltest du Formulare aus.

Soll jeder neue Eintrag von `enquiry` eine Seite in deinem privaten Ordner `Inbox` bekommen, nenne die Feld-IDs der Angaben, die sie zeigen darf. Alle anderen Angaben erscheinen nicht auf der Seite.

```toml
[forms.enquiry]
publish_fields = ["organisation", "description"]
```

## Orte auf der Karte

Sollen die Orte, die deine Seiten unter `location` nennen, auf Karten erscheinen, ergänze `.moss/config.toml`:

```toml
[types.places]
type = "place"
properties = ["location"]
title = "Orte"
```

Gib dann jedem Ort seine Koordinaten in `.moss/places.toml`, einer Datei, die du selbst schreibst:

```toml
["Kyoto"]
lat = 35.0116
lng = 135.7681
precision = "city"
```

`precision` legt fest, wie genau die Karte einen Ort zeigt: `exact`, `city`, `region` oder `country`. Ohne Angabe zeigt die Karte nur das Land. Jeder Ort bekommt eine Seite mit Karte, und `/places/` zeigt alle zusammen. Soll außerdem jede Seite mit Ort eine kleine Karte zeigen, setze unter `[site]` `locator = "align-right"`.

[[Suche auf deiner Website#KI und Suchmaschinen|KI und Suchmaschinen]] · [[Datendateien]] · [[Kommandozeile]]
