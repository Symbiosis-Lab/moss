# Debugging a moss site

Read `moss guide` first: it holds the rules every task shares.

## Logs

| Platform | Path |
|----------|------|
| macOS    | `~/Library/Logs/host.moss.publisher/` |
| Windows  | `%LOCALAPPDATA%\host.moss.publisher\logs\` |
| Linux    | `~/.local/share/host.moss.publisher/logs/` |

The table is where the desktop app keeps its logs; `moss build` logs to stderr instead, and only problems unless `MOSS_LOG_LEVEL` asks for more: `warn` is the default, so a build that prints nothing had nothing to report, not timings it kept back. `error` prints less; `info` adds the `build.summary` line (per-phase milliseconds) and a few summary lines (`[slots]`, `[search]`, `[cache]`, two `[render]`); `debug` adds the per-step `[render]`, `[reduce]`, `[scan]` and `[build]` timings. Chasing a slow build: `MOSS_LOG_LEVEL=debug moss build <folder>`. `RUST_LOG` is not read.

## Isolating plugin vs. core failures

```
moss build <folder> --no-plugins
```

If the problem disappears, a plugin is the cause. There is no CLI switch for one plugin at a time — `--no-plugins` is all-or-nothing — so narrow it from the build output, which names each plugin as it runs, or turn individual plugins off in Settings. The flag skips plugin hooks only — image and video conversion still run regardless, so a build that's still slow, or still mis-encoding media, with `--no-plugins` on isn't a plugin problem.

## Viewing the built output

```
moss build <folder> --serve
```

Builds the site, serves it and rebuilds on every change, on port 8080, or the next free port if 8080 is taken — read the port from the build output rather than assuming it, or you may be inspecting a different moss instance's site. The search starts at the port in the `MOSS_PREVIEW_PORT_BASE` environment variable when it is set (a value that is not a valid port number prints a warning and falls back to 8080), then tries each higher port in turn, up to 100 ports, until one is free on both IPv4 and IPv6 loopback; `--serve` has no `--port` flag, so set that variable to move the start. Inspect the built HTML in the folder `moss build <folder> --json` names as `output`. Useful for headless or automated checks without opening the GUI preview. The `.css` files under its `_moss/` are minified build output — don't read or edit them; use `moss describe --css <selector>` instead.

## Diffing a build before and after a change

Every sealed build lands in its own generation directory, and by default the newest 3 are kept (`[build].keep_generations`, floor 2), not only the latest. Note the `output` that `moss build <folder> --json` names, rebuild, and diff it against the new `output`; the old generation is still on disk, so nothing needs copying aside first (a site with drafts or members-only pages is the exception: its `output` is a copy without them, which the next build replaces). On APFS and other copy-on-write file systems a kept generation shares its files with the others, so `du` counts each generation at full size while the disk barely changes; measure with `df` before and after a build, never by deleting generations by hand.

## Verify a preview before handing it off

For an editing session, start with `moss build <folder> --serve` (it rebuilds on every change; `--no-watch` serves the build as it is) and use the URL printed by that process. Verify the exact URL the reader will open. A successful build or HTTP 200 for the page does not prove its styles loaded: check the linked CSS and JavaScript responses, their content types, and the rendered page. An HTML fallback can return 200 at a stylesheet URL while leaving the page unstyled.

Test watching with a reversible edit to the actual source, observe the changed page or asset through the running server, then restore it and verify restoration. Checking only the initial build cannot reveal a watcher that ignores source events. Edit source files, not the generated output (the `output` path `moss build --json` prints).

If you separately serve an exported build, set the server root explicitly to that output and preserve its `/_moss/` asset paths. A prototype-specific rewrite can break an otherwise valid documentation build.

## Starting moss from another program

An editor plugin or any program that keeps a preview for a folder starts `moss build <folder> --serve` and reads its output. Three rules make it a good neighbour to every other moss on the machine.

After each successful HTTP carrier token publication, stderr emits one complete `HTTP carrier token file: <JSON-encoded absolute path>` line, including in quiet mode; the file lives in this computer's folder record, outside the vault and served output. JSON-decode the path, read and trim the file, and send its value as `X-Moss-Token`; token bytes are never printed.

One folder has one server. If something already serves the folder, a `--serve` process does not fail: it prints the same line as a server of its own, `Preview server ready! Access at <address>`, with the other server's address, then waits and serves the folder itself once the other leaves. The line is printed again each time the address changes, so show the address from the newest line, not the first. With `--no-watch` the command exits with code 3 and one line saying the folder is already served, and by whom when moss can confirm it.

Stop what you start. Start the process with a pipe as its standard input and `MOSS_STOP_ON_STDIN_CLOSE=1` in its environment. moss then stops when that pipe closes, which the operating system does when your program ends, whether it quit, was closed or crashed. Stop it yourself as well when your own preview closes. The variable is needed because a shell job or a script starts moss with its input already closed, and moss must keep running there. An older moss ignores the variable. Leave the variable out on Windows until moss states it is supported there.

Do not start a second server to get around a refusal, and do not write under `.moss/`.

## Shortcode appears as literal text

Usually this means **no matching closing fence**. A fence with a name or
`{attributes}` opens a block, and a bare line of three or more colons closes the
innermost open block — the colon count does not matter, and nothing but
whitespace may follow it (`::: extra` is body text, not a closer). The build
warns with the line of an opener that is never closed and of a closer that has
nothing left to close. When two openers share one closer, the closer belongs to
the inner block and the warning names the outer one.

Two other causes produce the same symptom: the line sits somewhere fences are
inert (inside a code fence, an indented code block, an inline code span, or an
HTML comment), or it is not a valid opener at all — `:::` with no name and no
`{` is just text.

A **misspelled name does not render literally.** `:::gallry` still parses; it
renders as `<div class="moss-unknown-shortcode" data-name="gallry">` wrapping
your body, and the build prints:

```
[essays/piece.md] unknown shortcode `:::gallry` on line 12
```

So a block that came out as an unstyled div is a name problem, not a fence
problem. If you have lost the build log, grep the output instead:

```
grep -ro 'moss-unknown-shortcode[^>]*' "$(moss build . --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["output"])')"
```

`data-name` is the name moss did not recognize. For the valid names, run
`moss describe --json` and take the components with `authorable: true` — the
shortcode name is the `class` minus its `moss-` prefix (`moss-hero` →
`:::hero`), and each entry's `example_markdown` shows the exact syntax.

## Import stopped mid-crawl

`moss import --recursive` follows links for at most 200 pages; the pages a site's sitemap lists are imported beyond that cap. If you get a partial result,
check the logs for HTTP errors on individual pages, split the crawl by
path prefix, and re-import the missing sections into the same folder.

## A frontmatter field didn't take effect

A value that cannot satisfy its typed field is dropped **alone** — every other key survives. The build prints one line per dropped field:

```
[essays/piece.md] frontmatter: children_limit: invalid type: string "many", expected u32
```

So check the build log for `frontmatter:` lines first. The usual cause is a
field given the wrong type (`children_limit: many` — `children_limit` is a whole number). Scalars
are coerced wherever it is unambiguous, so a numeric `uid:` or `title:` (e.g.
`uid: 12345`) works unquoted and needs no fix.

A different failure drops every field on the page, not one: an unquoted value containing a colon followed by a space makes the frontmatter invalid YAML. The build prints `frontmatter: invalid YAML` and ignores the whole block, so quote such values (`title: "Notes: spring"`) and build with `--strict` so the warning fails the build.
