# moss

[![Latest release](https://img.shields.io/github/v/release/Symbiosis-Lab/moss?label=release)](https://github.com/Symbiosis-Lab/moss/releases/latest) [![License](https://img.shields.io/github/license/Symbiosis-Lab/moss)](LICENSE) [![npm](https://img.shields.io/npm/v/%40symbiosis-lab%2Fmoss)](https://www.npmjs.com/package/@symbiosis-lab/moss)

**Write anywhere. Publish everywhere. Own everything.**

moss turns a folder of markdown into a website. The folder on your disk is the site: there is no database, no CMS and no project to configure. Write in any editor, and moss builds the pages, the navigation, the styling and dark mode, then publishes them. It is for writers, researchers, artists and small organisations who want a site they own, and for the coding agents that build sites for them.

This repository is all of moss: the desktop app for macOS, Windows and Linux, the engine that builds the site, the CLI and the UI. To start, download the app from [Releases](https://github.com/Symbiosis-Lab/moss/releases/latest), or [install](#install) the CLI and run `moss build <folder> --serve` on a folder of markdown.

<img src="assets/new-folder.gif" width="720" alt="A folder of markdown files becomes a website in the moss app">

## Why moss

Your files stay on your computer. Your site lives on your domain. Your audience remains yours.

Like its namesake, moss thrives in the spaces others overlook. It doesn't compete with platforms for sunlight. It creates the foundation layer that enables an ecosystem: you publish to your own site first, and to the platforms your readers use second.

- **No setup.** Point moss at a folder. Sensible defaults stand in for a build config.
- **Any editor.** moss's own app, Obsidian, Typora, or anything else that saves markdown.
- **Media handled.** Images, video, HTML and Jupyter notebooks. Drop them in the folder.
- **Publish and syndicate.** Publish to your own server, a hosting plugin or the default host, seta by Symbiosis Lab. Send copies to other platforms and sync comments back.
- **Yours to extend.** CSS, JavaScript and plugins, with no generator config to learn.
- **Ready for coding agents.** `moss guide` and `moss describe` give an agent the conventions, the contract and the checks it needs to build a site correctly.

## Status

moss is in beta. Building, previewing and editing are open to everyone. You can publish to mosspub.com hosting with `moss deploy`. The built site is plain static files, so you can host it anywhere you choose.

## Install

Desktop app: download it from [Releases](https://github.com/Symbiosis-Lab/moss/releases/latest). The file is `moss.dmg` for macOS, `moss-windows-setup.exe` for Windows, and `moss-linux.AppImage` or `moss-linux.deb` for Linux. On macOS, `moss desktop install` from an existing CLI install fetches and verifies it for you.

CLI only, without `sudo` (macOS, Linux):

```sh
curl -fsSL https://mosspub.com/install.sh | sh
```

CLI only, in PowerShell (Windows):

```powershell
irm https://mosspub.com/install.ps1 | iex
```

macOS (desktop app + CLI, as a Homebrew cask):

```sh
brew install --cask symbiosis-lab/tap/moss
```

Linux (CLI only, x86_64):

```sh
brew install symbiosis-lab/tap/moss
```

Node.js (CLI only, macOS x64/arm64, Linux x64, or Windows x64):

```sh
npm install -g @symbiosis-lab/moss
```

`cargo install moss-cli` is coming — the crate is reserved on crates.io but not yet published.

## Quick start

Make a folder with a markdown file in it, then build it:

```sh
mkdir ~/blog && printf '# Hello\n\nMy first page.\n' > ~/blog/index.md
moss build ~/blog/            # build once
moss build ~/blog/ --serve    # build, serve a local preview and rebuild on every save; Ctrl-C stops it
moss list ~/blog/             # inventory every page: kind, URL, title, lang
moss env production ~/blog/  # choose where this folder publishes: mosspub.com
moss deploy ~/blog/ --site-id=my-blog --email you@example.com   # signs the folder in, then publishes my-blog.mosspub.page
moss deploy ~/blog/           # build and publish on every later run
```

`moss edit <folder>` opens the folder in moss desktop when it is installed and you run it from a terminal; otherwise it serves the editor in your browser, and `moss edit <folder> --serve` asks for the browser editor outright. `moss preview` opens a window, so it needs moss desktop: the CLI hands off to it if installed, or tells you how to get it. Run `moss --help` for the full command list.

To start with a coding agent, open a folder in it and paste `Design a website with moss: mosspub.com/start.md`. `moss guide` prints the conventions and rules, and `moss describe --json` prints the whole contract: tokens, components, frontmatter and commands.

## Build for clients

You can sell site design, maintenance or hosting around moss. For a client with their own server, start with the [hosting guide](site/docs/On%20the%20web/Hosting.md). You can publish over SFTP without a seta account.

If you work with a coding agent, give it the site folder and ask it to read `moss guide publishing`, identify the current destination and check access without publishing. Review the files together before the first upload. Keep private media outside the site folder.

At handoff, have the client authorize their own computer and publish a small correction. Remove your access with their permission and have them publish again. Check who controls the domain, backups and renewals. Keep a copy of the public output alongside the editable source in a separate archive.

To offer hosting through moss, start with the [deploy plugin example](packages/moss-api/README.md) and [plugin guide](crates/moss-build/src/assets/skills/moss/references/plugins.md). Your service can manage its own accounts and billing. After a successful publish, return your public plans or account page in `deployment.metadata.provider_url` so clients can find it in Settings.

## Where moss is going

Designs for things moss does not do yet live in [docs/proposals](docs/proposals/), and those opened for public discussion link to an issue. A proposal is not a promise. The [`proposal` label](https://github.com/Symbiosis-Lab/moss/labels/proposal) lists the ones under discussion.

## Contributing

Bug reports, comments on proposals and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how to build, how to check a change and what we ask of contributors. Issues labelled [`good first issue`](https://github.com/Symbiosis-Lab/moss/labels/good%20first%20issue) are sized for a first contribution.

## Repository layout

[ARCHITECTURE.md](ARCHITECTURE.md) says what each crate owns and where new code belongs.

| Path | What's there |
|---|---|
| `crates/moss-cli` | the `moss` CLI binary |
| `crates/moss-build` | the build engine every way of running moss calls |
| `crates/moss-core` | pure-Rust parsing and schema code, no I/O |
| `crates/moss-desktop`, `apps/desktop` | the desktop app: its native side, and its windows |
| `crates/moss-server` | the editor served to a browser, without a window |
| `packages/moss` | the `@symbiosis-lab/moss` npm wrapper that installs the CLI binary |
| `packages/moss-api` | the plugin API |
| `packages/moss-ui` | [shared UI components and the typed engine contract](packages/moss-ui/README.md) used by moss hosts |
| `packages/moss-syntax` | shared markdown/frontmatter syntax tooling |
| `packages/obsidian-moss` | the Obsidian plugin |
| `site/` | the source of [mosspub.com](https://mosspub.com), including the docs |

## Documentation

Full docs: [mosspub.com/docs](https://mosspub.com/docs). Source: [site/docs/](site/docs/). Changes: [CHANGELOG.md](CHANGELOG.md).

## Issues

[Open an issue](https://github.com/Symbiosis-Lab/moss/issues) for the CLI, the build engine, any of the packages above, or the desktop app.

## License

[MIT](LICENSE)
