/**
 * Render gate: the busy affordance is actually VISIBLE on a real trigger.
 *
 * `runAction` (node_modules/@symbiosis-lab/moss-ui/src/ui/shared/ui/run-action.ts) promises that a click
 * changes the screen in its own frame. DOM-level tests ("the class is on the
 * element") pass in jsdom while the user sees nothing. Two cascade facts live in
 * that blind spot:
 *
 *   1. `.moss-is-busy` must not set `pointer-events: none` alongside
 *      `cursor: progress`: an element that takes no pointer events shows no cursor.
 *   2. `.moss-folder-mode__card` and `.moss-composer__btn` set `cursor: pointer`
 *      at the same specificity in sheets editor.css @imports AFTER primitives.css,
 *      so source order would take the busy cursor away again.
 *
 * Neither is observable without a real engine computing a real cascade, which
 * is what this file is for. It is a render gate rather than an e2e spec because
 * nothing here needs the Tauri shell: the question is what the browser computes
 * for an element carrying `.moss-is-busy`, and the onboarding harness already
 * mounts the real folder-mode cards with the real handlers behind them.
 *
 *   npx playwright test -c playwright/busy-affordance.config.ts
 */
import { test, expect } from "../../support/browser-test";
import { buildSync } from "esbuild";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));

/** Bundle the real OnionPressPublishModal (fake deps) for the checking gate. */
const onionNameBundle = buildSync({
  entryPoints: [resolve(HERE, "harness/onion-name-harness.ts")],
  bundle: true,
  format: "iife",
  platform: "browser",
  target: "safari15",
  logLevel: "silent",
  write: false,
}).outputFiles[0].text;

interface Harness {
  ready?: boolean;
  reset(): void;
  mountEmpty(): void;
  invokes: { command: string }[];
}

type HarnessWindow = typeof globalThis & {
  __onbHarness: Harness;
  __mockCommandImpls: Record<string, (...args: unknown[]) => Promise<unknown>>;
};

const CARD = '[data-folder-mode-card="start-writing"]';

