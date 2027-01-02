---
uid: "d8e25171"
lang: de
title: Zusammenarbeiten
url: working-together
order: 5
description: "Über einen Cloudspeicher auf zwei Computern oder mit anderen an einer Website arbeiten."
translationKey: docs-working-together
builds_on:
  - "[[So funktioniert moss]]"
goes_on_to: ["[[Deine Daten]]"]
cover: false
---

Gib Lesern die Adresse deiner Website. Teile den Ordner nur mit Personen, denen du die Website anvertrauen würdest. Er enthält Entwürfe, Leserdaten und den Schlüssel, mit dem moss veröffentlicht.

## Ordner teilen

1. Schließe die Website in moss. Verschiebe ihren Ordner in deinen Cloudspeicher, falls er noch nicht dort liegt.
2. Lade die andere Person namentlich ein und erlaube ihr, den Ordner zu bearbeiten. Auf einem eigenen zweiten Computer meldest du dich beim selben Cloudspeicher an.

   Teile den Ordner nie über einen öffentlichen Link. Schon mit Leserechten kann jemand veröffentlichen, E-Mails an Abonnenten schicken und Entwürfe und Einsendungen lesen. Eine Kopie bleibt auch nach Ende der Freigabe nutzbar.
3. Wähle auf dem anderen Computer in moss **Ordner öffnen** und öffne den Ordner im Cloudspeicher. Fragt moss, ob du dem Ordner vertraust, aktiviere die Plugins der Website mit **Vertrauen**.

## Veröffentlichen

**Veröffentlichen** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26"> veröffentlicht die Änderungen von euch beiden, auch unfertige Texte. Um eine Seite zurückzuhalten, klicke darüber auf **+** und füge **Entwurf** hinzu.

Beim Hosting mit moss prüft moss vor der Veröffentlichung, ob deine Kopie aktuell ist. Andere Anbieter lassen diese Prüfung unter Umständen aus.

## Wenn ihr beide dieselbe Seite bearbeitet

Ist die Seite geöffnet, führt moss eure Änderungen zusammen. Wenn ihr dieselben Zeilen bearbeitet, behält moss deine Fassung. Die andere findest du per Rechtsklick auf die Seite unter **Versionen…**.

Legt der Cloud-Speicher eine zweite Kopie an, etwa `About 2` neben `About`, hält moss die Kopie von deiner Website fern. Übernimm, was du brauchst, in das Original und lösche die Kopie, oder klicke auf **Als eigene Seite veröffentlichen**.

## Cloudspeicher wählen

<!-- providers:drives -->
<ul class="providers">
<li data-state="tested"><img src="/assets/providers/icloud.svg" alt="" width="20" height="20"><a href="https://www.icloud.com">iCloud Drive</a><span class="state">Getestet</span><span class="check">Wähle <b>People you choose</b> und <b>Can edit</b>. Wähle dann per Rechtsklick auf den Ordner <b>Keep Downloaded</b>.</span></li>
<li data-state="tested"><img src="/assets/providers/google-drive.svg" alt="" width="20" height="20"><a href="https://drive.google.com">Google Drive</a><span class="state">Getestet</span><span class="check">Vergib die Rolle <b>Editor</b>. Die andere Person wählt auf drive.google.com per Rechtsklick auf den Ordner <b>Organize</b> und dann <b>Add shortcut</b>. Anschließend wählt ihr beide im Finder per Rechtsklick <b>Available offline</b>.</span></li>
<li data-state="tested"><img src="/assets/providers/dropbox.svg" alt="" width="20" height="20"><a href="https://dropbox.com">Dropbox</a><span class="state">Getestet</span><span class="check">Gib den Ordner mit <b>Can edit</b> frei. Wähle per Rechtsklick auf den Ordner <b>Make available offline</b>.</span></li>
<li data-state="tested"><img src="/assets/providers/nextcloud.svg" alt="" width="20" height="20"><a href="https://nextcloud.com">Nextcloud</a><span class="state">Getestet</span><span class="check">Gib den Ordner für das Konto der anderen Person zur Bearbeitung frei. Wähle beim Hinzufügen deines Kontos in der Mac-App <b>Synchronize everything</b> statt File Provider.</span></li>
</ul>
<!-- /providers -->

[[Datendateien]]

[Problem melden](https://github.com/Symbiosis-Lab/moss/issues/new/choose)
