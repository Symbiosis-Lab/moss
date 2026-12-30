---
title: Kommandozeile
lang: de
uid: "9369f781"
description: "Vorschau, Aufbau und Veröffentlichung im Terminal."
url: cli
order: 5
translationKey: docs-extend-cli
builds_on: ["[[So funktioniert moss]]"]
---

Im Terminal oder mit einem Skript kannst du deine Website ansehen, erstellen und veröffentlichen. Führe die Befehle im Ordner deiner Website aus.

Den Befehl `moss` installierst du unter macOS oder Linux mit `curl -fsSL https://mosspub.com/install.sh | sh`, unter Windows in der PowerShell mit `irm https://mosspub.com/install.ps1 | iex`. Öffne danach ein neues Terminal.

| Aufgabe | Befehl |
|---|---|
| Vorschau beim Bearbeiten | `moss build . --serve` |
| Website erstellen und Ausgabepfad anzeigen | `moss build . --json` |
| Beim gewählten Anbieter veröffentlichen | `moss publish .` |
| Leserdaten herunterladen | `moss data pull .` |
| Änderungen nach einem Update prüfen | `moss migrate` |
| Befehle auflisten | `moss --help` |

Mit `--help` siehst du die Optionen eines Befehls, zum Beispiel `moss build --help`.

## Nach einem Update

Prüfe die Ausgabe von `moss migrate`, bevor du mit `moss migrate --apply` Änderungen übernimmst. moss sichert vorher eine Version deiner Dateien. Mit `moss migrate --list` findest du veraltete Namen in deinem Theme.

[[Hosting]] · [[Deine Daten]] · [[Mit einem KI-Agenten arbeiten|Mit KI gestalten]] · [Referenz](/de/docs/reference/)
