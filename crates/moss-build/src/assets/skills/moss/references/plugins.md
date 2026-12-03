# Building a moss plugin

Read `moss guide` first: it holds the rules every task shares.

## When something is a plugin (not core)

Core turns a folder into a site with zero external input. A plugin is for the
**conversation with the outside world**: deploying, syndicating, pulling
comments or review metadata, importing from an external service. The test: if
the feature needs a network call, an API key, or an external server, it is a
plugin.

## Anatomy

A plugin is an npm package named `@symbiosis-lab/moss-plugin-<name>` that
bundles to a single IIFE. Two files matter:

- **`manifest.json`** — the contract moss reads. For the full field list, which
  is required, and what each means:

  ```
  moss describe --json | jq '.manifest_fields'
  ```

  Read it rather than working from the common few: `requires` grants
  capabilities like `execute_binary`, so a field you did not know about is a
  field you did not know you were granting.
- **`main.bundle.js`** — the build output, referenced by `entry`.

Build with esbuild as an IIFE that exposes a global:

```
esbuild src/main.ts --bundle --format=iife --global-name=<Name>Plugin \
  --outfile=dist/main.bundle.js
```

`global_name` in the manifest must match `--global-name`. Import host helpers
from the `moss-api` package (published as `@symbiosis-lab/moss-api` on npm).

The bundle runs in QuickJS, not a browser or Node. Its web globals are `console`, `atob`/`btoa`, `TextEncoder`/`TextDecoder`, timers, `URL`, a buffered `fetch`, `crypto.randomUUID` and part of `crypto.subtle`: `digest`, HMAC (`importKey("raw")`, `sign`) and ECDSA P-256 with SHA-256 (`generateKey`, `exportKey` as a public `jwk` or a `pkcs8` private key, `importKey("pkcs8")`, `sign`), enough for a DPoP sign-in. There is no `crypto.getRandomValues`, no `subtle.verify`, no DOM and no Web Streams; a call outside this list throws, so a plugin whose tests pass under Node can still fail in moss.

## Which moss a plugin needs

A plugin names the oldest moss it works with as `min_moss_version` in its manifest, and nothing else: there is no upper bound and no API version. Raise it whenever the plugin starts using a hook, host function, setting type or manifest field that an older moss lacks.

When moss is older than that floor, it does not run the plugin. Preview still builds the site and shows a notice that names the plugin and says it needs a newer moss; publishing, syndicating and sending email refuse until moss is updated. A floor that is not a version (`0.15`, `latest`) is refused the same way, and so is a manifest using something this moss doesn't know when the floor was set too low. The registry never offers, and an update never installs, a version whose floor this moss doesn't meet.

moss never changes what an existing hook means. A change that would break plugins arrives under a new hook or capability name, so a plugin that runs today keeps running on later versions of moss.

## Capabilities (the hooks)

A hook is a JS function the bundle exports, and moss calls it when the manifest declares what turns it on under `contributes`; a `capabilities` list is read only from old manifests. For the hooks this moss has, when each runs, whether it accepts one plugin or several, and in `capability` the declaration that turns it on:

```
moss describe --json | jq '.plugin_hooks'
```

## A process plugin: code that runs before the pages are made

A `process` hook reads the site's files and writes one of its own. This plugin collects the lines marked TODO, page by page. `.moss/plugins/todo/manifest.json`:

```json
{ "name": "todo", "version": "1.0.0", "entry": "main.js", "global_name": "TodoPlugin",
  "contributes": { "processor": {} } }
```

`.moss/plugins/todo/main.js`:

```js
var TodoPlugin = {
  async process(ctx) {
    const { invoke } = __TAURI__.core;
    const files = await invoke("list_project_files", {});
    const todos = {};
    for (const path of files.filter((file) => file.endsWith(".md")).sort()) {
      const text = await invoke("read_project_file", { relativePath: path });
      const lines = text.split("\n").filter((line) => line.includes("TODO"));
      if (lines.length) todos[path] = lines;
    }
    await invoke("write_plugin_file", { relativePath: "todos.json", content: JSON.stringify(todos, null, 2) });
    console.info(`${Object.keys(todos).length} pages of ${ctx.project_info.site_name} have a TODO`);
    return { success: true };
  },
};
```

`moss build <site> --allow-plugins` runs it, prints `[plugin todo] process done` and leaves the lines in `.moss/plugins/todo/todos.json`. `read_project_file` gives a page as it is written, front matter included. `console.info` shows on the command line only under `MOSS_LOG_LEVEL=info`. Paths are relative to the site folder; the list holds the files a build sees: not hidden files or folders, `node_modules`, a folder that is a site of its own, or an agent file such as `CLAUDE.md` at the root. `list_project_tree` gives the same files as `{ path, is_home }`, where `is_home` marks the home page of each folder. With `moss-api` the same calls are `listFiles()`, `listProjectTree()`, `readFile(path)` and `writePluginFile(path, text)`; `readPluginFile(path)` (`read_plugin_file`) reads the plugin's own file back on the next run.

The hook's context:

