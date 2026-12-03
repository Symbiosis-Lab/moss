// Safari reads an SVG favicon's base styles only, never the @media (prefers-color-scheme) rule in
// favicon.svg, so it would keep the light icon on a dark system. Swapping each link's href works in
// every engine; favicon-dark.svg's header says how its PNG counterparts are made.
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

// A page's ▶ is a plain link, `[▶](#scene=tree)`, or `[▶](#scene=)` to open the editor with no
// scripted scene (docs/reference/docs-demo.md). Each becomes a <moss-demo-marker>, and the page gets
// the one demo frame they drive: after the title where the stylesheet sets it beside the text, after
// the first paragraph where the window is narrower. demo.css hides a link that was never upgraded.
const sceneLinks = [...document.querySelectorAll('article a[href^="#scene="]')];
if (sceneLinks.length > 0) {
  const demoFrameModule = new URL('../../home/ui/demo/demo-frame.js', window.mossTheme.base);
  const editorDemoModule = new URL('../../home/ui/demo/moss-editor-demo.js', window.mossTheme.base);
  const markerModule = new URL('../../home/ui/demo/moss-demo-marker.js', window.mossTheme.base);
  // In this order: a marker's click reaches a frame only once the frame's listener is attached.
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
      // Always the editor: scripts/check-demo-scenes.mjs holds every scene a page links to one surface.
      if (!article.querySelector('moss-editor-demo')) {
        const frame = document.createElement('moss-editor-demo');
        const beside = matchMedia('(min-width: 1100px)').matches;
        article.querySelector(beside ? ':scope > h1' : ':scope > p').after(frame);
      }
    })
    .catch((error) => {
      console.error('Could not load the moss demo frame', error);
    });
}

// Docs front page: the reader's own system comes first, filled and in full words, and only its
// note stays under the buttons. Pointing at another button, or reaching it by keyboard, shows that
// one's note instead. A phone gets no note; an unknown system keeps the page as written.
(() => {
  const row = document.querySelector('article .moss-buttons:has(> [href$=".dmg"])');
  const phone = /iphone|ipad|android/i.test(navigator.userAgent);
  const platform = navigator.userAgentData?.platform || navigator.platform || '';
  const file = phone ? 'none' : /win/i.test(platform) ? '.exe' : /linux/i.test(platform) ? '.deb' : /mac/i.test(platform) ? '.dmg' : null;
  if (!row || !file) return;
  const primary = row.firstElementChild;
  const mine = row.querySelector(`[href$="${file}"]`) ?? primary;
  if (mine !== primary) {
    const [name, label] = [mine.firstChild, primary.firstChild];
    [name.data, label.data] = [label.data.replace('macOS', name.data), 'macOS'];
    [mine.dataset.role, primary.dataset.role] = ['primary', 'secondary'];
    primary.before(mine);
  }
  const notes = [...row.parentElement.querySelectorAll(':scope > p:has(> [href*="/latest/download/"])')];
  const show = (button) => {
    for (const note of notes) note.toggleAttribute('data-away', phone || note.querySelector('a').href !== button.href);
  };
  show(mine);
  const beside = matchMedia('(min-width: 900px) and (hover: hover)');
  for (const type of ['pointerover', 'pointerout', 'focusin', 'focusout']) {
    row.addEventListener(type, (event) => {
      if (beside.matches) show(row.querySelector(':hover') ?? row.querySelector(':focus-visible') ?? mine);
    });
  }
})();
