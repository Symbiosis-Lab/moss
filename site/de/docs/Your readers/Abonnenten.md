---
title: "Abonnenten"
url: subscribers
uid: "d1c01087"
lang: de
order: 15
description: "Verwalte deine E-Mail-Liste und verschicke Newsletter aus demselben Ordner."
translationKey: docs-start-newsletter
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Geschützte Seiten]]"
  - "[[Deine Daten]]"
cover: false
---

Leser können deine Beiträge per E-Mail abonnieren, auch wenn du einen anderen [[Hosting|Hostinganbieter]] nutzt.

## Eine Liste anlegen

Klicke unten in der Kanalleiste auf **+** und dann auf **Email Newsletter**. Nach dem Veröffentlichen erscheint auf jeder Seite ein Anmeldeformular. Leser bestätigen ihre Anmeldung per E-Mail.

## Bestehende Abonnenten hinzufügen

Klicke auf das Zahnrad <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, dann auf **Subscribers** und **+ Add**. Füge pro Woche bis zu 500 Adressen ein, eine pro Zeile. Nimm nur Personen auf, die sich angemeldet haben. Du kommst von Ghost? [[Website importieren|Beginne deine Website mit einem Import]], dann kommen deine Leser mit.

<figure class="app-shot">
<img class="on-light" src="/assets/app/subscribers-add.en.light.png" width="1144" height="512" loading="lazy" alt="The box that + Add opens: Emails, one per line, with three addresses in it, and the buttons Cancel and Add.">
<img class="on-dark" src="/assets/app/subscribers-add.en.dark.png" width="1144" height="512" loading="lazy" alt="The box that + Add opens: Emails, one per line, with three addresses in it, and the buttons Cancel and Add.">
</figure>

## Eine Willkommensmail schreiben

Öffne die Startseite im Editor. Klicke oben rechts auf das Seitensymbol mit dem Plus <img class="app-ico on-light" src="/assets/app/ico-newpage.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-newpage.dark.png" alt="" width="26" height="26">. Nenne die Seite `welcome-email` und schreibe deinen Brief.

Klicke hinter den Seiteneigenschaften auf **+**, gib `subject` ein und wähle **New setting “subject”**. Wähle Text und gib den Betreff ein.

Nach dem Veröffentlichen erhalten neue Abonnenten den Brief einmalig bei der Bestätigung ihrer Anmeldung. Ohne Brief erhalten sie eine kurze Bestätigung. Manuell hinzugefügte Personen erhalten keine Willkommensmail. Der Brief erscheint nicht auf deiner Website.

Schreibe bei einer [[Mehrsprachige Websites|mehrsprachigen Website]] auch in jedem Sprachordner einen Brief.

## Einen Beitrag versenden

Öffne den Beitrag in der Vorschau. Klicke in der Kanalleiste auf den Briefumschlag <img class="app-ico on-light" src="/assets/app/ico-email.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-email.dark.png" alt="" width="26" height="26"> und dann auf **Publish** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26">.

Sobald der Beitrag online ist, klicke auf **Review email** und gib unter **Subject** einen Betreff ein. Mit **Send test** schickst du dir eine Kopie. Prüfe mit **Send →** die Empfänger und verschicke die E-Mail mit **Send now →**.

Antworten gehen an die Adresse, mit der du dich angemeldet hast. Über das Zahnrad kannst du unter **Subscribers** › **Reply-to** eine andere Antwortadresse festlegen.

## Newsletterdienst wechseln

Beim Wechsel bleibt deine Liste in deinem Ordner.

<!-- providers:newsletter -->
<ul class="providers">
<li data-state="ready"><img class="on-light" src="/assets/providers/moss.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/moss-dark.svg" alt="" width="20" height="20"><a href="https://www.symbiosis-lab.org/services/newsletter/">moss hosting</a><span class="state">Verfügbar</span></li>
<li data-state="preview"><img src="/assets/providers/sendgrid.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/sendgrid">SendGrid</a><span class="state">Vorschau</span></li>
</ul>

### In Vorbereitung

<ul class="providers">
<li data-state="planned"><img src="/assets/providers/buttondown.svg" alt="" width="20" height="20"><span>Buttondown</span><span class="state">Geplant</span></li>
</ul>
<!-- /providers -->

[Dienst vorschlagen](https://www.symbiosis-lab.org/services/help/).

Öffne über das Zahnrad **Subscribers** › **Newsletter service**. Aktiviere [[Plugins#Vorschaufunktionen|Preview features]], um Dienste in der Vorschau zu sehen.

## Liste exportieren

Unter **Settings › Subscribers › Export CSV** erhältst du eine Tabelle mit Adressen und Abostatus.

## Ohne E-Mail mitlesen

Öffne über das Zahnrad **Site**. Aktiviere **RSS feed**, um in der Fußzeile einen Link für Feedreader einzufügen.

[[Datendateien]] · [[Konfiguration]]
