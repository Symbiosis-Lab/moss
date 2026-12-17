// Turns player.js's verbs into actions inside a framed surface: typing, clicking or right-clicking
// a named target, moving the pointer overlay. Knows nothing about scenes, markers, or when
// playback starts or stops — see docs/reference/docs-demo.md's module boundaries. Also knows nothing
// about any ONE surface: `findTarget` comes in as a dependency from whichever surface adapter
// (site/home/ui/demo/surfaces/*.js) demo-frame.js is driving, so this module has no import of its
// own to change when a second surface is added.

const PRESS_DIP_SCALE = 0.88;
const RING_EXPAND_SCALE = 2.4;

// Pace (docs/reference/docs-demo.md, "Pace") — every timing beat the driver uses, in ONE table, each
// row with the one-line reason the README gives. A demonstration is watched, not caused, so these
// are not interface-transition numbers (100-500ms): the viewer has to find the pointer, follow it,
// see the press, and take in what appeared.
const PACE = {
  // Travel: clamp(500, 450 + 0.5 x distance_px, 1000) ms, ease-in-out. Deliberate human pointing
  // takes 0.8-1.5s; slower than about a second drags. Scaled with distance so short hops aren't
  // sluggish.
  travelMinMs: 500,
  travelBaseMs: 450,
  travelPerPxMs: 0.5,
  travelMaxMs: 1000,
  // Dwell on the target before pressing: eye re-aim (~200ms) plus one fixation (~200ms). A
  // right-click's result is less expected, so it gets longer.
  dwellLeftMs: 400,
  dwellRightMs: 600,
  // Press: click feedback reads at 100-200ms, so the dot's dip is ~150ms; the ring's own fade
  // continues ~500ms, overlapping the hold below rather than blocking it.
  pressDipMs: 150,
  pressRingMs: 500,
  // Hold after the result appears: ~200ms to look at each new item, capped at five because a
  // viewer samples a menu rather than reading it. `reveals` is a number on the step (default 2);
  // the last step of a scene holds too — nothing here special-cases "last", since every click/
  // context step already carries its own hold regardless of position.
  holdBaseMs: 400,
  holdPerRevealMs: 200,
  holdRevealCap: 5,
  defaultReveals: 2,
  // Gap between a double-click's two presses: fast enough to read as one gesture, slow enough for
  // each press's own dip/ring to register on its own — a double click should LOOK like two
  // presses (docs/reference/docs-demo.md, "The pointer"), not one blurred one.
  dblclickGapMs: 180,
  // How long a step's own target may take to render before giving up: not a beat the viewer
  // watches, so it is generous rather than paced — a previous step's own effect (a menu opening, a
  // mode swap) may still be rendering when the next step goes looking for its target.
  targetWaitMs: 4000,
  // Fixed per-character cadence for typeInto: a name in a small field needs no human rhythm.
  typeIntoCharMs: 55,
};

/** Travel duration for a glide of `distancePx` (docs/reference/docs-demo.md, "Pace"). Pure function —
 * no DOM, no timers — so its clamp boundaries are unit-testable without a browser. Also used by
 * check-demo-scenes.mjs and check-docs-demo.mjs to pace-bound a scene without a browser. */
export function travelDurationMs(distancePx) {
  const raw = PACE.travelBaseMs + PACE.travelPerPxMs * distancePx;
  return Math.min(PACE.travelMaxMs, Math.max(PACE.travelMinMs, raw));
}

/** Hold duration once a step's result has appeared (docs/reference/docs-demo.md, "Pace"). `reveals` is
 * the step's own count of what just appeared; missing/undefined falls back to PACE.defaultReveals.
 * Pure function, same reason as travelDurationMs above. */
export function holdAfterResultMs(reveals) {
  const n = reveals ?? PACE.defaultReveals;
  return PACE.holdBaseMs + PACE.holdPerRevealMs * Math.min(n, PACE.holdRevealCap);
}

