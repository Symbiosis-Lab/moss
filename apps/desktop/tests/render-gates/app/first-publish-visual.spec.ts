import { test, expect, type Page } from "../../support/browser-test";
import { buildSync } from "esbuild";
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

/**
 * RENDER GATE for the first-publish morph's MOTION and FOCUS behaviour.
 *
 * The sibling `modal-spacing-geometry.spec.ts` measures static gaps against
 * static fixtures. This file mounts the REAL `renderPublishForm` (bundled with
 * esbuild, network seams stubbed) and drives real phase transitions, because
 * three claims of the design cannot be checked any other way:
 *
 *  1. the height MORPHS rather than snapping — the CSS `transition: height`
 *     rule and morph.ts's `transitionend` filter are both easy to lose, and
 *     both fail silently (the surface still ends at the right height);
 *  2. `prefers-reduced-motion` short-circuits before any style write, yet the
 *     content still appears;
 *  3. during `publishing`, a CLICK on the primary button leaves activeElement
 *     inside the modal. jsdom structurally cannot test this: it does not
 *     implement "a focused element that becomes non-focusable is unfocused",
 *     which is the entire reason the code uses `aria-disabled` instead of the
 *     `disabled` property.
 *
 * WebKit, because that is what the Tauri shell renders in (WebKitGTK/WKWebView).
 *
 *   npx playwright test -c playwright/first-publish-visual.config.ts
 *
 * With `SHOTS=1` it also writes a light+dark screenshot of every phase to
 * target/visual/first-publish/ for the PR body.
 */

// The two harness modules own the `Window` augmentation for the globals they
// install; pull their types in (erased at emit) instead of restating them here,
// where a second `declare global` would collide with theirs.
import type {} from "./harness/publish-form-harness";
import type {} from "./harness/upload-detail-harness";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../.."); // -> moss repo root
// NOT under test-results/: Playwright wipes that directory at the start of
// every run, so the stills would vanish the next time any gate is run.
const SHOT_DIR = resolve(ROOT, "target/visual/first-publish");
const WANT_SHOTS = !!process.env.SHOTS;

const stripImports = (css: string) => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const css = (p: string) => stripImports(readFileSync(resolve(ROOT, p), "utf8"));
const tokensCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css");
const primitivesCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css");
const modalCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css");
const appCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css");

/** Bundle the harness (and with it the real publish-form + morph + i18n). */
function bundle(entry: string): string {
  const out = buildSync({
    entryPoints: [resolve(HERE, "harness", entry)],
    bundle: true,
    format: "iife",
    platform: "browser",
    target: "safari15",
    write: false,
  });
  return out.outputFiles[0].text;
}
const publishFormBundle = bundle("publish-form-harness.ts");
const uploadDetailBundle = bundle("upload-detail-harness.ts");

/**
 * The app paints on `.moss-app`, not on <body> (body is transparent so the
 * rounded native window shows through), so the harness page supplies the page
 * colour itself. Nothing else is neutralised: the modal keeps its real fixed,
 * top-anchored geometry, which is what the morph animates.
 */
const PAGE = `
  html, body { margin: 0; height: 100%; background: var(--moss-color-bg); }
`;

async function mount(page: Page, opts: { dark?: boolean; script: string }) {
  await page.setContent(
    `<!doctype html><html${opts.dark ? ' data-theme="dark"' : ""}><head><meta charset="utf-8"></head><body></body></html>`,
  );
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: primitivesCss });
  await page.addStyleTag({ content: modalCss });
  await page.addStyleTag({ content: appCss });
  await page.addStyleTag({ content: PAGE });
  await page.addScriptTag({ content: opts.script });
}

const mountForm = (page: Page, dark = false) =>
  mount(page, { dark, script: publishFormBundle });

// ── Screenshots: every phase, light and dark ────────────────────────────────
//
// Not assertions — evidence. Guarded behind SHOTS=1 so the gate stays fast.

const SHOT_PHASES = ["email", "awaiting", "awaiting-open", "site", "publishing", "bounced", "expired"] as const;

test.describe("screenshots", () => {
  test.skip(!WANT_SHOTS, "set SHOTS=1 to write screenshots");
  for (const dark of [false, true]) {
    for (const phase of SHOT_PHASES) {
      test(`${phase} (${dark ? "dark" : "light"})`, async ({ page }) => {
        mkdirSync(SHOT_DIR, { recursive: true });
        await page.setViewportSize({ width: 900, height: 760 });
        await mountForm(page, dark);
        await page.evaluate(async (p) => {
          const h = window.harness;
          if (p === "bounced") {
            await h.showBounced();
          } else if (p === "expired") {
            await h.showExpired();
          } else if (p === "awaiting" || p === "awaiting-open") {
            await h.setPhase("awaiting");
            if (p === "awaiting-open") {
              h.form.showDisclosure();
              h.form.expandDisclosure();
            }
          } else if (p === "publishing") {
            await h.setPhase("site");
            await h.setPhase("publishing");
          } else if (p !== "email") {
            await h.setPhase(p);
          }
        }, phase);
        // Let the reveal/morph settle so the shot is the resting state.
        await page.waitForTimeout(600);
        await page.screenshot({
          path: `${SHOT_DIR}/${dark ? "dark" : "light"}-${phase}.png`,
        });
      });
    }
  }
});

