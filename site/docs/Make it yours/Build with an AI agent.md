---
title: Build with an AI agent
url: agents
uid: 98565f4a
weight: 23
description: "Give a coding agent your folder and one prompt."
translationKey: docs-agents
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Themes]]", "[[When moss changes]]", "[[Command line]]"]
---

Open your folder in a coding agent such as Claude Code, Codex or Cursor, and paste:

```text
Install moss if it is missing:
`npm install -g @symbiosis-lab/moss`
Read moss guide and moss describe --json. Help me make
a website in this folder. Ask what the site is for and
what content I want, then create plain Markdown pages
and keep styling in .moss/theme/. Follow the guide for
any settings. Run moss build . --strict and fix any
problems. Run moss build . --serve and give me the
preview URL it prints so I can review the site. When I
am ready to publish, help me use moss deploy . following
the guide. Ask me for the site name and email if needed,
and let me complete verification before publishing.
```

On Linux, install the [.deb](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-linux.deb) first (Ubuntu 22.04 or newer); it brings the `moss` command.

You end up with a folder of Markdown pages you can keep editing yourself, and a site to look at. To see it again later, run `moss build . --serve` in the folder and open the address it prints; Ctrl-C stops it.

[Download moss](/#downloads)

## Words and code stay apart

The agent writes your pages as plain Markdown and the look as CSS in `.moss/theme/`. Building the pages into a site is moss's job. Kept apart like this:

- A redesign never touches your words, and editing a page never touches the look.
- The pages open in any editor, live happily in git, and move to another tool as they are.
- When moss changes, the build tells you what in the theme to update ([[When moss changes]]), instead of a pile of generated code going stale.

## Where the agent may write

You and the agent write the pages, pictures and folders outside `.moss/`, and inside it:

- `.moss/theme/`, the look ([[Themes]]);
- `.moss/config.toml`, the settings ([[Configuration]]);
- `.moss/templates/`, the templates `moss new` starts a page from;
- `.moss/places.toml`, the places your pages name;
- `.moss/assets/`;
- `.moss/AGENTS.md`, this site's own conventions.

The rest of `.moss/` is moss's, changed only by its commands, such as `moss build`, `moss deploy`, `moss history` and `moss plugin`. `moss describe --json` lists every path and who writes it under `paths`, so an agent can check before it writes.

## `moss guide`: the agent's manual

`moss guide` prints moss's instructions for agents: how a folder is laid out, how to style it, the rules to keep and how to check that a change worked. `moss guide --list` names the topics and `moss guide all` prints every one. The guide is part of the moss you have installed, so it describes exactly that version and needs no network.

`moss describe --json` lists every token, class, page setting, config key and command by name, for when the agent needs the exact spelling. The [[Theme reference]], [[Plugin reference]], [[Configuration]] and [[Command line]] pages are the same lists, for you.

## `moss agents init`

The prompt above tells the agent to read `moss guide`. For it to find the guide in every session without being told, run this once in the folder:

```sh
moss agents init
```

It writes:

- `.claude/skills/moss/SKILL.md` for Claude Code and `.cursor/rules/moss.mdc` for Cursor, when that tool is set up in the folder or your home folder;
- `.moss/agents/SKILL.md`, for any other agent;
- `AGENTS.md` at the top of the folder, a short pointer that Codex, Gemini CLI, GitHub Copilot and others read first, unless the folder already has one;
- `.moss/AGENTS.md`, for your site's own conventions.

The pointer files say only "read `moss guide`". A build writes `.moss/agents/SKILL.md` and keeps the others current once they exist, but never creates the Claude Code, Cursor or `AGENTS.md` ones; `moss agents sync` refreshes them without touching your `.moss/AGENTS.md`.

## Look over what the agent did

Everything the agent changed is a file in your folder: look at the preview, and at `git diff` if the folder is in git. Before a big change, save a version:

```sh
moss history --save "before the redesign"
```

`moss history` lists the saved versions, and `moss history --restore --at <version> --yes` puts the folder back as it was.
