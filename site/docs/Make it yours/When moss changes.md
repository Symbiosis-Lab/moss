---
title: When moss changes
url: when-moss-changes
weight: 26
description: "Keep a site building after an update."
---

When a release renames or retires a class or token your theme uses, the build names it, the release it changed in, and what to use now.

`moss migrate` rewrites the folder for you. Without `--apply` it prints the change as a diff and writes nothing. With `--apply` it first saves a version of the site, then writes. To undo it, run `moss history --restore --at <version> --yes` with the version it names, or revert the commit if the folder is in git. Today it can:

- remove a `translationKey` the page's address already implies;
- move a fact written as a classed block on many pages into a front-matter field (`--lift`);
- move an imported page's original address from `syndicated:` to `origin:` (`--import-sources`).

Coming: every rename will ship with its own rewrite. `moss migrate --list` will show what in the folder is out of date, the build will end with one line when there is something to update, and `moss migrate` will rewrite renamed theme classes, tokens and old spellings in pages and settings.

Ask the agent to run `moss migrate`, read the diff, then run it with `--apply` and build. In a git folder, commit the migration on its own.
