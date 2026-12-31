---
uid: "b00a286b"
lang: de
title: Ordner und Seiten
url: folders
order: 3
description: "Wie Dateien und Ordner die Seiten, Rubriken und das Menü deiner Website bestimmen."
builds_on: ["[[So funktioniert moss]]"]
goes_on_to: ["[[Der Editor]]", "[[Links und Einbettungen]]"]
translationKey: docs-structure
cover: false
---

Jede Markdown-Datei wird zu einer Seite, jeder Ordner zu einer Rubrik. Legst du Beiträge im Ordner `News` ab, listet moss sie auf der Seite News auf.

## Seiten und Ordner anlegen

Klicke im Editor oben auf den Namen der Website. Klicke mit der rechten Maustaste auf einen Ordner und wähle **New Folder**.

Klicke oben rechts auf das Blatt mit dem Plus <img class="app-ico on-light" src="/assets/app/ico-newpage.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-newpage.dark.png" alt="" width="26" height="26">, um im aktuellen Ordner eine Seite anzulegen. Gib ihr einen Titel oder wähle eine [[Vorlagen|Vorlage]].

Ziehe eine Seite in einen Ordner, um sie zu verschieben. Zum Umbenennen wählst du per Rechtsklick **Rename**. moss passt die Links an. Wähle bei der nächsten Veröffentlichung **Redirect**, damit die alte Adresse erreichbar bleibt.

## Startseite eines Ordners

Die Startseite steht über der Liste der Seiten im Ordner.

Klicke mit der rechten Maustaste auf den Ordner und wähle **Create home page**.

## Neueste Beiträge auf der Startseite

Öffne die Startseite, klicke neben einer leeren Zeile auf **+** und wähle **Latest from a folder**. Ersetze `News` durch den Namen deines Ordners. Ändere die 3, wenn du mehr Beiträge zeigen möchtest.

Gib jedem Beitrag ein Datum (**Date**). Der neueste erscheint zuerst.

Unter deinem Text listet moss auch den Inhalt aller Ordner auf. Für eine Startseite nur mit den neuesten Beiträgen klickst du am Ende der Seiteneigenschaften auf **+** und wählst **Children** und dann **Off**.

## Darstellung der Seiten im Ordner

Öffne die Startseite des Ordners. Klicke am Ende der Eigenschaften auf **+** und wähle **Child Layout**. So sieht ein Ordner mit **summary** aus.

::: {.layout-demo}
![[Pictures/|style:summary]]
:::

Derselbe Ordner mit **grid**

::: {.layout-demo}
![[Pictures/|style:grid]]
:::

- **list** zeigt nur Titel und Datum.
- **lead** zeigt die erste Seite groß und die anderen klein darunter.
- **stream** zeigt alle Seiten in voller Länge untereinander.

## Orte auf der Karte

moss kann deine Seiten auf einer Karte zeigen. Nenne unter **Location** den Ort einer Seite und gib jedem Ort einmal seine Koordinaten ([[Konfiguration#Orte auf der Karte|Einrichtung]]). Jeder Ort bekommt dann eine eigene Seite mit Karte.

## Das Menü

Seiten der obersten Ebene erscheinen im Menü. Solange kein Unterordner eine Seite enthält, steht dort standardmäßig nur **About**.

Um eine Seite aus einem Unterordner aufzunehmen, klicke am Ende ihrer Eigenschaften auf **+**. Wähle **Show in Nav** und klicke darauf, bis ✓ erscheint. Mit — blendest du sie aus. Für einen Ordner stellst du das auf seiner Startseite ein.

Mit **Nav label** gibst du der Seite im Menü einen kürzeren Namen. **Order** legt die Reihenfolge fest. Kleinere Zahlen stehen weiter vorn. **Footer** verlinkt die Seite in der Fußzeile.

## Sichtbarkeit

- **Draft** zeigt die Seite nur in deiner Vorschau.
- Deaktiviere **Listed**, um die Seite aus Listen und dem RSS-Feed auszublenden. Über den Link bleibt sie erreichbar.
- Unter [[Geschützte Seiten|Seiten für Mitglieder]] legst du fest, wer eine Seite lesen darf.

Weitere Einstellungen findest du unter [[Der Editor#Titel und Einstellungen|Seiteneigenschaften]].

[[Zusammenarbeiten]] · [[Mehrsprachige Websites]] · [[Ordner und Adressen]]
