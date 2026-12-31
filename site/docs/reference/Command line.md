---
title: Command line
url: cli
uid: 4def1236
order: 5
description: "Preview, build and publish from a terminal."
translationKey: docs-extend-cli
builds_on: ["[[How moss works]]"]
---

You can preview, build and publish a site from a terminal or a script. Run these commands in your site folder.

To install the `moss` command on macOS or Linux, run `curl -fsSL https://mosspub.com/install.sh | sh`. On Windows, run `irm https://mosspub.com/install.ps1 | iex` in PowerShell. Then open a new terminal.

| Task | Command |
|---|---|
| Preview the site as you edit | `moss build . --serve` |
| Build the site and print the output path | `moss build . --json` |
| Publish to the configured host | `moss publish .` |
| Download reader records | `moss data pull .` |
| Check for changes after an update | `moss migrate` |
| List commands | `moss --help` |

For options, add `--help` to a command, as in `moss build --help`.

## When moss changes

Review the changes `moss migrate` prints before running `moss migrate --apply`. moss saves a version before editing your files. Run `moss migrate --list` to find retired names in your theme.

[[Hosting]] · [[Your records]] · [[Build with an AI agent]] · [Reference](/docs/reference/)
