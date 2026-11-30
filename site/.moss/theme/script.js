// Favicon dark-mode swap. The moss mark's SVG favicon (site/assets/brand/favicon.svg,
// same file whether it's the landing page's own <link> or the one moss's docs-page
// build rasterizes from) carries a `<style>@media (prefers-color-scheme:dark)` rule
// that darkens the disc under the mark and turns the ink to white/#a3d483 — but Safari
// (through at least 26.0) fetches and renders an SVG favicon's base styles only, never
// evaluating @media inside it, so Safari shows the light-mode icon regardless of OS
// theme. There is no reliable way to
// fix that with markup alone: Safari's support for the alternative, separate
// `<link rel="icon" media="...">` elements, is undocumented and inconsistently
// reported. So this swaps the icon links' `href` directly with a `matchMedia`
// listener — ordinary DOM behavior every engine (including Safari) implements the
// same way, sidestepping favicon-specific media handling entirely. site/assets/brand/
// carries pre-rendered dark counterparts (favicon-dark.svg/-16/-32/-180.png) for this;
// see favicon-dark.svg's own header for how they were generated.
(() => {
  const darkHref = (link) => {
    if (link.getAttribute('rel') === 'apple-touch-icon') return '/assets/brand/favicon-dark-180.png';
    if (link.type === 'image/svg+xml') return '/assets/brand/favicon-dark.svg';
    if (link.getAttribute('sizes') === '32x32') return '/assets/brand/favicon-dark-32.png';
    if (link.getAttribute('sizes') === '16x16') return '/assets/brand/favicon-dark-16.png';
    return null;
  };
  const icons = [...document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"]')]
    .map((link) => ({ link, light: link.getAttribute('href'), dark: darkHref(link) }))
    .filter((entry) => entry.dark);
  const apply = (dark) => {
    for (const entry of icons) entry.link.setAttribute('href', dark ? entry.dark : entry.light);
  };
  const query = matchMedia('(prefers-color-scheme: dark)');
  apply(query.matches);
  query.addEventListener('change', (event) => apply(event.matches));
})();

// Authors write a plain link at the end of a paragraph or list item — `[▶](#scene=tree)`, or
// `[▶](#scene=)` for "just open the surface" with no scripted scene (docs/reference/docs-demo.md,
// "Markdown markers"). This upgrades every such link into a <moss-demo-marker> and, if the
// article has any, inserts the one demo frame it drives after the article's first paragraph.
// `demo.css` hides an unupgraded `a[href^="#scene="]` outright, so a reader without JavaScript
// never sees a dead ▶ that does nothing (verified: the rule is removed only by the anchor itself
// being replaced below, never by a second toggle that could fall out of sync with it).
const sceneLinks = [...document.querySelectorAll('article a[href^="#scene="]')];
if (sceneLinks.length > 0) {
  const demoFrameModule = new URL('../../home/ui/demo/demo-frame.js', window.mossTheme.base);
  const editorDemoModule = new URL('../../home/ui/demo/moss-editor-demo.js', window.mossTheme.base);
  const markerModule = new URL('../../home/ui/demo/moss-demo-marker.js', window.mossTheme.base);
  // Sequenced, not parallel: a marker's click dispatches `moss-demo-play`, which only reaches a
  // frame if the frame's document-level listener is already attached — so demo-frame.js (via
  // moss-editor-demo.js, which defines the element) must finish attaching that listener before
  // moss-demo-marker.js can upgrade any link into a marker that might fire before the reader even
  // finishes loading the page.
  import(demoFrameModule.href)
    .then(() => import(editorDemoModule.href))
    .then(() => import(markerModule.href))
    .then(() => {
      const article = document.querySelector('article');
      for (const link of sceneLinks) {
        const name = decodeURIComponent(link.getAttribute('href').slice('#scene='.length));
        const marker = document.createElement('moss-demo-marker');
        marker.setAttribute('name', name);
        link.replaceWith(marker);
      }
      // One surface per page today (docs/reference/docs-demo.md, "Surfaces") — every scene a page
      // links is checked by scripts/check-demo-scenes.mjs to name the same surface, so inserting
      // the one editor-surface frame unconditionally is correct without first fetching every
      // linked scene's own JSON just to ask which surface it wants.
      if (article && !article.querySelector('moss-editor-demo')) {
        const frame = document.createElement('moss-editor-demo');
        const firstParagraph = article.querySelector('p');
        if (firstParagraph) firstParagraph.after(frame);
        else article.prepend(frame);
      }
    })
    .catch((error) => {
      console.error('Could not load the moss demo frame', error);
    });
}

// Docs front page: the visitor's own system's download moves to the front and becomes the
// primary button. Phones, an unknown system and readers without JavaScript keep the page's order.
(() => {
  if (/iphone|ipad|android/i.test(navigator.userAgent)) return;
  const platform = navigator.userAgentData?.platform || navigator.platform || '';
  const file = /win/i.test(platform) ? 'moss-windows-setup.exe' : /linux/i.test(platform) ? 'moss-linux.deb' : null;
  const mine = file && document.querySelector(`article .moss-buttons a[href$="/releases/latest/download/${file}"]`);
  const primary = mine?.parentElement.querySelector('[data-role="primary"]');
  if (!primary || primary === mine) return;
  primary.dataset.role = 'secondary';
  mine.dataset.role = 'primary';
  primary.before(mine);
})();

// `code` followed by `[Copy](#copy "Copied")` in one paragraph: the link becomes a button that copies the
// code. Its two words come from the page, so each language writes its own; both labels sit in one grid cell,
// so the swap can't change the button's width. Without JavaScript the link stays hidden (style.css).
for (const link of document.querySelectorAll('article a[href="#copy"]')) {
  const code = link.previousElementSibling;
  if (code?.tagName !== 'CODE') continue;
  const button = document.createElement('button');
  button.type = 'button';
  button.dataset.copy = '';
  const idle = document.createElement('span');
  idle.textContent = link.textContent;
  const done = document.createElement('span');
  done.textContent = link.title || link.textContent;
  done.setAttribute('aria-hidden', 'true');
  const status = document.createElement('span');
  status.className = 'visually-hidden';
  status.setAttribute('role', 'status');
  button.append(idle, done, status);
  let timer;
  button.addEventListener('click', async () => {
    // A refused write (no permission, plain http) selects the line instead, ready to copy by hand.
    try { await navigator.clipboard.writeText(code.textContent); } catch { getSelection().selectAllChildren(code); return; }
    button.dataset.copy = 'done';
    status.textContent = done.textContent;
    clearTimeout(timer);
    timer = setTimeout(() => { button.dataset.copy = ''; status.textContent = ''; }, 2000);
  });
  link.replaceWith(button);
}
