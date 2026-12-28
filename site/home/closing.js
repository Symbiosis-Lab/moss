(() => {
  // The subscriber's newsletter is the language they signed up in: the root
  // (English) is scope '', each language folder is its own scope.
  const subscriptionScope = () => {
    const locale = document.documentElement.lang;
    return locale === 'zh-hans' || locale === 'zh-hant' ? locale : '';
  };
  const ready = (fn) => document.readyState === 'loading'
    ? document.addEventListener('DOMContentLoaded', fn, { once: true })
    : fn();

  // Keep the direct universal link for unsupported browsers, copying and new tabs.
  // Only contact GitHub when someone requests a download. Older releases have no thin DMGs.
  async function macDownload(link, hints) {
    const chip = hints.architecture === 'arm' ? 'apple-silicon' : hints.architecture === 'x86' ? 'intel' : null;
    if (!chip || hints.bitness !== '64') return link.href;
    const response = await fetch('https://api.github.com/repos/Symbiosis-Lab/moss/releases/latest', {
      credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(2000),
    });
    if (!response.ok) return link.href;
    const release = await response.json();
    const name = `moss-${chip}.dmg`;
    if (!/^v\d+\.\d+\.\d+$/.test(release.tag_name) || !release.assets.some(asset => asset.name === name)) return link.href;
    return `https://github.com/Symbiosis-Lab/moss/releases/download/${release.tag_name}/${name}`;
  }

  ready(() => {
    // Not `closingWired`: older cached pages show their form on that flag, and nothing here would submit it.
    if (document.documentElement.dataset.landingWired === 'true') return;
    document.documentElement.dataset.landingWired = 'true';
    const downloads = document.querySelector('#downloads');
    const icon = { macos: 'apple.svg', windows: 'windows.svg', linux: 'linux.svg' };

    if (downloads) {
      const os = navigator.userAgentData?.platform || navigator.platform || '';
      const platform = /iphone|ipad|android/i.test(navigator.userAgent) ? null
        : /^win/i.test(os) ? 'windows' : /linux/i.test(os) ? 'linux' : /mac/i.test(os) ? 'macos' : null;
      const preferred = downloads.querySelector('a[data-platform="' + platform + '"]');
      if (preferred) {
        downloads.querySelector('[data-role="primary"]').dataset.role = 'secondary';
        preferred.dataset.role = 'primary';
        downloads.prepend(preferred.closest('.download-choice'));
      }
      for (const link of downloads.querySelectorAll('[data-platform]')) {
        const platform = link.dataset.platform;
        const img = document.createElement('img');
        img.src = `assets/platforms/${icon[platform]}`;
        img.alt = '';
        img.setAttribute('aria-hidden', 'true');
        link.prepend(img);
        if (platform === 'macos' && navigator.userAgentData?.platform === 'macOS') {
          link.addEventListener('click', async event => {
            if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            let url = link.href;
            try {
              const hints = await navigator.userAgentData.getHighEntropyValues(['architecture', 'bitness']);
              url = await macDownload(link, hints);
            } catch { /* Denied hints or unavailable release metadata leave the universal URL. */ }
            location.assign(url);
          });
        }
      }
    }

    // The messages are in the markup; this only shows the one that applies.
    const say = (which) => document.querySelectorAll('#copy-status [data-status]').forEach((m) => { m.hidden = m.dataset.status !== which; });
    const selectCommand = (code) => {
      const selection = window.getSelection();
      const range = document.createRange();
      range.selectNodeContents(code);
      selection.removeAllRanges();
      selection.addRange(range);
      code.scrollIntoView({ block: 'nearest' });
    };
    const copy = async (button) => {
      const code = button.closest('.command').querySelector('code');
      const value = code.textContent;
      let copied = false;
      try {
        if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(value);
          copied = true;
        }
      } catch (_) {}
      if (!copied) {
        selectCommand(code);
        try { copied = document.execCommand('copy') === true; } catch (_) {}
      }
      if (copied) {
        button.dataset.copied = 'true';
        say('copied');
        setTimeout(() => {
          delete button.dataset.copied;
          say(null);
        }, 1600);
      } else {
        selectCommand(code);
        say('selected');
      }
    };
    document.querySelectorAll('.command [data-copy]').forEach((button) => {
      button.addEventListener('click', () => copy(button));
    });

    // The sign-up itself is moss's subscribe form (home/subscribe.js); the
    // landing only says which newsletter the reader joins.
    const scope = document.querySelector('#beta-form input[name="scope"]');
    if (scope) scope.value = subscriptionScope();
    // subscribe.js exports nothing: its global is declared (and so present) once the script has run.
    if ('mossSubscribe' in window) document.documentElement.dataset.signupWired = 'true';
    // The visit counter counts a click on [data-track]; on success the button
    // only resets the form, so that click is not a sign-up.
    const form = document.querySelector('#beta-form');
    const button = form?.querySelector('button[type="submit"]');
    if (form && button) {
      const track = button.dataset.track;
      form.addEventListener('click', () => {
        if (form.dataset.state !== 'success') return;
        delete button.dataset.track;
        setTimeout(() => { button.dataset.track = track; });
      }, true);
    }

    document.querySelectorAll('a[href="#downloads"]').forEach((link) => {
      link.addEventListener('click', (event) => {
        event.preventDefault();
        const downloads = document.querySelector('#downloads');
        downloads?.scrollIntoView({ behavior: 'auto', block: 'center' });
        window.mossLanding?.openSignup();
        const started = performance.now();
        // The buttons live inside the staged closing scene, so they take the pointer only once it
        // has settled: the focus waits for the scene, not for the scroll.
        const focusDownload = () => {
          const state = window.__state?.();
          const first = downloads?.querySelector('a');
          if (first && !first.closest('[inert]') && state?.shown === 4 && !state.running) first.focus({ preventScroll: true });
          else if (performance.now() - started < 10000) setTimeout(focusDownload, 50);
        };
        focusDownload();
        if ('onscrollend' in window) addEventListener('scrollend', focusDownload, { once: true });
      });
    });
  });
})();
