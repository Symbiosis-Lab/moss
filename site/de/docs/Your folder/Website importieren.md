---
uid: "3456d333"
lang: de
title: Website importieren
url: import
order: 4
description: "Übernimm Seiten und Bilder von einer Website oder importiere einen Export aus Ghost oder WordPress."
builds_on: ["[[So funktioniert moss]]"]
goes_on_to: ["[[Hosting]]"]
translationKey: docs-start-from-matters
---

Importiere Seiten und Bilder in einen Ordner, um sie in moss zu bearbeiten. Die ursprüngliche Website bleibt unverändert.

## Website über die Adresse importieren

1. Klicke auf **New site…** und wähle **From an existing site**.
2. Gib die Adresse unter **Website address** ein und klicke auf **Continue**.
3. Klicke auf **Bring it in**.
4. Ersetze **Untitled site** durch einen Ordnernamen, wähle den Speicherort und bestätige.

Während des Imports erscheinen Seiten, Titel, Datumsangaben, Titelbilder und Fotos in der Vorschau.

## Auch unveröffentlichte Seiten übernehmen

- **Ghost** öffnet die Anmeldung, sobald du den Ordner benannt hast. Melde dich an, um deine Leser, Entwürfe und vollständige Beiträge für Mitglieder zu übernehmen. Mit **Public site only** kommen nur die öffentlichen Seiten. Unter Windows gibt es noch keine Ghost-Anmeldung: moss übernimmt, was jeder Besucher lesen kann, oder die Beiträge aus einer Exportdatei, aber keine Leser.
- **WordPress, Ghost oder Douban**. Klicke in Schritt 2 auf **Choose file…** und wähle eine Exportdatei aus WordPress oder Ghost oder eine Sicherung aus Douban. In WordPress findest du den Export unter **Werkzeuge › Export**. Entwürfe kommen mit, Kommentare nicht.

Deine Ghost-Leser kommen in deinen Newsletter, sobald du beim [[Hosting|Hosting mit moss]] veröffentlichst. Dort melden sie sich mit ihrer E-Mail-Adresse an und lesen die Beiträge für Abonnenten. Wer sich abgemeldet hat, bleibt außen vor. Nutzt du auf einem Mac eine Exportdatei, statt dich anzumelden, warten die Leser daraus unter Settings › **Subscribers**, bis du sie hinzufügst. Unter Linux ist die Übernahme der Leser erst wenig getestet.

Zahlende Leser öffnen beim Hosting mit moss die bezahlten Beiträge auf dieselbe Weise. moss hält fest, wer am Tag des Imports zahlt. Kommt jemand dazu oder kündigt, öffne einen bezahlten Beitrag, bearbeite seine Liste unter [[Geschützte Seiten|**Who can read**]] und veröffentliche erneut. Leser mit einer geschenkten Mitgliedschaft fügst du von Hand hinzu. Die Zahlungen laufen weiter über dein eigenes Stripe-Konto, lass deine Ghost-Website also vorerst online.