// ── Motion: the height actually interpolates ────────────────────────────────

/**
 * Drive one height change and SCRUB the resulting transition.
 *
 * Sampling real frames is not viable here: a headless WebKit page is
 * off-screen, so its rendering updates are throttled to ~30-60ms and a 240ms
 * transition is sometimes never observed mid-flight — a genuine morph then
 * looks exactly like a snap. Instead the probe takes the engine's own
 * `CSSTransition` object, pauses it, and reads the box at chosen offsets.
 * Deterministic, and it asserts strictly more: a missing `transition: height`
 * rule yields NO transition object at all, and a bubbling `transitionend` that
 * clears the morph early yields a curve that stops short.
 */
async function morphProbe(page: Page, drive: string) {
  return page.evaluate(async (driveSrc) => {
    const el = window.harness.modal;
    const from = el.getBoundingClientRect().height;
    // morphHeight writes both heights synchronously before it awaits, so the
    // transition already exists by the time the next line runs.
    // eslint-disable-next-line no-new-func
    void new Function("harness", `return (async () => { ${driveSrc} })()`)(window.harness);

    const anims = el.getAnimations();
    const described = anims.map((a) => ({
      kind: a.constructor.name,
      property: (a as unknown as { transitionProperty?: string }).transitionProperty ?? null,
      duration: a.effect?.getComputedTiming().duration ?? null,
    }));

    const height = anims.find(
      (a) => (a as unknown as { transitionProperty?: string }).transitionProperty === "height",
    );
    let curve: { t: number; h: number }[] = [];
    if (height) {
      height.pause();
      curve = [0, 60, 120, 180, 240].map((t) => {
        height.currentTime = t;
        return { t, h: el.getBoundingClientRect().height };
      });
      height.play();
    }
    await new Promise((r) => setTimeout(r, 600));
    return { from, to: el.getBoundingClientRect().height, anims: described, curve };
  }, drive);
}

function expectSmoothGrowth(probe: { from: number; to: number; curve: { t: number; h: number }[] }) {
  expect(probe.to).toBeGreaterThan(probe.from); // it grew
  expect(probe.curve.map((s) => s.t)).toEqual([0, 60, 120, 180, 240]);
  const h = probe.curve.map((s) => s.h);
  expect(h[0]).toBeCloseTo(probe.from, 0);
  expect(h[h.length - 1]).toBeCloseTo(probe.to, 0);
  // Strictly increasing through the middle: the box passes through every
  // intermediate size instead of jumping.
  for (let i = 1; i < h.length; i++) expect(h[i]).toBeGreaterThan(h[i - 1]);
  // And it decelerates — cubic-bezier(.2,0,0,1) puts more than half the
  // distance in the first quarter of the duration.
  const covered = (h[1] - h[0]) / (probe.to - probe.from);
  expect(covered).toBeGreaterThan(0.2);
}

test("MORPH: awaiting → site interpolates the height instead of snapping", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("awaiting"));
  const probe = await morphProbe(page, `await harness.setPhase('site');`);
  expect(probe.anims).toContainEqual({ kind: "CSSTransition", property: "height", duration: 240 });
  expectSmoothGrowth(probe);
});

test("COLLAPSE: the CTA is really gone in `awaiting`, and the surface is shorter", async ({ page }) => {
  // `.moss-btn` sets `display: inline-block`, which outranks the UA stylesheet's
  // `[hidden] { display: none }`. jsdom's `.hidden` assertions pass either way,
  // so this shipped as a dead "Send link" sitting under "Link sent…" and a
  // surface that never got shorter — the morph had nothing to animate.
  await mountForm(page);
  const email = await page.evaluate(() => ({
    cta: (document.querySelector(".fp-primary") as HTMLElement).getBoundingClientRect().height,
    modal: window.harness.modal.getBoundingClientRect().height,
  }));
  expect(email.cta).toBeGreaterThan(0);
  await page.evaluate(() => window.harness.setPhase("awaiting"));
  await page.waitForTimeout(500);
  const awaiting = await page.evaluate(() => ({
    display: getComputedStyle(document.querySelector(".fp-primary")!).display,
    cta: (document.querySelector(".fp-primary") as HTMLElement).getBoundingClientRect().height,
    modal: window.harness.modal.getBoundingClientRect().height,
  }));
  expect(awaiting.display).toBe("none");
  expect(awaiting.cta).toBe(0);
  expect(awaiting.modal).toBeLessThan(email.modal - 20);
});

