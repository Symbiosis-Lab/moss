---
title: Plugin-Referenz
lang: de
uid: "0f4f0fea"
description: "Manifest und Hooks."
url: plugin
order: 7
translationKey: docs-reference-plugin
builds_on: ["[[Plugins]]"]
---

Ein Plugin kann vor dem Erstellen der Website Daten abrufen oder nach dem Veröffentlichen einen Beitrag in einem anderen Netzwerk teilen. Der Hook legt fest, wann moss den Code ausführt.

## Ein einfaches Plugin

Dieses Plugin protokolliert vor jedem Build den Namen des Website-Ordners. Speichere beide Dateien unter `.moss/plugins/hello/`.

### Manifest

Nenne in `manifest.json` den Hook und das JavaScript-Objekt, das ihn ausführt.

```json
{
  "name": "hello",
  "version": "1.0.0",
  "description": "Says hello before each build",
  "entry": "main.bundle.js",
  "capabilities": ["process"],
  "global_name": "HelloPlugin"
}
```

### Skript

Gib diesem Objekt in `main.bundle.js` eine Methode namens `process`.

```js
var HelloPlugin = {
  async process(ctx) {
    console.log("Hello from " + ctx.project_info.folder_name);
    return { success: true };
  }
};
```

Führe `moss build . --allow-plugins` nur aus, wenn du allen Plugins im Ordner vertraust. Suche in der Ausgabe nach einer Zeile, die mit `[plugin hello] process` beginnt.

## Hooks

| Hook | Zeitpunkt | Aufgabe |
|---|---|---|
| `process` | Vor jedem Build | Externe Daten abrufen, Dateien vorbereiten |
| `deploy` | Beim Veröffentlichen | Beim eigenen Anbieter veröffentlichen (ein Deploy-Plugin pro Website) |
| `publish_copy`, `update_copy`, `find_copy` | Nach der Veröffentlichung | Beiträge an ein anderes Netzwerk senden |
| `login` | Beim Klick auf **Anmelden** | Beim Netzwerk des Kanals anmelden |
| `listing` | Beim Erstellen einer Ordnerübersicht | Die Seiten im eigenen Stil auflisten |

### Text aus Dateien auslesen

Mit `contributes.derivations` kann ein Plugin Text aus Dateien gewinnen. Eine festgelegte Programmversion liest eine Datei und gibt JSON aus. moss speichert das Ergebnis, bis sich die Datei ändert.

[Anleitung zum Manifest](https://github.com/Symbiosis-Lab/moss/blob/develop/packages/moss-api/docs/plugin-manifest.md) · [SDK-Referenz](https://github.com/Symbiosis-Lab/moss/tree/develop/packages/moss-api/docs/api)
