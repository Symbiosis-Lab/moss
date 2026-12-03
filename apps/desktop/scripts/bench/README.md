# rebuild-bench

Measures what a person actually feels when they save a file in a moss vault: **(number of builds that one save triggers) × (cost of each build)**. Both halves matter, and measuring either alone is how a rebuild loop hides — a 300 ms build fired nine times is not a fast rebuild.

It instruments nothing. The app already emits every phase timing, the parse-cache verdict and the carried-page count under the `[timing]`, `[incremental]` and `[phase]` log targets; this drives the real app over a real vault and reads them back.

## Safety

**Never point `--vault` at a live folder someone else edits.** The harness writes to the pages it measures, and a shared Google Drive folder syncs to its owner within seconds. It hard-refuses any path containing `.shortcut-targets-by-id`, but that guard is a backstop, not permission to try.

Use a replica. A replica must exclude, at minimum: `.moss/identity/` (site signing key), `.moss/state.toml` (carries `site_id` and `last_deployment_url` — a bench instance holding it could deploy to the live site), `.moss/deploy/`, `.moss/data/email/` (real subscriber PII), `.git`, and `Icon` + CR (a macOS resource fork git cannot represent). moss mints a fresh signing key for the replica on first run; that is expected and is not the original site's.

`--drive` and `--local` read their replicas from `MOSS_BENCH_DRIVE_VAULT` and `MOSS_BENCH_LOCAL_VAULT`: for example `MOSS_BENCH_LOCAL_VAULT=<path> node scripts/bench/rebuild-bench.mjs --local`, where `<path>` is a `cp -cR` clone of a site with `.moss/deploy`, `.moss/state.toml`, and any symlink resolving back into the source checkout removed (`find <clone> -type l` after the copy — `.moss/build.nosync/current` is exactly such a symlink and is absolute, so a naive clone leaves it pointing at the source tree's build output).

Launches go through `scripts/moss-claude.sh`, which gives every release build its own per-worktree bundle identifier. A release binary under the shipped identifier would hand its `preview <vault>` to a running `/Applications/moss.app` instead of starting.

The app runs with its window hidden, which normally drops it to the Background cadence, where rebuilds coalesce to one per 30 s and an edit plus its restore become no build. The harness launches with `MOSS_WATCH_CADENCE=live`, prints the cadence in the report header, and stops if the log shows a switch to Background.

## Usage

```
node scripts/bench/rebuild-bench.mjs --local     # off-Drive control
node scripts/bench/rebuild-bench.mjs --drive     # on-Drive replica
node scripts/bench/rebuild-bench.mjs --vault <path> --cases leaf,footer --label after-fix-1
node scripts/bench/rebuild-bench.mjs --drive --repeat 5          # more samples, less noise
node scripts/bench/rebuild-bench.mjs --list      # show discovered cases, measure nothing
node scripts/bench/rebuild-bench.mjs --compare before.json after.json   # measure nothing
node scripts/bench/rebuild-bench.mjs --vault <path> --cases touch,body-edit,frontmatter-title-edit,equation-only-edit --repeat 3
node scripts/bench/rebuild-bench.mjs --vault <path> --cases equation-heavy-cold-build,image-changed-cold-start
node scripts/bench/rebuild-bench.mjs --instrument focus-point --repeat 8   # an editing instrument, release to confirmed paint
```

Results land in `scripts/bench/results/` as JSON alongside the printed table.

## Per-save cost columns

Alongside the always-present build count and edit→preview latency, every scenario also reports:

- **process CPU seconds** — a `ps -A` snapshot walked from the app PID through every descendant (ppid tree), summed, sampled just before and just after the edit's measurement window. Descendants matter: an `ps -o cputime= -p <pid>`-only reading silently excludes ffmpeg/cwebp/image-conversion child processes the build pipeline shells out to, which is exactly the cost a heavy media edit spends most of its time on. This is the app's own CPU cost of the one save, not wall clock: a build that waits on iCloud/Drive I/O can be slow in wall time while cheap in CPU seconds, and the two questions ("did this get slower" vs "did this get more expensive") need separate numbers. **Excluded:** WebKit content-process CPU (macOS spawns those as separate XPC services reparented to launchd, not as descendants of the app PID) — the preview webview's own rendering cost is a different question from the build pipeline's.
- **files written under `.moss/`** — a marker file's mtime, set right before the edit, compared against `find <vault>/.moss -type f -newer <marker>` once the edit's seal has promoted. The seal is debounced (20 s idle, 120 s cap) and would otherwise land in whichever later sample is running, so every sample waits for its own seal, and for its revert's, before the next begins; that keeps samples comparable with a binary that sealed inline. Wall and felt time are still taken when the log goes quiet, before that wait. **of them seal** is the subset under `.moss/build.nosync/generations/`, the files the seal's materialize wrote. Counts everything under `.moss/` (build output, cache, search index, the sealed manifest itself), not only `.moss/build.nosync/` — a stage that moves cost from a rebuild into some other `.moss/` writer would be invisible to a narrower count.
- **reload fallbacks** — WARN lines matching `morph failed: … → reload fallback` in the log slice for that edit. This is `apps/desktop/app/preview/navigation-manager.ts`'s own message when the preview iframe's in-place morph fails and falls back to a full reload; the frontend's `warn()` (`apps/desktop/app/platform/log.ts`) delegates to `@tauri-apps/plugin-log` inside a running Tauri window, so it lands in the same app log file this harness already reads — no new instrumentation. Deliberately narrower than every reload-fallback cause: `morph timed out → reload fallback` is a different message and is not counted, matching the pattern this column was specified against.

The pure parsing/generation logic behind these — cputime parsing, the reload-fallback pattern, the equation fixture generator and its two mutators — lives in `lib.mjs` and is unit tested in `__tests__/lib.test.js`, separately from the OS-interaction wrappers (`ps`, `find`, `sips`) in the harness itself, which is not practical to unit test and is instead covered by a dry run (see the commit that added these columns for its output).

## Log isolation, and why a run can redo a sample

The app log file is **not per-run**. `appLogDir()` keys it only by worktree hash, so every `launch()` in this worktree — this script's own sequential scenarios, a previous invocation's smoke test, anything else run from here — appends to the same file across process launches; a "session start" line for a new PID can sit a few hundred lines below an old PID's tail. Two consequences follow, and both are guarded now rather than assumed away:

- `launch()` kills whatever `moss-claude.sh`'s own state file remembers for this worktree and waits for it to actually die BEFORE launching, because moss-claude.sh's "reuse existing session" check verifies the remembered PID is alive and owns the remembered MCP port but never checks that the remembered folder matches the vault being requested now — a stale still-alive process from a PREVIOUS run would otherwise be silently handed back, still watching the OLD vault. `launch()` also verifies its own `Preview window opened for: <vault>` line actually appears before trusting the session, and every reader of "this run's log" is scoped from `launch()`'s own returned `logFrom` offset, never from byte 0.
- Case boundaries get the same treatment for a subtler reason: a previous case's edit-then-revert can still be settling (a title edit's own FULL RENDER has taken up to 58s end to end) when the next case's window would otherwise open. `runCase` (a) waits via `quiesceOrThrow`, which retries rather than trusting a single timeout-return as "quiet", and (b) after the window closes, checks every build inside it against the case's OWN file (its trigger detail or, for a full render, its cause) — a build naming a different file means the window is contaminated, and the whole sample is discarded and redone. Redo counts appear per-case in the run output and are summed into the report and the JSON's `meta.totalRedos`; a bench run with many redos is itself a result (the machine or the vault is too active to isolate a clean window), not a number to average away.

