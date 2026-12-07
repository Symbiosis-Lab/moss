# Docs tooling

## Release channels

`release-channels.json` records the release assets and install commands that
were verified for the landing's download controls. Keep unavailable targets
explicitly unavailable; update the record from the public GitHub release, npm,
and Homebrew metadata whenever a new release changes platform coverage.

## sync-reference.mjs — keep the reference docs in sync with moss

The pages under `site/docs/reference/` (CSS tokens, component classes, HTML
structure, the plugin contract, the CLI) and the frontmatter table in
`site/docs/Write/Page settings.md` are **generated from the moss binary**, not
hand-maintained. The single source of truth is `moss describe --json`; this
script fills the `<!-- auto:start:NAME -->…<!-- auto:end:NAME -->` regions of
those pages from it, so the published contract can never silently drift from the
shipped binary.

```bash
MOSS_BIN=/path/to/moss node scripts/sync-reference.mjs --check   # exit 1 if stale
MOSS_BIN=/path/to/moss node scripts/sync-reference.mjs --write   # rewrite in place
```

`MOSS_BIN` defaults to `moss` on `PATH`. Edit the source (tokens.json /
components.rs / the describe command), never the generated region.

### Region → source mapping

| Page | Regions (auto:NAME) | describe section |
|------|---------------------|------------------|
| `reference/css-tokens.md` | `tokens-<category>` | `tokens` |
| `reference/components.md` | `components` | `components` |
| `writing/frontmatter.md` | `frontmatter-<group>` | `frontmatter` |
| `reference/hooks.md` | `plugin-hooks` | `plugin_hooks` |
| `reference/manifest.md` | `manifest-fields` | `manifest_fields` |
| `reference/slots.md` | `slots` | `slots` |
| `reference/cli.md` | `cli-commands` | `cli_commands` |

## Where the check runs

`--check` runs against the CLI built from the tree being checked, in two places: the pre-push hook (`.githooks/pre-push`, with `target/debug/moss-cli` or `$MOSS_BIN`; skipped where no CLI is built) and the pull-request workflow's "Build moss-cli" job. After a change to the contract tables, the tokens or the describe command, rebuild the CLI and run `--write`:

```bash
bash scripts/build-moss-cli.sh
MOSS_BIN=target/debug/moss-cli node scripts/sync-reference.mjs --write
```

## check-sc-demos.sh

Pre-commit consistency check for the shortcode demo blocks under
`site/docs/Write/`. See [../CONTRIBUTING-DOCS.md](../CONTRIBUTING-DOCS.md).

## The docs demo (site/home/ui) — check-demo-scenes.mjs, check-docs-demo.mjs, record-scene.mjs

A documentation page can pin a real moss interface beside the text and let a reader play a short scripted scene against it, or take over at any moment — see [../docs/reference/docs-demo.md](../docs/reference/docs-demo.md) for the authoring contract and module map.

`npm run test:demo-player` is the no-browser gate: player unit tests plus `check-demo-scenes.mjs`, which walks every page's `#scene=` links against `site/home/ui/demo/scenes/*.json` and each scene's surface adapter, in seconds, before a browser is ever involved.

`check-docs-demo.mjs` is the real-browser check, in both Chromium and WebKit, against a served build; it plays every scene on every docs page, in every language:

```bash
node scripts/check-docs-demo.mjs http://127.0.0.1:PORT/
```

`record-scene.mjs` records an author's own clicks against the real framed document and writes the scene JSON a Markdown link plays back:

```bash
node scripts/record-scene.mjs my-scene
```

`check-demo-fresh.mjs` is red when the framed editor is older than `origin/develop`'s; `node packages/moss-ui/scripts/build-demo.mjs` refreshes it.

The two browser scripts launch Playwright through `landing-harness.mjs`'s `loadPlaywright()` (`PLAYWRIGHT_MODULE` to point at an existing install) and, for `record-scene.mjs`'s unscripted server mode, `resolveBaseURL()`.

## Landing animation checks

These checks are timing-sensitive and must never run while another browser-heavy job runs on the same machine; concurrent runs on 2026-09-20 produced false failures (a script moving the page under a drag, and a wheel gesture split into extra commits under load) that were not real bugs.

