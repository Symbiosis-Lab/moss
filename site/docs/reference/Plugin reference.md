---
title: Plugin reference
url: plugin
uid: 8ec7c709
order: 7
description: "Manifest and hooks."
translationKey: docs-reference-plugin
builds_on: ["[[Plugins]]"]
---

The exact shape of a plugin: its folder, its manifest and the hooks moss calls. The SDK's own documentation, generated from its source, has every type and function: [moss-api reference](https://github.com/Symbiosis-Lab/moss/tree/develop/packages/moss-api/docs/api), and the [manifest guide](https://github.com/Symbiosis-Lab/moss/blob/develop/packages/moss-api/docs/plugin-manifest.md) covers contributions and settings in full.

A plugin adds what pages, settings and a theme cannot: bringing in posts from another service, publishing to other hosting, sending each post to a network moss does not know yet. It is a folder in `.moss/plugins/` with a manifest and a script; moss finds it there and calls the functions it names at the right moment of each build. A plugin that came with a folder runs only once the folder is trusted: `--allow-plugins` on the command line, or trusting the folder in the moss app. Without that, the build says the plugin is off and why.

## A minimal plugin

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

`moss build . --allow-plugins` then prints a line starting `[plugin hello] process`.

| Hook | When it runs | For |
|---|---|---|
| `process` | before each build | fetching outside data, preparing files |
| `deploy` | on publish | publishing to your own hosting; one plugin per site |
| `publish_copy`, `update_copy`, `find_copy` | after a post is live | sending a copy of each post to another network |
| `login` | when the person presses Sign in | signing in to the network a channel posts to |
| `listing` | while a folder's list of pages is drawn | a listing style of the plugin's own |

`capabilities` names what the plugin does: `process`, `deploy`, `syndicate` (the copy hooks) or `login`. `contributes.processor`, `contributes.deploy_target` and `contributes.channel` turn on the same hooks, and `listing` comes with `contributes.listing_styles`. moss calls each hook by name on the object `global_name` names.

## Writing in TypeScript

`npm install @symbiosis-lab/moss-api` gives the types and the functions a hook needs: reading and writing files in the folder, fetching from the web, a secret store, progress messages. Bundle to one file, so the global object is defined when moss runs it; `--global-name` matches `global_name` in the manifest:

```sh
esbuild src/main.ts --bundle --format=iife --global-name=MyPlugin --outfile=main.bundle.js
```

## The plugin folder

```
.moss/plugins/my-plugin/
├── manifest.json      what the plugin is and what it does
├── main.bundle.js     the script moss runs
├── config.json        the plugin's settings, when it has some
└── icon.svg           optional
```

The folder's name is the plugin's `name`. moss reads a plugin's settings from `config.json` and `config.toml` in its folder, merged, with `config.json` winning where both set a key. Only when neither file exists does it fall back to `[plugins.<name>]` in `.moss/config.toml`.

## Manifest