test("ANCHOR: title and email row hold their position across the LIVE transitions", async ({ page }) => {
  // The sibling gate proves this for static per-phase fixtures. This one drives
  // the real form through the real morphs, which is where an anchor actually
  // breaks (a re-render, a centred modal, a stray margin on a revealed row).
  await mountForm(page);
  const read = () =>
    page.evaluate(() => ({
      title: document.querySelector(".fp-title")!.getBoundingClientRect().top,
      row: document.querySelector(".fp-email-row")!.getBoundingClientRect().top,
      modalTop: window.harness.modal.getBoundingClientRect().top,
      height: window.harness.modal.getBoundingClientRect().height,
    }));
  const email = await read();
  await page.evaluate(() => window.harness.setPhase("awaiting"));
  await page.waitForTimeout(500);
  const awaiting = await read();
  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(700);
  const site = await read();

  for (const p of [awaiting, site]) {
    expect(Math.abs(p.title - email.title)).toBeLessThanOrEqual(1);
    expect(Math.abs(p.row - email.row)).toBeLessThanOrEqual(1);
    // Top-anchored: the box's own top edge never moves either, which is what
    // makes the growth downward-only.
    expect(Math.abs(p.modalTop - email.modalTop)).toBeLessThanOrEqual(1);
  }
  expect(site.height).toBeGreaterThan(awaiting.height);
});

test("MORPH: the inline height and overflow are cleared afterwards", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("awaiting"));
  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(500);
  const leaked = await page.evaluate(() => ({
    height: window.harness.modal.style.height,
    overflow: window.harness.modal.style.overflow,
  }));
  expect(leaked).toEqual({ height: "", overflow: "" });
});

test("MORPH: opening the disclosure animates too (no jump inside `awaiting`)", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(async () => {
    await window.harness.setPhase("awaiting");
    window.harness.form.showDisclosure();
  });
  await page.waitForTimeout(400);
  const probe = await morphProbe(page, `harness.form.expandDisclosure();`);
  expect(probe.anims).toContainEqual({ kind: "CSSTransition", property: "height", duration: 240 });
  expectSmoothGrowth(probe);
});

test("MOTION: the loader runs while waiting; the confirmed seal is still", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("awaiting"));
  await page.waitForTimeout(300);
  const pulse = await page.evaluate(() => {
    const dot = document.querySelector(".fp-loader span") as HTMLElement;
    if (getComputedStyle(document.querySelector(".fp-loader")!).display === "none") return null;
    // BY NAME: sibling transitions still running would otherwise be picked up.
    const anim = dot
      .getAnimations()
      .find((a) => (a as unknown as { animationName?: string }).animationName === "fp-loader-pulse");
    if (!anim) return null;
    anim.pause();
    const at = (t: number) => {
      anim.currentTime = t;
      return parseFloat(getComputedStyle(dot).opacity);
    };
    return {
      duration: anim.effect?.getComputedTiming().duration ?? null,
      trough: at(0),
      crest: at(560), // 40% of 1400ms — the keyframe crest
    };
  });
  expect(pulse?.duration).toBe(1400);
  // 0.3 ↔ 1: a real breath, not a flicker.
  expect(pulse!.crest - pulse!.trough).toBeGreaterThan(0.5);

  // The three dots are staggered, or they read as one blinking bar.
  const delays = await page.evaluate(() =>
    Array.from(document.querySelectorAll(".fp-loader span")).map(
      (el) => getComputedStyle(el).animationDelay,
    ),
  );
  expect(new Set(delays).size).toBe(3);

  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(600);
  const confirmed = await page.evaluate(() => {
    const seal = document.querySelector(".fp-seal") as HTMLElement;
    return {
      state: seal.dataset.state,
      opacity: getComputedStyle(seal).opacity,
      running: seal.getAnimations().length,
    };
  });
  expect(confirmed.state).toBe("confirmed");
  expect(parseFloat(confirmed.opacity)).toBeCloseTo(1, 1);
  expect(confirmed.running).toBe(0); // the 200ms land flourish is over
});

