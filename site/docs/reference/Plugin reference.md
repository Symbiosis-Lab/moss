---
title: Plugin reference
url: plugin
uid: 8ec7c709
order: 7
description: "Manifest and hooks."
translationKey: docs-reference-plugin
builds_on: ["[[Plugins]]"]
---

A plugin can fetch data before a build or send a post to another network after you publish. Each hook tells moss when to run your code.

## A minimal plugin

This plugin logs the site folder’s name before each build. Save both files in `.moss/plugins/hello/`.

### Manifest

In `manifest.json`, declare the hook and name the JavaScript object that implements it.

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

### Script

In `main.bundle.js`, give that object a `process` method.

```js
var HelloPlugin = {
  async process(ctx) {
    console.log("Hello from " + ctx.project_info.folder_name);
    return { success: true };
  }
};
```

Only run `moss build . --allow-plugins` if you trust every plugin in the folder. Look for a line starting with `[plugin hello] process`.

## Hooks

| Hook | When it runs | For |
|---|---|---|
| `process` | before each build | fetching outside data, preparing files |
| `deploy` | on publish | publishing to your own host (one deploy plugin per site) |
| `publish_copy`, `update_copy`, `find_copy` | after a post is live | sending a copy of each post to another network |
| `login` | when the person presses Sign in | signing in to the network a channel posts to |
| `listing` | while a folder's list of pages is drawn | a listing style of the plugin's own |

### Derivations

A plugin can declare `contributes.derivations` to extract text from files. A pinned program reads one file and prints JSON. moss caches the result until the file changes.

[Manifest guide](https://github.com/Symbiosis-Lab/moss/blob/develop/packages/moss-api/docs/plugin-manifest.md) · [SDK reference](https://github.com/Symbiosis-Lab/moss/tree/develop/packages/moss-api/docs/api)
