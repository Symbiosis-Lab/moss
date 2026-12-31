---
title: Schreibweisen
lang: de
uid: "72f8ef15"
description: "Markdown, Einbettungen, Blöcke und Formulare."
url: syntax
order: 2
translationKey: docs-reference-syntax
builds_on: ["[[Markdown]]", "[[Seitenblöcke]]"]
cover: false
---

In jedem Texteditor kannst du Text formatieren, Seiten verlinken und Blöcke einfügen. Speichere die Datei als Markdown (`.md`) und öffne den Ordner in moss für die Vorschau.

## Markdown

```markdown
## Überschrift

**Fett**, *kursiv* und [ein Link](https://example.org).

[[Eine Seite]]
![[foto.jpg]]
```

## Links und Einbettungen

### Teile einer Seite einbetten

Die Beispiele zeigen eine ganze Seite, einen Abschnitt und einen Absatz. Änderungen am Original erscheinen überall.

```markdown
![[Medien und Dateien]]
![[Ordner und Adressen#Eine Adresse festlegen]]
![[Ordner und Adressen#^folder-page]]
```

Mit `!` bettest du den Inhalt ein, ohne `!` verlinkst du ihn. Gib einem Absatz einen Namen, indem du ein Leerzeichen und `^name` anhängst.

### Ordnerübersichten

Ein abschließender Schrägstrich zeigt die Seiten eines Ordners als Karten. Hier sind es höchstens fünf.

```markdown
## Neue Einträge

![[journal/|limit:5]]
```

## Blöcke

### Banner

Beginne ein breites Banner mit `:::hero` und schließe es mit `:::`. Füge in der ersten Zeile des Blocks ein Bild ein, um den Text darüberzulegen.

### Galerie

Schreibe jedes Bild in eine eigene Zeile. Die Zahl bestimmt die Anzahl der Spalten.

:::grid 2 {.sc-demo}
```markdown
:::gallery 3
![](/assets/animations/new folder.png)
![](/assets/animations/editing.png)
![](/assets/animations/first time publish.png)
:::
```
+++
::::gallery 3
![](/assets/animations/new folder.png)
![](/assets/animations/editing.png)
![](/assets/animations/first time publish.png)
::::
:::

### Formular

Mit diesem Formular können Besucher ein Fotoshooting anfragen. Nach dem Absenden gelangen sie zu `/danke/`.

```markdown
:::form {#enquiry next=/danke/ button="Anfragen"}
- Name * {autocomplete=name}
- E-Mail * {type=email}
- Fotoshooting * {type=radio}
  - Porträt
  - Familie
- Weitere Hinweise {type=textarea}
:::
```

Ein Stern kennzeichnet Pflichtfelder. Verwende `type=date` für Datumsfelder und eine eingerückte Liste für Auswahlmöglichkeiten.

## Formeln

Schreibe LaTeX im Satz zwischen `$`-Zeichen oder in eigenen Zeilen zwischen `$$`.

```markdown
Die Energie ist $E = mc^2$.

$$
\int_0^1 x^2 \, dx
$$
```

Wird aus zwei Dollarbeträgen in einem Absatz eine Formel, schreibe jedes Dollarzeichen als `\$`.

## Seiten für Mitglieder

### Öffentlicher Einstieg

Setze auf einer Seite mit `members: subscribers` die Marke `<!--members-only-->` an den Anfang des geschützten Textes. Ohne diese Marke bleibt der ganze Artikel geschützt.

[[Markdown]] · [[Seitenblöcke]] · [[Text wiederverwenden|Inhalte einbetten]] · [[Geschützte Seiten|Seiten für Mitglieder]]