test("MOTION: the revealed subdomain block fades and rises, it does not pop", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("awaiting"));
  const reveal = await page.evaluate(() => {
    void window.harness.setPhase("site");
    const el = document.querySelector(".fp-subdomain") as HTMLElement;
    const anim = el
      .getAnimations()
      .find((a) => (a as unknown as { animationName?: string }).animationName === "fp-reveal");
    if (!anim) return null;
    anim.pause();
    const at = (t: number) => {
      anim.currentTime = t;
      const s = getComputedStyle(el);
      const m = new DOMMatrixReadOnly(s.transform === "none" ? undefined : s.transform);
      return { opacity: parseFloat(s.opacity), ty: Math.round(m.m42 * 100) / 100 };
    };
    return {
      name: getComputedStyle(el).animationName,
      // 140ms delay (58% of the height morph) then a 160ms fade+rise, so the
      // content lands AFTER the space for it exists.
      delay: anim.effect?.getComputedTiming().delay ?? null,
      duration: anim.effect?.getComputedTiming().activeDuration ?? null,
      atDelay: at(100),
      mid: at(220),
      end: at(300),
    };
  });
  expect(reveal?.name).toBe("fp-reveal");
  expect(reveal?.delay).toBe(140);
  expect(reveal?.duration).toBe(160);
  // Still hidden and 6px low while the height morph makes room for it…
  expect(reveal!.atDelay).toEqual({ opacity: 0, ty: 6 });
  // …then fades and rises…
  expect(reveal!.mid.opacity).toBeGreaterThan(0.1);
  expect(reveal!.mid.opacity).toBeLessThan(0.99);
  expect(reveal!.mid.ty).toBeGreaterThan(0);
  expect(reveal!.mid.ty).toBeLessThan(6);
  // …landing at rest.
  expect(reveal!.end).toEqual({ opacity: 1, ty: 0 });
});

// ── prefers-reduced-motion ──────────────────────────────────────────────────

test.describe("reduced motion", () => {
  // `page.emulateMedia`, not the `reducedMotion` fixture option: with this
  // Playwright version the fixture does not reach a page whose content is set
  // via `setContent`, and a silently-unemulated run would make these two tests
  // assert nothing.
  test.beforeEach(async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
  });

  test("nothing animates, nothing translates, and the content still appears", async ({ page }) => {
    await mountForm(page);
    expect(await page.evaluate(() => matchMedia("(prefers-reduced-motion: reduce)").matches)).toBe(true);
    await page.evaluate(() => window.harness.setPhase("awaiting"));
    const probe = await morphProbe(page, `await harness.setPhase('site');`);
    // morphHeight short-circuits before any style write: no transition exists
    // and the box is already at its final height on the first sample.
    expect(probe.anims).toEqual([]);
    expect(probe.curve).toEqual([]);
    expect(probe.to).toBeGreaterThan(probe.from); // it still grew, instantly

    const after = await page.evaluate(() => {
      const sub = document.querySelector(".fp-subdomain") as HTMLElement;
      const s = getComputedStyle(sub);
      const seal = document.querySelector(".fp-seal") as HTMLElement;
      return {
        inlineHeight: window.harness.modal.style.height,
        visible: sub.getBoundingClientRect().height > 0,
        opacity: parseFloat(s.opacity),
        transform: s.transform,
        revealAnimation: s.animationName,
        sealAnimation: getComputedStyle(seal).animationName,
      };
    });
    expect(after.inlineHeight).toBe("");
    expect(after.visible).toBe(true);       // content appears
    expect(after.opacity).toBe(1);
    expect(after.transform).toBe("none");   // nothing translated
    expect(after.revealAnimation).toBe("none");
    expect(after.sealAnimation).toBe("none");
  });

  test("the loader still reads as in-progress without moving", async ({ page }) => {
    await mountForm(page);
    await page.evaluate(() => window.harness.setPhase("awaiting"));
    const dots = await page.evaluate(() => {
      const shown = getComputedStyle(document.querySelector(".fp-loader")!).display !== "none";
      const s = getComputedStyle(document.querySelector(".fp-loader span")!);
      return { shown, animation: s.animationName, background: s.backgroundColor, opacity: s.opacity };
    });
    // Still present and still legible — three lit dots instead of a pulse.
    expect(dots.shown).toBe(true);
    expect(dots.animation).toBe("none");
    expect(dots.opacity).toBe("1");
    expect(dots.background).not.toBe("rgba(0, 0, 0, 0)");
  });
});

// ── Focus: the fix jsdom cannot test ────────────────────────────────────────

/**
 * WebKit does not necessarily focus a <button> on click (the macOS/WebKit
 * convention), so every focus case here focuses the control FIRST and then
 * clicks it — which is exactly the state the Linux/Windows shells are in when
 * the click handler runs, and the state in which `disabled = true` would drop
 * activeElement to <body>.
 */
