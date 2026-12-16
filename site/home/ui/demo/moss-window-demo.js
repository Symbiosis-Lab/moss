import { string } from './strings.js';
import './moss-demo-marker.js';
import { pointerMarkup } from './demo-frame.js';
import { waitForWindow, runScene } from './window-player.js';

const labels = {
  en: {
    phone: 'The demo runs on a computer.', wider: 'Widen the window to play the demo.',
    share: 'Share link', copied: 'Link copied',
  },
  'zh-hans': {
    phone: '演示需要在电脑上运行。', wider: '请加宽窗口再播放演示。',
    share: '分享链接', copied: '已复制链接',
  },
  'zh-hant': {
    phone: '示範需要在電腦上執行。', wider: '請加寬視窗再播放示範。',
    share: '分享連結', copied: '已複製連結',
  },
};

export function mountWindow(marker) {
  const paragraph = marker.closest('p');
  const figure = paragraph?.nextElementSibling;
  const picture = figure?.querySelector('picture');
  if (!picture) return;
  const lang = document.documentElement.lang.toLowerCase();
  const text = labels[lang] ?? labels.en;
  const phone = matchMedia('(hover:none) and (pointer:coarse) and ((max-width:600px) or (max-height:500px))');
  // The app switches to one pane below two 390px panels. Measure the article,
  // including its gutters, before mounting the side-by-side scene.
  const tooNarrow = () => figure.getBoundingClientRect().width < 782;
  let narrow = tooNarrow();
  const url = new URL('/docs/playground/', location.href);
  const name = marker.hash.slice('#scene='.length);
  url.searchParams.set('sample', '1');
  url.searchParams.set('lang', lang);
  const caption = document.createElement('figcaption');
  caption.setAttribute('aria-live', 'polite');
  figure.append(caption);
  const trigger = document.createElement('moss-demo-marker');
  trigger.setAttribute('name', name);
  marker.replaceWith(trigger);
  figure.insertAdjacentHTML('beforeend', pointerMarkup);
  const pointer = figure.querySelector('.moss-demo__pointer');
  let frame, controller;
  const resume = 'moss-play:' + location.pathname;

  function button(label, action) {
    return Object.assign(document.createElement('button'), { type: 'button', textContent: label, onclick: action });
  }

  async function share({ currentTarget }) {
    const link = new URL(location.href);
    let heading = paragraph.previousElementSibling;
    while (heading && !heading.matches('h2, h3')) heading = heading.previousElementSibling;
    link.hash = heading?.id || '';
    try {
      if (navigator.share) return await navigator.share({ title: document.title, url: link.href });
      await navigator.clipboard.writeText(link.href);
      currentTarget.textContent = text.copied;
    } catch (error) {
      if (error.name !== 'AbortError') window.prompt(text.share, link.href);
    }
  }

  function state(phase) {
    figure.dataset.phase = phase;
    document.dispatchEvent(new CustomEvent('moss-demo-state', { detail: { name, phase } }));
  }

  function stop() {
    controller?.abort();
    controller = null;
    pointer.hidden = true;
    state('stopped');
  }

  function layout(saved) {
    trigger.hidden = phone.matches || narrow;
    figure.toggleAttribute('data-phone', phone.matches);
    figure.toggleAttribute('data-narrow', narrow);
    caption.hidden = !trigger.hidden;
    if (phone.matches) caption.replaceChildren(text.phone, button(text.share, share));
    else caption.replaceChildren(narrow ? text.wider : '');
    if (trigger.hidden) {
      stop();
      frame?.remove();
    } else if (saved) {
      const { y, play } = JSON.parse(saved);
      if (Number.isFinite(y)) scrollTo({ top: y, behavior: 'instant' });
      start(play, true);
    } else start(false);
  }

  async function start(play, resuming = false) {
    stop();
    frame?.remove();
    frame = null;
    controller = new AbortController();
    const { signal } = controller;
    state(play ? 'playing' : 'loading');
    try {
      if (!crossOriginIsolated) {
        if (resuming) throw new Error('Isolation unavailable');
        await navigator.serviceWorker.register('/demo-isolation.js', { scope: location.pathname });
        await navigator.serviceWorker.ready;
        signal.throwIfAborted();
        sessionStorage.setItem(resume, JSON.stringify({ y: scrollY, play }));
        location.reload();
        return;
      }
      const worker = await navigator.serviceWorker.register('/docs/playground/sw.js');
      const installing = worker.installing ?? worker.waiting;
      if (installing) await new Promise((resolve, reject) => {
        installing.addEventListener('statechange', () => {
          if (installing.state === 'activated') resolve();
          if (installing.state === 'redundant') reject(new Error('Window worker failed'));
        }, { signal });
      });
      signal.throwIfAborted();
      frame = document.createElement('iframe');
      frame.title = string(lang, 'window');
      frame.allow = 'cross-origin-isolated';
      frame.src = url.href;
      picture.after(frame);
      const ready = await waitForWindow(frame, signal);
      if (!play) return state('ready');
      const response = await fetch(new URL('scenes/' + name + '.json', import.meta.url), { signal });
      const scene = await response.json();
      signal.throwIfAborted();
      await runScene(ready, pointer, scene, lang, signal, stop);
      if (!signal.aborted) {
        stop();
        state('ended');
      }
    } catch (error) {
      if (signal.aborted) return;
      console.error(error);
      stop();
      state('error');
    }
  }

  trigger.addEventListener('moss-demo-play', () => start(true));
  trigger.addEventListener('moss-demo-stop', () => {
    if (frame) stop();
    else start(false);
  });
  phone.addEventListener('change', () => layout());
  new ResizeObserver(() => {
    const next = tooNarrow();
    if (next === narrow) return;
    narrow = next;
    layout();
  }).observe(figure);
  const saved = sessionStorage.getItem(resume);
  sessionStorage.removeItem(resume);
  layout(saved);
}
