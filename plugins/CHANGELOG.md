# Changelog

All notable changes across all moss plugins are documented in this file. Per-plugin notes are tagged with the plugin name.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Changed

- `[github]` `1.6.6`: publishing no longer shortens the history of your own git repository. If your site's folder is a git repository whose `origin` is the GitHub repository you publish to, earlier versions cut its history on your computer. To bring it back, run `git fetch --unshallow origin` once in the folder. See [github/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/github/CHANGELOG.md).
- `[github]` `1.6.5`: publishing sends only your built site. The plugin no longer pushes your folder's own files to the repository's `main` branch; files an earlier version pushed there stay until you delete them. See [github/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/github/CHANGELOG.md).
- `[matters]` `1.8.0`: the plugin no longer imports articles, drafts or pictures from Matters, and its tab drops the Auto-Import setting, the last-synced line and the list of pictures that failed to download. Pages imported before stay as ordinary pages. Comments on the Matters copies still come back. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[douban]` `[linkedin]` `[substack]` `[x]` `[xiaohongshu]` The unfinished plugins that pulled posts from these platforms into the folder are removed. moss only sends posts out; LinkedIn and X are covered by the registry's channel plugins.
- `[github]` `1.6.3`: publishing to GitHub Pages works again. Since moss 0.15.1 keeps the built site in `.moss/build.nosync/`, the plugin looked for it in the old place and every publish stopped with "Cannot locate current generation".
- `[onionpress]` `0.4.2`: publishing to OnionPress works again; every publish had stopped with "Could not package the built site" for the same reason.
- `[github]` `[onionpress]` Pages marked `draft: true` are no longer published. moss builds drafts for the preview and leaves them off the files it hands a deploy plugin; both plugins published the whole build instead.
- `[github]` The copy of a site's source pushed to the repository's `main` branch leaves out pages marked `draft: true`. On Windows, publishing stops at once with a plain message instead of failing part-way; Windows support arrives in the next moss update.
- `[host]` The launcher window now lists every site moss has opened on this Mac, newest first, each with where it lives and when it was last opened. A renamed or moved site is still found, and one that is gone stays listed with Locate… instead of vanishing. A folder or a Markdown file dropped anywhere on the window opens as a site, becomes one, or opens on its own, and the window says which before you let go. New from starter… names the folder in a save panel and opens the starter picker on it. File > Open Recent reads the same list.
- `[host]` Adding or removing a built-in plugin channel now closes the install progress ring when the build finishes, instead of leaving it at its last percentage until a timeout.
- `[host]` Opening a site whose design needs a newer moss now checks for an update straight away and offers it, and says so when no published release meets the site.
- `[host]` Opening or building a site no longer rewrites its `.moss/config.toml`, so a newer moss that only looked at a shared site no longer leaves a config an older moss refuses to publish.
- `[host]` A bug hit while saving or editing a page, rebuilding the preview or opening a site now fails only that action, with the error logged (and reported, if you allow crash reports), instead of quitting moss.
- `[map-layers]` `0.1.0`: a new plugin that downloads the historical map scans a site's map layer needs into the site's own folder, so the map keeps working offline. It fetches only the part of each scan the layer's area needs, at the detail the layer's highest zoom shows, and skips scans it already has. See [map-layers/CHANGELOG.md](./map-layers/CHANGELOG.md).
- `[host]` A template can now belong to a folder, and every page made from it lands there, whichever page or folder is selected. "Save as Template…" on a page inside `work/` remembers that folder, the create menu shows it ("Production — in work"), and "Folder…" under Manage Templates changes or clears it. In a folder that exactly one template belongs to, ⌘N and + make a page from that template, with "Blank page" in the menu for the rare other case. On a site with more than one language, the menu also offers a "<language> version of this page" that makes the matching page in the other language's folder, starts it from that language's template, copies the dates and pictures across, and links the two pages. The same works from the command line with `moss new`.
- `[host]` Dropping an image, video, audio file, PDF, web page or 3D model into the editor, from the file tree or from Finder, now writes standard Markdown, `![](../assets/photo.jpg)`: the path from the page to the file, which any Markdown editor can follow, instead of `![[photo.jpg]]`, which only moss and Obsidian understand. Pasting a screenshot, picking a file with the Media button and typing `/img` write the same form. A space or another character that would break the link is written as `%20` and the like; names in other scripts stay as they are. Pages, tables, notebooks and folders are inserted the same way (`![](journal/)` for a folder), and the build shows them inside the page exactly as `![[name]]` does.
- `[host]` Comments can be listed, hidden and unhidden from the command line with `moss comments`, and a hide made in the app and one made from the command line at the same moment can no longer collide.
- `[onionpress]` Publishing reports each step once instead of repeating the same line every ten seconds — moss counts the upload itself as activity now. See [onionpress/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/onionpress/CHANGELOG.md).
- `[github]` `1.6.0`: signing in to GitHub happens when you click Publish, in moss's own window, instead of halfway through a publish behind a progress bar that said it was working. See [github/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/github/CHANGELOG.md).
- `[host]` When a publish stops to ask you something, the progress panel opens even if you had minimized it. A job that was already running when it turned into a question left the question sitting in a collapsed panel, so the publish looked stalled.
- `[host]` The Host row names the destination rather than the plugin's id — "GitHub Pages" where it used to read "github", and whatever a plugin calls its own target.
- `[host]` The first time you publish to a new host, moss shows you every address it went live at — a gateway link to open, a content hash to copy. After that publishing is quiet again: the completion toast carries the same two, plus one click to the full list.
- `[host]` The deploy tab now lists every way to reach your published site — a gateway URL to open, a content hash to copy — for as long as the site is published. A plugin that publishes to more than one address could only say so in the toast at the end of a publish, so the moment you dismissed it the addresses were gone.
- `[host]` Every installed plugin now has its own settings page, listed in Settings under the plugin's own name. Which plugins got one used to depend on which hook they happened to implement, so a plugin you publish through could have settings you had no way to reach. The deploy tab links straight to the page for whichever host publishes this site.
- `[host]` A plugin can declare a setting as a choice between named values, and moss renders a dropdown instead of a text box. The IPFS plugin's provider was free text, where a typo and a provider moss has never heard of looked exactly the same — to you and to the plugin.
- `[host]` Plugin settings now draw as labelled rows with the same rounded controls as the rest of Settings. Every setting gets a description underneath it, and related settings sit under a heading, so a plugin's settings tab no longer looks like a different, older app.
- `[host]` A deploy plugin can now say why it cannot publish yet, and offer to fix it. When the target declares a setup check, the Publish click asks the plugin, and anything it reports — a daemon that isn't running, an account that isn't linked — opens in moss's own window with the plugin's own buttons. Clicking one asks the plugin again, so the window follows the work instead of sending you elsewhere and back. An action that keeps something running after moss quits says so before you click it, not after.
- `[host]` Publishing to a target that needs a credential now asks for it, in moss's own window, before the build starts — and publishes as soon as you save. Nothing to hunt for in settings first, and nothing typed into a window a plugin drew. When the credential is already stored, the check costs nothing and you see no window at all.
- `[host]` A deploy plugin can declare what it needs before it can publish: `contributes.deploy_target.setup` lists the credentials moss should collect (with a label and a link to where the user gets one), and a `when` clause picks between them when the answer depends on the user's own settings — a plugin supporting two providers needs one provider's token, not both. moss reads this without running the plugin, so a publish that is already set up costs nothing.
- `[host]` A plugin can declare a `secret` field in its `config_schema`. moss renders it as a credential field on the settings page — stored or not, replace or remove, never the value — and keeps what the user types in moss's own credential store rather than `config.toml`. That file lives in the site folder, which for many people is a synced or shared folder, so a token written there travels further than the user meant. Plugins read theirs with `getSecret()` and can tell moss a token has stopped working with `rejectSecret()`.
- `[host]` Publishing through a plugin now stops on a missing image, the way publishing to moss's own hosting already did. A site whose page points at a file that isn't there could still go live through a plugin — the check that refuses it only ran in the window, not in the publish itself.
- `[host]` A plugin's panel is named after the plugin. Every plugin panel was titled "Local" — the word came from an internal address, not from anything the plugin said — and the last panel's title could stay on the window after it closed. The panel now carries the plugin's own name, and the strip clears when the panel does.
- `[host]` Cancelling a plugin's login page no longer strands you on an empty panel. The "return to editor" step plugins call after closing a login had been unreachable since the current plugin engine became the default; it works again.
- `[matters]` `1.5.6`: images imported from Matters are written into your articles as standard Markdown, `![](../assets/photo.jpg)`, which any Markdown editor can follow, instead of `![[photo.jpg]]`. Articles already imported keep the form they have. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[matters]` `1.4.13`: syndicating no longer rewrites articles that were already recorded (a no-op rewrite re-serialized hand-written frontmatter, grew a stray blank line each time, and triggered a site rebuild), and comments saved into the site's social data now name their source. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[host]` A long step inside a publish no longer cancels it. When a plugin asked moss to do something slow on its behalf — pushing a repository, uploading a large site — moss counted the quiet as the plugin having hung and stopped it after a minute, even though the work was going fine. Time moss spends on the plugin's own request now counts as progress, as does time a plugin spends waiting on an answer from you — and once you answer, the publish is back under the same one-minute rule, so a step that hangs after the question still stops.
- `[host]` The progress panel stays shut when you shut it. Every status message a plugin sent during a publish re-opened the panel, so it could not be collapsed for the length of one — and plugins report progress constantly. It now opens when something new starts, not on every update to something already running.
- `[host]` A plugin that stores no cookies is told so. `set_plugin_cookie` with an empty list quietly did nothing and reported success, so a plugin asking moss to forget a credential kept it — the revoked token came back every session. moss now refuses the call and names `clearPluginCookies()`, the verb that removes them.
- `[host]` Plugin settings now reach the hooks that need them. A deploy plugin was handed an empty settings map on every publish, so nothing you configured for it applied and the plugin author's own declared defaults never arrived either; syndication channels had the same gap. Settings you have already saved take effect on the next publish with no action needed.
- `[onionpress]` moss now starts and watches the OnionPress stack only while a site hosted on it is open in moss. Launching moss on its own no longer brings the stack up, and opening a site hosted on OnionPress brings it up right away; a published site whose folder is closed is left to the stack's own watchdog and menu bar app. The change is in moss, not the plugin. See [onionpress/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/onionpress/CHANGELOG.md).
- `[onionpress]` `0.4.0`: publishing a large site no longer runs the machine out of memory — the
  upload streams from disk instead of being held in memory twice over, when the receiver is new
  enough to accept it. The plugin also stops raising its own status toasts (moss now describes
  every channel's publish in one voice), and a fresh install pins a stack that can actually
  accept a site of real size. See [onionpress/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/onionpress/CHANGELOG.md).
- `[matters]` `1.4.12`: the plugin now marks itself as a preview in its manifest, so moss offers
  it only to users who have turned on preview features. An already-installed copy stays listed and
  fully functional. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[github]` `1.5.3`: the plugin now marks itself as a preview in its manifest. It shows up in
  moss's plugin catalog for users who have turned on preview features — previously it was hidden
  from everyone by a list inside moss itself. See [github/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/github/CHANGELOG.md).
- `[onionpress]` `0.3.1`: the plugin's preview status and companion-stack requirement now travel
  with it into the plugin registry; 0.3.0 was cut from a snapshot that predated both declarations.
  See [onionpress/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/onionpress/CHANGELOG.md).
- `[matters]` `1.4.11`: no behaviour change — moss's heading permalink became an empty link with the `#` drawn in CSS, and the plugin's anchor stripping already removed the whole link, so a syndicated heading reads the same before and after. Recorded, and pinned by tests, because the thing it depends on moved. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[onionpress]` `0.3.0`: publishing now tells you whether your site is live, instead of guessing when
  it will be. The old message promised the address would resolve "within a minute"; when it
  didn't, moss said so anyway. See [onionpress/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/onionpress/CHANGELOG.md).
- `[onionpress]` `0.3.0`: on a first publish, the "Published to your onion site" toast no longer
  duplicates the publish window that is already showing the address. Later publishes still
  toast as before. See [onionpress/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/onionpress/CHANGELOG.md).
- `[matters]` `1.4.8`: equations survive syndication — multi-line display math keeps its line structure (hoisted into `<pre><code>`, the only whitespace-preserving container Matters keeps) and a LaTeX `%` comment no longer swallows the rest of the formula. Also fixes the paragraph-shape mismatch that had silently disabled the image, audio and display-math hoists in production. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[matters]` `1.4.7`: renamed collection folders are no longer re-created on every sync — collections now carry identity (known-id gate from plugin config, `syndicated:` collection-URL marker on new collection files, member-location placement for new articles); `parseFrontmatter` now reads moss-normalized (serde_yaml) frontmatter so stamped files keep their `syndicated:` identity. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[matters]` `1.4.4`: permanently-dead image downloads (403/404/410) are memoized to `failed-media.json`; future builds skip them without a network attempt. Unavailable images surface in Matters settings instead of as repetitive advisory toasts. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[matters]` `1.4.1`+ — local-first comments (`uid` contract, Artalk integration, tombstone reconcile), social data to `.moss/data/social/`, stranded-comment recovery, session-expiry/auth-routing hardening; quieter, recoverable login (cancel/fail returns to the editor) and homepage title from the vault folder name; plus a **standalone, reopenable login** (new `login` capability — connect from Settings or an unlogged preview without importing, auto-open-once with a dismiss latch, faster first cookie check, locale-aware success toast). See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[github]` `1.5.1`: deploy from the active build generation (`.moss/build/current` → `.moss/build/generations/<id>/`) instead of the now-permanently-empty `.moss/build/site/`; the generated GitHub Actions workflow uploads from `.moss/build/current`. Plus a README / public-mirror docs refresh. See [github/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/github/CHANGELOG.md).

## 2026-06-11

**matters** bumped to `1.4.0`. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md) for full notes.
- `[matters]` Local-first comments: uid contract, Artalk server integration, tombstone reconcile.
- `[matters]` Social data written to `.moss/data/social/`; stranded-comment recovery.

