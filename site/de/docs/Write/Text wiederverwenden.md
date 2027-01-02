---
uid: "8c624f07"
lang: de
title: Text wiederverwenden
url: transclusion
order: 13
description: "Denselben Text und dieselben Dateien ohne Kopien auf mehreren Seiten zeigen."
translationKey: docs-transclusion
builds_on: ["[[Links und Einbettungen]]"]
---

Mit Transklusion zeigst du dieselben Öffnungszeiten auf der Startseite und der Besuchsseite. Ändere sie an einer Stelle. Beim nächsten Erstellen der Website aktualisiert moss beide Seiten.

## Öffnungszeiten einmal eintragen

Schreibe diesen Absatz auf eine Seite namens `Öffnungszeiten`. Der Name `^hours` kennzeichnet den Absatz, auch wenn sich die Zeiten ändern.

```markdown
Donnerstag bis Sonntag von 11 bis 17 Uhr geöffnet. ^hours
```

Schreibe auf einer anderen Seite `![[Öffnungszeiten#^hours]]` in eine eigene Zeile. Beide Beispiele verwenden denselben Absatz.

:::grid 2
**Startseite**

![[Öffnungszeiten#^hours]]

+++

**Besuchsseite**

![[Öffnungszeiten#^hours]]
:::

## Umfang wählen

- `![[Besuch]]` zeigt die ganze Seite.
- `![[Besuch#Anfahrt]]` zeigt einen Abschnitt.
- `![[Besuch#^hours]]` zeigt einen benannten Absatz.

Klicke im Editor neben einer leeren Zeile auf **+**. Wähle **Seite oder Ordner** für eine ganze Seite oder **Teil einer Seite** für einen Abschnitt. Gib dann den Seitennamen oder die Überschrift ein. [[Schreibweisen#Teile einer Seite einbetten|Schreibweise für einen Seitenabschnitt]]

### Quelle ohne eigene Seite verwenden

Wähle in den Eigenschaften der Datei **+ › Baustein › ✓**, um sie ohne eigene öffentliche Adresse einzubetten. Der Text bleibt überall sichtbar, wo du ihn einbettest.

## Dateien einbetten

`![[events.csv]]` zeigt eine Tabelle. Bilder und PDFs öffnen sich in einem eigenen Betrachter. Jupyter-Notebooks laufen direkt im Browser. Unter [[Medien und Dateien]] findest du alle unterstützten Formate. Für andere Dateien zeigt moss einen Link an.