async function activeInModal(page: Page) {
  return page.evaluate(() => ({
    inside: window.harness.modal.contains(document.activeElement),
    tag: document.activeElement?.tagName ?? null,
    cls: (document.activeElement as HTMLElement | null)?.className ?? null,
  }));
}

test("FOCUS: clicking Publish keeps activeElement inside the modal through `publishing`", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(400);
  await page.evaluate(() => (document.querySelector(".fp-primary") as HTMLElement).focus());
  await page.click(".fp-primary");
  await page.waitForTimeout(500);

  const phase = await page.evaluate(() => window.harness.form.phase());
  expect(phase).toBe("publishing");
  const active = await activeInModal(page);
  expect(active.inside).toBe(true);
  expect(active.cls).toContain("fp-primary");
  // The button is inert but still FOCUSABLE — that is the whole mechanism.
  const btn = await page.evaluate(() => {
    const el = document.querySelector(".fp-primary") as HTMLButtonElement;
    return { ariaDisabled: el.getAttribute("aria-disabled"), disabled: el.disabled };
  });
  expect(btn.ariaDisabled).toBe("true");
  expect(btn.disabled).toBe(false);
});

test("BUSY: the CTA looks inert while publishing (the reveal must not pin opacity)", async ({ page }) => {
  // `.fp-reveal` used `animation-fill-mode: both`, and a forwards-filled
  // animation applies its last keyframe at ANIMATION origin — outranking every
  // author rule. `to { opacity: 1 }` therefore pinned the revealed CTA at full
  // opacity forever, so `.fp-primary[aria-disabled="true"] { opacity: .5 }`
  // silently did nothing. jsdom computes no animations, so only a real engine
  // can see this.
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(500);
  await page.evaluate(() => window.harness.setPhase("publishing"));
  await page.waitForTimeout(500);
  const busy = await page.evaluate(() => {
    const el = document.querySelector(".fp-primary") as HTMLElement;
    const cs = getComputedStyle(el);
    return { opacity: parseFloat(cs.opacity), cursor: cs.cursor, aria: el.getAttribute("aria-disabled") };
  });
  expect(busy.aria).toBe("true");
  expect(busy.cursor).toBe("not-allowed");
  expect(busy.opacity).toBeCloseTo(0.5, 2);
});

// ── The three claims a visual pass caught the shipped code contradicting ────

test("NO REFLOW: the CTA keeps its box between `Publish` and the busy label", async ({ page }) => {
  // Labelled with `publish.loading` it would read — "Setting up your site..." —
  // which is both the caption's own sentence, repeated six pixels below it, and
  // wide enough to grow the button from ~112px to ~221px mid-flight. The design
  // freezes the CTA's min-width at 11ch precisely so the label swap costs
  // nothing; a label that outgrows 11ch defeats the rule it was written under.
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(500);
  const idle = await page.evaluate(() => {
    const el = document.querySelector(".fp-primary") as HTMLElement;
    return { w: el.getBoundingClientRect().width, label: el.textContent };
  });
  await page.evaluate(() => window.harness.setPhase("publishing"));
  await page.waitForTimeout(500);
  const busy = await page.evaluate(() => {
    const el = document.querySelector(".fp-primary") as HTMLElement;
    const caption = document.querySelector(".fp-site-caption") as HTMLElement;
    return {
      w: el.getBoundingClientRect().width,
      label: el.textContent,
      caption: caption.textContent,
    };
  });
  expect(idle.label).toBe("Publish");
  expect(busy.label).toBe("Publishing…");
  // The long explanation lives under the subdomain field, where it replaces
  // that field's own instruction — that is where it belongs.
  expect(busy.caption).toBe("Setting up your site…");
  expect(busy.label).not.toBe(busy.caption);
  // Both labels fit inside the frozen min-width box: the button does not move.
  expect(Math.abs(busy.w - idle.w)).toBeLessThanOrEqual(1);

  // …and so does every OTHER label this one button carries. The min-width is
  // the whole mechanism, so measure it against the full label set rather than
  // the one pair the phase change happens to exercise.
  const widths = await page.evaluate(() => {
    const el = document.querySelector(".fp-primary") as HTMLElement;
    const keep = el.textContent;
    const out: Record<string, number> = {};
    for (const label of ["Publish", "Publishing…", "Send link", "Sending…", "发送确认链接"]) {
      el.textContent = label;
      out[label] = el.getBoundingClientRect().width;
    }
    el.textContent = keep;
    return out;
  });
  const measured = Object.values(widths);
  expect(Math.max(...measured) - Math.min(...measured)).toBeLessThanOrEqual(1);
});

