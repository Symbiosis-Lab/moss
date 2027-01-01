import { string } from './strings.js?v=steps5';
import './moss-demo-marker.js?v=steps5';
import { setTheme } from './surfaces/editor.js';
import { demoHint, pageTheme, pointerMarkup, reportFailure, resolveChain } from './demo-frame.js?v=steps5';
import { waitForWindow, runScene } from './window-player.js?v=steps5';

const labels = {
  de: {
    phone: 'Die Demo läuft auf einem Computer.', wider: 'Verbreitere das Fenster, um die Demo abzuspielen.',
    share: 'Link teilen', copied: 'Link kopiert',
  },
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

export async function activateWorker(url, options) {
  const registration = await navigator.serviceWorker.register(url, options);
  const worker = registration.installing ?? registration.waiting;
  if (!worker) return;
  await new Promise((resolve, reject) => {
    const check = () => {
      if (worker.state === 'activated') resolve();
      else if (worker.state === 'redundant') reject(new Error('Demo worker failed'));
      else worker.addEventListener('statechange', check, { once: true });
    };
    check();
  });
}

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
  let name = marker.hash.slice('#scene='.length);
  url.searchParams.set('sample', name === 'write-and-preview' ? 'folder' : '1');
  url.searchParams.set('lang', lang);
  const caption = document.createElement('figcaption');
  caption.setAttribute('aria-live', 'polite');
  figure.append(caption);
  const links = [...paragraph.querySelectorAll('a[href^="#scene="]')];
  const triggers = links.map(link => {
    // Give each Play button its own sentence as an accessible description.
    if (links.length > 1) {
      const sentence = document.createElement('span');
      while (link.previousSibling && !link.previousSibling.matches?.('[data-demo-sentence]')) {
        sentence.prepend(link.previousSibling);
      }
      sentence.dataset.demoSentence = '';
      link.before(sentence);
      sentence.append(link);
    }
    const trigger = document.createElement('moss-demo-marker');
    trigger.setAttribute('name', link.hash.slice('#scene='.length));
    link.replaceWith(trigger);
    return trigger;
  });
  figure.insertAdjacentHTML('beforeend', pointerMarkup);
  const pointer = figure.querySelector('.moss-demo__pointer');
  const hint = demoHint(figure, 'typeHere');
  let frame, controller;
  function syncTheme() {
    if (frame?.contentDocument?.documentElement) setTheme(frame.contentDocument, pageTheme());
  }
  new MutationObserver(syncTheme).observe(document.documentElement, {
    attributes: true, attributeFilter: ['data-theme'],
  });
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
    hint(phase);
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
    const hidden = phone.matches || narrow || !isSecureContext;
    figure.previousElementSibling.hidden = hidden;
    for (const trigger of triggers) trigger.hidden = hidden;
    figure.toggleAttribute('data-phone', phone.matches);
    figure.toggleAttribute('data-narrow', narrow);
    caption.hidden = !hidden;
    if (phone.matches) caption.replaceChildren(text.phone, button(text.share, share));
    else caption.replaceChildren(narrow ? text.wider : '');
    if (hidden) {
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
    if (play) name = play;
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
      await activateWorker('/docs/playground/sw.js');
      signal.throwIfAborted();
      frame = document.createElement('iframe');
      frame.title = string(lang, 'window');
      frame.allow = 'cross-origin-isolated';
      frame.src = url.href;
      picture.after(frame);
      const ready = await waitForWindow(frame, signal);
      syncTheme();
      if (!play) return state('ready');
      for (const step of await resolveChain(name)) {
        signal.throwIfAborted();
        const instant = step.name !== name || matchMedia('(prefers-reduced-motion: reduce)').matches;
        await runScene(ready, pointer, step.scene, lang, signal, stop, instant);
      }
      if (!signal.aborted) {
        stop();
        state('ended');
      }
    } catch (error) {
      if (signal.aborted) return;
      reportFailure(error);
      stop();
      state('error');
    }
  }

  // Window markers control only their adjacent figure, even beside another demo.
  paragraph.addEventListener('moss-demo-play', event => {
    event.stopPropagation();
    start(event.detail.name);
  });
  paragraph.addEventListener('moss-demo-stop', event => {
    event.stopPropagation();
    if (frame) stop();
    else start(false);
  });
  phone.addEventListener('change', () => layout());
  // Only the window's width changes the figure's. A ResizeObserver here, beside the one on the article
  // that holds the figure, makes WebKit report undelivered notifications while the page loads.
  addEventListener('resize', () => {
    const next = tooNarrow();
    if (next === narrow) return;
    narrow = next;
    layout();
  });
  const saved = sessionStorage.getItem(resume);
  sessionStorage.removeItem(resume);
  layout(saved);
}
