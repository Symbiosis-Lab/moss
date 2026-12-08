# Agent instructions for this repository

Read [ARCHITECTURE.md](../ARCHITECTURE.md) before creating or moving any file — it names what each crate owns, what it must never depend on, and where new code belongs. A relocation is never scheduled for its own sake.

## This repository is public

This is moss: the engine and the command line (`moss-core`, `moss-build`, `moss-cli`), the desktop app (`moss-desktop`, `moss-server`, `apps/desktop`) and `packages/`, MIT-licensed. Everything committed here is visible to the world. Before writing anything (code, comments, commit messages, docs):

- No paths from outside this repository, and no names of other repositories.
- No internal ADR ids or design-doc paths (`docs/decisions/…`, `docs/archive/…`) — they live in a private repository and a stranger can't open them. Keep the claim and reword it to stand on its own. `25dc7f1f` removed about 560 of these, and a change prepared the same day re-added two from text it had copied before that commit.
- No client, site, or person names.
- No internal issue/tracker numbers — they resolve against the wrong tracker for a stranger reading this repo, or don't resolve at all.
- No vocabulary from the private work process: plan stage or task labels ("Stage 3", "Task A5"), the names of review passes ("the thermo review"), "the design doc", or the filenames of private documents (even a bare name like `proving-a-change.md`). Say the technical reason itself. In one batch on 2026-09-29, four of seven commits leaked terms like these after the bullets above had been read, because none of those bullets names them.
- No AI attribution in commits or generated text.

`node scripts/check-public-comments.mjs` enforces the label and ticket-id patterns (plan stage and task labels, `LOG-` ticket ids, ADR ids, `NORTH-STAR`, report references) in Rust and TypeScript comments, in the describe-facing `description:` strings, and in every line of ARCHITECTURE.md and the ratchet baseline; the pre-commit hook and the PR workflow run it, so say the technical reason instead of the label.

## Rust conventions

- Never create `foo/mod.rs`. This tree uses the sibling-file pattern only (`foo.rs` + `foo/bar.rs`). Confirm before assuming otherwise: `find crates -name mod.rs` must be empty.
- Never run `rustfmt` or `cargo fmt` on an existing file. The tree isn't fmt-clean and nothing gates it, so reformatting one file for a small fix produces a diff many times the size of the actual change. Match the surrounding style by hand. `rustfmt` is fine on a brand-new file only.

## Testing

On a branch, test the crate you touched, narrowed to what you changed: `cargo test -p <crate> --lib <filter>`, plus the integration tests that cover it (`--test <name>`). The full `cargo test --workspace`, run from the repo root, is the landing gate; it builds every crate's test binaries and needs tens of gigabytes of disk. A plain `cargo test` inside one crate's directory tests only that crate, so it is never the gate.

Two checks of generated files run at the landing gate and in the pre-push hook, but not in a narrowed test run, so run both before a branch is landed: `MOSS_BIN=target/debug/moss-cli node scripts/sync-reference.mjs --check` (the reference pages `moss describe` generates, such as a hook's row) and `cargo test -p moss-build --lib the_bindings_page_css` (the bindings page's stylesheet). A stale file found at the gate sends the batch back through the whole gate. In November 2026 that happened to two batches in a row.

Build output is checked byte-for-byte by a snapshot suite: `cargo test -p moss-build --test snapshot_tests`. Regenerate its fixtures deliberately, never to silence a failure you haven't read, with `SNAPSHOTS=overwrite cargo test -p moss-build --test snapshot_tests`. The desktop app keeps a second set of snapshot fixtures under `apps/desktop/tests/fixtures/*/expected`, so a change to published-page CSS or markup regenerates those too: `SNAPSHOTS=overwrite cargo test -p moss-desktop --test it snapshot_tests -- --test-threads=1`. In December 2026 a batch passed every moss-build snapshot and went red at the landing gate on the desktop set, which still held the old stylesheet.

A change to published-page CSS, a site script (the places explorer, embeds) or the markup they read also runs `scripts/render-gates.sh`, which builds real sites and checks layout and paint in chromium and webkit. Neither `cargo test` nor the snapshots can see either. A gate that pins behaviour you changed on purpose is updated in the same change, with the reason in the commit; otherwise the code is wrong. In October 2026 a run of map changes landed with green unit and snapshot suites, and about fourteen render gates failed only at the release check.

