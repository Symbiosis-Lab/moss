---
uid: "ddb6acba"
lang: de
title: Links und Einbettungen
url: links
order: 8
description: "Eine Seite über ihren Namen verlinken oder eine Datei einbetten."
translationKey: docs-author-links
builds_on: ["[[Markdown]]"]
goes_on_to: ["[[Medien und Dateien]]"]
---

Ein Link führt zu einer anderen Seite. Eine Einbettung zeigt deren Inhalt direkt im Text.

## Verlinken

Tippe `[[` und wähle eine Seite. Der Link bleibt erhalten, wenn du sie verschiebst oder umbenennst.

Für eine neue Seite tippe `[[` und ihren Namen ein. Wähle **Seite „Name“ anlegen**. Halte beim Klick auf den Link **⌘** (Mac) oder **Strg** (Windows und Linux) gedrückt, um dort weiterzuschreiben. [▶](#scene=follow-page)

![[write-and-preview.png|Links steht ein Gedicht im Editor, rechts siehst du die Vorschau derselben Seite.||wide]]

- `[[Ordner und Seiten|eigener Linktext]]` zeigt deinen Text statt des Seitennamens.
- `[[Ordner und Seiten#Das Menü]]` führt zu einer Überschrift.
- `[[Besucherstatistik#^skipped]]` führt zu einem benannten Absatz.

Haben zwei Seiten denselben Namen, schreibe den Ordner dazu, zum Beispiel `[[Bibliothek/Öffnungszeiten]]`. Für die Seite im selben Ordner schreibst du `[[./Öffnungszeiten]]`. Dasselbe gilt für Einbettungen.

Für einen externen Link markiere einige Wörter und füge die Adresse darüber ein.

### Einen Absatz oder eine Liste benennen

Gib einem Absatz einen Namen, um ihn zu verlinken oder auf einer anderen Seite einzubetten. Setze ans Ende ein Leerzeichen und einen Namen wie `^about`. Verwende Buchstaben, Zahlen und Bindestriche. Der Name bleibt unsichtbar. `/#about` öffnet diesen Absatz auf deiner Startseite.

- `- Dienstag 9–17 Uhr ^tuesday` benennt einen Listeneintrag.
- `^hours` in einer eigenen Zeile direkt nach einer Liste, einem Zitat, einem Hinweis oder einer Tabelle benennt den ganzen Block.

## Bild oder Datei anzeigen

Klicke neben einer leeren Zeile auf **+** und wähle **Bild oder Datei** für Bilder, Videos oder Tonaufnahmen ([[Medien und Dateien]]). Ziehe ein PDF oder eine Tabelle im CSV- oder TSV-Format hinein. Du kannst die Einbettung auch tippen, etwa <code class="whole">!&#91;&#91;hafen.jpg]]</code>.

Für YouTube, Vimeo oder CodePen schreibe `![](Adresse)` in eine eigene Zeile. Ersetze `Adresse` durch den Link.

## Text auf mehreren Seiten anzeigen

Mit [[Text wiederverwenden|Transklusion]] zeigst du denselben Text, etwa Öffnungszeiten, auf mehreren Seiten.

### Text ohne eigene Seite

[[Text wiederverwenden#Quelle ohne eigene Seite verwenden|Eine Quelle einbetten, ohne sie separat zu veröffentlichen]].

## Seiten eines Ordners auflisten

Klicke neben einer leeren Zeile auf **+**. Wähle **Seiten eines Ordners** für alle Seiten oder **Neueste aus einem Ordner** für die drei neuesten, etwa [[Ordner und Seiten#Neueste Beiträge auf der Startseite|auf der Startseite]].

[[Schreibweisen]]