function dwellMs(button) {
  return button === 'right' ? PACE.dwellRightMs : PACE.dwellLeftMs;
}

/** Resolves `true` once `ms` elapses, or `false` the instant `signal` aborts — the same
 * true-means-completed / false-means-interrupted convention every other driver step already uses
 * (glideTo, press). Every dwell/hold below is one of these, so none of them can outlive the load
 * that started them. */
function sleep(ms, signal) {
  if (signal?.aborted) return Promise.resolve(false);
  return new Promise((resolve) => {
    const timer = setTimeout(() => { cleanup(); resolve(true); }, ms);
    const onAbort = () => { cleanup(); resolve(false); };
    function cleanup() {
      clearTimeout(timer);
      signal?.removeEventListener('abort', onAbort);
    }
    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

/** Waits, bounded and abortable, for a named target to exist in `doc`. A step's target may not be
 * there yet because the previous step's own effect — a menu opening, a mode swap — is still
 * rendering; this lives here, once, rather than as a sleep verb in a scene, so every click/context
 * step benefits instead of only the scenes that happen to need it (docs/reference/docs-demo.md keeps the
 * verb table free of timing hacks on purpose). Resolves the element as soon as it appears; rejects
 * with an AbortError if `signal` aborts first, or after PACE.targetWaitMs. Exported for its test. */
export function waitForTarget(resolveTarget, doc, name, signal) {
  const immediate = resolveTarget(doc, name);
  if (immediate) return Promise.resolve(immediate);
  return new Promise((resolve, reject) => {
    if (signal?.aborted) { reject(new DOMException('Aborted', 'AbortError')); return; }
    const timer = setTimeout(() => {
      cleanup();
      reject(new Error(`Target "${name}" did not appear in time`));
    }, PACE.targetWaitMs);
    const recheck = () => {
      const el = resolveTarget(doc, name);
      if (el) { cleanup(); resolve(el); }
    };
    // A resolver may scroll to bring its target in; a scroll over content already drawn mutates nothing.
    const observer = new MutationObserver(recheck);
    const onAbort = () => { cleanup(); reject(new DOMException('Aborted', 'AbortError')); };
    function cleanup() {
      observer.disconnect();
      doc.removeEventListener('scroll', recheck, true);
      clearTimeout(timer);
      signal?.removeEventListener('abort', onAbort);
    }
    signal?.addEventListener('abort', onAbort, { once: true });
    observer.observe(doc.documentElement, { childList: true, subtree: true, attributes: true });
    doc.addEventListener('scroll', recheck, true);
  });
}

/** waitForTarget, but resolves `null` instead of rejecting on an abort — every driver method below
 * treats "the reader interrupted us while we waited" exactly like any other interrupted step. A
 * genuine timeout or an unknown-target-name error still propagates: those are real failures. */
async function awaitTarget(resolveTarget, doc, name, signal) {
  try {
    return await waitForTarget(resolveTarget, doc, name, signal);
  } catch (error) {
    if (error?.name === 'AbortError') return null;
    throw error;
  }
}

// waitForTarget confirms that the target exists, not that it has stopped moving: rows still
// mounting from the step before push it along for ~140ms. glideTo reads the rect once, so a read
// mid-move would leave the pointer resting beside the target, though the press itself reads the
// rect afresh and lands. Bounded, so a target that never stops cannot hang playback.
const RECT_SETTLE_STABLE_FRAMES = 2;
const RECT_SETTLE_MAX_FRAMES = 20; // ~330ms at 60fps — comfortably past the ~140ms above
function waitForRectStable(el, signal) {
  return new Promise((resolve) => {
    let lastKey = null;
    let stableCount = 0;
    let frame = 0;
    function tick() {
      if (signal?.aborted) { resolve(); return; }
      const r = el.getBoundingClientRect();
      const key = `${r.top},${r.left},${r.width},${r.height}`;
      stableCount = key === lastKey ? stableCount + 1 : 0;
      lastKey = key;
      frame += 1;
      if (stableCount >= RECT_SETTLE_STABLE_FRAMES || frame >= RECT_SETTLE_MAX_FRAMES) { resolve(); return; }
      requestAnimationFrame(tick);
    }
    requestAnimationFrame(tick);
  });
}

/**
 * @param {{
 *   frame: HTMLIFrameElement,
 *   frameWrap: HTMLElement,
 *   pointerEl: HTMLElement,
 *   findTarget: (doc: Document, name: string) => Element | null,
 * }} deps `findTarget` comes from the active surface adapter
 *   (site/home/ui/demo/surfaces/*.js) — demo-frame.js supplies it, so this module never imports a
 *   surface directly.
 */
/** `el`'s box in this page's viewport, through any frames that hold it (the window's editor sits
 * inside the window's own frame). */
function rectOnPage(el) {
  const rect = el.getBoundingClientRect();
  let { left, top } = rect;
  for (let win = el.ownerDocument.defaultView; win !== window && win.frameElement; win = win.parent) {
    const outer = win.frameElement.getBoundingClientRect();
    left += outer.left + win.frameElement.clientLeft;
    top += outer.top + win.frameElement.clientTop;
  }
  return { left, top };
}

export function createDriver({ frame, frameWrap, pointerEl, findTarget, feedback }) {
  // `pointerEl` must already be shown: hidden, its `offsetWidth` is 0 and the pointer lands half
  // its size below and right of the target.
  function pointerTargetXY(el) {
    const frameRect = rectOnPage(frame);
    const hostRect = frameWrap.getBoundingClientRect();
    const targetRect = el.getBoundingClientRect();
    // CSS owns the pointer's size (demo.css); measuring it here keeps that the only place
    // that does, instead of a second constant here that CSS could silently drift from.
    const size = pointerEl.offsetWidth;
    return {
      x: frameRect.left - hostRect.left - frameWrap.clientLeft + targetRect.left + targetRect.width / 2 - size / 2,
      y: frameRect.top - hostRect.top - frameWrap.clientTop + targetRect.top + targetRect.height / 2 - size / 2,
    };
  }

  // The iframe-local center of `el`, for a real MouseEvent dispatched inside the framed
  // document — a different coordinate space from pointerTargetXY above, which positions the host
  // page's own pointer overlay relative to frameWrap instead.
  function centerOf(el) {
    const rect = el.getBoundingClientRect();
    return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
  }

  function pointerPosition() {
    const dot = centerOf(pointerEl);
    const pane = rectOnPage(frame);
    return { x: dot.x - pane.left - frame.clientLeft, y: dot.y - pane.top - frame.clientTop };
  }

  function hover() {
    const { x, y } = pointerPosition();
    feedback.hover(frame.contentDocument.elementFromPoint(x, y));
  }

  function hidePointer() {
    feedback?.clear();
    pointerEl.hidden = true;
  }

  // The pointer's last animated-to position, in frameWrap-local px — parsed back out of its own
  // inline transform (glideTo's `from`) rather than tracked as separate state, so there is exactly
  // one place (the transform) that can disagree with itself. Used only to scale travel duration by
  // distance (docs/reference/docs-demo.md, "Pace"); defaults to (0, 0), the pointer's initial position.
  function currentPointerXY() {
    const match = /translate\(([-\d.]+)px,\s*([-\d.]+)px\)/.exec(pointerEl.style.transform || '');
    return match ? { x: parseFloat(match[1]), y: parseFloat(match[2]) } : { x: 0, y: 0 };
  }

  /** Glides the pointer to `el`'s center, scaled and eased per PACE.travel* (docs/reference/docs-demo.md,
   * "Pace"). The Web Animations API, not a CSS transition plus a matching sleep, is the pointer's
   * one owner of how long that takes: the click below awaits the animation's own `.finished`
   * instead of racing a separately-tracked duration. Resolves false, without moving the pointer to
   * its target position, if `signal` aborts mid-glide. */
  async function glideTo(el, signal, move) {
    // Un-hide before measuring the target (pointerTargetXY's own comment): reading
    // pointerEl.offsetWidth while still `hidden` (display:none) would read 0.
    pointerEl.hidden = false;
    const { x, y } = pointerTargetXY(el);
    const from = currentPointerXY();
    const distance = Math.hypot(x - from.x, y - from.y);
    const animation = pointerEl.animate(
      [{ transform: `translate(${from.x}px, ${from.y}px)` }, { transform: `translate(${x}px, ${y}px)` }],
      { duration: travelDurationMs(distance), easing: 'ease-in-out', fill: 'forwards' },
    );
    let tick;
    function track() {
      if (move) move();
      else hover();
      tick = requestAnimationFrame(track);
    }
    if (feedback || move) track();
    const onAbort = () => animation.cancel();
    signal?.addEventListener('abort', onAbort, { once: true });
    try {
      await animation.finished;
    } catch {
      return false; // cancelled mid-glide
    } finally {
      signal?.removeEventListener('abort', onAbort);
      if (tick) cancelAnimationFrame(tick);
    }
    animation.commitStyles();
    animation.cancel(); // release the effect now that the inline style carries the final position
    return true;
  }

  /** Waits out the dwell before a press (docs/reference/docs-demo.md, "Pace") — longer before a
   * right-click, whose result is less expected. Resolves false, same convention as every other
   * step here, if `signal` aborts mid-dwell. */
  function dwell(button, signal) {
    return sleep(dwellMs(button), signal);
  }

  // The dip/ring Animation objects the last press() call created (Web Animations API, from
  // dot.animate()/ring.animate() below) — tracked explicitly so a back-to-back press can cancel
  // exactly those two rather than querying `element.getAnimations()`, which returns EVERY
  // animation affecting the element, including the declarative CSS `moss-demo-hollow` keyframe a
  // right-click's own `data-button="right"` mutation (below) just triggered on the same `dot`.
  // Calling `.cancel()` on that CSSAnimation object the instant it starts is what silently killed
  // the hollow look entirely (confirmed with an instrumented `getAnimations()`/MutationObserver
  // probe in both engines: the hollow keyframe reports `playState: "running"` one synchronous
  // call after `data-button` is set, then never renders a single hollow frame afterwards) — not
  // "too early", but never at all, which is what an owner watching for it reports as "too early"
  // (no hollow at the press they expected, so the next thing they see — the solid dot already
  // mid-glide toward the NEXT target — reads as the look never having arrived on time). Tracking
  // our own two animations here fixes that without weakening the "a still-running previous press
  // is cancelled first" guarantee the comment below still describes.
  let activeDip = null;
  let activeGlow = null;

  /** Presses the pointer (docs/reference/docs-demo.md, "The pointer"): records which button on the
   * pointer element itself (`data-button="left"|"right"`) — demo.css keys every visual treatment,
   * including a right-click's hollow dotted dot, off that attribute alone. The attribute is cleared and reflowed before
   * being reapplied so that CSS keyframe restarts
   * even when back-to-back presses use the same button, which a bare reassignment to an unchanged
   * attribute value would not trigger. Restarts the dot's dip (never a grow, only ~88% and back)
   * and the ring's expand-and-fade via the Web Animations API; a still-running previous press is
   * cancelled first so back-to-back presses each get a full animation instead of blending into
   * one. Resolves once the dip completes (PACE.pressDipMs) — the ring keeps fading in the
   * background through the hold that follows (docs/reference/docs-demo.md, "Pace": "during the hold"),
   * so this does not block on it. An abort cancels both animations early rather than leaving them
   * running past the load that started them. */
  function press(button, signal) {
    // The right-click look is a CSS keyframe keyed off
    // `[data-button="right"]` and only restarts on a genuine attribute mutation — reassigning the
    // SAME value again is a no-op the browser doesn't restyle for. Only that one case (two
    // right-clicks back to back) needs the clear-and-reflow trick; every other press already
    // mutates the attribute on its own (including left, which no CSS animation keys off at all),
    // so this stays a single DOM mutation per press there — load-bearing for
    // checkVersionsAfterChainAndPointer's own press count in check-docs-demo.mjs, which counts
    // one MutationObserver record per press.
    if (button === 'right' && pointerEl.dataset.button === 'right') {
      pointerEl.removeAttribute('data-button');
      void pointerEl.offsetWidth;
    }
    pointerEl.dataset.button = button;
    const dot = pointerEl.querySelector('.moss-demo__pointer-dot');
    const ring = pointerEl.querySelector('.moss-demo__pointer-ring');
    // Cancel only the WAAPI animations THIS module created for the previous press — never
    // `dot.getAnimations()` (see the comment on activeDip/activeGlow above).
    activeDip?.cancel();
    activeGlow?.cancel();
    const dip = dot.animate(
      [{ transform: 'scale(1)' }, { transform: `scale(${PRESS_DIP_SCALE})`, offset: 0.35 }, { transform: 'scale(1)' }],
      { duration: PACE.pressDipMs, easing: 'ease-out' },
    );
    const glow = ring.animate(
      [{ transform: 'scale(1)', opacity: 0.7 }, { transform: `scale(${RING_EXPAND_SCALE})`, opacity: 0 }],
      { duration: PACE.pressRingMs, easing: 'ease-out' },
    );
    activeDip = dip;
    activeGlow = glow;
    return new Promise((resolve) => {
      const onAbort = () => { dip.cancel(); glow.cancel(); resolve(false); };
      signal?.addEventListener('abort', onAbort, { once: true });
      dip.finished.then(() => {
        signal?.removeEventListener('abort', onAbort);
        resolve(true);
      }, () => {}); // dip.cancel() (onAbort) already resolved false; swallow the resulting rejection
    });
  }

  /** Holds on the result once a step's press has fired (docs/reference/docs-demo.md, "Pace"), scaled by
   * the step's own `reveals`. Resolves false, same convention as every other step here, if `signal`
   * aborts mid-hold. */
  function hold(reveals, signal) {
    return sleep(holdAfterResultMs(reveals), signal);
  }

  // A target is an element, or a Range: a word of text has a box but no element of its own.
  const elementOf = (target) => target.startContainer?.parentElement ?? target;

  function dispatchMouse(target, type, init) {
    const { x, y } = centerOf(target);
    elementOf(target).dispatchEvent(new MouseEvent(type, {
      bubbles: true, cancelable: true, clientX: x, clientY: y, ...init,
    }));
  }

  // A target the frame has scrolled out of its view (a list longer than the pane) comes into it
  // first, by its nearest scroller inside the frame only: the docs page around the frame stays put.
  function bringIntoView(target) {
    const win = frame.contentWindow;
    const doc = frame.contentDocument;
    const box = target.getBoundingClientRect();
    let scroller = elementOf(target).parentElement;
    while (scroller && !(/auto|scroll/.test(win.getComputedStyle(scroller).overflowY) && scroller.scrollHeight > scroller.clientHeight)) scroller = scroller.parentElement;
    scroller ??= doc.scrollingElement;
    const rect = scroller === doc.scrollingElement ? { top: 0, bottom: win.innerHeight } : scroller.getBoundingClientRect();
    const top = Math.max(rect.top, 0);
    const bottom = Math.min(rect.bottom, win.innerHeight);
    const off = box.bottom > bottom ? box.bottom - bottom : Math.min(box.top - top, 0);
    if (Math.abs(off) >= 1) scroller.scrollTop += off;
  }

  // The margin + and the rows of its menu act on `mousedown`, buttons on `click`.
  function dispatchPress(target, detail = 1) {
    dispatchMouse(target, 'mousedown', { detail, buttons: 1 });
    dispatchMouse(target, 'mouseup', { detail });
    elementOf(target).click();
  }

  function dispatchContextMenu(target) {
    dispatchMouse(target, 'contextmenu', { button: 2 });
  }

  // `detail` is how the text tells the second press of a double-click, which selects the word.
  function dispatchDblClick(target) {
    dispatchPress(target, 1);
    dispatchPress(target, 2);
    dispatchMouse(target, 'dblclick', { detail: 2 });
  }

  // One DataTransfer serves the whole drag, as in a real one.
  function dispatchDrag(type, target, dataTransfer) {
    const { x, y } = centerOf(target);
    elementOf(target).dispatchEvent(new DragEvent(type, {
      bubbles: true, cancelable: true, clientX: x, clientY: y, dataTransfer,
    }));
  }

  function placeCaret(range) {
    const doc = frame.contentDocument;
    doc.querySelector('.cm-content')?.focus();
    const selection = doc.getSelection();
    selection.removeAllRanges();
    range.collapse(false);
    selection.addRange(range);
  }

  function insertChar(doc, ch) {
    if (ch === '\n') doc.execCommand('insertParagraph');
    else doc.execCommand('insertText', false, ch);
  }

  /** The one press-sequence every click/context/dblclick verb and its instant twin is built from:
   * find the named target, then glide → dwell → press(es) → the real DOM event → hold on the
   * result (docs/reference/docs-demo.md, "Pace") — or, when `instant` is set (reduced motion, or every
   * scene but the last in an `after` chain), skip straight from finding the target to `dispatch`
   * with no animation at all, same as every `*Instant` method did before this was one function.
   * `presses` (default 1) inserts `PACE.dblclickGapMs` between presses when there is more than one,
   * so a double-click keeps each press's own dip/ring rather than blurring into one
   * (docs/reference/docs-demo.md, "The pointer"). `dispatch` fires at the moment the real gesture it
   * stands for would: before the sole press for a single click or right-click (matching
   * `click`/`context`'s own event, which the browser fires the same moment as the visual press), or
   * once after both presses for a double-click (a real `dblclick` event only fires after the second
   * physical click — see the call sites' own comments for the target-specific event constructors).
   * Every animated phase is abortable on its own, exactly as before extraction; the instant path
   * only ever refuses via the signal already being aborted when the animated path's own callers
   * check it. */
  async function pressSequence(name, { button, presses = 1, dispatch, signal, reveals, instant = false } = {}) {
    if (!instant && signal?.aborted) return false;
    const el = await awaitTarget(findTarget, frame.contentDocument, name, signal);
    if (!el) return false;
    if (instant) {
      dispatch?.(el);
      return true;
    }
    bringIntoView(el);
    // The target exists (waitForTarget/awaitTarget above), but a previous step's own effect may
    // still be moving it into its final position (waitForRectStable's own comment) — settle
    // before glideTo takes its one-time reading of where to send the pointer.
    await waitForRectStable(el, signal);
    if (signal?.aborted) { hidePointer(); return false; }
    const arrived = await glideTo(el, signal);
    if (!arrived) { hidePointer(); return false; }
    if (feedback) hover();
    if (!(await dwell(button, signal))) { hidePointer(); return false; }
    // Menu actions fire on mousedown and can remove the row immediately.
    const previewPress = dispatch && feedback?.down(PACE.pressDipMs);
    if (presses === 1 && !previewPress) dispatch?.(el);
    for (let i = 0; i < presses; i++) {
      const pressed = await press(button, signal);
      if (!pressed) { hidePointer(); return false; }
      if (i < presses - 1 && !(await sleep(PACE.dblclickGapMs, signal))) { hidePointer(); return false; }
    }
    if (previewPress) feedback.up();
    if (presses > 1 || previewPress) dispatch?.(el);
    const held = await hold(reveals, signal);
    hidePointer();
    return held;
  }

  return {
    async follow(name, { signal, instant }) {
      const doc = frame.contentDocument;
      const mac = /mac/i.test(navigator.userAgentData?.platform || navigator.platform);
      const key = mac ? 'Meta' : 'Control';
      const held = mac ? { metaKey: true } : { ctrlKey: true };
      // A new preview invalidates cached references. Keep the dwell without motion
      // so the editor can resolve the new link before it handles mousedown.
      if (instant && !await dwell('left', signal)) return false;
      const content = doc.querySelector('.cm-content');
      if (!instant) pointerEl.dataset.key = mac ? '⌘' : 'Ctrl';
      content.dispatchEvent(new KeyboardEvent('keydown', { key, ...held, bubbles: true }));
      try {
        return await pressSequence(name, { button: 'left', signal, instant, dispatch(el) {
          dispatchMouse(el, 'mousedown', { ...held, buttons: 1 });
          dispatchMouse(el, 'mouseup', held);
        } });
      } finally {
        delete pointerEl.dataset.key;
        content.dispatchEvent(new KeyboardEvent('keyup', { key, bubbles: true }));
      }
    },
    point(name, options) { return pressSequence(name, { ...options, button: 'left' }); },
    // Types into a named target a character at a time, on PACE.typeIntoCharMs's fixed cadence, for
    // the interface's own `<input>` fields (a rename prompt, a properties search box).
    // Commits with a real Enter keydown/keyup, since typing a name and pressing Enter is one
    // gesture, not two.
    async typeInto(name, text, { signal } = {}) {
      const el = await awaitTarget(findTarget, frame.contentDocument, name, signal);
      if (!el) return false;
      el.focus();
      el.value = '';
      el.dispatchEvent(new Event('input', { bubbles: true }));
      // A date field refuses half a date.
      for (const ch of el.type === 'date' ? [text] : text) {
        if (signal?.aborted) return false;
        el.value += ch;
        el.dispatchEvent(new Event('input', { bubbles: true }));
        if (!(await sleep(PACE.typeIntoCharMs, signal))) return false;
      }
      const opts = { bubbles: true, cancelable: true, key: 'Enter' };
      el.dispatchEvent(new KeyboardEvent('keydown', opts));
      el.dispatchEvent(new KeyboardEvent('keyup', opts));
      return true;
    },
    // Instant equivalent of typeInto: sets the value and commits in one step, no per-character cadence.
    async setTextInto(name, text, { signal } = {}) {
      const el = await awaitTarget(findTarget, frame.contentDocument, name, signal);
      if (!el) return false;
      el.value = text ?? '';
      el.dispatchEvent(new Event('input', { bubbles: true }));
      const opts = { bubbles: true, cancelable: true, key: 'Enter' };
      el.dispatchEvent(new KeyboardEvent('keydown', opts));
      el.dispatchEvent(new KeyboardEvent('keyup', opts));
      return true;
    },
    // Clicks the end of the text, then types `text` into the editor a character at a time. A real
    // `\n` is a paragraph insertion, which the editor's content element takes as Enter.
    async write(name, text, { signal, reveals } = {}) {
      if (!(await pressSequence(name, { button: 'left', signal, reveals: 0 }))) return false;
      // Found again: the editor redraws and re-measures its lines while the pointer glides, so the
      // target found before the press may be gone, or not yet at the end of the text.
      const range = await awaitTarget(findTarget, frame.contentDocument, name, signal);
      if (!range) return false;
      placeCaret(range);
      const doc = frame.contentDocument;
      for (const ch of text) {
        if (signal?.aborted) return false;
        insertChar(doc, ch);
        if (!(await sleep(PACE.typeIntoCharMs, signal))) return false;
      }
      return hold(reveals, signal);
    },
    async writeInstant(name, text, { signal } = {}) {
      const range = await awaitTarget(findTarget, frame.contentDocument, name, signal);
      if (!range) return false;
      placeCaret(range);
      // The editor reads each character as typed, as in `write`, but without its pace: one bulk
      // insertion opens no `[[` completion and leaves the lines the next step's target reads stale.
      for (const ch of text) {
        insertChar(frame.contentDocument, ch);
        if (!(await sleep(0, signal))) return false;
      }
      return true;
    },
    click(name, opts = {}) {
      return pressSequence(name, { ...opts, button: 'left', dispatch: (el) => dispatchPress(el) });
    },
    clickInstant(name, opts = {}) {
      return pressSequence(name, { ...opts, button: 'left', dispatch: (el) => dispatchPress(el), instant: true });
    },
    context(name, opts = {}) {
      return pressSequence(name, { ...opts, button: 'right', dispatch: dispatchContextMenu });
    },
    contextInstant(name, opts = {}) {
      return pressSequence(name, { ...opts, button: 'right', dispatch: dispatchContextMenu, instant: true });
    },
    dblclick(name, opts = {}) {
      return pressSequence(name, { ...opts, button: 'left', presses: 2, dispatch: dispatchDblClick });
    },
    dblclickInstant(name, opts = {}) {
      return pressSequence(name, { ...opts, dispatch: dispatchDblClick, instant: true });
    },
    // The editor captures pointer events on its grips. The divider tracks the mouse on the document.
    async dragHandle(from, to, { signal, reveals, instant, mouse = false }) {
      const doc = frame.contentDocument;
      const source = await awaitTarget(findTarget, doc, from, signal);
      const target = source && await awaitTarget(findTarget, doc, to, signal);
      if (!target) return false;
      const receiver = mouse ? doc : source.closest('.cm-editor');
      const EventClass = mouse ? frame.contentWindow.MouseEvent : frame.contentWindow.PointerEvent;
      const send = (type, { x, y }) => {
        const receiverForEvent = type === 'down' ? source : receiver;
        receiverForEvent.dispatchEvent(new EventClass((mouse ? 'mouse' : 'pointer') + type, {
          bubbles: true, cancelable: true, isPrimary: true, pointerType: 'mouse',
          screenX: x, screenY: y, clientX: x, clientY: y, buttons: type === 'up' ? 0 : 1,
        }));
      };
      const start = centerOf(source);
      let dropped = false;
      try {
        if (!instant && (!await glideTo(source, signal) || !await dwell('left', signal))) return false;
        send('down', start);
        if (!instant && !await press('left', signal)) return false;
        const move = () => send('move', pointerPosition());
        if (!instant && !await glideTo(target, signal, move)) return false;
        send('move', centerOf(target));
        if (!instant && !await dwell('left', signal)) return false;
        send('up', centerOf(target));
        dropped = true;
        return instant || hold(reveals, signal);
      } finally {
        if (!dropped) send(mouse ? 'up' : 'cancel', start);
        hidePointer();
      }
    },
    async drag(from, to, { signal, reveals } = {}) {
      const source = await awaitTarget(findTarget, frame.contentDocument, from, signal);
      if (!source) return false;
      await waitForRectStable(source, signal);
      const data = new DataTransfer();
      let started = false;
      const play = async () => {
        if (!(await glideTo(source, signal)) || !(await dwell('left', signal))) return false;
        dispatchDrag('dragstart', source, data);
        started = true;
        if (!(await press('left', signal))) return false;
        const target = await awaitTarget(findTarget, frame.contentDocument, to, signal);
        if (!target || !(await glideTo(target, signal))) return false;
        dispatchDrag('dragover', target, data);
        if (!(await dwell('left', signal))) return false;
        dispatchDrag('drop', target, data);
        return hold(reveals, signal);
      };
      try {
        return await play();
      } finally {
        if (started) dispatchDrag('dragend', source, data);
        hidePointer();
      }
    },
    async dragInstant(from, to, { signal } = {}) {
      const source = await awaitTarget(findTarget, frame.contentDocument, from, signal);
      const target = source && await awaitTarget(findTarget, frame.contentDocument, to, signal);
      if (!target) return false;
      const data = new DataTransfer();
      dispatchDrag('dragstart', source, data);
      dispatchDrag('dragover', target, data);
      dispatchDrag('drop', target, data);
      dispatchDrag('dragend', source, data);
      return true;
    },
  };
}
