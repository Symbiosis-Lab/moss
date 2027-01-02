---
title: "Themes"
url: themes
uid: "16c6acb6"
lang: de
order: 1
description: "Ändere das Aussehen deiner Website unabhängig von deinen Texten."
translationKey: docs-design
builds_on: ["[[So funktioniert moss]]", "[[Seitenblöcke]]"]
goes_on_to: ["[[So funktioniert moss]]"]
cover: false
---

Mit einem Theme änderst du Farben, Schriften und Layout der gesamten Website, ohne jede Seite einzeln zu bearbeiten. [[So funktioniert moss#Ordner öffnen|Startordner]] enthalten bereits ein Theme.

## Farbe oder Schrift ändern

In moss
: Rechtsklick auf das Element in der Vorschau › Textfarbe, Hintergrund oder Schrift

Das Menü zeigt die geltenden Regeln. Änderst du eine Regel, gilt die Änderung für alle Elemente, die sie verwenden. Klicke auf ein Farbfeld, um eine Farbe auszuwählen.

## Senkrechter Text

Auf chinesischen oder japanischen Seiten kannst du den Text in senkrechten Spalten von rechts nach links anordnen. Klicke am Ende der Seiteneigenschaften auf **+**, wähle **Satzrichtung** und dann **vertical**.

<figure class="app-shot">
<img class="on-light" src="/assets/app/vertical-page.light.png" width="1152" height="960" loading="lazy" alt="A page set in columns from right to left: the title, 湖心亭看雪, then the two paragraphs of a short essay by Zhang Dai.">
<img class="on-dark" src="/assets/app/vertical-page.dark.png" width="1152" height="960" loading="lazy" alt="A page set in columns from right to left: the title, 湖心亭看雪, then the two paragraphs of a short essay by Zhang Dai.">
</figure>

Für eine neue Website wähle den Startordner **Vertical**.

## Ein eigenes Theme schreiben

Bearbeite `.moss/theme/style.css` oder [[Mit einem KI-Agenten arbeiten|bitte einen KI-Agenten darum]]. Du kannst eine einzelne Seite, die ganze Website oder nur den Dunkelmodus gestalten.

[[Theme-Referenz|CSS-Beispiel]]

[[Plugins]] · [[Vorlagen]]
