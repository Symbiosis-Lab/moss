---
title: Plugins
url: plugins
uid: 1bcf1f9b
weight: 25
description: "Add what moss doesn't do, including a new provider for a service."
translationKey: docs-extend
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Plugin reference]]", "[[Configuration]]"]
---

A plugin adds what pages, settings and a theme can't: bring in posts from another service, publish to your own hosting, send each post to a network moss doesn't know yet. For a different look, a theme is enough ([[Themes]]).

A plugin is a folder in `.moss/plugins/` with a manifest and a script. moss finds it there and calls the functions it names at the right moment of each build.

## A plugin in two files

`.moss/plugins/hello/manifest.json`:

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

`.moss/plugins/hello/main.bundle.js`:

```js
var HelloPlugin = {
  async process(ctx) {
    console.log("Hello from " + ctx.project_info.folder_name);
    return { success: true };
  }
};
```

Build with `moss build . --allow-plugins` and the output shows `[plugin hello] process done`. A plugin that came with a folder runs only once you allow it: with `--allow-plugins` on the command line, or by trusting the folder in the moss app. Without that, the build says the plugin is off and why.

## What a plugin can hook into

| Hook | When it runs | For |
|---|---|---|
| `process` | before each build | fetching outside data, preparing files |
| `deploy` | on publish | publishing to your own hosting; one plugin per site |
| `publish_copy`, `update_copy`, `find_copy` | after a post is live | sending a copy of each post to another network |
| `login` | when the person presses Sign in | signing in to the network a channel posts to |
| `listing` | while a folder's list of pages is drawn | a listing style of the plugin's own |

`capabilities` in the manifest turns on `process` and `deploy`; a channel's copy hooks and `login` come with `contributes.channel`, and `listing` with `contributes.listing_styles`. moss calls each by its name on the object `global_name` names. Each gets a context and answers whether it worked. [[Plugin reference#Hooks]] has every context and answer.

## Write it in TypeScript

The SDK has the types and the functions a hook needs: reading and writing files in the folder, fetching from the web, a secret store, progress messages.

```sh
npm install @symbiosis-lab/moss-api
```

Bundle to one file, so the global object is defined when moss runs it:

```sh
esbuild src/main.ts --bundle --format=iife --global-name=MyPlugin --outfile=main.bundle.js
```

`--global-name` matches `global_name` in the manifest. Plugins run in a JavaScript engine inside moss, not in a browser or Node, so an npm package that needs the DOM or Node's built-ins won't load; [[Plugin reference#Where plugins run]] says what is there.

## Running programs

Most plugins need nothing outside the sandbox. One that runs a program on the computer, as a git deploy runs `git`, names each program in its manifest as `"requires": ["execute_binary:git"]`; a call to any other program fails ([[Plugin reference#Permissions]]).

## Your own keys

A plugin can have its own signing keys, for an IPNS record, a Nostr event or anything a protocol signs. moss keeps the key and signs on request; the plugin never receives the private bytes, so a broken or compromised build of it can't take the key away.

```ts
import { getKey, signWithKey } from "@symbiosis-lab/moss-api";

const key = await getKey("ipns", "ed25519");           // created the first time
const signature = await signWithKey("ipns", recordBytes);
```

- The keys belong to your plugin: two plugins that both ask for `"ipns"` get two different keys, and `listKeys()` lists only yours.
- They need no permission, since using them costs the person nothing.
- moss signs exactly the bytes you pass. Any framing the protocol wants, such as an IPNS record's signature prefix, you add first.
- Two algorithms: `ed25519`, the right default for most protocols, and `secp256k1-schnorr` for Nostr.

A key like this is often a name's identity (an IPNS name is its public key and can't be changed), so moss keeps it out of the folder and out of git. Tell your users the site's identity lives in `.moss/`, and that it is worth backing up.

## A plugin with no script

A plugin that only turns one kind of file into text needs no JavaScript. It declares `contributes.derivations`: the file types it reads, the pieces of text it returns, and a pinned program that reads one file and prints JSON. moss runs the program once per file, in a sandbox, and keeps the answer until the file changes. Authors then embed the text like any file ([[Links and embeds]]).

## A new provider for a service

Today analytics is the service that takes a plugin as its provider: set `provider` in `[services.analytics]` to the plugin's name, with the `site_id` it needs ([[Configuration]]). A plugin's own site settings go in a `[services.<plugin>]` table, declared in its manifest under `contributes.site_settings`.
