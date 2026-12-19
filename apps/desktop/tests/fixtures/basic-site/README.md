# basic-site

Covers: docs/author/frontmatter.md, docs/author/wikilinks-and-embeds.md

A minimal working moss site: three pages (`index.md`, `about.md`, `contact.md`) with
standard frontmatter and a wikilink or two. Exercises the happy-path build.

## Layout

- `input/` — source site, as a user would author it.
- `expected/` — build output from `moss build input` with `--no-plugins`. Canonical
  snapshot; tests diff against this.

## Regenerating `expected/`

```bash
# from the repository root
./target/debug/moss build tests/fixtures/basic-site/input --no-plugins
# then diff .moss/build/site vs expected/; if the diff is justified, replace expected/.
```