test("FREEZE: the subdomain field is dimmed and aria-disabled while publishing", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(500);
  const live = await page.evaluate(() => {
    const wrap = document.querySelector(".fp-subdomain") as HTMLElement;
    const input = document.querySelector(".moss-inline-edit__input") as HTMLInputElement;
    const cs = getComputedStyle(wrap);
    return {
      opacity: parseFloat(cs.opacity),
      pointerEvents: cs.pointerEvents,
      aria: input.getAttribute("aria-disabled"),
      readOnly: input.readOnly,
    };
  });
  expect(live).toEqual({ opacity: 1, pointerEvents: "auto", aria: null, readOnly: false });

  await page.evaluate(() => window.harness.setPhase("publishing"));
  await page.waitForTimeout(500);
  const frozen = await page.evaluate(() => {
    const wrap = document.querySelector(".fp-subdomain") as HTMLElement;
    const input = document.querySelector(".moss-inline-edit__input") as HTMLInputElement;
    const cs = getComputedStyle(wrap);
    return {
      opacity: parseFloat(cs.opacity),
      pointerEvents: cs.pointerEvents,
      aria: input.getAttribute("aria-disabled"),
      readOnly: input.readOnly,
      // Inert, never `disabled`: an element that becomes non-focusable while
      // focused is unfocused, and `publishing` is undismissable.
      disabled: input.disabled,
    };
  });
  expect(frozen).toEqual({
    opacity: 0.5,
    pointerEvents: "none",
    aria: "true",
    readOnly: true,
    disabled: false,
  });
});

test("HIERARCHY: a bounced surface reads reason → remedy → CTA, and states the address once", async ({ page }) => {
  // The notice's resting place is the BOTTOM of the form, which is right while
  // it is a secondary channel — but on a bounce it carries the primary message,
  // and it must not sit underneath the very button the user is asked to press, below
  // generic advice. CSS `order` moves it, so the aria-live node itself is never
  // re-parented.
  await mountForm(page);
  await page.evaluate(() => window.harness.showBounced());
  await page.waitForTimeout(500);
  const layout = await page.evaluate(() => {
    const top = (s: string) => document.querySelector(s)!.getBoundingClientRect().top;
    return {
      row: top(".fp-email-row"),
      notice: top(".fp-notice"),
      caption: top(".fp-caption"),
      cta: top(".fp-primary"),
      noticeText: document.querySelector(".fp-notice")!.textContent,
      captionText: document.querySelector(".fp-caption")!.textContent,
      phase: (document.querySelector(".first-publish-form") as HTMLElement).dataset.phase,
    };
  });
  expect(layout.phase).toBe("email");
  expect(layout.notice).toBeGreaterThan(layout.row);      // under the address
  expect(layout.caption).toBeGreaterThan(layout.notice);  // reason leads
  expect(layout.cta).toBeGreaterThan(layout.caption);     // the button is last
  expect(layout.noticeText).toContain("didn't accept");
  expect(layout.captionText).toContain("Check the spelling");
});

test("HIERARCHY: a calm notice stays in its resting slot at the bottom", async ({ page }) => {
  // The reorder is scoped to an ERROR notice on the address surface; a resend
  // confirmation must not shove the form around.
  await mountForm(page);
  await page.evaluate(() =>
    window.harness.form.setNotice({ tone: "calm", text: "Sent again — check your inbox." }),
  );
  await page.waitForTimeout(200);
  const layout = await page.evaluate(() => {
    const top = (s: string) => document.querySelector(s)!.getBoundingClientRect().top;
    return { caption: top(".fp-caption"), cta: top(".fp-primary"), notice: top(".fp-notice") };
  });
  expect(layout.notice).toBeGreaterThan(layout.cta);
  expect(layout.cta).toBeGreaterThan(layout.caption);
});

test("ONE ADDRESS: `site` states the confirmation as a mark, in no words at all", async ({
  page,
}) => {
  // The email row is the anchor and shows the address; the caption below it
  // shipped as "mira@example.com confirmed", printing it a second time. Then it
  // shipped as "Confirmed." — one word saying what the ✓ after the address
  // already says. Now the mark carries it alone and the status row is gone.
  await mountForm(page);
  await page.evaluate(() => window.harness.setPhase("site"));
  await page.waitForTimeout(500);
  const text = await page.evaluate(() => {
    const status = document.querySelector(".fp-status") as HTMLElement;
    const seal = document.querySelector(".fp-seal") as HTMLElement;
    return {
      caption: document.querySelector(".fp-caption")!.textContent ?? "",
      statusDisplay: getComputedStyle(status).display,
      sealState: seal.dataset.state,
      sealDisplay: getComputedStyle(seal).display,
      input: (document.querySelector(".fp-email-input") as HTMLInputElement).value,
    };
  });
  expect(text.input).toBe("mira@example.com");
  expect(text.caption).toBe("");
  expect(text.statusDisplay).toBe("none");
  expect(text.sealState).toBe("confirmed");
  // `inline-flex` blockifies to `flex` — the seal is a flex item of the email
  // row. What the gate is for is that it is shown at all.
  expect(text.sealDisplay).not.toBe("none");
});

