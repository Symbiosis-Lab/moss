---
uid: "a22a2076"
lang: de
title: Medien und Dateien
url: media
order: 2
description: "Bilder, Videos, Audio, Notebooks und Webanwendungen auf deinen Seiten."
translationKey: docs-media
builds_on: ["[[Links und Einbettungen]]"]
cover: false
---

Auf deiner Seite lassen sich Filme abspielen, PDFs öffnen und Notebooks ausführen. Ziehe Bilder, Videos, Audiodateien, Notebooks oder Webseiten in den Editor. moss kopiert sie in deinen Ordner.

## Datei einfügen

In moss
: \+ neben einer leeren Zeile › Bild oder Datei

Bilder kannst du auch aus der Zwischenablage einfügen. Ziehe PDFs, 3D-Modelle, Notebooks und Webseiten in den Editor.

- **Bilder** veröffentlicht moss in einem platzsparenden Format. Die Originale bleiben erhalten. Bilder mit Unterschrift oder Beschreibung lassen sich im Vollbild öffnen. Auch HEIC-Fotos vom iPhone funktionieren; moss wandelt sie auf einem Mac um.
- **Videos** veröffentlicht moss in mehreren Größen für schnelle und langsame Verbindungen. Wähle **FFmpeg herunterladen**, wenn moss es anbietet. Ohne FFmpeg erscheint das Video nur in Originalgröße. Für YouTube und Vimeo siehe [[Links und Einbettungen]].
- **Audiodateien, PDFs und 3D-Modelle** lassen sich direkt abspielen oder ansehen.
- **Jupyter-Notebooks** laufen im Browser des Lesers.
- **Webseiten** wie kleine Anwendungen laufen in einem eingebetteten Rahmen.

## Größe und Ausschnitt

Klicke im Editor auf das kleine Bild am Rand. Ziehe im Fenster, das sich öffnet, an der rechten unteren Bildecke, um die Größe zu ändern. Ein Doppelklick auf die Ecke stellt die ursprüngliche Größe wieder her.

In moss
: Rechtsklick auf das Bild in der Vorschau › Bild einrahmen

In einem Raster oder Titelbild ist manchmal nur ein Ausschnitt zu sehen. Ziehe im Fenster, das sich öffnet, einen Rahmen um den Teil, der sichtbar bleiben soll.

## Bildunterschrift und Beschreibung

In moss
: Rechtsklick auf das Bild in der Vorschau › Beschreibung bearbeiten

Der Cursor springt zum Bildtext im Editor. Der Text erscheint unter dem Bild. Ein Screenreader liest ihn vor und überspringt Bilder ohne Text.

- **Nur Beschreibung**. Setze ans Ende ein `|`, etwa `![Zwei Tänzer auf einer rosa Bühne|](dancers.jpg)`.
- **Unterschiedliche Texte**. Ergänze nach derselben Schreibweise die Bildunterschrift in Kursivschrift in der nächsten Zeile.

## Titelbild

In moss
: \+ hinter den Eigenschaften über der Seite › Titelbild

Ein Bild oder Video steht in Listen und Linkvorschauen für die Seite. Auf der Startseite eines Ordners erscheint es auch neben dem Titel. Ohne Titelbild verwenden Listen das erste Bild der Seite.

## Bild für die Linkvorschau

Lege `cover.jpg` oder `cover.png` neben die Startseite, um das Bild beim Teilen deiner Website festzulegen. Jeder Ordner kann eine eigene `cover.jpg` für seine Seiten enthalten.

Für eine einzelne Seite wähle **Titelbild** oder schreibe `cover: photo.jpg` in ihre [[Der Editor#Titel und Einstellungen|Eigenschaften]].

Verwende ein Querformat mit 1200 × 630 Pixeln als JPG oder PNG. Das Vorschaubild erscheint nicht auf der Seite selbst.

[[Text wiederverwenden]] · [[Schreibweisen]]
