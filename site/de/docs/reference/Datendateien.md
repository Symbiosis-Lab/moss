---
title: Datendateien
lang: de
uid: "3b629e76"
description: "Leserdaten im Ordner .moss/data/."
url: data-files
order: 8
translationKey: docs-reference-data-files
builds_on: ["[[Deine Daten]]"]
---

moss lädt Besuche, Abonnentenlisten, Formulareinträge und Kommentare in `.moss/data/` herunter. Halte den Ordner privat. Wer eine Kopie besitzt, kann diese Daten lesen.

## Dateien in `.moss/data/`

| Datei | Inhalt | Wann moss die Daten abruft |
|---|---|---|
| `events.jsonl` | Jeder gezählte Besuch | Beim Veröffentlichen oder Öffnen von **Statistiken** |
| `email/subscribers.csv` | Abonnenten und ihr Status | Beim Öffnen von **Abonnierende** |
| `email/events.jsonl` | Anmeldungen, Bestätigungen und Abmeldungen | Beim Veröffentlichen |
| `forms/entries.jsonl` | Vollständige Formulareinträge | Beim Veröffentlichen |
| `comments/comment.jsonl` | Kommentare mit der jeweiligen E-Mail-Adresse | Beim Veröffentlichen |

CSV-Dateien kannst du in einer Tabellenkalkulation öffnen. In JSONL-Dateien steht pro Zeile ein Datensatz.

Mit `moss data pull .` im Ordner deiner Website holst du alle aktuellen Daten ab, mit `moss data pull . forms` nur Formulareinträge.

[[Deine Daten]] · [[Datenschutz]]
