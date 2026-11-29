---
title: Plugin reference
url: plugin
uid: 8ec7c709
weight: 30
description: "Manifest and hooks."
translationKey: docs-reference-plugin
---

## Manifest

### Directory structure

```
.moss/plugins/my-plugin/
├── manifest.json      Plugin metadata and config
├── main.bundle.js     Built JavaScript entry point
├── config.json        Runtime config (overrides defaults)
└── icon.svg           Plugin icon (optional)
```

Each plugin lives in `.moss/plugins/<name>/` inside the project.

### Manifest fields

<!-- auto:start:manifest -->
| Field | Type | Required | Description |
|---|---|---|---|
| `name` | `string` | yes | Plugin identifier (e.g. "matters"). Must match the plugin directory name. |
| `version` | `string` | yes | Plugin version in semver format (e.g. "1.0.0"). |
| `entry` | `string` | no | Entry point JavaScript file path, relative to the plugin directory. Required unless the plugin declares only contributes.derivations (a pinned binary) or contributes.blocks (custom elements moss places) or contributes.public_data or contributes.site_settings, which need no script. |
| `capabilities` | `string[]` | no | Hook names this plugin implements (e.g. ["process", "syndicate"]). Each must be a valid hook name. An empty or omitted capabilities field is valid (plugin implements no hooks). |
| `description` | `string` | no | Human-readable description of what the plugin does. |
| `author` | `string` | no | Plugin author name or contact. |
| `global_name` | `string` | no | Global JavaScript variable name the plugin exports. Defaults to PascalCase(name) + "Plugin". |
| `display_name` | `string` | no | Human-readable name shown in the moss Settings UI section title (e.g. "Comments"). |
| `icon` | `string` | no | Path to the plugin icon file, relative to the plugin directory. Falls back to icon.svg / icon.png / logo.svg / logo.png. |
| `domain` | `string` | no | Primary domain for cookie access (e.g. "matters.town"). Required for plugins using cookie-based authentication. |
| `domains` | `string[]` | no | Full set of domains the plugin operates on (e.g. prod + staging). Used for scope-wide cookie clearing on force-fresh login. |
| `config` | `object` | no | Plugin-specific configuration key-value pairs (e.g. login_url, api_endpoint). Merged with .moss/config.toml at runtime. |
| `config_schema` | `object` | no | Legacy alias: field name -> type string, folded at parse into the contribution's setup.settings[]. New manifests declare settings[] directly. |
| `config_labels` | `object` | no | Legacy alias: field name -> label, folded into settings[].label. A dotted "<field>.<value>" key labels one enum option. |
| `config_descriptions` | `object` | no | Legacy alias: field name -> help text, folded into settings[].description. |
| `config_options` | `object` | no | Legacy alias: field name -> allowed values, folded into settings[].options on a string field. |
| `config_placeholders` | `object` | no | Legacy alias: field name -> placeholder text, folded into settings[].placeholder. |
| `contributes` | `object` | no | Contributions (deploy targets, frontmatter fields, embed renderers, job descriptors, stack declarations, derivations, blocks, public data, site settings, identity proofs, listing styles), VS Code style. Each contribution may carry a setup block — needs (host-checked preconditions like "stack"), settings (fields moss draws, the Field vocabulary), credentials, and check (the plugin implements the check_setup hook). A stack contribution carries its own artifact pin (id, version, sources) instead of a setup block. A derivation (contributes.derivations[id]) names the file extensions it accepts, the fragments it produces, and a pinned one-shot binary that turns a file into markdown fragments an author embeds as ![[file.ext#fragment]]. A listing style (contributes.listing_styles[id] = {label, description, content_width}) is a way of listing a folder that the plugin's `listing` export draws; authors choose it with `children_style: <id>` on the folder's home page. |
| `min_moss_version` | `string` | no | Minimum moss version this plugin supports (semver). The registry client checks it at install and load; older moss ignores the field. |
| `repository` | `string` | no | Source repository URL. Display and provenance only. |
| `homepage` | `string` | no | Homepage URL. Display only. |
| `requires_stack` | `boolean` | no | Legacy alias: parses as needs: ["stack"] on every contribution. New manifests declare the need inside the contribution's setup block. |
| `requires` | `array` | no | Declared host-capability requirements, named per binary: "execute_binary:<basename>" grants exactly one executable (e.g. "execute_binary:git"). The bare "execute_binary" blanket is a deprecated alias that still grants every binary, with a warning per run. |
<!-- auto:end:manifest -->

### Example manifest

```json
{
  "name": "my-deploy",
  "version": "1.0.0",
  "description": "Deploy to My Hosting",
  "author": "Your Name",
  "entry": "main.bundle.js",
  "capabilities": ["deploy"],
  "global_name": "MyDeployPlugin",
  "domain": "myhost.example",
  "icon": "icon.svg",
  "config": {
    "auto_deploy": false,
    "region": "us-east"
  },
  "config_schema": {
    "auto_deploy": "boolean",
    "region": "string"
  },
  "config_labels": {
    "auto_deploy": "Auto Deploy",
    "region": "Server Region"
  },
  "config_descriptions": {
    "auto_deploy": "Automatically deploy after each build",
    "region": "Hosting region for your site"
  }
}
```

### Configuration

#### Defaults and schema

`config` sets default values. `config_schema` declares the type of each field (`"boolean"`, `"number"`, `"string"`). moss generates a settings UI from these fields automatically.

| Manifest field | Purpose |
|---------------|---------|
| `config` | Default values |
| `config_schema` | Field types for UI generation |
| `config_labels` | Display labels in settings |
| `config_descriptions` | Help text in settings |
| `config_placeholders` | Placeholder text for inputs |

#### Config resolution

Plugin configuration is resolved in priority order:

1. `.moss/plugins/<name>/config.json` (highest priority)
2. `.moss/plugins/<name>/config.toml`
3. `.moss/config.toml` `[plugins.<name>]` section (lowest)

#### Config verification

`config_verify` probes an endpoint after the user saves config:

```json
"config_verify": {
  "api_key": {
    "probe": "https://api.example.com/verify/{value}",
    "expect": "ok"
  }
}
```

The `value` placeholder in the probe URL is replaced with the user's input. moss probes the URL and checks the response.

### Schema contributions

Plugins can add frontmatter fields via `contributes.frontmatter.fields`:

```json
"contributes": {
  "frontmatter": {
    "fields": {
      "syndicated_url": {
        "type": "string",
        "description": "URL where this article was syndicated"
      }
    }
  }
}
```

Contributed fields are merged into the active schema at runtime and appear in the moss editor.

### moss-api SDK

The `@symbiosis-lab/moss-api` package provides types and utilities for plugin development:

```sh
npm install @symbiosis-lab/moss-api
```

#### Types

| Export | Description |
|--------|-------------|
| `DeployContext` | Passed to deploy hooks |
| `HookResult` | Return type for all hooks |
| `PluginManifest` | Manifest shape |

#### Utilities

| Export | Description |
|--------|-------------|
| `reportProgress` | Show progress message in the UI |
| `reportError` | Report a non-fatal error |
| `log` / `warn` / `error` | Structured logging |

#### Browser

| Export | Description |
|--------|-------------|
| `openBrowser` | Open a URL in the system browser |
| `closeBrowser` | Close a previously opened browser tab |

### Building

Bundle with esbuild as an IIFE:

```sh
esbuild src/main.ts --bundle --format=iife --global-name=MyPlugin --outfile=dist/main.bundle.js
```

### Testing

Use vitest with the mock Tauri setup from `moss-api`:

```typescript
import { describe, it, expect } from 'vitest';

describe('deploy', () => {
  it('returns success', async () => {
    const result = await MyPlugin.deploy(mockContext);
    expect(result.success).toBe(true);
  });
});
```

```sh
npx vitest run
```

## Hooks

### Build pipeline

When moss compiles a site, it runs through these stages in order:

```
Scan folder
  → process hooks (pre-generation)
    → moss builds HTML (no plugin hook)
      → deploy hook (push to hosting)
        → copy hooks (a copy of each new post on other networks)
```

`login` runs outside this pipeline: moss invokes it once, via `connect_account`, when the user starts a connection flow — not on every build.

Plugins attach to stages by declaring **capabilities** in their manifest.

### Hook reference

<!-- auto:start:hooks -->
| Hook | Arity | Context | Description |
|---|---|---|---|
| `process` | multiple | `ProcessContext` | Pre-process source files before generation (e.g. download remote assets, transform markdown). |
| `deploy` | single | `DeployContext` | Deploy the built site to a hosting platform (e.g. GitHub Pages, Netlify). |
| `publish_copy` | multiple | `CopyJob` | Post one copy of a post to a channel's network once its page is live (contributes.channel.syndication); returns the copy's id and address. |
| `update_copy` | multiple | `CopyJob` | Edit a posted copy after its post's source changed; optional, absent means the network cannot edit a copy. |
| `find_copy` | multiple | `CopyJob` | Look a copy up after a send whose outcome is unknown, or one handed off to the author; optional. Answers the copy, a `handoff` still waiting, or `absent: true`; anything else leaves it unknown, and only `absent` lets moss send again. |
| `copy_account` | multiple | `AccountQuery` | Say which account a channel is signed in to, as `copy.account` (and `copy.name`, shown to the person), or `copy.signed_out: true` (or a refusal with cause `auth`) when its session or credential was read and holds none or the service refused it; optional. Asked once per run before a channel's copies are worked on; a copy sent from another account is left alone until that account is signed in again, and a signed-out channel's copies wait for a sign-in. A read that failed or is not available on this host is a failed call, never `signed_out`. |
| `listing` | multiple | `ListingContext` | Draw a folder's listing in a style the plugin contributes (contributes.listing_styles); runs after render, once per folder home page whose children_style names one of the plugin's styles. |
| `login` | multiple | `BaseContext` | Sign the person in to a channel's account (contributes.channel.login: true) when they press Sign in, never during a build. Answers a `LoginResult`: `completed` with the account's stable `id` (and `name`, shown), which moss records as the folder's account in `.moss/state.toml`, `cancelled`, or `failed` with a `message`. A `login` that answers nothing is read from its own config, as before. |
<!-- auto:end:hooks -->

### process

Runs before HTML generation. Multiple plugins can have this capability.

Use for: fetching external data, transforming source files, pre-processing content.

**Context passed to the hook:**

| Field | Type | Description |
|-------|------|-------------|
| `project_path` | string | Absolute path to the project folder |
| `moss_dir` | string | Path to `.moss/` directory |
| `project_info` | object | `total_files`, `homepage_file`, `site_name`, `lang` |
| `config` | object | Plugin configuration values |

**Data contract:** A process hook that fetches external data writes JSON to `.moss/data/social/<plugin>.json`. The build core does not read this file; moss's native slot-filling and other plugins consume it.

The generated source-to-output map (paths plus uids) is `article-map.json` in the build output's root, the folder above the `output` path `moss build --json` prints.

### deploy

Pushes the compiled site to a hosting platform. **Only one plugin** can have this capability.

Use for: GitHub Pages, Netlify, or custom hosting.

**Context:** Includes `site_files` (all compiled output), `deployment` info, and `domain`.

### The copy hooks

A channel posts a copy of each new post to another network (POSSE: publish on your own site, syndicate elsewhere). It declares what its network carries under `contributes.channel.syndication`, and moss decides which posts are due, shapes each copy to the network's limits, never posts one twice, and writes each copy's address back into the post's `syndicated:`. The channel exports one function per operation, each handling exactly one copy: `publish_copy`, and optionally `update_copy` and `find_copy`. Deleting a post leaves its copies where they are. A channel that exports `copy_account` keeps each copy with the account it was sent from.

Use for: cross-posting to Bluesky, Mastodon, Matters.town, LinkedIn, X; a hand-off for a network with no posting API.

**Context:** a `CopyJob`: the site's address and name, the post's address, title, language, date and tags, the form moss chose, and the copy already shaped (a long article also as plain text). The full contract is in the [syndication design](https://github.com/Symbiosis-Lab/moss/tree/develop/docs/proposals/syndication).

### login

Signs the person in to a channel's account (e.g. Matters). Not a build-pipeline stage: moss calls it once via `connect_account` when the person starts a sign-in, from the channel's settings or the prompt on a folder with no signed-in account, not on every build. The channel declares it as `contributes.channel.login: true`.

How it is known that a channel is signed in: its `copy_account` answer. `copy.account` (with `copy.name`, shown to the person) means signed in; `copy.signed_out: true` means its session or credential was read and holds none, or the service refused authentication; a refusal with `copy.refused.cause: "auth"` means the same. A read that failed, or that is not available where moss runs (the webview's cookies exist only in the desktop app, not in a terminal), is `success: false` with any other cause, never `signed_out` or `auth`, so it leaves the recorded sign-in as it was. moss records each definite answer per channel on this computer, outside the site folder.

An OAuth channel signs in through the person's default browser, where they are usually signed in already: `startBrowserSignIn()` from `@symbiosis-lab/moss-api` listens once on `127.0.0.1` and gives the redirect address to register, and its `open(authorizeUrl)` opens the provider's page and resolves with the redirect's query. The plugin checks `state` and exchanges the code; `crypto.subtle.digest` makes the PKCE challenge. moss opens only `https` addresses (and `http` to a loopback address) in the browser. A sign-in ends after ten minutes, when the channel starts another, or in a terminal at once ("Sign in from the moss app"). The browser does not tell moss when its tab closes, so a press on Sign in while one waits in the browser ends that `login` run and starts a new one, whose `open` opens a new page; the old `open` rejects with `SignInCancelled`. A second press while the sign-in is still on a page moss shows joins it instead. A token the sign-in earns is a setting with `"type": "secret", "hidden": true`, which signing out removes.

`login` answers a `LoginResult`: `{ status: "completed", account: { id, name } }`, `{ status: "cancelled" }` or `{ status: "failed", message }`. A channel whose accounts live on many servers, as Mastodon's do, asks which server inside its own sign-in page and adds `account.host`, the account's server: moss records it with the account and takes a `syndicated:` address on that host as the channel's copy.

Use for: authenticating with a remote platform before `process` or a copy hook can act on the user's behalf.

**Context:** `BaseContext` — `project_info` and the plugin's resolved `config`.

### Plugin runtime

Plugins run in the Tauri webview. The lifecycle:

1. Rust backend sends plugin code and manifest.
2. Plugin code is injected as a `<script>` tag.
3. Plugin creates a global object (e.g., `window.MattersPlugin`).
4. moss calls `onload({ project_path, config })` if defined.
5. Hooks are called with their respective contexts.
6. Results are sent back to the Rust backend.

`console.log`, `console.warn`, and `console.error` from plugins are forwarded to the moss terminal.

### Plugin modes

How plugins run depends on the compilation mode:

| Mode | Behavior |
|------|----------|
| **Blocking** | `moss compile`: waits for process hooks to complete |
| **NonBlocking** | Preview mode: fires process hooks but doesn't wait |
| **SlotsOnly** | Watch rebuilds: skips `process` hooks, renders native template slots only |
| **Skip** | `--no-plugins`: bypasses all plugin hooks |