One command runs the whole regression net — every check below — against a single served build, printing one script/engine/pass-or-fail table:

```bash
PLAYWRIGHT_MODULE=/absolute/path/to/playwright/index.mjs node scripts/check-landing-all.mjs
```

With no argument it builds nothing itself but serves `site/.moss/build.nosync/current` on a free local port (`scripts/landing-harness.mjs`); run `target/debug/moss-cli build site` first. Every script below is also independently runnable the same way — `node scripts/check-landing-pin.mjs` with no URL serves the local build; passing a URL (`https://scratch.mosspub.com/` or another `http://localhost:PORT/`) runs the same script against a deployed site instead, including the scratch deployment used before publication. The preview bridge can change harvested HTML; in September 2026 it masked a shipping transform that corrupted a quoted `data-moss-preview` attribute and broke the watercolor renderer only after deployment — native preview remains the editing workflow, the plain artifact check verifies exactly what gets published.

The scripts reuse an installed Playwright package (`playwright` by default); no new browser dependency is required. The transition check runs Chromium and WebKit; `ENGINE=chromium` or `ENGINE=webkit` narrows a diagnosis.

`check-landing-all.mjs --landing-only` skips the three doc-theme checks (`check-docs-media.mjs`, `check-docs-footer-icon.mjs`, `check-favicon-theme.mjs`) for a faster loop while iterating on the landing page alone; the URL argument still works in either position. `LANDING_GPU=1` (read by `scripts/landing-harness.mjs`'s `launchChromium`) launches Chromium's own headless-new mode with hardware graphics on (`--enable-gpu --use-angle=metal --ignore-gpu-blocklist`) instead of its default software rasterizer, to measure whether GPU compositing changes wash timing; unset (or any value but `1`), Chromium launches exactly as it always has.

`check-landing-cold-bottom.mjs <site-url>` delays the captured UI and verifies closing-scene display before capture readiness (on desktop once the picture has followed the page there, in WebKit), reversal, and a jump during an active join on desktop and mobile. It accepts `PLAYWRIGHT_MODULE` like the other browser harnesses. Run it against plain compiled files or the scratch deployment as well as the native preview.

`check-landing-pin.mjs <site-url>` verifies the pinned visual's top and that the stage stays where it was at every scroll offset, immediately after scrolling and again after animation frames, in Chromium and WebKit. `LANDING_HTML_OVERRIDE` optionally supplies an older source document for regression verification; `check-landing-mobile.mjs` and `check-landing-readiness.mjs` take it too (`LANDING_HTML_STDIN` also works for the mobile check). Desktop scrolling is native, so its checks drive it with input a browser really handles. `check-landing-desktop-scroll.mjs` (Chromium and WebKit, pointer in the left margin) requires nothing to scroll before input, a wheel notch and PageDown or PageUp to step one scene and rest without rebound (also while the editor demo holds focus), two quick notches to advance one scene, End to rest on the close and a notch up from the footer to rest on it again, the snap to be back after a carried notch, a key step to land at once under reduced motion with the snap kept and the picture not trailing the page, and the page never to cancel a wheel event; in WebKit only it also times the wash (running within 300 ms of a notch, scene 2 whole about two seconds later, four notches ending whole on scene 4, down-then-up ending whole on the scene it left). Synthetic wheel events dispatched from inside the page cannot move a natively scrolled page, so no check uses them; the page's own scroll position, scrolled by the browser, is read instead. `check-landing-desktop-pace.mjs` (WebKit, whose headless desktop simulation runs at full rate) requires the picture to follow the page at no more than its pace, the wash to follow the picture between the two rests and be whole only on arrival, the title to dissolve as ink, a resting scene to have the screen to itself, scene 2's Publish cue to send one ring at a time from the button while nothing else in the resting scene is redrawn for nothing, scene 3's artifacts to keep running through the retakes of its print, keys to stay with an editor demo the reader has used, and the close to play its recording with the picture all the way to scene 5 without stopping. Because the page snaps to its rests, a check that must hold the page between two of them turns the snap off with a style rule.

`check-landing-wash-recovery.mjs <url>` injects failures on mobile in Chromium and WebKit — a wash frame that throws, a lost WebGL context, a next scene whose print has not been taken, a context that is lost and then restored, and a capture that fails once — and requires the shown scene to keep following the reader across that boundary and the next; a lost context must not raise the cover, and a missing print must not delay the wash past the first fifth of the copy's passage. It then reaches the close without scene 4's print, by a fling from the top and with the print taken away at scene 4's rest on a phone and on desktop, and requires scene 4 to be covered by its dissolve, the crossfade to follow, and the close's print to carry the Publish control's disc and icon, the fling counted in frames against what its crossings may take. It flings a phone into the close three quarters deep, from the top and from scene 4's rest in one frame, and requires what is on screen of scene 4's art never to go from about whole to mostly gone between two frames, the close's progress to take no fewer frames to reach the reader than the four a crossing it paces, the crossfade never to run ahead of the close's dissolve, and the close to reach the reader within a frame budget with nothing left faded. A phone that reaches the bottom on a cold load and comes back three quarters into the close before boot must not see the crossfade rise once the close begins. A close frame that throws must leave the art following the reader back to scene 3, and on desktop the Publish bridge turned back to rest exactly on the scene it began on must finish there within 10 s. Last it flings a phone through scenes 3 and 4 with no print of either, into the close, back from it, and back as scene 3 fades, and requires the art being left to stand whole for no more than two frames after the target has moved past it (or 100 ms where frames come bunched), never to go from whole to nothing between two frames at any boundary the fling crosses, and to leave nothing faded. And it flings a phone from the top to a fifth, a half and four fifths of the way through scene 3's copy, which carries the crossing from scene 3 to scene 4, and rests there 3 s, or until as many frames as its budget allows where frames come slow, and requires the art to stop changing within a frame budget on a whole scene (or a wash's cover), the scene whose half of the crossing the reader stopped in, never to return to a scene it left during the rest, and to leave nothing faded.

`check-landing-slow-network.mjs <url>` loads each language with nothing but the HTML document and requires the copy to be readable end to end and the signup to say it needs the runtime instead of offering a form that cannot submit.

`check-landing-mobile-handoff.mjs <url>` checks mobile source geometry and visibility at zero watercolor progress, then confirms gradual target reveal in Chromium and WebKit. Set `PLAYWRIGHT_MODULE` to an existing Playwright installation.

Before any deploy of the landing page, staging or production, run `node scripts/predeploy-landing.mjs`: it refuses a commit that is not on `develop` or a `site/` with uncommitted changes, then runs `check-landing-download.mjs`, which scrolls to the close by wheel and by jump on desktop and phone in Chromium and WebKit, clicks the macOS button and requires a `.dmg` download, and then requests the link itself. The link is `releases/latest/download/moss.dmg`, so it only works while the release marked Latest is the app's (`release-plz.toml` keeps the crate release from taking the badge). Added 2026-10-12, after a download button with a good link was reported dead and no check clicked it. Run it again with the staged URL as its argument after a staging deploy.

Before publishing the landing page, run `check-landing-subscription.mjs <url>` with `PLAYWRIGHT_MODULE` set. It intercepts API requests and exercises validation, focus, new and existing subscriber responses, and failure recovery in all three languages without creating subscribers. Compare the production form action with the proposed form: a successful HTTP response alone does not prove the correct subscriber list is being used. Keep an exact backup of the currently published file generation before a prebuilt deployment. Stop the native watcher before creating and freezing release output, and run browser checks against that plain frozen output.

### Download counts

The download button's clicks are intent; completed downloads are GitHub's count, kept per release asset. This prints the completed macOS downloads for each release:

```sh
gh api repos/Symbiosis-Lab/moss/releases --jq '.[] | {tag: .tag_name, dmg: ([.assets[] | select(.name == "moss.dmg") | .download_count] | add)}'
```

## render-share-cards.mjs

The landing's share cards (`site/assets/brand/share-*.png`, its `og:image` in each language) are cut from the hero by `node scripts/render-share-cards.mjs` after `target/debug/moss-cli build site`, or from a deployed site by passing its URL. Run it whenever the hero's words change, and commit the cards with the change.
