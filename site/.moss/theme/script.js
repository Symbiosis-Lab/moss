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

// The full window stays in the article. Smaller panels sit beside the text on wide screens.
const sceneLinks = [...document.querySelectorAll('article a[href^="#scene="]')];
if (sceneLinks.length > 0) {
  const demo = (file) => new URL(`../../home/ui/demo/${file}`, window.mossTheme.base).href;
  const sceneOf = (link) => decodeURIComponent(link.getAttribute('href').slice('#scene='.length));
  async function mountDemo() {
    const inline = sceneLinks.find(link => link.closest('p')?.nextElementSibling?.matches('figure:has(img[src*="/write-and-preview."])'));
    const panels = sceneLinks.filter(link => !inline || link.parentElement !== inline.parentElement);
    if (inline) {
      const { mountWindow, activateWorker } = await import(demo('moss-window-demo.js'));
      mountWindow(inline);
      // An isolated article needs an isolated document for its separate Versions frame too.
      if (panels.length && crossOriginIsolated) {
        await activateWorker('/demo-isolation.js', { scope: demo('../app-editor.html') });
      }
    }
    if (!panels.length) return;
    const paragraph = panels[0].closest('p');
    const response = await fetch(demo(`scenes/${sceneOf(panels[0])}.json`));
    if (!response.ok) throw new Error(response.statusText);
    const kind = (await response.json()).surface ?? 'editor';
    await import(demo(`moss-${kind}-demo.js`));
    await import(demo('moss-demo-marker.js'));
    const article = document.querySelector('article');
    const frame = document.createElement(`moss-${kind}-demo`);
    for (const link of panels) {
      const marker = document.createElement('moss-demo-marker');
      marker.setAttribute('name', sceneOf(link));
      link.replaceWith(marker);
    }
    if (inline) return paragraph.after(frame);
    const beside = matchMedia('(min-width: 1100px)').matches;
    article.querySelector(beside ? ':scope > h1' : ':scope > p').after(frame);
  }
  mountDemo().catch((error) => console.error('Could not load the moss demo frame', error));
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
