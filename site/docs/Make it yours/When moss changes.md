---
title: When moss changes
url: when-moss-changes
weight: 26
description: "Keep a site building after an update."
builds_on: ["[[Themes]]"]
goes_on_to: ["[[Command line]]"]
---

When a new moss renames or retires a class or token your theme uses, the build says so: the old name, the release that changed it, and what to use now. Your pages and theme keep building in the meantime.

To see everything in the folder that an older moss left behind, run:

```sh
moss migrate --list
```

It reads `.moss/theme/style.css` and prints each retired name, how often it appears and what replaces it. It changes nothing.

## Let moss rewrite it

`moss migrate` rewrites the folder for you. On its own it prints the change as a diff and writes nothing; with `--apply` it first saves a version of the site, then writes. Today it can:

- remove a `translationKey` a page's address already implies;
- move a fact written as a classed block on many pages into a page setting (`--lift <class> --as <field> --place <place>`);
- move an imported page's original address from `syndicated:` to `origin:` (`--import-sources <list.json>`).

A retired class or token in your theme is still yours to rename, by hand or with an agent, using what `--list` prints.

To undo a migration, restore the version it saved with `moss history --restore --at <version> --yes`, or revert the commit if the folder is in git.

## With an agent

Ask the agent to run `moss migrate --list` and `moss migrate`, read the diff with you, then run it with `--apply` and build. In a git folder, commit the migration on its own, so it is easy to read and easy to undo.
