---
title: "Geschützte Seiten"
url: members
translationKey: docs-members
uid: "b87ad0f3"
lang: de
order: 19
description: "Seiten und Formulare für Abonnenten oder eingeladene Personen."
builds_on:
  - "[[Abonnenten]]"
  - "[[Der Editor]]"
---

Beim [[Hosting|Hosting mit moss]] kannst du eine Seite nur für [[Abonnenten]] oder für Personen auf einer E-Mail-Liste freigeben. Alle anderen sehen eine öffentliche Vorschau.

## Eine Seite schützen

Öffne im Editor über der Seite **Wer darf lesen**. Fehlt die Einstellung, klicke auf das **+** mit der Zahl daneben. Wähle **Abonnenten** oder den Namen einer Liste und veröffentliche die Seite.

Um die ganze Seite für alle freizugeben, wähle **Alle** und veröffentliche sie erneut. Bevor moss den Schutz online aufhebt, bittet es dich um Bestätigung.

## Ein Formular für eingeladene Personen

1. Lege für das [[Formulare|Formular]] eine eigene Seite an. Wenn du mit einer [[Geschützte Seiten#Den Anfang öffentlich zeigen|öffentlichen Einladung]] beginnst, setze das Formular unter die Trennlinie.
2. Öffne **Wer darf lesen** und wähle **Neue Liste…**. Gib einen Namen wie `fruehlingsfest` ein und drücke die Eingabetaste. moss wählt die neue Liste aus und öffnet sie.
3. Füge unter `email` eine Adresse pro Zeile ein. Klicke neben dem Seitentitel auf den Zurück-Pfeil.
4. Prüfe **Wer darf lesen**. Wähle bei Bedarf die Liste anhand ihres Namens aus. Über den Stift daneben bearbeitest du die Adressen.
5. Veröffentliche nur bei einem Anbieter, der die Liste prüfen kann. Falls moss die Veröffentlichung verweigert, lass den Schutz bestehen. Veröffentliche nach jeder Änderung der Liste erneut.

Öffne die veröffentlichte Seite vor dem Versand der Einladungen in einem privaten Browserfenster. Prüfe, ob das Formular ohne Anmeldung und mit einer Adresse außerhalb der Liste verborgen bleibt. Melde dich mit einer Adresse aus der Liste über den Link in der E-Mail an. Sende eine Testantwort und prüfe, ob sie unter [[Formulare#Antworten lesen|deinen Antworten]] erscheint.

Eingeladene Personen brauchen kein Abo. Für das Formular gilt die Liste der Seite.

Für die Automatisierung nutze `moss guide authoring "A form only the people on a list can send"`.

## Den Anfang öffentlich zeigen

Normalerweise sind nur Titel, Beschreibung und Titelbild öffentlich. Sollen auch die ersten Absätze sichtbar sein, schreibe `<!--members-only-->` in eine eigene Zeile vor dem privaten Teil.

Bilder, Audio und Videos bleiben für alle zugänglich, die den jeweiligen Link haben.

## So öffnen Leser die Seite

Leser geben auf der Seite ihre E-Mail-Adresse ein und folgen dem Link in der E-Mail. Auf Seiten für Abonnenten können sie direkt ein Abo abschließen. Mit der Abmeldung endet der Zugang zu diesen Seiten.

## Andere Hostinganbieter

Anbieter, die nur die öffentliche Vorschau veröffentlichen, lassen den privaten Teil samt Formular weg. Beim Hosting mit moss funktioniert die vollständige Seite auch unter einer eigenen Domain.
