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

// A page's ▶ is a plain link, `[▶](#scene=tree)` (docs/reference/docs-demo.md). Each becomes a
// <moss-demo-marker>, and the page gets the one demo frame they drive, picked by the scenes'
// `surface` (scripts/check-demo-scenes.mjs holds a page to one). The editor, or the Analytics tab, goes after the title
// where the stylesheet sets it beside the text, after the first paragraph where the window is
// narrower. Any other surface follows the paragraph of its first ▶. The whole window takes the place of the still after its first ▶, which ends the
// sentence that introduces it. demo.css hides a
// link that was never upgraded.
const sceneLinks = [...document.querySelectorAll('article a[href^="#scene="]')];
if (sceneLinks.length > 0) {
  const demo = (file) => new URL(`../../home/ui/demo/${file}`, window.mossTheme.base).href;
  const sceneOf = (link) => decodeURIComponent(link.getAttribute('href').slice('#scene='.length));
  const first = sceneOf(sceneLinks[0]);
  const surface = fetch(demo(`scenes/${first}.json`))
    .then((res) => (res.ok ? res.json() : {}))
    .then((scene) => scene.surface ?? 'editor');
  // In this order: a marker's click reaches a frame only once the frame's listener is attached.
  Promise.all([surface, import(demo('demo-frame.js'))])
    .then(([kind]) => import(demo(`moss-${kind}-demo.js`)).then(() => kind))
    .then((kind) => import(demo('moss-demo-marker.js')).then(() => kind))
    .then((kind) => {
      const article = document.querySelector('article');
      const frame = document.createElement(`moss-${kind}-demo`);
      if (kind === 'window') {
        const still = [...article.querySelectorAll('img')]
          .find((img) => sceneLinks[0].compareDocumentPosition(img) & Node.DOCUMENT_POSITION_FOLLOWING);
        const block = still?.closest('figure, p');
        frame.setAttribute('scene', first);
        if (block) {
          // The still goes in first: the window looks for it as it connects.
          frame.append(still);
          if (block.dataset.width) frame.dataset.width = block.dataset.width;
          block.before(frame);
          if (!block.textContent.trim() && !block.querySelector('img, video')) block.remove();
        } else {
          sceneLinks[0].closest('p')?.after(frame);
        }
      }
      // The window's Settings goes under the paragraph whose ▶ opens it, at the column's width.
      if (kind === 'settings') {
        frame.dataset.width = 'wide';
        sceneLinks[0].closest('p, li')?.after(frame);
      }
      for (const link of sceneLinks) {
        const marker = document.createElement('moss-demo-marker');
        marker.setAttribute('name', sceneOf(link));
        link.replaceWith(marker);
      }
      if (kind !== 'window') {
        const beside = matchMedia('(min-width: 1100px)').matches;
        article.querySelector(beside ? ':scope > h1' : ':scope > p').after(frame);
      } else if (kind !== 'window') {
        // Any other surface follows the paragraph its first ▶ ends, at the column's width.
        article.querySelector('moss-demo-marker')?.closest('p')?.after(frame);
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
// fan-out:begin
// The fan-out plays once when it is on screen, and again when asked. The clip is the clock: each place's
// line is drawn when the clip reaches that place's moment (data-cues, seconds, in the order of the places).
// Without this script, or with reduced motion, the figure is its finished still.
(() => {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches || !("IntersectionObserver" in window)) return;
  const PLACES = ["site", "email", "mastodon", "bluesky"];
  for (const fig of document.querySelectorAll(".fan-out[data-cues]")) {
    const cues = fig.dataset.cues.split(" ").map(Number);
    const again = fig.querySelector(".fan-out__again");
    let clip = null;
    const arrive = (i, on) => { for (const el of fig.querySelectorAll(`.at-${PLACES[i]}`)) el.classList.toggle("is-there", on); };
    const finish = () => { clip = null; delete fig.dataset.live; again.hidden = false; };
    const follow = () => {
      if (!clip) return;
      cues.forEach((t, i) => arrive(i, clip.currentTime >= t));
      if (clip.ended) finish(); else requestAnimationFrame(follow);
    };
    const play = () => {
      const still = [...fig.querySelectorAll("img")].find((i) => i.offsetParent);
      if (!still) return;
      clip = still.nextElementSibling?.matches("video") ? still.nextElementSibling : null;
      if (!clip) {
        clip = Object.assign(document.createElement("video"), { muted: true, playsInline: true, src: still.dataset.clip, className: still.className });
        clip.setAttribute("aria-hidden", "true");
        still.after(clip);
      }
      again.hidden = true;
      PLACES.forEach((_, i) => arrive(i, false));
      fig.dataset.live = "";
      clip.currentTime = 0;
      clip.play().then(follow, () => { clip.remove(); finish(); });
    };
    again.addEventListener("click", play);
    const seen = new IntersectionObserver((entries) => { if (entries.some((e) => e.isIntersecting)) { seen.disconnect(); play(); } }, { threshold: 0.6 });
    seen.observe(fig.querySelector(".fan-out__stage"));
  }
})();
// fan-out:end