- `project_info`: `site_name`, `folder_name` and `homepage_file` (each may be null), `lang` and `total_files`.
- `config`: the plugin's own settings, by key. They are declared inside the contribution, `"processor": { "setup": { "settings": [{ "key": "marker", "type": "string", "label": "Marker", "default": "TODO" }] } }`, and set in `.moss/plugins/todo/config.toml` (`marker = "FIXME"`); a key the person has not set holds its `default`.
- `site_config`: the site's `.moss/config.toml` as a plain JSON object, read-only (`{}` when there is none). A plugin reads its own documented tables from it, such as `[map.layers.<name>]`. Withheld: the `[plugins]` table and any key, at any depth, named like a credential (`token`, `secret`, `password`, `api_key`, `credential`, `private_key`). This is the only way to read the config, since `.moss/` paths are closed to `readFile` and `writeFile`.
- `trigger`: `"background"` in a build and when a live preview opens the site, `"settings_manual"` under `moss sync`, `"onboarding_flow"` right after the person installs the plugin in the app (`project_info` then holds only `folder_name`).

It returns `{ success: true }`, or `{ success: false, message }` when it could not do its work; throwing is the same as the second. A failure is reported and the build goes on, unless it runs with `--strict`.

What it may do depends on who started it. In a build it reaches no network and writes only its own storage (`write_plugin_file`) and `.moss/data/social/<plugin>.json`. When a person starts it (`moss sync <site> --allow-plugins`, which runs the process hooks without building, a live preview opening the site, or an install in the app) it may also fetch from the hosts its manifest names under `network` and write pages and files into the site folder; the next build reads them.

A plugin cannot add text to an article while the site is built, and no slot in the page is open to it. To show something on a page, contribute a block or a listing style (below).

To save binary files into the site folder, `writeFileBinary(path, bytes)` writes exact bytes under the same rules as `writeFile` (inside the project, never `.moss/`). `downloadAsset(url, dir, { filename, headers })` saves a download under a name you choose; without `filename` it is named from the URL's last segment, so URLs that all end in `default.jpg` overwrite each other. Every plugin HTTP request carries moss's `User-Agent` unless the plugin sets its own header.

## Derivations: a file type that becomes text

A plugin that reads a kind of file (documents, slide decks) and returns markdown needs no script: it declares `contributes.derivations[<id>]` with the extensions it `accepts`, the named `fragments` it may return, a `noun` for counting files, a `stub` layout for the page written beside each file, and `run`, a pinned one-shot binary (`download` sources need a `sha256`; a `path` source is a binary you already have). Give each `download` a `platform` (`darwin-arm64`, `linux-x64`, …) when the binary is built for one kind of computer; a source with none fits every computer, and a plugin with no source for the computer it is on is shown as not available there and refused at install. Omit `entry` when the plugin declares nothing else. moss runs the binary once per file in a sandbox, with `{"path": "<absolute path>"}` on stdin, and caches its answer by the file's content, so keep the output deterministic. It prints one JSON object: `{"kind":"derived","fragments":{"text":"…"},"facts":{"title":"…","description":"…"}}`, or `{"kind":"skip","reason":"…","message":"…"}` to decline a file (a result, cached; the message is shown to readers and in `moss import --status`). Any other outcome is a failure and is retried next build. The authoring side is `![[file.ext#text]]` in a page; the full field list and protocol are in the manifest reference (`moss describe --json | jq '.manifest_fields'`, and the plugin manifest page on the docs site).

## A listing style

A plugin can draw how a folder lists its pages. It declares `contributes.listing_styles.<id>` (`label`, `description`, optional `content_width` of `wide` or `full`) and exports `listing(ctx)`; an author then writes `children_style: <id>` on the folder's home page, and the editor offers the id in the same select as `list`, `summary`, `grid` and `stream`. An id belongs to one plugin, and the ids moss draws itself are taken. Without the plugin (or under `--no-plugins`) the folder is listed in moss's default style with one build warning.

