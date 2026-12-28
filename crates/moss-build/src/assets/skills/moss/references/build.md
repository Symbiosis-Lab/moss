# Building and checking a moss site

Read `moss guide` first: it holds the rules every task shares.

## Build and check

**Headless / agent self-check:** `moss build <folder> --serve` builds and
serves, printing the URL it bound — read that, do not assume a port. (8080 is
only the first one tried; a foreign dev server holding it means moss lands
elsewhere, and a hardcoded `localhost:8080` would audit someone else's site.)
Inspect built HTML in the folder `moss build <folder> --json` names as `output`;
the `.css` files under its `_moss/` are minified build output — use
`moss describe --css <selector>` instead of reading them.

**Check your work.** `moss build` exits 0 even when it reported problems; add `--strict` to make warnings fail the build. `--strict` fails on problems, which the author can fix in the folder; notes are advice and never fail it. A problem prints as `[WARN]` and counts; a note prints as `[NOTE]` (a dead root-relative link is one, since a proxy may serve the path; so is a file the build left out because it is still downloading from cloud storage, or a suspended process); environment, timing and cache notes log at INFO and are hidden unless `MOSS_LOG_LEVEL=info`. A build's last status line is `Built N pages (M skipped) · K problems`, plus ` · J notes` when there are any; `moss: K problems reported above` follows it only when K is not 0, and is the line to grep for. A build that finds nothing changed since the last one prints `Unchanged since the last build.` and no problems; `moss build --strict` renders every page and reports them. `moss list [--json]` is the inventory of what actually got published — url, kind, date (an event page with `start:` and no `date:` shows its start day), and the LANG column that confirms a new language tree registered; in `--json`, `translations` lists where a page's versions in other languages publish, so rows that are one piece can be grouped. Use `moss rename <old> <new>` for renames: it rewrites every `[[wikilink]]` and `[text](link)` project-wide, which hand-editing will not.

#### A site in cloud storage

A folder in Google Drive, iCloud Drive, Dropbox or OneDrive can hold files that are only in the cloud. `moss build` waits for them while they keep arriving, and exits 1 when the provider has stopped delivering, naming it and saying what to open. `moss fetch <folder>` downloads every cloud-only file in the folder and writes nothing there, so a tool that copies the folder (rsync, a backup) does not block on each file; it exits 1 the same way. It leaves moss's own cache (`.moss/cache/`) in the cloud, since a build downloads what it needs again, so exclude that from a copy.

#### Save a version before a restructure

Moving pages, rewriting the theme, or deleting sections is safer with a named snapshot first: `moss versions --save "before restructuring the nav"`. Both `--save` and `--restore` read the files currently on disk without running a build, so versions work before the site has ever been built. `moss versions [--json]` lists what's saved, newest first — every landed publish gets one automatically, `--save` adds one on demand. `moss versions <path> --restore --at <id> [--copy]` brings back one page (`--copy` writes it alongside the current file instead of overwriting it); `moss versions --restore --at <id> --yes` brings back the whole site (`--yes` is required, since it can move pages added since that version to the Trash). A restore saves its own version of the current state first, so a restore is itself undoable the same way. `<id>` is a version's id from the timeline (or an unambiguous prefix), and `--json` includes it. This history lives in `.moss/history/` inside the site folder itself, gitignored and not part of the published output — being inside the folder, it travels along with whatever sync the site already uses, the same as `.moss/config.toml`. To try a restructure on a copy instead, copy the folder without `.moss/identity/`, `.moss/data/`, `.moss/state.toml` and `.moss/build.nosync/`: the site's identity and publish record stay with the original, and `moss publish <copy> --dry-run` on the copy reports that it has no site and that a real deploy would create a new signing key and be refused until `moss env` names an environment.

**Version control.** Commit `.moss/config.toml`, `.moss/theme/`, `.moss/redirects.json` and `.moss/AGENTS.md`, and any assets or plugins folder there, with the site; moss's own `.moss/.gitignore` keeps identity, data, caches, history and build output out. A root `.gitignore` rule `.moss/*` (an older GitHub Pages deploy wrote it with `!.moss/site/`) hides those too, and `.moss/` cannot be undone by `!` lines at all: use `.moss/*` followed by a `!` line for each of those (the build prints the exact lines), and never delete the rule outright.

## Where you may write

Outside `.moss/`, paths are the author's by default; inside `.moss/`, paths are moss's by default. `moss describe --json` is the authoritative list of exceptions under `.paths`: write paths marked `author`, and leave paths marked `moss` to the command in `changed_by` (`null` for output moss regenerates). The theme, assets, templates, settings and this site's own notes for agents are authoring surfaces. Build output, version history, publish records and the site's keys belong to moss; a hand edit there is overwritten or breaks publishing.

Never hand-apply a rewrite `moss migrate` offers: run it, so it saves a version first. Never lower `min_moss_version` or `schema_version`. Never add a class to pages to make a theme rule match again.
