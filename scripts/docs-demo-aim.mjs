// Watches a demo scene play for two things a reader sees go wrong without any error:
//   - a pointer press whose dot is not on the control it clicks (`presses`), and
//   - a step after which the editor holds another page than the preview shows (`opens`),
//     the preview given a moment to catch up.
// `watchAim` installs the watch in the page before the scene plays; `readAim` returns what it saw.
// Used by check-docs-demo.mjs and by the audit run against the built docs.

const PREVIEW_CATCH_UP_MS = 3000;

export async function watchAim(page, tag) {
  await page.evaluate(([selector, catchUpMs]) => {
    const el = document.querySelector(selector);
    const { driver, pointerEl } = el;
    const aim = { presses: [], opens: [], step: 0, current: null, editorPath: null };
    window.__aim = aim;

    // A box in this page's viewport, through every frame that holds it.
    const onPage = (rect, doc) => {
      let { left, top, right, bottom } = rect;
      for (let win = doc.defaultView; win !== window && win.frameElement; win = win.parent) {
        const outer = win.frameElement.getBoundingClientRect();
        const dx = outer.left + win.frameElement.clientLeft;
        const dy = outer.top + win.frameElement.clientTop;
        left += dx; right += dx; top += dy; bottom += dy;
      }
      return { left, top, right, bottom };
    };
    const targetOf = (name) => el.surface.findTarget(el.frame.contentDocument, name);
    const boxOf = (target) => {
      const rect = target.getBoundingClientRect?.() ?? target.getClientRects()[0];
      return rect && onPage(rect, target.ownerDocument ?? target.startContainer.ownerDocument);
    };
    // A target is an element, or a Range over a word; the pointer is on it when what a click would
    // reach there is it, or inside it.
    const reaches = (target, hit) => (target.intersectsNode ? target.intersectsNode(hit) : target.contains(hit));

    // What is under the dot, found the way a click would: down through every frame and shadow root.
    const under = (x, y) => {
      let root = document;
      let hit = null;
      for (;;) {
        hit = root.elementFromPoint(x, y);
        if (hit?.shadowRoot && hit.shadowRoot !== root) { root = hit.shadowRoot; continue; }
        if (!hit?.contentDocument) return hit;
        const rect = hit.getBoundingClientRect();
        x -= rect.left + hit.clientLeft;
        y -= rect.top + hit.clientTop;
        root = hit.contentDocument;
      }
    };

    // One press per step, measured before the page reacts to it: a click redraws what it lands on.
    const record = (target) => {
      const { step, verb, name } = aim.current;
      aim.current.seen = true;
      const dot = pointerEl.querySelector('.moss-demo__pointer-dot').getBoundingClientRect();
      const x = dot.left + dot.width / 2;
      const y = dot.top + dot.height / 2;
      const box = target && boxOf(target);
      const hit = under(x, y);
      const landed = !!(hit && target && reaches(target, hit));
      const miss = box ? Math.max(box.left - x, x - box.right, box.top - y, y - box.bottom, 0) : null;
      aim.presses.push({ step, verb, name, miss: miss === null ? 'no target' : Math.round(miss * 10) / 10, x: Math.round(x), y: Math.round(y), landed, hit: hit && `${hit.localName}${hit.id ? '#' + hit.id : ''}.${[...hit.classList].join('.')}`, box: box && Object.fromEntries(Object.entries(box).map(([k, v]) => [k, Math.round(v)])) });
    };
    // The driver dispatches a click, right-click or double-click on the target itself: the first
    // such event of a step is its press.
    let watched = null;
    const onPress = (event) => { if (aim.current && !aim.current.seen && aim.current.verb !== 'write') record(event.composedPath()[0]); };
    (function watchFrame() {
      const doc = el.frame.contentDocument;
      if (doc && doc !== watched) {
        for (const type of ['mousedown', 'click', 'contextmenu', 'dblclick']) doc.addEventListener(type, onPress, true);
        watched = doc;
      }
      requestAnimationFrame(watchFrame);
    })();
    // Writing presses at the end of the text with no event of its own; nothing has changed yet.
    new MutationObserver(() => {
      if (pointerEl.dataset.button == null || aim.current?.verb !== 'write' || aim.current.seen) return;
      let target = null;
      try { target = targetOf(aim.current.name); } catch { /* a surface that does not know the name has no box */ }
      record(target);
    }).observe(pointerEl, { attributes: true, attributeFilter: ['data-button'] });

    // The page the editor itself reports having loaded, not the address the window reads.
    const editorPath = () => (el.frame.contentWindow?.__editor?.path ?? '').replace(/^\/vault\/[^/]+\//, '');
    const shownPath = () => el.previewFrame?.contentDocument?.documentElement.dataset.path ?? null;
    // Without the editor's own report there is nothing to hold the preview to, and a pass would mean nothing.
    if (el.previewFrame && !editorPath()) throw new Error('watchAim: the editor reports no open page (__editor.path)');
    aim.editorPath = editorPath();
    aim.pending = [];

    const after = (step, verb, name) => {
      if (!el.previewFrame) return;
      const path = editorPath();
      if (path === aim.editorPath) return;
      aim.editorPath = path;
      const rec = { step, verb, name, editor: path, shown: shownPath() };
      aim.opens.push(rec);
      aim.pending.push(new Promise((done) => {
        const end = Date.now() + catchUpMs;
        (function poll() {
          rec.shown = shownPath();
          if (rec.shown === rec.editor || Date.now() > end) return done();
          setTimeout(poll, 50);
        })();
      }));
    };

    for (const verb of ['click', 'context', 'dblclick', 'write']) {
      const original = driver[verb]?.bind(driver);
      if (!original) continue;
      driver[verb] = async (name, ...rest) => {
        const step = aim.step++;
        aim.current = { step, verb, name };
        try {
          return await original(name, ...rest);
        } finally {
          if (!aim.current.seen) aim.presses.push({ step, verb, name, miss: 'no press' });
          aim.current = null;
          after(step, verb, name);
        }
      };
    }
  }, [tag, PREVIEW_CATCH_UP_MS]);
}

/** What the watch saw, once every preview has had its moment to catch up. */
export async function readAim(page) {
  await page.evaluate(() => Promise.all(window.__aim.pending));
  return page.evaluate(() => ({ presses: window.__aim.presses, opens: window.__aim.opens }));
}

/** The presses that missed their target by more than `slackPx`, and the opens whose preview stayed behind. */
export function aimFaults({ presses, opens }, slackPx = 1) {
  return [
    ...presses.filter((p) => !p.landed || p.miss === 'no target' || p.miss > slackPx)
      .map((p) => p.miss === 'no press' ? `step ${p.step} ${p.verb} "${p.name}": the pointer never pressed` : `step ${p.step} ${p.verb} "${p.name}": pointer at ${p.x},${p.y} is over ${p.hit}, target box ${JSON.stringify(p.box)}, off by ${p.miss}`),
    ...opens.filter((o) => o.shown !== o.editor)
      .map((o) => `step ${o.step} ${o.verb} "${o.name}": editor holds ${o.editor}, preview shows ${o.shown}`),
  ];
}