`listing` runs after render, once per folder home page that names one of the plugin's styles. `ctx` is `{ model: 1, style, page, pages, folders, terms }`. `page`, every entry of `pages` and every entry of `folders` are the same record: `{ title, url_path, url, lang, translations: [{lang, url_path}], frontmatter, html, folder }`. `pages` are exactly the pages moss's own listing of that folder shows, `url` is relative to the listing page, `html` is the rendered body with its relative links and image sources rewritten to resolve from the listing page, and `terms[namespace][name]` is where the page for each name those pages use is, written like `url`, so it resolves from the listing page; on a page in a language tree such as `de/`, that is the term page of the same tree (`de/authors/ada-example/`), not the default edition's. `pages` and `folders` come in the order moss's own listing shows them. Return `{ html, head, files, warnings }`: `html` replaces the listing, `head` is `[{stylesheet: href} | {script: href}]` for the page's `<head>` (a script is emitted with `defer`, so it runs after the listing is in the page), `files` are `{path, text}` or `{path, base64}` written beside the page (a path that is absolute, contains `..`, starts with `_moss/` or collides with a page is refused with a warning), and each `warnings` entry, a string or `{text, page}` with `page` a record's `url_path` (the warning then names that page's source file), becomes a build warning, so `--strict` fails on it. A throw, a timeout or a malformed result also leaves the default listing with one warning.

A plugin that only contributes listing styles declares no `capabilities` (a `"listing"` entry there fails to parse, since `listing` is dispatched by style, not declared). A plugin that carries its own renderer script or stylesheet reads those bundled files with the host call `read_plugin_file` and returns them in `files`: in plain JavaScript, `await __TAURI__.core.invoke("read_plugin_file", { relativePath: "assets/board.js" })` resolves to the file's text, the path is relative to the plugin's own folder, and only text files can be read this way. A `stylesheet` in `head` is in no cascade layer either, so a theme restyles a listing the way it restyles a block (next section).

```json
{ "name": "boardview", "version": "1.0.0", "entry": "main.js",
  "contributes": { "listing_styles": { "board": { "label": "Board", "description": "One card per page" } } } }
```

```js
var BoardviewPlugin = {
  async listing(ctx) {
    const cards = ctx.pages.map(p => `<li><a href="${p.url}">${p.title}</a></li>`).join("");
    return { html: `<ul class="board">${cards}</ul>`, head: [{ stylesheet: "board.css" }],
             files: [{ path: "board.css", text: ".board { display: grid; gap: 1rem; }" }] };
  }
};
```


## A block: a custom element an author places

A plugin can give authors a custom element to place on a page, without running any plugin code at build. It declares the element under `contributes.blocks.<short>`, with a script and stylesheet from its own folder and the attributes the element accepts:

```json
{ "name": "catalog", "version": "1.0.0",
  "contributes": { "blocks": { "card": {
    "element": "catalog-card", "script": "card.js", "stylesheet": "card.css",
    "attributes": [{ "key": "size", "type": "number" }] } } } }
```

An author writes a `:::card` fence around ordinary markdown, and moss emits `<catalog-card>` with the body as its children and loads the script and stylesheet once, only on pages that use the block. Write the body so it works alone: it is what a reader gets with the plugin missing, JavaScript off or a failed start, and another tool shows it too.

- Each of `attributes` has a `key` and may say `type` (`string`, the default, `number` or `boolean`), `required`, `options` (the only values a string takes) and `pattern`, a regular expression the value must contain a match of (anchor it with `^…$` for the whole value), with an optional `pattern_message` for the warning. An attribute the block does not declare, or a value its `type`, `options` or `pattern` refuses, is dropped with a warning at the fence's line, and a missing `required` one is reported. A fence's `.class`, `#id` and width are ignored the same way.
- moss emits only what the fence wrote; an attribute has no default in the manifest. The element reads its attribute first, then any data the site publishes for it, then its own default.
- `script` (`.js` or `.mjs`) and `stylesheet` (`.css`) are paths inside the plugin's folder, served at `/_moss/plugins/<plugin>/<path>`. The stylesheet is in no cascade layer, so what it sets beats a theme's plain `h1` or `button` rule; a property it leaves unset still takes the theme's value, so set the ones your layout depends on. A theme overrides the rest on purpose by naming the element with `!important`. Read custom properties for what a site is likely to change, such as an accent color or a heading size, and document them, so a theme rarely needs that. A plugin that only declares blocks needs no `entry`.
- A block's full name is `<plugin>--<short>`. The short name works while one installed plugin declares it; when two do, neither places it, the body shows, and a warning names the full names to write. Names moss uses for its own shortcodes cannot be declared.
- The element must be a valid custom element name, an attribute may not be an event handler (`on…`), and a `pattern` must compile. A manifest that breaks one of these does not load.

An element that needs the site's own settings names them under `contributes.public_data`: `{ "keys": ["currency", "cancel.late_percent", "services.*.name"] }`, paths below the plugin's own table `[services.<plugin>]` in `.moss/config.toml`, where `*` stands for any one key, such as the ids of a map. moss publishes `/_moss/extensions/<plugin>.json` holding `{ "schema": 1, "data": { … } }`, built from those paths only: each ends at a value that is not a table (a string, number, boolean, date, or a list of those), and anything else in the table, at any depth, is left out, so a private address or a token added there later cannot publish. A left-out key the plugin's own `site_settings` draws is private by design; any other is named in a warning. A key that `*` admits is left out too when its name looks like a secret, and a path cannot put a named key beside `*` at the same step. A path cannot start with `*` or contain a name that looks like a secret (`token`, `secret`, `password`, `api_key` and the like). A site that has no such table publishes nothing. An installed plugin named `booking` that declares `public_data` owns `[services.booking]`: moss's own booking reader is off, so the plugin's keys draw no warning and moss writes no `booking` object into `/_moss/commerce.json`. A plugin that only declares blocks or public data needs no `entry`.

A key the site leaves out can be filled by the build with the address of one of moss's own services for this site: `"fill": { "endpoint": { "service": "commerce", "path": "/sites/{site}/booking" } }` beside `keys`. The address follows the folder's environment and is never written into the folder; a value written in the table wins. Where the service does not run, or the folder has never been published, nothing is filled.

### Settings kept in the site's own table

A plugin whose settings belong to the site, and should travel with it and be readable in `.moss/config.toml`, declares them under `contributes.site_settings` instead of `setup.settings`. moss draws them in the plugin's tab and writes each change into `[services.<plugin>]`, one key at a time, keeping the file's comments and order, so a person, an agent or a text editor can change the same keys by hand. A field's `default` is what applies while its key is absent: the tab shows it without writing it, and moss does not fill it in for you, so the plugin and its service must read an absent key as that value.

```json
"site_settings": {
  "settings": [
    { "key": "currency", "type": "string", "label": "Currency", "format": "currency" },
    { "key": "items", "type": "map", "label": "Products", "add_label": "Add product",
      "key_from": "name", "summary": ["sold_as", "price"], "order_in": "order",
      "items": { "type": "object", "fields": [
        { "key": "name", "type": "string", "label": "Name" },
        { "key": "sold_as", "type": "string", "label": "Sold", "default": "unit",
          "options": [{ "value": "unit", "label": "Each" }, { "value": "weight", "label": "By weight" }] },
        { "key": "price", "type": "number", "label": "Price", "scale": 100, "format": "money", "when": { "sold_as": "unit" } },
        { "key": "per_kilo", "type": "number", "label": "Price", "unit": "per kg", "scale": 100, "format": "money", "when": { "sold_as": "weight" } }
      ] } },
    { "key": "open", "type": "object", "label": "Opening hours", "fields": [
      { "key": "mon", "type": "array", "label": "Monday", "items": { "type": "string", "format": "time-range" } } ] }
  ],
  "actions": [{ "id": "connect", "label": "Connect payments", "service": "commerce", "method": "POST", "path": "/sites/{site}/stripe/onboarding" }]
}
```

- The field vocabulary is `setup.settings`' plus `object` (named `fields`, a table; `optional: true` draws a switch that adds or removes it), `map` (entries under ids, fixed once made, checked by `key_pattern`; `items` is an `object` or a scalar) and `array` (scalar values, written comma-separated). A `number` takes `scale` (a power of ten: `100` shows `12000` as `120.00`) and `unit` (the word after the input).
- A screen drawn from a manifest is a screen. Open the tab on a filled-in site and look: nobody should have to type an id, a code or a format, and what is set once should not stand open every day. The keys that do this:
  - `format` on a `string`: `timezone` and `currency` are chosen from a list that can be searched; `options` beside `currency` limits the codes. `time-range` on an `array`'s `items` draws two times and Add hours, and stores `09:00-17:00`. On a `number`, `money` takes the symbol and decimals of the `currency` field in the same table or the one around it, so `12000` is $120.00 and ¥12,000. A format moss does not know is a plain input.
  - `suggest` on a `number` offers choices, each a number or `{ "value", "label" }`, and Other, which takes any number. It is never the default: with nothing stored and no `default`, the field says Choose….
  - A `map` whose entries are named things declares `key_from`, the member the person types (`name`); moss makes the id from it, and the id stays when the name changes. `summary` lists the members a closed entry prints, `order_in` the key beside the map that holds the ids in order, and `names_in` the map of strings beside it that holds each entry's name, drawn as one row. Without `key_from` the person types the id, and the map's `placeholder` shows an example of one; a plugin in moss's registry must declare it for named objects.
  - `fold: true` closes a field to its label and a count, at the end of the form: for words, templates and what is rarely opened.
  - A value the list does not offer stays as it is stored and is shown.
- An older moss leaves these keys out and draws the plain input. `unit` under `setup.settings` is refused before 0.15.34, so a plugin using it there says `"min_moss_version": "0.15.34"`. An older moss divides every `scale: 100` amount by 100, yen included.
- `when` looks back within the same table. A select with no stored value is read from the fields it reveals; changing it removes the keys of the fields it hides and writes the defaults of the ones it shows, in one save.
- `secret` and `hidden` are refused: the table syncs with the folder, and a key the tab does not draw is simply left out of the manifest and kept as written.
- An action calls a route on one of moss's own services, signed by the folder, and opens the `https` address in the answer. moss makes the call only for plugins it ships or its registry lists. `moss plugin action <plugin> <action> [<folder>]` makes the same call with no app open and prints the address to open.
- `secrets` are credentials a service needs for this site, such as a calendar's secret address: `{ "id": "calendar", "label": "Calendar", "service": "commerce", "path": "/sites/{site}/calendar", "pattern": "^(https|webcal)://" }`, with optional `group`, `placeholder` and `pattern_message`. The tab draws a field and Connect; moss posts `{"value": "…"}` to `path`, signed by the folder, keeps its own copy on this computer for the site (never in the folder), and posts `{"value": null}` on Disconnect. A `GET` on `path` answers `{"state": "none" | "set" | "forgotten", "fingerprint", "read_at", "error": null | "gone" | "unreadable"}` and never the value; `fingerprint` is the first 8 hex of the value's sha256. On `none` moss sends its copy again (a new service, or one that lost it); on `forgotten`, or `set` with another fingerprint, it drops its copy.
- `live` names settings the service applies as they are saved, with no publish: `{ "service": "commerce", "path": "/sites/{site}/schedule", "keys": ["timezone", "open"], "connect": "/sites/{site}", "published": "/sites/{site}/refresh" }`. `keys` are top-level keys of the plugin's table; they need not be in `public_data`. moss sends a signed `PUT` to `path` with `{"settings": {…}, "base": …}`, `base` being the hash the service last answered here, or `null`. The service answers `200` with `{hash, settings}`, `409` with the same when it holds settings this computer never saw and they differ, or `422` with the `field` it does not take, which the tab names with its `placeholder` as the example; a `GET` answers `{hash, settings}`, both `null` when it holds none, and then it takes what is sent whatever the `base`. Settings it holds from before it kept any, such as those of an earlier publish, count as held: it names them with a hash too, so the person is asked before a first sync replaces them. The optional `connect` introduces a site the service answered `404 unknown_site` or `403` for, a `PUT` of its `address` and `name`. The optional `published` is posted the `hash` (sha256) of the plugin's `public_data` file after each publish.
- `translations` at the manifest's top level, keyed by locale and then by the English text (`{ "zh": { "Currency": "币种" } }`), show the manifest's words in the reader's language; a missing entry shows the English.

### Proving the site is the person's

A network that lets a person's domain stand for their account (a Bluesky handle, a verified Mastodon link) checks a proof on the site. A plugin declares that proof under `contributes.identity`, and moss writes it on every build from the plugin's own `[services.<plugin>]` table, so the person writes one line, never the file:

```json
"site_settings": { "settings": [
  { "key": "did", "type": "string", "label": "Account ID" },
  { "key": "account", "type": "acct", "label": "Account" }
] },
"identity": [
  { "file": ".well-known/atproto-did", "body": "{did}" },
  { "link": "me", "href": "https://{account.host}/@{account.user}" },
  { "meta": "fediverse:creator", "content": "@{account.user}@{account.host}" }
]
```

- A proof is a `file` under `.well-known/`, a `link` or a `meta` written into the head of every page. A file is `atproto-did` or `nostr.json`, a link's rel is `me`, and a meta's name is `fediverse:creator`. Any other is refused and the manifest does not load: another file could grant an app authority over the domain (`webauthn`, `assetlinks.json`), and another rel or name could change every page (`canonical`, `robots`). A network that needs one more is added to moss by name.
- `{key}` reads a setting the plugin declares in `site_settings`. An `acct` setting holds `@name@host`, refused in any other shape, and `{key.user}` and `{key.host}` read its two halves. Any other brace is text, so a `.json` body is written as JSON: each value goes in a string, escaped, and a body that is not JSON once filled does not load.
- An `acct` or `string` setting marked `"from": "account"` is not drawn in the settings form: while `[services.<plugin>]` holds no value for it, a proof reads the account the folder is signed in to (an `acct` its name, which must be `@name@host` on the account's own server; a `string` its id), and signing out removes the proof; a value written in the table wins.
- A proof whose setting is unset is not written, without a warning: the person has not set that network up. A hand-written value that cannot be written (an `acct` without a host, a control character) is left out with a warning naming the setting.
- Proofs are data, read even by a build that runs no plugin code (`moss build --no-plugins`), so a CI deploy keeps them. A path two suppliers claim is written once, from `[site]` first and then plugins by name, with a warning naming both. When a proof the last build served is gone, the build says so (`identity: .well-known/atproto-did removed`), since that was someone's live handle.

## A hosting provider’s page

A deploy plugin can return `"provider_url": "https://host.example/plans"` inside `deployment.metadata` on each successful publish. In Settings, the Provider row under Host opens that page in the browser. Give the public address where clients can find your service, plans and sign-in. Use HTTPS with no credentials or query string. A section such as `#plans` is fine. The address stays in the deployment record, so never include a token or a private account link.

## A provider: one account, the parts it serves

A plugin for an outside company holds one account there. It declares how the person signs in once, in `contributes.account`, and lists in `contributes.provider` each part of the site that one sign-in serves: the part, every outside address the site's pages or moss reach for it, what the part `needs` from the account in the company's own word (a permission or a scope), what each of its actions costs, and the part's own fields. A second part at the same company is another entry in the same plugin, never a second plugin. A plugin's `deploy_target` and `channel` read as its host and channels entries, so a deploy or channel plugin writes no `provider` for them.

`account` is one of these, by `kind`:

- `key`: a key or token the person makes and pastes, with `url` (the page that makes keys), the `prefix` every key starts with (left out when the company's keys share none), its `length` (a number, or `[fewest, most]` when the company issues keys of several forms), and `env`, the environment variable that may hold it in the company's own documented spelling. moss reads `env` only for a command the person runs for one of the account's parts, never for a build or a preview. In a plugin with code, the pasted key is the plugin's `token` secret: the app asks for it on the plugin's settings page and before a publish that needs it, and the code reads it with `getSecret("token")`.
- `none`: nothing to sign in to.

A channel plugin declares no `account`: it signs in with its channel's `login`, which `moss provider status` reports as a `code` sign-in (`login: true`) or a `session` (an address).

A cost is `{ "action", "variant", "amount", "unit", "price_url" }`: the plugin's name for the action, the shape of the call the price follows where it has one (a post with a link and one without), the amount as a decimal string such as `"0.20"`, an ISO currency code or `credits`, and the page that states the price. A read that costs declares its price as a send does. `moss provider status --json` reports each account's parts and their costs.

A mailing service a site's subscribers are copied to is a provider of the `newsletter` part, signs in with a `key`, and needs no `entry`. It is a channel, never the only copy: the list stays with moss, with a copy in the folder's `.moss/data/email/subscribers.csv`, so removing the line or switching services loses no subscriber. The person picks it under Subscribers in the app, which writes `provider = "<plugin name>"` under `[channels.email]` in `.moss/config.toml`, then makes a key in the service and pastes it. moss draws the steps and checks the key's prefix and length before anything is sent; the service's side runs on moss's server, which keeps a narrower key it makes from the pasted one.

```json
"account": { "kind": "key", "env": "SENDGRID_API_KEY", "url": "https://app.sendgrid.com/settings/api_keys", "prefix": "SG.", "length": 69 },
"provider": [
  {
    "part": "newsletter",
    "needs": "Full Access",
    "newsletter": {
      "steps": ["Open API Keys in SendGrid", "Create API Key, name it {name}, keep {permission}, then Create & View", "Copy the key and paste it here"],
      "webhooks_url": "https://app.sendgrid.com/settings/mail_settings/webhook_settings",
      "senders_url": "https://app.sendgrid.com/settings/sender_auth"
    }
  }
]
```

The steps are written in the service's own words, since the person reads them beside the service's window; the first is the link to the key's `url`. `{name}` stands for `moss`, the name the server looks for before it deletes the pasted key, and `{permission}` for the part's `needs`, which stays in the service's words in every translation. The service is shown by the manifest's `display_name`. Every address is `https`, and a field moss does not know is refused. The steps are translated through the manifest's `translations` table, keyed by the English text. A provider brings no code, so one installed from the registry at the registry's bytes needs no folder trust; an edited copy does.

A company that holds a domain's DNS is a provider of the `address` part. Its body names the name servers it answers for, as suffixes such as `ns.cloudflare.com`; they only decide which signed-in accounts moss asks first, and a zone is the account's when the account lists it. Its code exports the zone's verbs: `dns_zones`, `dns_records`, `dns_set` (replace every record of one name and type) and `dns_delete`.

An analytics service is a provider of the `analytics` part. Its body is the `script` every page loads, which is also one of the part's `addresses`, the script tag's `data-` `attributes`, where `{site_id}` stands for the site's `[services.analytics] site_id`, and `reads`: `events` when its code's `analytics_read` returns one record per visit, `daily_counts` when it returns visits per page per day. A site turns it on with `provider = "<plugin name>"` and its `site_id` under `[services.analytics]` in `.moss/config.toml`; every published page then loads the script, and the preview never does. A build whose plugin is missing succeeds without analytics and names the install command.

Its code exports two verbs, each taking one object: `analytics_site({ host })` returns `{ site_id }`, the service's id for the site at that domain, made when the service has none, and `analytics_read({ site_id, since })` returns what was counted from that ISO date on. A verb that cannot do what it was asked returns `{ refused: "sign_in" }` when the service no longer takes the key, or `{ refused: "missing_permission", needs }` naming the permission, rather than throwing. `moss provider connect <folder> analytics --provider <plugin>` keeps the key, asks for the site's id at the site's domain and writes both lines. After each publish moss reads the counts back into `.moss/data/visits.jsonl`, one JSON object per page per day.

One token that publishes the site, holds its domain's DNS and reads its visits:

```json
"account": { "kind": "key", "env": "CLOUDFLARE_API_TOKEN", "url": "https://dash.cloudflare.com/profile/api-tokens", "length": [40, 64] },
"deploy_target": {},
"provider": [
  { "part": "address", "needs": "Zone · DNS · Edit", "addresses": ["https://api.cloudflare.com/client/v4"],
    "address": { "nameservers": ["ns.cloudflare.com"] } },
  { "part": "analytics", "needs": "Account · Account Analytics · Read",
    "addresses": ["https://static.cloudflareinsights.com/beacon.min.js", "https://api.cloudflare.com/client/v4"],
    "analytics": { "script": "https://static.cloudflareinsights.com/beacon.min.js",
      "attributes": { "data-cf-beacon": "{\"token\": \"{site_id}\"}" }, "reads": "daily_counts" } }
]
```

## Setup: declare, don't build UI

A contribution that needs anything from the user declares a `setup` block — moss draws all of it; a plugin never builds settings or first-publish UI. Three members, ordered by what they cost to evaluate:

- **`needs`** — preconditions the host checks with no plugin code running (e.g. `"stack"`). A failed need short-circuits: moss owns the remedy. A plugin naming `"stack"` in `needs` also declares `contributes.stack` — the id, version and download/path sources for the companion process that need refers to.
- **`settings`** — a list of fields (`key`, `type` of `string`/`number`/`boolean`/`secret`, plus `label`, `options`, `when`, `pattern`, `required`, `hidden`…). moss renders them on the settings page and, when a required one is empty, at the publish gate. A `secret` goes to moss's secret store on this computer, outside every folder, read back with `moss.getSecret(key)` — never config. A key passed to `setSecret`/`getSecret` may be any text up to 128 bytes except one containing `/`, `\`, NUL or `..`, or a Windows device name (`con`, `com1`); moss makes the file name safe on every system, and each byte other than an ASCII letter, digit, `.`, `_` or `-` counts three toward a limit of 200.
- **`check: true`** — the plugin implements the `check_setup(ctx)` hook for what only it can know (daemon running, token valid). It answers `{status: "ready"}` or `{status: "blocked", blockers}`; each blocker may carry a form of the same field vocabulary, and a submitted blocker's id comes back as `ctx.action`. Return `field_errors` to re-ask.

The old spellings — `config_schema` and the other `config_*` maps, `setup.credentials`, `requires_stack` — still parse, as aliases folded into this shape. Write the new one.

## A channel: one copy of each new page on a network

A channel posts a copy of each new page to a network once the page is live. The smallest one is a manifest and one export:

```json
{ "name": "echo", "version": "0.1.0", "entry": "main.bundle.js", "global_name": "EchoPlugin",
  "network": { "hosts": ["echo.example"] },
  "contributes": { "channel": { "display_name": "Echo",
    "syndication": { "forms": ["short", "teaser"], "max_chars": 300 } } } }
```

`network` names what the plugin's code may reach; without it every request is refused. `hosts` takes exact hosts or `*.example.org`, each optionally with `:<port>`; a loopback address needs its port (`127.0.0.1:8080`). `setting_hosts` names settings holding an address the person types, and `site: true` allows the site's own address: `[site] url`, or the one seta gave it, never an address a deploy plugin answered. `moss plugin check` and a dry run do not test this.

```js
window.EchoPlugin = {
  async publish_copy(job) {
    console.info(`echo: ${job.post.url} as ${job.form}`);
    // Post job.parts[0].text (a teaser: job.teaser) to the network here.
    return { success: true, copy: { id: "post-1", url: "https://echo.example/post-1" } };
  },
  async copy_account(query) {
    return { success: true, copy: { account: "user-42", name: "@ada" } };
  },
};
```

`job.post` has `url`, `source_path`, `title` (empty for an untitled post), `lang`, `date` and `tags`; `job.site` has `url`, `name` and, when the site has one, `icon`; `job.config` is the channel's settings.

`syndication` says what the network carries, and moss shapes each copy to it before the hook runs: `job.form` is the form that fit, `job.parts` its text (one part, or a thread's parts in order), `job.teaser` or `job.article` for those forms. Every key it takes is listed by `moss describe --json | jq '.manifest_fields[] | select(.name | startswith("contributes.channel.syndication"))'`, and a key it does not list refuses the manifest. The hooks a channel may export are `moss describe --json | jq '.plugin_hooks[] | select(.capability == "contributes.channel.syndication")'`.

Every hook answers `{ success, message?, copy? }`. `publish_copy` answers the copy's `id` and `url`; a network that refused is `{ success: false, copy: { refused: { cause, message } } }`, `cause` one of `auth`, `content`, `rate`, `network`, `locked`, `unknown`. A refused copy is sent again when the person retries the channel (`moss publish --retry-copies=<channel>`) or its page changes, not by the next publish. `copy_account` answers `copy.account`, an id that stays the same while it is that account, and `copy.name`, shown to the person; a channel with no session answers `copy: { signed_out: true }`, or `copy: { no_session: true }` when a stored access token still sends its copies. An empty `copy: {}` means a live session that does not say whose it is: moss shows it as signed in, and leaves copies sent from a known account alone until `login` learns who it is.

To run it, copy the manifest and bundle into `<site>/.moss/plugins/echo/` (see Distribution below; `--allow-plugins` is the trust consent). A site turns the channel on with a `[channels.echo]` table in `.moss/config.toml` and names it in a page's `syndicate: [echo]`; a page that names it and has no copy yet is sent, including one written before the first publish. After `moss publish --allow-plugins` lands a publish, moss requests each new page at the published address and sends a copy only for a page that answers with a 2xx status; one that does not is held, reported as "its page does not answer yet", and tried on the next run. When the site publishes through a deploy plugin (`[hooks] deploy = "<id>"` in `.moss/config.toml`), its manifest declares `"contributes": { "deploy_target": {} }`, its `deploy(ctx)` finds the built files in `ctx.site_dir`, and that address is the `url` the hook answered (`http://127.0.0.1:<port>` works for a local trial), as `{ success: true, deployment: { method, url, deployed_at } }` with `url` absolute and `deployed_at` an ISO time; a deploy that answers success with no `deployment` fails the publish. `moss publish <folder> --dry-run --json --allow-plugins` lists each copy as it would be sent, sending nothing. A copy that is refused or unconfirmed does not fail the deploy, so read the report. A refused one is tried again on the next deploy; an unconfirmed one is looked up with `find_copy` on the next deploy; where the channel has no `find_copy`, or it cannot say, it waits until you have checked that the network did not take it and run `moss publish <folder> --retry-copies=echo --allow-plugins`. So export `find_copy` wherever the network can be asked: without it, a copy whose send got no answer is not sent again until the author chooses Post anyway in the app or names the channel in `--retry-copies`.

`console.info`, `console.warn` and `console.error` reach moss's log, prefixed `[plugin console]`; `console.log` and `console.debug` appear only under `MOSS_LOG_LEVEL=debug`. From the command line the log is stderr, at `warn` unless `MOSS_LOG_LEVEL` asks for more, so a channel's `console.info` lines need `MOSS_LOG_LEVEL=info`.

## Signing in to a channel

A channel that posts to an account signs in with one button: its manifest sets `contributes.channel.login` to `true` and the plugin exports `login(ctx)`, or sets it to the provider's sign-in address for moss to open. Never ask for a handle or a token in `settings`; the sign-in finds them out. A network whose accounts live on servers the person names (Mastodon) declares the server as a plain `string` setting with `"at_sign_in": true`: moss's own sign-in row asks for it, writes the answer to the plugin's `config.toml`, and only then runs `login`, which reads it from `ctx.config` (and `logout` the same way). The settings page does not draw it again; the row shows it inside the account name. The plugin never opens a page of its own to collect it. A stored session issued by another server than the setting names is the plugin's to treat as signed out.

`login` answers a `LoginResult`: `{ status: "completed", account: { id, name } }`, `{ status: "cancelled" }` or `{ status: "failed", message }`. `id` is the provider's stable identifier for the account (a DID, a numeric user id written as a string, `id@server`), never the handle: moss records the folder as signed in to it, under `[accounts.<plugin>]` in `.moss/state.toml`, and runs a channel's first sync when that binds a folder that had no account. `name` is only shown. A plugin never writes its own binding into its config (`boundUserName`, `boundUserId` are read only for plugins from before this contract), and a plugin that returns a `LoginResult` sets `min_moss_version` to `0.15.29`.

An OAuth sign-in runs in the person's own browser with `startBrowserSignIn()`: register its `redirectUri`, then `open(authorizeUrl)` resolves with the redirect's query. It rejects with `SignInCancelled` when the person closes the sign-in or another one starts; answer `{ status: "cancelled" }` for that, and let other errors fail. Keep what the sign-in earned with `moss.setSecret(key, value)` under a key the manifest declares as a hidden `secret` setting, and answer `copy_account` from it.

## The data contract (verified paths)

- Plugins that fetch external data write JSON to **`.moss/data/social/<plugin>.json`**.
  Other plugins read it, and so does core, for the built-in
  comment and review features, which load every `.moss/data/social/*.json`
  during the build. Do not assume a file there is inert.
- The source→output map (paths + uids), for correlating plugin data with
  generated pages, is `article-map.json` in the build output's root, the
  second folder above the `output` path `moss build --json` prints.

> Note: older moss documentation says `.moss/social/`,
> `.moss/article-map.json` or `.moss/build.nosync/article-map.json`. Those
> paths are stale; use the ones above.

## Distribution

**How a user gets a plugin: `moss plugin install <id> [<folder>]`.** It puts the plugin into the site, either from moss's plugin registry or, for a plugin moss ships, by copying it out of moss. In the app, the plugin installer and the first-publish flow install plugins too. The registry is moss's own and its catalog is fetched on every install, so a plugin you write reaches a user's site by being added to that registry, not by publishing it somewhere for users to fetch. An install keeps a copy already in the site; `moss plugin update <id> [<folder>]` takes the newer version the registry offers, keeping the files the plugin wrote beside its code.

A plugin whose manifest says `"preview": true` is unfinished: moss's plugin catalog hides it and `moss plugin install` refuses it until the user turns on **Preview features** in moss's Settings (without the app, by adding `"experimental": {"preview_features": true}` to `app-config.json` in moss's app-data folder, which the refusal names). A copy already in a site keeps running either way.

**Trying a plugin before it is in the registry.** `moss plugin check <plugin-dir>` says whether this moss would load it, and names each thing loading would refuse for any computer and folder; withdrawal and trust are checked where it runs. Copy the built plugin (its `manifest.json`, the file its `entry` names, its icon) into `<site>/.moss/plugins/<name>/`, where `<name>` is the manifest's `name`. moss runs a folder's plugins only once the folder is trusted on that computer: the app asks "Trust this folder?" the first time it opens a folder with plugins, and from the command line `--allow-plugins` on `moss build` or `moss publish` is the consent. `moss plugin install` records no trust and says so. The answer is kept outside the folder, so every computer that opens it asks once; after that, a plugin added or changed in a trusted folder runs without asking. A plugin whose `min_moss_version` is above the running moss, or one the registry withdrew, is refused whatever the answer. The settings it declares under `setup.settings` are read from `.moss/plugins/<name>/config.toml`, one `key = value` line each; those under `contributes.site_settings` live in `.moss/config.toml`, as above. `moss publish <folder> --dry-run --allow-plugins` shows what each channel would be sent without sending it.

The packages are also published to npm as `@symbiosis-lab/moss-plugin-*`, but moss does not install from npm. There is no scaffolding command: copy an existing plugin and adapt it.
