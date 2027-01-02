---
uid: "de36b6b1"
lang: de
title: Markdown
url: markdown
order: 6
description: "Reiner Text mit wenigen Zeichen für die Formatierung."
translationKey: docs-editors
builds_on: ["[[Der Editor]]"]
goes_on_to: ["[[Links und Einbettungen]]", "[[Seitenblöcke]]"]
cover: false
---

Bei Markdown steht die Formatierung im Text. [[Der Editor]] ergänzt beim Schreiben die Zeichen für Überschriften, Listen und Links. Dieselbe Datei kannst du in [[Markdown#In Obsidian schreiben|einem anderen Editor]] öffnen.

```markdown
## Eine Überschrift

Ein **fettes** Wort, ein *kursives* und ein [Link](https://example.org).

- eine Liste
> ein Zitat
```

Klicke doppelt auf ein Wort und dann auf **Fett**. Nun stehen auf beiden Seiten zwei Sternchen.

Eine Leerzeile beginnt einen neuen Absatz. Weitere Zeichen erklärt der [Markdown Guide](https://www.markdownguide.org/basic-syntax/).

## Was moss ergänzt

- `[[Eine Seite]]` verlinkt eine Seite über ihren Namen. `![[foto.jpg]]` zeigt eine Datei an ([[Links und Einbettungen]]). Du kannst auch [[Text wiederverwenden|Text aus einer anderen Seite einbinden]].
- `:::` öffnet und schließt Raster, Galerien und andere [[Seitenblöcke|Blöcke]].
- Über **+** neben einer leeren Zeile findest du **Codeblock** und **Formelblock**. Mit **Formel im Text** setzt du eine Formel in einen Satz. Aus einem Codeblock mit der Kennzeichnung `mermaid` wird ein Diagramm.
- Die [[Der Editor#Titel und Einstellungen|Seiteneigenschaften]] stehen in den ersten Zeilen der Datei.

## Fußnoten

Für Quellen oder Anmerkungen kannst du Fußnoten verwenden. Setze `[^1]` an die passende Stelle und schreibe `[^1]: Deine Anmerkung.` in eine eigene Zeile.[^names]

Fußnoten stehen am Rand. Auf schmalen Bildschirmen tippst du auf die Nummer, um sie zu lesen.

[^names]: Statt einer Zahl kannst du ein Wort wie `[^hafen]` verwenden. moss nummeriert die Fußnoten der Reihe nach, auch wenn du später eine dazwischen einfügst.

## In Obsidian schreiben

Öffne denselben Ordner in moss und Obsidian. Sobald du eine Notiz speicherst, aktualisiert moss die Vorschau. Öffne einen Unterordner, um nur die darin enthaltenen Notizen zu veröffentlichen.

<!-- row:obsidian -->
<ul class="providers">
<li data-state="building"><img src="/assets/providers/obsidian.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss/tree/develop/packages/obsidian-moss">moss für Obsidian</a><span class="state">In Entwicklung</span></li>
</ul>
<!-- /row -->