test("FOCUS: clicking Send link keeps activeElement inside the modal through `awaiting`", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(() => (document.querySelector(".fp-primary") as HTMLElement).focus());
  await page.click(".fp-primary");
  await page.waitForTimeout(500);
  expect(await page.evaluate(() => window.harness.form.phase())).toBe("awaiting");
  expect((await activeInModal(page)).inside).toBe(true);
});

test("FOCUS: clicking Resend keeps focus on the button it just cooled down", async ({ page }) => {
  await mountForm(page);
  await page.evaluate(async () => {
    await window.harness.setPhase("awaiting");
    window.harness.form.showDisclosure();
    window.harness.form.expandDisclosure();
  });
  await page.waitForTimeout(400);
  await page.evaluate(() => (document.querySelector(".moss-resend-btn") as HTMLElement).focus());
  await page.click(".moss-resend-btn");
  await page.waitForTimeout(200);
  const active = await activeInModal(page);
  expect(active.inside).toBe(true);
  expect(active.cls).toContain("moss-resend-btn");
  const btn = await page.evaluate(() => {
    const el = document.querySelector(".moss-resend-btn") as HTMLButtonElement;
    return { ariaDisabled: el.getAttribute("aria-disabled"), disabled: el.disabled, label: el.textContent };
  });
  expect(btn.ariaDisabled).toBe("true");
  expect(btn.disabled).toBe(false);
  expect(btn.label).toMatch(/30/);
});

// ── Upload progress detail (the pixel claims of the upload plan) ────────────

const mountUpload = (page: Page, dark = false) =>
  mount(page, { dark, script: uploadDetailBundle });

/** x of the "/" column, measured through a DOM Range on the real text node. */
async function slashX(page: Page, done: number, total: number, rate: number | null) {
  return page.evaluate(
    ([d, tot, r]) => {
      const el = window.uploadHarness.render(d as number, tot as number, r as number | null).count;
      const node = el.firstChild as Text;
      const idx = node.data.indexOf("/");
      const range = document.createRange();
      range.setStart(node, idx);
      range.setEnd(node, idx + 1);
      return {
        text: node.data,
        slashLeft: range.getBoundingClientRect().left,
        slotLeft: el.getBoundingClientRect().left,
        slotRight: el.getBoundingClientRect().right,
      };
    },
    [done, total, rate] as const,
  );
}

test("UPLOAD: the U+2007 pad holds the size pair fixed-width as `done` grows", async ({ page }) => {
  await mountUpload(page);
  const small = await slashX(page, 4.1e6, 58e6, 2.1e6);   // padded, 1 integer digit
  const big = await slashX(page, 12.4e6, 58e6, 2.1e6);    // 2 integer digits
  expect(small.text.startsWith("\u2007")).toBe(true);
  expect(big.text.startsWith("\u2007")).toBe(false);
  // Same rendered width ⇒ the pair does not shift as done crosses 9.9 → 10.0.
  expect(Math.abs(small.slashLeft - big.slashLeft)).toBeLessThanOrEqual(1);
  expect(Math.abs(small.slotLeft - big.slotLeft)).toBeLessThanOrEqual(1);
});

test("UPLOAD: the rate is right-anchored on the DETAIL row and the filename is what yields", async ({ page }) => {
  // The rate lives one register down — it is
  // evidence for the headline, not a peer of it, and the two of them together
  // in one nowrap row is what left no room to name a file at all.
  //
  // The claim that moved with it: a wider rate must not push anything out of
  // the panel. It is pinned right and the FILENAME absorbs the difference,
  // which is the same single-ellipsis-point rule the headline has.
  await mountUpload(page);
  const measure = (rate: number) =>
    page.evaluate((r) => {
      const l = window.uploadHarness.render(12.4e6, 58e6, r as number);
      return {
        rateText: l.rate.textContent,
        rateRight: l.rate.getBoundingClientRect().right,
        detailRight: l.detail.getBoundingClientRect().right,
        fileWidth: l.file.getBoundingClientRect().width,
        overflow: l.detail.scrollWidth - l.detail.clientWidth,
      };
    }, rate);

  const narrow = await measure(9.9e6);   // "9.9 MB/s"
  const wide = await measure(10.0e6);    // "10.0 MB/s" — one column wider
  expect(narrow.rateText).toBe("9.9 MB/s");
  expect(wide.rateText).toBe("10.0 MB/s");
  // Pinned right (margin-left:auto), on both readings.
  expect(Math.abs(narrow.rateRight - narrow.detailRight)).toBeLessThanOrEqual(1);
  expect(Math.abs(wide.rateRight - wide.detailRight)).toBeLessThanOrEqual(1);
  // The filename gives up exactly what the rate took, and nothing overflows.
  expect(narrow.fileWidth).toBeGreaterThan(wide.fileWidth);
  expect(narrow.overflow).toBeLessThanOrEqual(0);
  expect(wide.overflow).toBeLessThanOrEqual(0);
});

