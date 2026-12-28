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

[[Suche auf deiner Website#KI und Suchmaschinen|KI und Suchmaschinen]] · [[Datendateien]] · [[Kommandozeile]]