test.describe("busy affordance", () => {
  test.beforeEach(async ({ page }) => {
    page.on("pageerror", (err) => console.log("[browser:error]", err.message));
    await page.goto("/app/editor/onboarding-harness.html");
    await page.waitForFunction(
      () => (window as unknown as HarnessWindow).__onbHarness?.ready === true,
    );
    await page.evaluate(() => {
      const w = window as unknown as HarnessWindow;
      w.__onbHarness.reset();
      w.__onbHarness.mountEmpty();
      // Hold the action open so the busy frame can be measured. The harness
      // proxy resolves `__mockCommandImpls[key]` per call, so replacing the
      // entry here is enough — no harness change needed.
      w.__mockCommandImpls.onboardingStartWriting = () => new Promise(() => {});
    });
  });

  test("a busy card shows the wait cursor and still takes clicks", async ({ page }) => {
    const card = page.locator(CARD);
    await card.click();
    await expect(card).toHaveClass(/moss-is-busy/);

    const computed = await card.evaluate((el) => {
      const s = getComputedStyle(el);
      return { cursor: s.cursor, pointerEvents: s.pointerEvents, opacity: s.opacity };
    });

    // Second defect: folder-mode.css loads after primitives.css, so before
    // the fix this computed `pointer` on the one screen a new user starts on.
    expect(computed.cursor).toBe("progress");
    // Defect 1: a cursor on an element that takes no pointer events is never
    // painted, so this is not a restatement of the line above — it is the
    // precondition that makes it true on screen.
    expect(computed.pointerEvents).toBe("auto");
    expect(Number(computed.opacity)).toBeLessThan(1);

    // And the engine agrees: the point the user is aiming at still resolves to
    // the card. `pointer-events: none` inherits, so before the fix this hit the
    // grid behind the card instead — which is why `onRepeat` could never fire.
    const hitsTheCard = await card.evaluate((el) => {
      const r = el.getBoundingClientRect();
      const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      return hit !== null && el.contains(hit);
    });
    expect(hitsTheCard).toBe(true);

    // The second click is refused by the re-entrancy guard, not by the CSS —
    // which is the whole reason dropping `pointer-events: none` is safe. Sent
    // through the mouse rather than `locator.click()`, because Playwright's
    // actionability check reads `aria-disabled` and would refuse to deliver a
    // click that a real impatient user has no trouble delivering.
    const box = (await card.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    const starts = await page.evaluate(
      () =>
        (window as unknown as HarnessWindow).__onbHarness.invokes.filter(
          (i) => i.command === "onboardingStartWriting",
        ).length,
    );
    expect(starts).toBe(1);
  });

  test("the composer's send-test button shows the wait cursor too", async ({ page }) => {
    // The second surface whose own sheet outranked the busy cursor. Its markup
    // is built in email-composer-surface.ts, and mounting the whole composer
    // would need a different harness for one computed property — so this loads
    // the real sheet in the real order (primitives first, per editor.css) over
    // the real class list instead.
    await page.addStyleTag({ url: "/app/editor/email-composer.css" });
    const cursor = await page.evaluate(() => {
      const btn = document.createElement("button");
      btn.className = "moss-composer__btn moss-composer__btn--secondary moss-is-busy";
      btn.textContent = "Send test";
      document.body.appendChild(btn);
      return getComputedStyle(btn).cursor;
    });
    expect(cursor).toBe("progress");
  });

  // ── The other shared busy primitive: .moss-checking-dots ──────────────────
  //
  // `.moss-is-busy` above says "this control is working". The checking dots say
  // "this *answer* is being fetched" — the onion-name step and InlineEdit both
  // trail their waiting caption with them. Same question, same blind
  // spot: the dots' geometry and colour live in primitives.css while the rule
  // that reveals them (`:not([data-state="checking"]) … { display: none }`)
  // lives in style.css, so whether they are ever painted is a cascade question
  // that no jsdom test can answer.
  //
  // It is not academic here either. The state machine can be correct and still never reach the DOM on the
  // opening path: no indicator at all, and a dead Claim button.
  // The row that gate
  // measures is therefore the row the real modal builds, not a fixture: the
  // harness mounts OnionPressPublishModal itself, so a rename of the class or
  // the data-state values fails here instead of silently passing over markup
  // the app no longer emits.
  const ROW = '[data-slot="availability-row"]';
  const CAPTION = '[data-slot="availability"]';
  const DOTS = `${ROW} .moss-checking-dots`;

  async function mountOnionName(page: import("@playwright/test").Page) {
    // The app shell's own sheet, loaded exactly as index.html loads it: a
    // single link to style.css, whose @imports pull primitives in first. The
    // harness page already has primitives standalone — production order is
    // preserved either way, because the revealing rule sits in style.css's body.
    await page.addStyleTag({ url: "/app/style.css" });
    await page.addScriptTag({ content: onionNameBundle });
    await page.evaluate(() => window.onionNameHarness.openChecking());
  }

  test("the checking dots are actually painted while a name is being checked", async ({
    page,
  }) => {
    await mountOnionName(page);

    await expect(page.locator(ROW)).toHaveAttribute("data-state", "checking");

    const painted = await page.locator(DOTS).evaluate((el) => {
      const s = getComputedStyle(el);
      const box = el.getBoundingClientRect();
      const spans = [...el.children].map((c) => {
        const cs = getComputedStyle(c as Element);
        const r = (c as Element).getBoundingClientRect();
        return {
          w: r.width,
          h: r.height,
          bg: cs.backgroundColor,
          opacity: cs.opacity,
          animationName: cs.animationName,
        };
      });
      return { display: s.display, w: box.width, h: box.height, spans };
    });

    expect(painted.display).not.toBe("none");
    // A zero-size mark is the same as no mark. Three dots, each a real 4px disc.
    expect(painted.w).toBeGreaterThan(0);
    expect(painted.h).toBeGreaterThan(0);
    expect(painted.spans).toHaveLength(3);
    for (const dot of painted.spans) {
      expect(dot.w).toBeGreaterThan(0);
      expect(dot.h).toBeGreaterThan(0);
      // --moss-color-accent-quiet must actually resolve in the APP shell. A
      // token that exists only in the site stylesheet computes to an invalid
      // background, and the dots turn into three invisible holes — the exact
      // failure the .fp-caption comment in style.css documents for --moss-size-*.
      expect(dot.bg).not.toBe("transparent");
      expect(dot.bg).not.toBe("rgba(0, 0, 0, 0)");
      // Painted, whatever frame of the pulse this lands on.
      expect(Number(dot.opacity)).toBeGreaterThan(0);
      // The motion IS the information for an indeterminate wait, so a dot that
      // has stopped animating (or never started) is a dot that lies about the
      // wait still being on.
      expect(dot.animationName).toBe("moss-checking-pulse");
    }

    // The caption is the half of the affordance that says WHAT is being waited
    // on; a dot cluster with no sentence is not an explanation.
    const caption = page.locator(CAPTION);
    await expect(caption).toHaveText("Checking availability");
    await expect(caption).toBeVisible();
    await expect(caption).toHaveAttribute("aria-busy", "true");
  });

  test("the three verdicts are told apart on screen, and none of them moves the layout", async ({
    page,
  }) => {
    await mountOnionName(page);
    const row = page.locator(ROW);
    const checkingHeight = (await row.boundingBox())!.height;
    const checkingText = await page.locator(CAPTION).innerText();
    const checkingColor = await page
      .locator(CAPTION)
      .evaluate((el) => getComputedStyle(el).color);

    // Available: the dots must go, or "still checking" and "free to claim" look
    // identical and the mark stops meaning anything.
    await page.evaluate(() => window.onionNameHarness.settle(true));
    await expect(row).toHaveAttribute("data-state", "ok");
    expect(await page.locator(DOTS).evaluate((el) => getComputedStyle(el).display)).toBe("none");
    const okText = await page.locator(CAPTION).innerText();
    const okHeight = (await row.boundingBox())!.height;
    // Green is the one coloured verdict — checking and the blocking verdicts
    // stay in the calm voice — so "available" differs from "checking" in BOTH
    // channels, words and hue, per the status-marks rule that a mark whose
    // meaning exists only in its colour is a defect.
    const okColor = await page.locator(CAPTION).evaluate((el) => getComputedStyle(el).color);
    expect(okText).not.toBe(checkingText);
    expect(okColor).not.toBe(checkingColor);

    // One line is RESERVED (min-height), so a verdict landing never shoves the
    // suggestion chips or the CTA cluster down the modal under the cursor.
    expect(Math.round(okHeight)).toBe(Math.round(checkingHeight));

    // Taken: still no dots, and the reason is on screen rather than implied by
    // a button that went quiet.
    await page.evaluate(() => window.onionNameHarness.close());
    await page.evaluate(() => window.onionNameHarness.openChecking());
    await page.evaluate(() => window.onionNameHarness.settle(false, "Already taken"));
    await expect(page.locator(ROW)).toHaveAttribute("data-state", "bad");
    expect(await page.locator(DOTS).evaluate((el) => getComputedStyle(el).display)).toBe("none");
    await expect(page.locator(CAPTION)).toContainText("Already taken");
    expect(Math.round((await page.locator(ROW).boundingBox())!.height)).toBe(
      Math.round(checkingHeight),
    );
  });

  test("reduced motion freezes the dots rather than erasing the only indicator", async ({
    page,
  }) => {
    // Emulated HERE, explicitly, and not inherited from the config's
    // `use.reducedMotion`: measured, that key does not reach the
    // page under this config (`matchMedia('(prefers-reduced-motion: reduce)')`
    // reports false in both engines), while `page.emulateMedia` does. A gate
    // that assumed the config would have been asserting the ordinary regime
    // while claiming to assert the reduced one.
    await page.emulateMedia({ reducedMotion: "reduce" });
    await mountOnionName(page);
    await expect(page.locator(ROW)).toHaveAttribute("data-state", "checking");

    const frozen = await page.locator(DOTS).evaluate((el) =>
      [...el.children].map((c) => {
        const cs = getComputedStyle(c as Element);
        const r = (c as Element).getBoundingClientRect();
        return { animationName: cs.animationName, opacity: cs.opacity, w: r.width };
      }),
    );
    for (const dot of frozen) {
      expect(dot.animationName).toBe("none");
      // Frozen at FULL opacity, not at the pulse's 0.3 floor: a mark stopped
      // mid-fade is a mark the user cannot see, which is the same as removing
      // the indicator for everyone who asked for less motion.
      expect(Number(dot.opacity)).toBe(1);
      expect(dot.w).toBeGreaterThan(0);
    }
    // And the sentence is still there to carry the meaning on its own.
    await expect(page.locator(CAPTION)).toHaveText("Checking availability");
  });
});
