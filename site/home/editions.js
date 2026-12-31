
// Enhance moss's translation links without guessing which editions exist.
;(() => {
  const group = document.querySelector('.nav-lang-toggle');
  if (!group || !('popover' in HTMLElement.prototype)) return;
  const current = document.documentElement.lang.toLowerCase();
  const langs = {
    de: ['Deutsch', 'Sprache'],
    en: ['English', 'Language'],
    'zh-hans': ['简体中文', '语言'],
    'zh-hant': ['繁體中文', '語言']
  };
  const links = new Map(Array.from(group.querySelectorAll('a[hreflang]'), a => [a.hreflang.toLowerCase(), a]));
  if (!langs[current] || !links.size || [...links.keys()].some(lang => !langs[lang])) return;

  const [name, label] = langs[current];
  // The homepage writes its own button and panel; moss's generated list of links is turned into them.
  let trigger = group.querySelector('.edition-button'), panel = group.querySelector('#editions');
  if (!trigger) {
    trigger = document.createElement('button');
    trigger.type = 'button';
    trigger.className = 'edition-button';
    trigger.setAttribute('aria-label', label + ' · ' + name);
    trigger.innerHTML = '<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 5h13M8.5 2v3M13 5C12 10 8 14 3 16M5 8c1.5 3 3.5 5 6 6M12 22l5-12 5 12M14 18h6"/></svg><span></span>';
    trigger.lastElementChild.textContent = name;
    panel = document.createElement('div');
    panel.id = 'editions';
    panel.popover = 'auto';
    trigger.popoverTargetElement = panel;
    for (const [lang, [title]] of Object.entries(langs)) {
      const row = lang === current ? document.createElement('span') : links.get(lang);
      if (!row) continue;
      if (lang === current) row.setAttribute('aria-current', 'page');
      row.lang = lang;
      row.textContent = title;
      row.removeAttribute('aria-label');
      panel.append(row);
    }
    group.setAttribute('aria-label', label);
    group.replaceChildren(trigger, panel);
  }

  function position() {
    const box = trigger.getBoundingClientRect();
    panel.style.right = Math.max(8, document.documentElement.clientWidth - box.right) + 'px';
    panel.style.top = box.bottom + 5 + 'px';
  }
  panel.addEventListener('beforetoggle', e => {
    if (e.newState === 'open') position();
  });
  panel.addEventListener('toggle', () => {
    if (panel.matches(':popover-open')) window.addEventListener('resize', position);
    else window.removeEventListener('resize', position);
  });
  group.addEventListener('focusout', e => {
    if (e.relatedTarget && !group.contains(e.relatedTarget)) panel.hidePopover();
  });
  group.addEventListener('keydown', e => {
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    panel.showPopover();
    const rows = Array.from(panel.querySelectorAll('a'));
    let i = rows.indexOf(e.target);
    if (e.key === 'Home') i = 0;
    if (e.key === 'End') i = rows.length - 1;
    if (e.key === 'ArrowDown') i++;
    if (e.key === 'ArrowUp') i = i <= 0 ? rows.length - 1 : i - 1;
    rows[i % rows.length].focus();
  });
  // A language choice applies to this visit, not every future page.
  const home = group.matches('.language-picker');
  if (!home && !document.body.dataset.path?.includes('/docs/')) return;

  const offers = {
    de: ['Auf Deutsch lesen', 'Schließen'],
    en: ['Read in English', 'Dismiss'],
    'zh-hans': ['阅读简体中文版', '关闭'],
    'zh-hant': ['閱讀繁體中文版', '關閉']
  };
  const preferred = navigator.languages.map(tag => {
    const locale = new Intl.Locale(tag);
    if (locale.language === 'zh') return 'zh-' + locale.maximize().script.toLowerCase();
    return locale.language;
  }).find(lang => Object.hasOwn(offers, lang));
  if (!preferred || preferred === current || !links.has(preferred)) return;
  const dest = links.get(preferred);
  if (!home && !dest.pathname.includes('/docs/')) return;

  const hint = document.createElement('div');
  hint.id = 'edition-hint';
  hint.lang = preferred;
  hint.popover = 'manual';
  const read = document.createElement('a');
  read.href = dest.href;
  read.hreflang = preferred;
  read.textContent = offers[preferred][0] + ' →';
  const close = document.createElement('button');
  close.type = 'button';
  close.textContent = '×';
  close.setAttribute('aria-label', offers[preferred][1]);
  hint.append(read, close);


  const place = () => {
    if (!hint.isConnected) return;
    const box = trigger.getBoundingClientRect();
    const detached = box.top < 0 || !box.width;
    hint.toggleAttribute('data-detached', detached);
    hint.style.right = Math.max(8, document.documentElement.clientWidth - box.right) + 'px';
    hint.style.top = detached ? '12px' : box.bottom + 12 + 'px';
    hint.style.setProperty('--tip', box.width / 2 + 'px');
  };
  const events = new AbortController();
  const options = {signal: events.signal};
  let timer;
  const remove = () => { clearTimeout(timer); events.abort(); hint.remove(); };
  const dismiss = () => {
    if (hint.contains(document.activeElement)) trigger.focus({preventScroll:true});
    remove();
  };
  close.addEventListener('click', dismiss);
  document.addEventListener('keydown', e => { if (e.key === 'Escape') hint.isConnected ? dismiss() : remove(); }, options);
  panel.addEventListener('beforetoggle', remove, options);
  window.addEventListener('scroll', place, options);
  window.addEventListener('resize', place, options);
  window.addEventListener('pagehide', remove, options);
  const schedule = () => {
    clearTimeout(timer);
    if (document.hidden || document.readyState !== 'complete' || hint.isConnected) return;
    timer = setTimeout(() => {
      if (document.querySelector(':popover-open, dialog[open]')) return remove();
      group.append(hint);
      place();
      hint.showPopover();
    }, 1100);
  };
  document.addEventListener('visibilitychange', schedule, options);
  window.addEventListener('load', schedule, options);
  schedule();
})();