// At both panel widths: 300px, and the 280px rung a viewport
// under 700px drops to. "Uploading…" and "rebuild paused" were BOTH reported
// truncated, because three children shared one nowrap row and only one of them
// could shrink.
for (const width of [300, 280]) {
  test(`UPLOAD: at ${width}px the ledger truncates nothing but the filename`, async ({ page }) => {
    await mountUpload(page);
    const m = await page.evaluate((w) => {
      const l = window.uploadHarness.render(12.4e6, 58e6, 2.1e6);
      window.uploadHarness.setWidth(w as number);
      const full = (el: HTMLElement) => el.scrollWidth <= el.clientWidth + 1;
      const verb = l.line.querySelector(".moss-status-line__verb") as HTMLElement;
      const base = l.file.querySelector(".moss-status-detail__base") as HTMLElement;
      return {
        lineOverflow: l.line.scrollWidth - l.line.clientWidth,
        detailOverflow: l.detail.scrollWidth - l.detail.clientWidth,
        verbFull: full(verb),
        countFull: full(l.count),
        rateFull: full(l.rate),
        verbText: verb.textContent,
        // The condition is a sentence on its own line and may wrap, but must
        // never be clipped — that is the "rebuild pau…" that was reported.
        conditionClipped: l.condition.scrollHeight > l.condition.clientHeight + 1,
        conditionText: l.condition.textContent,
        // Grouping: 6px inside the block, 12px below it (1:2).
        gap: Math.round(
          l.detail.getBoundingClientRect().top - l.line.getBoundingClientRect().bottom,
        ),
        padBottom: getComputedStyle(l.block).paddingBottom,
        baseWidth: base.getBoundingClientRect().width,
      };
    }, width);

    expect(m.lineOverflow).toBeLessThanOrEqual(0);
    expect(m.detailOverflow).toBeLessThanOrEqual(0);
    expect(m.verbFull).toBe(true);
    expect(m.verbText).toBe("Uploading…");
    expect(m.countFull).toBe(true);
    expect(m.rateFull).toBe(true);
    expect(m.conditionClipped).toBe(false);
    expect(m.conditionText).toBe("Rebuild paused until upload finishes");
    // The filename is still worth reading — the ellipsis eats the tail of a
    // long path, it does not eat the whole row.
    expect(m.baseWidth).toBeGreaterThan(40);
    expect(m.gap).toBe(6);
    expect(m.padBottom).toBe("12px");
  });
}

test("UPLOAD: the surface handle is a 26px band with the chevron on its optical centre", async ({ page }) => {
  // 34px with 8/10 padding was two complaints with one cause — the heavier
  // BOTTOM pad lifts the glyph off the floor, and 34px is a lot of band on a
  // panel whose body is often ~60px. Still over the WCAG 2.2 §2.5.8 24px floor.
  await mountUpload(page);
  const h = await page.evaluate(() => {
    window.uploadHarness.render(12.4e6, 58e6, 2.1e6);
    const btn = document.createElement("button");
    btn.className = "moss-surface-handle";
    document.querySelector(".moss-progress-panel")!.appendChild(btn);
    const cs = getComputedStyle(btn);
    return {
      minHeight: parseFloat(cs.minHeight),
      top: parseFloat(cs.paddingTop),
      bottom: parseFloat(cs.paddingBottom),
    };
  });
  expect(h.minHeight).toBe(26);
  expect(h.minHeight).toBeGreaterThanOrEqual(24);
  expect(h.top).toBe(h.bottom);
});

test.describe("upload screenshots", () => {
  test.skip(!WANT_SHOTS, "set SHOTS=1 to write screenshots");
  for (const dark of [false, true]) {
    test(`progress panel detail (${dark ? "dark" : "light"})`, async ({ page }) => {
      mkdirSync(SHOT_DIR, { recursive: true });
      await page.setViewportSize({ width: 640, height: 320 });
      await mountUpload(page, dark);
      await page.evaluate(() => window.uploadHarness.renderAll());
      await page.screenshot({ path: `${SHOT_DIR}/${dark ? "dark" : "light"}-upload-detail.png` });
    });
  }
});
