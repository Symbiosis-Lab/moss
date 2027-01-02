---
title: "Adresse"
url: address
uid: "75accca5"
lang: de
order: 12
description: "Kaufe eine Domain oder verbinde eine, die dir schon gehört."
translationKey: docs-start-domain
builds_on:
  - "[[Hosting]]"
cover: false
---

Mit einer eigenen Domain wie `deinname.de` behältst du deine Adresse, wenn du den [[Hosting|Hostinganbieter]] wechselst.

## Eine Domain kaufen

Klicke auf das Zahnrad <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, gib unter **Domain** deinen Wunschnamen ein, wähle eine Domain und fülle das Formular aus.

Um die Domain einer anderen Website zuzuweisen, öffne diese Website und wähle die Domain unter **Domain** aus.

## Eine eigene Domain verbinden

Klicke auf das Zahnrad und gib unter **Domain** den vollständigen Namen ein. Wähle in der Liste **deinname.de verbinden**, dann **Verbinden**.

moss zeigt zwei Einträge an. Melde dich dort an, wo du die Domain gekauft hast, und füge beide Einträge in den DNS-Einstellungen hinzu. Klicke in moss auf einen Wert, um ihn zu kopieren.

Entferne nur A-, AAAA- oder CNAME-Einträge für `@` und `www`, die den neuen Einträgen widersprechen. Lass alle anderen stehen. Dein E-Mail-Dienst braucht sie möglicherweise.

DNS-Änderungen können einen Tag dauern. Solange unter **Domain** der Status **Wird verbunden** steht, funktioniert deine moss-Adresse weiter. Teste die neue Adresse, sobald **Online** erscheint.
