import('/home/editions.js');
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
  const demo = (file) => {
    const url = new URL(`../../home/ui/demo/${file}`, window.mossTheme.base);
    if (file.endsWith('.js')) url.search = 'v=steps5';
    return url.href;
  };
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
  // A browser cuts off a page's requests as it leaves; that is not a failure to report.
  let leaving = false;
  addEventListener('beforeunload', () => { leaving = true; });
  mountDemo().catch((error) => { if (!leaving) console.error('Could not load the moss demo frame', error); });
}

// Keep the platform name when the full download label no longer fits.
(() => {
  const row = document.querySelector('article .moss-buttons:has(> [href$=".dmg"])');
  if (!row) return;
  const platform = navigator.userAgentData?.platform || navigator.platform || '';
  const phone = /iphone|ipad|android/i.test(navigator.userAgent) || (platform === 'MacIntel' && navigator.maxTouchPoints > 1);
  const file = phone ? null : /^win/i.test(platform) ? '.exe' : /linux/i.test(platform) ? '.deb' : /mac/i.test(platform) ? '.dmg' : null;
  const mine = file && row.querySelector(`[href$="${file}"]`);
  const label = row.firstElementChild.firstChild.data;
  for (const button of row.children) {
    const name = button.firstChild;
    button.dataset.platform = name.data.includes('macOS') ? 'macOS' : name.data;
    name.data = button.dataset.platform;
    button.dataset.role = button === mine ? 'primary' : 'secondary';
  }
  if (mine) {
    row.prepend(mine);
    const small = matchMedia('(max-width: 32rem)');
    const update = () => { mine.firstChild.data = small.matches ? mine.dataset.platform : label.replace('macOS', mine.dataset.platform); };
    update();
    small.addEventListener('change', update);
  }
  const notes = row.parentElement.querySelectorAll(':scope > p:has(> [href*="/latest/download/"])');
  const show = button => {
    for (const note of notes) note.toggleAttribute('data-away', note.querySelector('a').href !== button?.href);
  };
  show(mine);
  const hover = matchMedia('(hover: hover)');
  row.addEventListener('pointerover', event => {
    if (hover.matches) show(event.target.closest('a') ?? mine);
  });
  row.addEventListener('pointerleave', () => show(row.querySelector('a:focus-visible') ?? mine));
  row.addEventListener('focusin', event => { if (hover.matches) show(event.target); });
  row.addEventListener('focusout', () => show(mine));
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

// The built-in Copy control needs the secure Clipboard API. A private HTTP preview lacks it.
(() => {
  const line = document.querySelector('body[data-path$="/docs/"] article > .moss-code-line');
  if (!line || navigator.clipboard?.writeText || line.querySelector('.moss-copy')) return;
  const [copy, copied, manual] = {
    de: ['Kopieren', 'Kopiert', 'Markiert. Mit ⌘C oder Strg+C kopieren.'],
    'zh-hans': ['复制', '已复制', '已选中，请按 ⌘C 或 Ctrl+C'],
    'zh-hant': ['複製', '已複製', '已選取，請按 ⌘C 或 Ctrl+C'],
  }[document.documentElement.lang.toLowerCase()] ?? ['Copy', 'Copied', 'Selected. Press ⌘C or Ctrl+C to copy.'];
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'moss-copy';
  button.setAttribute('aria-label', copy);
  button.dataset.done = copied;
  const status = document.createElement('span');
  status.className = 'visually-hidden';
  status.setAttribute('role', 'status');
  line.append(button, status);
  let timer;
  button.addEventListener('click', () => {
    const selection = getSelection();
    selection.selectAllChildren(line.querySelector('code'));
    let ok = false;
    try { ok = document.execCommand('copy'); } catch {}
    clearTimeout(timer);
    status.textContent = ok ? copied : manual;
    status.classList.toggle('visually-hidden', ok);
    button.toggleAttribute('data-copied', ok);
    if (ok) selection.removeAllRanges();
    timer = setTimeout(() => {
      button.removeAttribute('data-copied');
      status.textContent = '';
      status.className = 'visually-hidden';
    }, ok ? 1600 : 5000);
  });
})();
