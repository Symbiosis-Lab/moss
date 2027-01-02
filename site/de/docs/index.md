---
title: Erste Schritte
nav_label: Doku
lang: de
uid: 8cde7701
order: 0
description: "Öffne einen Ordner in moss, schreibe und veröffentliche deine Website. Erreiche deine Leser per Newsletter und in sozialen Netzwerken."
translationKey: docs-start
children: false
children_limit: 5
---

::::buttons
[Download für macOS](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss.dmg)
[Windows](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-windows-setup.exe)
[Linux](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-linux.deb)
::::

[Windows](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-windows-setup.exe) meldet möglicherweise, dass der PC geschützt wurde. Wähle **Weitere Informationen** und dann **Trotzdem ausführen**.

[Linux](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-linux.deb): .deb-Paket für Ubuntu ab 22.04.

Oder gib deinem KI-Agenten diesen Auftrag.

`Gestalte eine Website mit moss: mosspub.com/start.md`

<div class="docs-film">
<video width="1920" height="1280" controls muted playsinline preload="none" aria-label="Mit moss aus einem Ordner eine Website, einen Newsletter und Beiträge für soziale Netzwerke veröffentlichen" poster="/assets/guides/moss-journey-3x2.webp" src="/assets/guides/moss-journey-3x2.mp4"><a href="/assets/guides/moss-journey-3x2.mp4">moss in einer Minute</a></video>
<button hidden type="button" aria-label="Kurzfilm zu moss abspielen"><span aria-hidden="true">▶　0:59</span></button>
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
  body[data-path="/de/docs/"] main > article:has(> .docs-film) { grid-template-columns: minmax(0, 31rem) minmax(0, 1fr); column-gap: 2.75rem; }
  body[data-path="/de/docs/"] article:has(> .docs-film) > :is(h1, .moss-buttons, p):has(~ .docs-film) { grid-column: 1; }
  body[data-path="/de/docs/"] article > .docs-film { grid-column: 2; grid-row: 1 / span 5; margin-block-start: calc(clamp(1.5rem, 5vw, 4rem) + 5px); }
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
### 1 Ordner anlegen

[[Website importieren|Importiere eine Website]], [[So funktioniert moss#Ordner öffnen|öffne einen Beispielordner]] oder [[So funktioniert moss#Ordner öffnen|schreib einfach los]].

- [[Ordner und Seiten]]
- [[Zusammenarbeiten]]
:::

::: {.docs-start-step}
### 2 Schreiben

Schreibe in [[Markdown]] oder als [[Der Editor#Schreiben|Klartext]] im [[Markdown#In Obsidian schreiben|Editor deiner Wahl]]. Mit <svg class="app-insert-plus" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" role="img" aria-label="+"><path d="M12 5v14M5 12h14"/></svg> am Rand [[Seitenblöcke#Block einfügen|fügst du Abschnitte ein]]. Ziehe [[Medien und Dateien|Bilder, Filme, Musik und Notebooks]] auf die Seite.

- [[Links und Einbettungen]]
- [[Vorlagen]]
:::

::: {.docs-start-step}
### 3 Veröffentlichen

Klicke auf [[Hosting#Deine Website veröffentlichen|Veröffentlichen]], melde dich per E-Mail an und gib deiner Website einen Namen. Du kannst auch eine [[Adresse|eigene Domain]] nutzen.

- [[Suche auf deiner Website]]
- [[Mehrsprachige Websites]]
:::

::: {.docs-start-step}
### 4 Leser erreichen

Aktiviere [[Abonnenten|Abonnements]] für deinen Newsletter. Über [[Kanäle]] teilst du Beiträge in sozialen Netzwerken.

- [[Kommentare]]
- [[Formulare]]
:::

::: {.docs-start-step}
### 5 Anpassen

moss ist ein Local-First-Framework. [[Themes|Gestalte deine Website]] und deinen Arbeitsablauf mit einem KI-Agenten. Dann schreibst und veröffentlichst du selbst. Nutze moss auf dem Server per [[Kommandozeile|CLI]], in [VS Code](https://github.com/Symbiosis-Lab/moss/tree/develop/packages/vscode-moss) oder in [Obsidian](https://github.com/Symbiosis-Lab/moss/tree/develop/packages/obsidian-moss).

- [[Plugins]]
- [[Mit einem KI-Agenten arbeiten|Mit KI gestalten]]
:::
::::