<!-- auto:start:manifest -->
| Field | Type | Required | Description |
|---|---|---|---|
| `name` | `string` | yes | Plugin identifier (e.g. "matters"). Must match the plugin directory name. |
| `version` | `string` | yes | Plugin version in semver format (e.g. "1.0.0"). |
| `entry` | `string` | no | Entry point JavaScript file path, relative to the plugin directory. Required unless the plugin declares only contributes.derivations (a pinned binary) or contributes.blocks (custom elements moss places) or contributes.public_data or contributes.site_settings, which need no script. |
| `capabilities` | `string[]` | no | Capability names: `process`, `deploy`, `syndicate`, `login`. |
| `description` | `string` | no | Human-readable description of what the plugin does. |
| `author` | `string` | no | Plugin author name or contact. |
| `global_name` | `string` | no | Global JavaScript variable name the plugin exports. Defaults to PascalCase(name) + "Plugin". |
| `display_name` | `string` | no | Human-readable name shown in the moss Settings UI section title (e.g. "Comments"). |
| `icon` | `string` | no | Path to the plugin icon file, relative to the plugin directory. Falls back to icon.svg / icon.png / logo.svg / logo.png. |
| `domain` | `string` | no | Primary domain for cookie access (e.g. "matters.town"). Required for plugins using cookie-based authentication. |
| `domains` | `string[]` | no | Full set of domains the plugin operates on (e.g. prod + staging). Used for scope-wide cookie clearing on force-fresh login. |
| `config` | `object` | no | Plugin-specific configuration key-value pairs (e.g. login_url, api_endpoint). Merged with .moss/config.toml at runtime. |
| `contributes` | `object` | no | Contributions (deploy targets, frontmatter fields, embed renderers, job descriptors, stack declarations, derivations, blocks, public data, site settings, identity proofs, listing styles), VS Code style. Each contribution may carry a setup block — needs (host-checked preconditions like "stack"), settings (fields moss draws, the Field vocabulary), credentials, and check (the plugin implements the check_setup hook). A stack contribution carries its own artifact pin (id, version, sources) instead of a setup block. A derivation (contributes.derivations[id]) names the file extensions it accepts, the fragments it produces, and a pinned one-shot binary that turns a file into markdown fragments an author embeds as `![[file.ext#fragment]]`. A listing style (contributes.listing_styles[id] = {label, description, content_width}) is a way of listing a folder that the plugin's `listing` export draws; authors choose it with `children_style: <id>` on the folder's home page. |
| `contributes.channel.syndication.forms` | `string[]` | no | The shapes of copy the network takes: "short" (the whole text), "thread" (parts, each a reply to the one before), "long" (the whole article) and "teaser" (title, description and link). moss takes the first that fits in that order, whatever order the list is in. |
| `contributes.channel.syndication.max_chars` | `integer` | no | The longest short post or thread part, counted as `counting` says. A post that does not fit goes in the next form that does. |
| `contributes.channel.syndication.counting` | `string` | no | How the network counts length: "graphemes" (the default), "chars", "utf16" (a JavaScript string's length) or "weighted" (Latin one, everything else two, each link `link_chars`). |
| `contributes.channel.syndication.link_chars` | `integer` | no | What every address counts as, where the network counts it so (23 on X and Mastodon). Weighted counting assumes 23. |
| `contributes.channel.syndication.images` | `object` | no | `{max, alt}`: how many pictures a short post may attach, and whether the network shows alt text, so moss sends it. |
| `contributes.channel.syndication.idempotent` | `boolean` | no | The plugin passes the job's idempotency key to its network, so a retry after an interrupted send cannot make a second copy. |
| `contributes.channel.syndication.host_setting` | `string` | no | The name of the setting holding the author's own server (a Mastodon instance), whose host the copies live on. |
| `contributes.channel.syndication.long_setting` | `string` | no | The name of the on/off setting without which the channel does not take "long", for a network whose article format only some accounts have. |
| `contributes.channel.syndication.max_article_chars` | `integer` | no | The longest article the "long" form holds, as plain text counted as `counting` says; a longer page goes as a teaser, where the channel takes one. |
| `contributes.channel.syndication.editor` | `string[]` | no | The forms whose copy opens the network's editor in the panel for the author to finish. moss opens these one after another, in the order of their ids. A copy of such a form whose page is shut before the plugin filled it or sent any request but GET and HEAD is sent again by the next publish. An older moss refuses the key: set `min_moss_version`. |
| `contributes.channel.syndication.finds_drafts` | `boolean` | no | `find_copy` asks the network for a waiting draft by its id, and answers `draft: true` beside its `handoff` where it is still one, neither published nor scheduled. moss writes into a draft in an `editor` only after this answer, or where `signals` can tell; with neither, it leaves the draft as it is. An older moss refuses the key: set `min_moss_version`. |
| `contributes.channel.syndication.signals` | `object` | no | How the network's editor page says where an article stands: `address` (the editor's, with `{id}` for the draft's id and `{host}` for the host in `host_setting`), `answers` (which of the page's own answers to read, each with `on` as "load" for a draft's opening or "publish" for the author's press, its method, its path and the JSON paths of `id`, `state` and `url`) and `states` (the network's words for draft, published and scheduled). moss reads a waiting draft before it fills it again, and leaves a published one alone; after the author's press it records the copy and goes on with the next channel. Nothing is in force until the plugin's `recordings.json` proves it can tell the cases apart. |
| `min_moss_version` | `string` | no | Minimum moss version this plugin supports (semver). The registry client checks it at install and load; older moss ignores the field. |
| `repository` | `string` | no | Source repository URL. Display and provenance only. |
| `homepage` | `string` | no | Homepage URL. Display only. |
| `requires` | `array` | no | Declared host-capability requirements, named per binary: "execute_binary:`<basename>`" grants exactly one executable (e.g. "execute_binary:git"). The bare "execute_binary" blanket is a deprecated alias that still grants every binary, with a warning per run. |
| `network.hosts` | `array` | no | Hosts the plugin's code may reach: exact, or "*.domain", each optionally ":`<port>`"; a loopback host needs its port. Without network, every request is refused. |
| `network.setting_hosts` | `array` | no | Settings whose value is an address the person typed; its host may be reached. |
| `network.site` | `boolean` | no | Allows the site's own address: [site] url, or the one seta gave it. |
<!-- auto:end:manifest -->

A deploy plugin, for example:

```json
{
  "name": "my-deploy",
  "version": "1.0.0",
  "description": "Publish to My Hosting",
  "author": "Your Name",
  "entry": "main.bundle.js",
  "capabilities": ["deploy"],
  "global_name": "MyDeployPlugin",
  "requires": ["execute_binary:rsync"]
}
```

### Settings

A plugin's settings are a `setup.settings` list on the contribution they belong to. moss draws them in the plugin's section of Settings and checks required ones before a publish. Each field has a `key` and a `type` (`string`, `number`, `boolean` or `secret`), and may add a `label`, `description`, `default`, `options`, `required`, `placeholder` and more; the manifest guide lists them all. A `secret` goes to the computer's keystore and comes back through `getSecret(key)`, never through the plugin's config or a file. The older `config_schema`, `config_labels`, `config_descriptions`, `config_options` and `config_placeholders` fields still work and are read as `settings`.

### Contributions

`contributes` declares what a plugin adds besides hooks: a deploy target, page settings the editor checks and completes (`contributes.frontmatter.fields`), a file type turned into text with no script (`contributes.derivations`), blocks, listing styles, a channel and more. Each one is described in the manifest guide.

### Permissions

A plugin runs in a sandbox. To run a program on the computer, it names each one in `requires` as `execute_binary:<name>`. A call to a program it did not name fails with an error. A bare `execute_binary` still grants every program, with a warning on each run; name the program instead.

A plugin that runs a program, as a git deploy runs `git`, names it as `"requires": ["execute_binary:git"]`.

### Signing keys

A plugin can have signing keys of its own, for an IPNS record, a Nostr event or anything a protocol signs. moss keeps the key and signs on request; the plugin never receives the private bytes.

```ts
import { getKey, signWithKey } from "@symbiosis-lab/moss-api";

const key = await getKey("ipns", "ed25519");           // created the first time
const signature = await signWithKey("ipns", recordBytes);
```

- Keys belong to the plugin: two plugins that both ask for `"ipns"` get different keys, and `listKeys()` lists only the caller's.
- They need no permission.
- moss signs exactly the bytes passed; any framing the protocol wants, such as an IPNS record's signature prefix, is added first.
- Algorithms: `ed25519` and `secp256k1-schnorr` (for Nostr).

A site's keys are in `.moss/keys` and `.moss/identity` inside the folder. git ignores them and a cloud drive copies them, so a second computer can publish the same site. The key is the site's identity for protocols where the name is the public key, so it is worth backing up.

### Providers

A plugin can be the provider of a service in two ways.

An account at a company. `contributes.account` declares the sign-in once (`kind: "key"`, with `url`, the page that makes keys, its `prefix` and `length`, and optionally `env`), and `contributes.provider` lists the parts of the site that one sign-in serves, each with the permission it `needs` and what its actions cost. The parts:

| Part | Declared as | A site turns it on with | Plugin exports |
|---|---|---|---|
| Host | `deploy_target` | `[hooks] deploy` | the `deploy` hook |
| Channels | `channel` | `[channels.<id>]` | the copy hooks |
| `newsletter` | `provider` entry | `provider` under `[channels.email]` | none |
| `analytics` | `provider` entry | `provider` and `site_id` under `[services.analytics]` | `analytics_site`, `analytics_read` |
| `address` (a domain's DNS) | `provider` entry | signing in to the account | `dns_zones`, `dns_records`, `dns_set`, `dns_delete` |

moss reads an analytics plugin's counts into `.moss/data/visits.jsonl` after each publish. A newsletter provider receives a copy of the list; the list itself stays in the folder.

A page element with settings of its own. `contributes.blocks` places the element, `contributes.site_settings` draws the settings and writes them to `[services.<plugin>]`, and `contributes.public_data` names the paths of that table the element may read in a visitor's browser, published as `/_moss/extensions/<plugin>.json`. Booking is this shape: its hosted service is called from the visitor's browser at `endpoint`. A plugin keeps its own server's address as a setting; moss fills in an address only for the one hosted service it runs (`fill`), and signs `site_settings` actions and secrets only for its own plugins.

Comments, forms and your own server take an address, not a plugin ([[Configuration]]). moss reads records back into `.moss/data/` only from the services it runs and from an analytics plugin's `analytics_read`; a plugin with code can also call `write_project_file`. It may write ordinary project files outside `.moss/`, and the one exception inside `.moss/data/` is `.moss/data/social/<plugin_id>.json` for the plugin's own id, which a build reads. Every other path under `.moss/` is refused.

### Derivations

A plugin that only turns one kind of file into text needs no script. It declares `contributes.derivations`: the file types it reads, the pieces of text it returns, and a pinned program that reads one file and prints JSON. moss runs the program once per file, in a sandbox, and keeps the answer until the file changes; authors embed the text like any file.

### Bundled plugins

The Matters plugin, chosen as **Plugin**, then **Matters** in an empty folder, opens Matters' login page; after sign-in the window waits about twenty seconds and closes. It copies published posts with their covers, pictures, and comment and like counts; drafts stay on Matters. Posts go in a folder named `文章` for Chinese, `articles` otherwise. The first copy is slow; later ones bring only what is new or changed.


## Hooks

Hooks are functions on the plugin's global object (`global_name`), each called with a context object and answering a result.

```
moss reads the folder
  → process hooks
    → moss builds the site
      → deploy hook
        → copy hooks, one call per copy
```

`login` and `listing` run outside this line: `login` when the person presses Sign in, `listing` while moss draws a folder's list of pages in a style the plugin contributes.

<!-- auto:start:hooks -->
| Hook | Arity | Context | Turned on by | Description |
|---|---|---|---|---|
| `process` | multiple | `ProcessContext` | `contributes.processor` | Pre-process source files before generation (e.g. download remote assets, transform markdown). |
| `deploy` | single | `DeployContext` | `contributes.deploy_target` | Deploy the built site to a hosting platform (e.g. GitHub Pages, Netlify). |
| `publish_copy` | multiple | `CopyJob` | `contributes.channel.syndication` | Post one copy of a post to a channel's network once its page is live (contributes.channel.syndication); returns the copy's id and address. |
| `update_copy` | multiple | `CopyJob` | `contributes.channel.syndication` | Edit a posted copy after its post's source changed; optional, absent means the network cannot edit a copy. |
| `find_copy` | multiple | `CopyJob` | `contributes.channel.syndication` | Look a copy up after a send whose outcome is unknown, or one handed off to the author; optional. Answers the copy, a `handoff` still waiting (with `draft: true` where the network called it a draft), or `absent: true`; anything else leaves it unknown, and only `absent` lets moss send again. |
| `copy_account` | multiple | `AccountQuery` | `contributes.channel.syndication` | Say which account a channel is signed in to, as `copy.account` (and `copy.name`, shown to the person), or `copy.signed_out: true` (or a refusal with cause `auth`) when its session or credential was read and holds none or the service refused it; optional. Asked once per run before a channel's copies are worked on; a copy sent from another account is left alone until that account is signed in again, and a signed-out channel's copies wait for a sign-in. A read that failed or is not available on this host is a failed call, never `signed_out`. |
| `listing` | multiple | `ListingContext` | `contributes.listing_styles` | Draw a folder's listing in a style the plugin contributes (contributes.listing_styles); runs after render, once per folder home page whose children_style names one of the plugin's styles. |
| `login` | multiple | `BaseContext` | `contributes.channel.login` | Sign the person in to a channel's account (contributes.channel.login: true) when they press Sign in, never during a build. Answers a `LoginResult`: `completed` with the account's stable `id` (and `name`, shown), which moss records as the folder's account in `.moss/state.toml`, `cancelled`, or `failed` with a `message`. A `login` that answers nothing is read from its own config, as before. |
<!-- auto:end:hooks -->

Every hook answers a `HookResult`: `success`, and optionally a `message` for the log and a `toast` for moss to show. A deploy hook adds `deployment`, a copy hook `copy`.

### process

Runs before each build. Several plugins can have one; `[hooks] process` in `.moss/config.toml` lists them. Use it to fetch outside data or prepare files. The context has:

| Field | Meaning |
|---|---|
| `project_info` | `total_files`, `homepage_file`, `folder_name`, `site_name`, `lang` |
| `config` | the plugin's settings |
| `site_config` | `.moss/config.toml` as an object, without the `[plugins]` table or anything named like a secret |
| `trigger` | why it runs: `"background"` for a build, `"onboarding_flow"` from the app's first-run cards, `"settings_manual"` from a button in Settings, `"manual_one"` for one post |

A process hook that fetches posts, comments or other outside data writes it as JSON to `.moss/data/social/<plugin>.json`, where moss's own parts and other plugins read it. `moss sync <folder>` runs the process hooks without building, and `moss build --no-plugins` runs none, so it reads no network.

### deploy

Publishes the built site. Only one plugin can have it, chosen by `[hooks] deploy`. The context adds `site_files` (every file, relative to `site_dir`), `site_dir` (a read-only folder holding exactly those files), `index_file` and the site's `domain`.

### The copy hooks

A channel copies each new post to another network: publish on your own site, then send a copy elsewhere. It declares what its network carries under `contributes.channel.syndication`, and moss decides which posts are due, shapes each copy to the network's limits, never sends one twice, and writes each copy's address back into the post's `syndicated:`. The channel exports one function per operation, each handling one copy: `publish_copy`, and optionally `update_copy` and `find_copy`. Deleting a post leaves its copies where they are.

The context is a `CopyJob`: the site's address and name, the post's address, title, language, date and tags, the form moss chose and the copy already shaped. The full contract is in the [syndication proposal](https://github.com/Symbiosis-Lab/moss/tree/develop/docs/proposals/syndication).

### copy_account and login

`copy_account` tells moss which account a channel is signed in to, so a copy stays with the account that sent it. It answers `copy.account` (and `copy.name`, shown to the person) when signed in, and `copy.signed_out: true` when it read the session and found none or the service refused it. A read that failed, or one not possible where moss runs (a webview's cookies exist only in the moss app, not in a terminal), is a failed call, never `signed_out`, so it leaves the recorded sign-in as it was.

`login` signs the person in, when they press Sign in, never during a build. The channel declares it as `contributes.channel.login: true`. It answers a `LoginResult`: `{ status: "completed", account: { id, name } }`, which moss records in `.moss/state.toml`, `{ status: "cancelled" }` or `{ status: "failed", message }`. A channel whose accounts live on many servers, as Mastodon's do, adds `account.host`.

An OAuth sign-in goes through the person's own browser. `startBrowserSignIn()` listens once on `127.0.0.1` and gives the redirect address to register; its `open(authorizeUrl)` opens the provider's page and resolves with the redirect's query. The plugin checks `state` and exchanges the code, with `crypto.subtle.digest` for the PKCE challenge. A sign-in ends after ten minutes, when the channel starts another, or at once in a terminal. A token it earns is a setting with `"type": "secret", "hidden": true`, which signing out removes.

## Where plugins run

Plugins run in QuickJS, a JavaScript engine inside moss, not in a browser and not in Node. There is no DOM, no `localStorage` and no Node built-ins; `fetch`, `URL`, `TextEncoder`, timers and part of `crypto.subtle` are there. Before adding an npm dependency, check it needs none of the missing ones: the [runtime guide](https://github.com/Symbiosis-Lab/moss/blob/develop/packages/moss-api/docs/runtime-environment.md) lists exactly what exists. `console.log`, `warn` and `error` go to moss's log.

How much of a build waits for plugins:

| Build | Plugins |
|---|---|
| `moss build`, `moss publish` | waits for the process hooks |
| the preview's first build | starts the process hooks without waiting |
| the preview's rebuilds on each save | skips the process hooks |
| `moss build --no-plugins` | runs no hooks at all |

## Testing

`@symbiosis-lab/moss-api/testing` stands in for moss in a test runner such as vitest: `setupMockTauri()` and its mock filesystem, browser and secret store let a hook run with no moss around it.

```ts
import { describe, it, expect, beforeEach } from "vitest";
import { setupMockTauri } from "@symbiosis-lab/moss-api/testing";

beforeEach(() => setupMockTauri());

describe("deploy", () => {
  it("succeeds", async () => {
    const result = await MyPlugin.deploy(context);
    expect(result.success).toBe(true);
  });
});
```
