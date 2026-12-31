---
title: Get started
nav_label: Docs
uid: bebba90a
order: 0
description: "Open a folder in moss, write, press Publish, and your readers can follow by email or on the networks they're on."
translationKey: docs-start
children: false
children_limit: 5
---

::::buttons
[Download for macOS](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss.dmg)
[Windows](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-windows-setup.exe)
[Linux](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-linux.deb)
::::

[Windows](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-windows-setup.exe) may say it protected your PC: click **More info**, then **Run anyway**.

[Linux](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-linux.deb): a .deb package, for Ubuntu 22.04 and newer.

Or paste this into your AI agent.

`Design a website with moss: mosspub.com/start.md`

<div class="docs-film">
<video width="1920" height="1280" controls muted playsinline preload="none" aria-label="Publish a website, newsletter and social posts from one folder with moss" poster="/assets/guides/moss-journey-3x2.webp" src="/assets/guides/moss-journey-3x2.mp4"><a href="/assets/guides/moss-journey-3x2.mp4">Watch the one-minute moss demo</a></video>
<button hidden type="button" aria-label="Play the one-minute moss demo"><span aria-hidden="true">▶　0:59</span></button>
</div>
<style>
.docs-film { position: relative; margin-block-start: 1.75rem; border-radius: .625rem; overflow: hidden; background: #f2f1e9; }
.docs-film video { display: block; width: 100%; height: auto; aspect-ratio: 3 / 2; object-fit: contain; margin: 0; }
.docs-film button { position: absolute; inset: 0; width: 100%; border: 0; background: transparent; cursor: pointer; }
.docs-film button[hidden] { display: none; }
.docs-film button span { position: absolute; right: 3%; bottom: 5%; font: 500 .8125rem system-ui; color: white; background: #20382a; border-radius: 2rem; padding: .45rem .875rem; }
.docs-film button:hover span { background: #101e15; }
.docs-film button:focus-visible { outline: 3px solid #345; outline-offset: -5px; }
@media (min-width: 1000px) {
  body[data-path="/docs/"] main > article:has(> .docs-film) { grid-template-columns: minmax(0, 31rem) minmax(0, 1fr); column-gap: 2.75rem; }
  body[data-path="/docs/"] article:has(> .docs-film) > :is(h1, .moss-buttons, p):has(~ .docs-film) { grid-column: 1; }
  body[data-path="/docs/"] article > .docs-film { grid-column: 2; grid-row: 1 / span 5; margin-block-start: calc(clamp(1.5rem, 5vw, 4rem) + 5px); }
}
</style>
<script>
(() => {
  const film = document.querySelector('.docs-film video');
  const play = film.nextElementSibling;
  film.controls = false;
  play.hidden = false;
  play.addEventListener('click', () => {
    play.hidden = true;
    film.controls = true;
    film.focus();
    film.play().catch(() => { film.controls = true; });
  });
  film.addEventListener('ended', () => {
    film.controls = false;
    film.load();
    play.hidden = false;
  });
})();
</script>

:::: {.docs-start-steps}
::: {.docs-start-step}
### 1 Make a folder

[[Bringing a site in|Import from an existing site]], [[How moss works#Open a folder|start from a starter folder]], or [[How moss works#Open a folder|simply start writing]].

- [[Folders and pages]]
- [[Working together]]
:::

::: {.docs-start-step}
### 2 Write

Write in [[Markdown]], or [[The editor#Write|plain text]], with [[Markdown#Write in Obsidian|any editor]]. [[Page blocks#Add a block|Insert sections]] with <svg class="app-insert-plus" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" role="img" aria-label="+"><path d="M12 5v14M5 12h14"/></svg> in the margin. Drop [[Media and files|pictures, films, songs and notebooks]] onto the page.

- [[Links and embeds]]
- [[Templates]]
:::

::: {.docs-start-step}
### 3 Publish

Press [[Hosting#Put your site online|Publish]], sign in by email, and choose a name for your site. Get [[Address|your own domain]] if you want one.

- [[Search on your site]]
- [[Sites in several languages]]
:::

::: {.docs-start-step}
### 4 Audiences

Turn on [[Subscribers]] for email newsletters, and add [[Channels]] to send posts to the networks you’re on.

- [[Comments]]
- [[Forms]]
:::

::: {.docs-start-step}
### 5 Customize

moss is a local-first framework. [[Themes|Design your site]] and publishing workflow with an AI coding agent. Then write, preview and publish on your own. Run moss on a server with the [[Command line|CLI]], or use it in [VS Code](https://github.com/Symbiosis-Lab/moss/tree/develop/packages/vscode-moss) or [Obsidian](https://github.com/Symbiosis-Lab/moss/tree/develop/packages/obsidian-moss).

- [[Plugins]]
- [[Build with an AI agent]]
:::
::::