## 2026-06-04

**matters** bumped to `1.2.0`. See [matters/CHANGELOG.md](https://github.com/Symbiosis-Lab/moss-registry/blob/main/plugins/matters/CHANGELOG.md).
- `[matters]` Session-expiry handling: JWT decode, tri-state session, dead-token filter, trigger-aware auth routing.

## 2026-05-30

**matters** bumped to `1.1.2`.
- `[matters]` Reconcile manifest after QuickJS runtime upgrade.

## 2026-05-29 — Open-source release (npm publication pending)

All active plugins moved to the `Symbiosis-Lab/moss-plugins` public mirror and integrated into
the monorepo CI. npm publishing is manual (via `changesets-release` workflow dispatch) and
has not yet been triggered; see individual plugin CHANGELOGs for version history.

- `[github]` `@symbiosis-lab/moss-plugin-github@1.5.0` — deploy fixes, CI integration.
- `[matters]` `@symbiosis-lab/moss-plugin-matters@1.1.1` — rebuild fix, language-aware article folder.
- `[douban]` `@symbiosis-lab/moss-plugin-douban@0.1.0` — initial WIP release, moved to `WIP/`.
- `[linkedin]` `@symbiosis-lab/moss-plugin-linkedin@0.1.0` — initial WIP release, moved to `WIP/`.
- `[substack]` `@symbiosis-lab/moss-plugin-substack@0.1.0` — initial WIP release, moved to `WIP/`.
- `[x]` `@symbiosis-lab/moss-plugin-x@0.1.0` — initial WIP release, moved to `WIP/`.
- `[xiaohongshu]` `@symbiosis-lab/moss-plugin-xiaohongshu@0.1.0` — initial WIP release, moved to `WIP/`.
