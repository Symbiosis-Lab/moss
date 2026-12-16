import { string } from './strings.js';

const labels = {
  en: {
    phone: 'The demo runs on a computer.', wider: 'Widen the window to play the demo.',
    share: 'Share link', copied: 'Link copied', tab: 'Opens in a new tab',
    restart: 'Start over', failed: 'Open the demo in a new tab',
  },
  'zh-hans': {
    phone: '演示需要在电脑上运行。', wider: '请加宽窗口再播放演示。',
    share: '分享链接', copied: '已复制链接', tab: '在新标签页打开',
    restart: '重新开始', failed: '在新标签页打开演示',
  },
  'zh-hant': {
    phone: '示範需要在電腦上執行。', wider: '請加寬視窗再播放示範。',
    share: '分享連結', copied: '已複製連結', tab: '在新分頁開啟',
    restart: '重新開始', failed: '在新分頁開啟示範',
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
  const narrow = matchMedia('(max-width:699px)');
  const url = new URL('/docs/playground/', location.href);
  url.searchParams.set('scene', 'write-and-preview');
  url.searchParams.set('lang', lang);
  const caption = document.createElement('figcaption');
  caption.setAttribute('aria-live', 'polite');
  figure.append(caption);
  const play = '▶ ' + string(lang, 'play');
  const weight = '≈ 9 MB';
  let frame, timer;

  function button(label, action) {
    return Object.assign(document.createElement('button'), { type: 'button', textContent: label, onclick: action });
  }

  async function share({ currentTarget }) {
    const link = new URL(location.href);
    link.hash = paragraph.previousElementSibling?.id || '';
    try {
      if (navigator.share) return await navigator.share({ title: document.title, url: link.href });
      await navigator.clipboard.writeText(link.href);
      currentTarget.textContent = text.copied;
    } catch (error) {
      if (error.name !== 'AbortError') window.prompt(text.share, link.href);
    }
  }

  function poster(failed = false) {
    clearTimeout(timer);
    frame?.remove();
    frame = null;
    control.textContent = play;
    control.onclick = start;
    figure.toggleAttribute('data-phone', phone.matches);
    if (phone.matches) caption.replaceChildren(text.phone, button(text.share, share));
    else if (narrow.matches) caption.replaceChildren(text.wider);
    else if (failed || !window.crossOriginIsolated) {
      const link = Object.assign(document.createElement('a'), {
        href: url.href, target: '_blank', rel: 'noopener', textContent: failed ? text.failed : play,
      });
      caption.replaceChildren(link, failed ? weight : weight + ' · ' + text.tab);
    } else caption.replaceChildren(control, weight);
  }

  function expectReply() {
    clearTimeout(timer);
    timer = setTimeout(() => poster(true), 90000);
  }

  function start() {
    frame = document.createElement('iframe');
    frame.title = string(lang, 'window');
    frame.allow = 'cross-origin-isolated';
    frame.src = url.href;
    picture.after(frame);
    expectReply();
    control.textContent = string(lang, 'stop');
    control.onclick = () => poster();
    caption.replaceChildren(control);
  }

  const control = button(play, start);
  window.addEventListener('message', ({ origin, source, data }) => {
    if (!frame || source !== frame.contentWindow || origin !== url.origin) return;
    const state = data?.mossDemo;
    if (!['playing', 'stopped', 'ended', 'error'].includes(state)) return;
    clearTimeout(timer);
    if (state === 'error') return poster(true);
    const playing = state === 'playing';
    control.textContent = playing ? string(lang, 'stop') : text.restart;
    control.onclick = () => {
      frame.contentWindow.postMessage({ mossDemo: playing ? 'stop' : 'restart' }, url.origin);
      expectReply();
    };
  });
  for (const query of [phone, narrow]) query.addEventListener('change', () => poster());
  poster();
}