## Served paths are published URLs

A path the build writes (the feed, the sitemap, a page's URL) is stored by people and machines outside this repository the moment a site is published. Changing one is never a refactor: every stored link and subscription to the old path starts returning 404, and nothing in the test suite goes red, because the tests that pin the path are edited in the same change. Keep the old path resolving in the same commit — a file or a page gets an entry in the redirect table (`feeds::redirect_table::FORMER_PATHS` for a path the generator renamed, `[redirects]` in `.moss/config.toml` for an author's own rename), which writes the stub or copy — and give the alias its own test. `tests/served_path_inventory_test.rs` enforces this for moss's own paths: it builds a site with every generator on and fails when a listed path is no longer served, until `FORMER_PATHS` keeps it answering. The publish gate (`deploy::removal_gate`) covers only the author's own pages, refusing a publish that stops serving one the author did not delete. The feed moved from `feed.xml` to `rss.xml` without one in 2026-05, and subscribers to existing sites got a 404 until 2026-10.

## Worktrees

One worktree per agent, under `.worktrees/` at the repo root. Never switch the branch of the root checkout. Before landing, resolve the base to a SHA once (`git rev-parse origin/develop`) rather than re-reading the remote-tracking ref later — it is shared across worktrees and can move under you while you work.

Land a finished branch on `develop` as one squashed commit, with a conventional-commit subject describing the feature, not the branch.

## The size gate

`scripts/ratchet.mjs` enforces shrink-only budgets on file size (code lines, not comments or blanks), function length and directory-child counts (see ARCHITECTURE.md's "Size rules"). A pure data table can be listed in `prod_lines_per_file.data_tables{}` if it stays a table (few functions, almost no branches; `check` re-measures it). A function over 200 code lines is a `<path>::<fn name>` entry in the `lines_per_function` row, and `accept` takes that whole key as its `--path`. The `string_slices_per_crate` row counts byte-index `&str` slices (`clippy::string_slice`) in moss-build and moss-cli production code; it needs a clippy build, so `check` only validates its shape and `node scripts/ratchet.mjs slices` (with `--tighten` or `--accept "<reason>"`) measures it, in CI's clippy job and before landing. The `artifact_bytes` row holds one row per shipped binary, measured on the pull request's build of the recipe that ships (the linux asset, built by `scripts/build-cli-release-asset.sh linux-x86_64`); `node scripts/ratchet.mjs size <artifact> <file>` is red when the file is more than 0.5% over or under its row. A red run prints the command to fetch that run's artifact and `--accept "<reason>"` or `--tighten` it; never measure a build from another machine. `--baseline <file>` reads the row from another repo's file of the same shape. A disposition that waits on something is written `{"reason": ..., "waits_on": "<path>"}`; `check` goes red when the path appears. Run it yourself before committing:

```sh
node scripts/ratchet.mjs check
```

If it's red because your change grew something and that growth is deliberate, use `accept` with a real path and a real reason — never a bare sweep:

```sh
node scripts/ratchet.mjs accept prod_lines_per_file "<reason>" --path <file>
```

The reason must say why the growth is worth it, in at least 15 characters; `wip`, the row name or the path alone are refused. On structural rows (`prod_lines_per_file`, `direct_deps_per_crate`, `children_per_dir`, `seam_surface`), the reason must also include `[offset: ...]` or `[consolidation: M-nnn]`. Include the printed `Ratchet-Accept: <row> <key> — <reason>` line(s) in your commit message; a `commit-msg` hook checks for it whenever the baseline file is staged. If your change only shrank something, run `tighten` instead — it lowers the baseline, drops entries and dispositions that no longer apply, and never raises it.

Hooks live in `.githooks/` and install automatically via `pnpm install`'s `prepare` script. If they aren't active, `git config core.hooksPath .githooks` from the repo root wires them in.

## Proposals

A design for something moss does not do yet goes in `docs/proposals/<name>/README.md`, with its screens beside it. It gets no public issue unless there is a reason for one (an outside contributor to talk with, or public feedback we want): proposals stay internal so they can change fast. [docs/proposals/README.md](../docs/proposals/README.md) has the format and the status words. Screens and examples in a proposal use invented site names and addresses, like every fixture here, and the rules above about private paths and names apply to it in full.