## Edit-kind and cold scenarios

Six scenarios beyond the six auto-discovered page classes below, which measure how a rebuild's cost scales with the size of the edit:

| scenario | file | what it measures |
|---|---|---|
| `touch` | the `leaf` file | identical bytes rewritten — the cost of a save that changed nothing |
| `body-edit` | the `leaf` file | the same append-a-comment edit `leaf` always did, named explicitly |
| `frontmatter-title-edit` | the `leaf` file | only the `title:` value changes (inserted if the page had none — a missing title is valid moss content, per the field's own filename-fallback description) |
| `equation-only-edit` | a generated `bench-equation-heavy.md` (~200 display + inline equations, `nav: false`, always present — `lib.mjs`'s `genEquationHeavyMarkdown`) | one display equation's body changes, byte-identical everywhere else — the target of a per-equation math cache |
| `equation-heavy-cold-build` | the whole vault, `.moss`'s build output and caches wiped first (site configuration kept) | first-ever build of a fresh vault carrying the equation fixture — a genuinely COLD measurement, not warm-up-gated |
| `image-changed-cold-start` | one real image, re-encoded via `sips --resampleWidth <width-1>` while the app is closed | the app was already built once, one image changed on disk, then it reopened — also cold, also not warm-up-gated |

The two cold scenarios run first and share one running instance across both (wipe → cold build → close → change an image → reopen), then hand off to the same app instance for the warm scenarios — avoiding three extra `moss-claude.sh` launches (each pays a `cargo build --release` existence check even when nothing changed). Cold scenarios are measured as cold on purpose: they skip the warm-up gate entirely (a full or partial cold build finishing at all IS the thing being measured) and are reported separately, at `n=1` unless re-run, never mixed into the noise-aware median/range table the warm scenarios get.

`--resampleWidth <same width>` was tried first for the image mutation and rejected: verified by hash, `sips` treats a same-width resample as a no-op and writes the file back byte-identical, which would have silently measured a scenario where nothing had changed.

## Instruments: from the gesture, not the write

`--instrument focus-point` times the image focus point on a fresh copy of a small fixture (`writeVisualEditingFixture` in `lib.mjs`; `--vault` instead uses that folder's `index.md`, which must open with a `:::hero`). The rebuild cases start at a file write; an instrument's edit starts in the editor, so this drives the real widget through the MCP bridge and reads each hop where it happens: the editor webview (pointerup, the transaction, and through its IPC fetches the save call and each live emit), the file's mtime, the log's rebuild duration, and the shell webview (FileChanged, morph applied, the next frame, each live restyle's acknowledgement). It reports the legs (transaction, debounce, write, watcher, rebuild, morph, paint), how long the preview shows the value from before the drag, and the live leg per move. The app log stamps whole seconds, so it is used for durations only.

A window WebKit counts as hidden runs no animation frames and throttles timers, so a run with the app's windows covered reports no paint and a debounce up to 200 ms long; the report header says which it was.

## Noise

**One run of one case is a sample, not a measurement.** Every case is measured `--repeat` times (default 3) and reported as a median with its full observed range, because the range is the part that tells you whether the median means anything.

The same binary, measured twice on the same vault fifteen minutes apart, reported `generate_blocking_content` at 2.07s and then 518ms for the `listing` case: a 4x swing with nothing changed but the machine's load average.

So the harness now refuses to let a single number pose as a result:

- The table prints `median (min–max)` and a `noise` column — the largest spread across the row's three metrics. A row at ±40% is telling you it cannot resolve a 20% change.
- Above 25% noise the run prints a warning naming the threshold, because a contended machine cannot support a claim smaller than its own variance.
- `--compare A.json B.json` applies **the overlap rule**: two ranges that overlap are not different. If the slowest A is slower than the fastest B, the machine could have produced either ordering, and the difference is not evidence. Only disjoint ranges get a `FASTER`/`SLOWER` verdict, and it is reported as a lower bound (`FASTER by 300ms+`), never as a point estimate. A comparison where no case clears its own noise says so in one line instead of printing a table that invites a story.

`--compare` reads result files written before this existed, and correctly reports `no repeats — cannot judge` for them rather than pretending a one-sample file supports a verdict.

Repeats are run **round-robin**, not case-by-case: `leaf, home, …, footer` three times over, rather than `leaf` three times and then `home`. On an interactive machine load ramps during a run, and measuring one case to exhaustion before starting the next charges the entire ramp to whichever case ran last.

Two things follow for anyone using this. Run it on as quiet a machine as you can get, and quote the range, not the median, when you write the result down. If the effect you are looking for is smaller than the range, the honest report is "this harness cannot see it" — which is a result, and a cheaper one than a wrong number.

## The warm-up gate

The harness refuses to measure a vault that is not at steady state, because numbers from a vault that is not at steady state describe a cold start rather than an edit. Two conditions:

1. **A sealed manifest exists** (`.moss/build.nosync/hashes.json`), and **its seal has promoted**. The manifest is written by the detached seal+persist task, which runs only after the deferred phase (image/video conversion, asset copying) drains; since the seal was debounced, the materialize and promote follow up to 120 s later, and the harness waits for seal_phase's `promoted gen` line too.
2. **Nothing rebuilds unprovoked** for 45 s. An idle vault that keeps rebuilding is the bug this harness exists to catch, and it also ruins every number after it — a background build steals cores from the one being timed and its log lines land in the measured slice.

A warm-up failure is a **result**, not a harness bug. "No sealed manifest after 10 minutes" is the signature of the pre-seal-baseline rebuild loop: the sweep dispatches a rebuild that restarts the deferred phase before it can drain, so the seal never lands.

## Page classes

Auto-discovered, because "rebuild is fast" is only true if it holds for the common case *and* stays correct for the global one:

| case | what it exercises |
|---|---|
| `leaf` | a deep article — the common edit, and the one that should be incremental |
| `home` | the home page — a slot page, a global invalidator |
| `listing` | a folder index — moves a subtree's `page_map` shape |
| `translated` | a page under a language root |
| `image-heavy` | the most image references — exercises `event_level_image_lookup` |
| `footer` | a theme partial — *must* rebuild every page; the control that proves the incremental path did not become incorrect |

`leaf` is the deepest page and `home` the page named after the folder; set `MOSS_BENCH_LEAF` or `MOSS_BENCH_HOME` to a path relative to the vault to pick another page.

`footer` is the important one to read last. Every other case getting faster while `footer` also gets faster means something stopped rebuilding that should have.
