---
title: Theme-Referenz
lang: de
uid: "43e3fdcb"
description: "Stylesheets, Skripte und CSS-Variablen."
url: theme
order: 6
translationKey: docs-reference-theme
builds_on: ["[[Themes]]"]
cover: false
---

Mit `.moss/theme/style.css` änderst du das Aussehen aller Seiten. moss lädt dein CSS nach den eigenen Regeln. JavaScript kannst du in `.moss/theme/script.js` ergänzen.

## CSS-Variablen

Diese Variablen legen Akzentfarbe und Textschrift fest. Fehlt Inter, verwendet der Browser eine serifenlose Schrift.

```css
:root {
  --moss-color-accent: #2d5a2d;
  --moss-font-body: "Inter", sans-serif;
}
```

Öffne die Website in moss oder starte die Vorschau mit `moss build . --serve`.

## CSS-Klassen

Mit `moss describe --css ".moss-btn"` siehst du die Standardregeln für Schaltflächen. Ersetze `.moss-btn` durch einen anderen Selektor, um dessen Regeln zu prüfen.

`moss describe --json` zeigt Variablen, Klassen, Attribute und Slots deiner Version. Beispiele findest du mit `moss guide authoring`.

## HTML-Struktur

Jede Seite hat eine Kopfzeile, ein `main`-Element und eine Fußzeile. Eine einzelne Seite wählst du über ihren Pfad aus, etwa mit `body[data-path="/posts/a/"]`.

## Slots

Mit einem Slot kannst du denselben Inhalt auf mehreren Seiten anzeigen. Für die Fußzeile der Website verwendest du `footer.md`. Der Inhalt einer Seite mit `slot: before-article-end` erscheint in jedem Artikel ihres Ordners und seiner Unterordner.
