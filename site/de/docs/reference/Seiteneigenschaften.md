---
title: Seiteneigenschaften
lang: de
uid: "1f026d1c"
description: "Felder für Seiten und Veranstaltungen."
url: page-properties
order: 1
translationKey: docs-reference-page-settings
builds_on: ["[[Der Editor]]"]
---

Mit den Seiteneigenschaften legst du Titel, Adresse und Titelbild fest. Der folgende Entwurf bleibt unveröffentlicht, bis du `draft: true` entfernst oder auf `false` setzt.

Schreibe die Eigenschaften an den Anfang der Markdown-Datei zwischen zwei Zeilen mit `---`.

```yaml
---
title: Studio visit
url: /visit/
date: 2026-10-20
cover: studio.jpg
draft: true
---
```

| Eigenschaft | Bedeutung |
|---|---|
| `title` | Titel statt Dateiname anzeigen |
| `url` | [Adresse der Seite](/de/docs/reference/addresses/) festlegen |
| `date` | Veröffentlichungsdatum angeben |
| `cover` | Bild für Übersichten auswählen |
| `draft` | Mit `true` als Entwurf behalten |
| `translationKey` | Übersetzungen derselben Seite verknüpfen |

## Termine

### Veranstaltungen

Mit `start:` wird eine Seite zur Veranstaltung. `date:` bleibt das Veröffentlichungsdatum.

| Feld | Bedeutung |
|---|---|
| `start` | Beginn, etwa `2026-11-01` für einen ganzen Tag oder `2026-11-01 14:00` |
| `end` | Ende, bei ganztägigen Veranstaltungen einschließlich des letzten Tages |
| `timezone` | Zeitzone, etwa `Asia/Taipei` |
| `status` | `cancelled`, `postponed`, `moved-online` oder `rescheduled` |
| `tickets` | Link für Karten oder Anmeldung |
| `online` | Link zur Online-Teilnahme |

Gib die Ortszeit ohne Zeitverschiebung an (`14:00`) und die Zeitzone unter `timezone:`. moss warnt dich, wenn `end` vor `start` liegt.

So änderst du die [[Der Editor#Titel und Einstellungen|Eigenschaften im Editor]]. Mit `moss describe --json` siehst du alle Felder.
