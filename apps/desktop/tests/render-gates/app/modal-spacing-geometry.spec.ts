import { test, expect } from "../../support/browser-test";
import { buildSync } from "esbuild";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));

/**
 * RENDER GATE for modal vertical spacing — the `.moss-stack` system.
 *
 * Why this exists: the unit tests (vitest/jsdom) assert CSS rule *strings* and
 * DOM structure, but jsdom has NO layout engine, so it cannot see a zero-gap
 * collision. Vertical rhythm lives on a
 * container-owned `.moss-stack` (owl selector) so no child can ever render with
 * zero spacing. This spec loads the branch's real tokens.css + primitives.css +
 * style.css against the real modal DOM and measures pixel gaps. Run:
 *   npx playwright test -c playwright/modal-spacing.config.ts
 * (Runs in CI via `pnpm run test:render-gates`; run it by hand on any change
 * to the modal spacing CSS or the .moss-stack primitive.)
 */

const ROOT = resolve(HERE, "../../.."); // -> moss repo root
const stripImports = (css: string) => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const tokensCss = stripImports(readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8"));
const primitivesCss = stripImports(readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css"), "utf8"));
// style.css @imports this one, and stripImports drops the @import — without
// loading it explicitly the reverify modal renders with UA styles and its
// title test measures a 2em <h2> that production never shows (the rules live
// there so the editor webview can share them).
const modalCss = stripImports(readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css"), "utf8"));
const appCss = stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8"));

// Neutralise the modal's fixed/centred/scaled positioning so getBoundingClientRect
// measures a stable, statically-laid-out box. scale(0.95) would otherwise shrink
// every gap by 5%; opacity:0 / transitions would race the measurement.
const NEUTRALISE = `
  .moss-modal{position:static!important;transform:none!important;opacity:1!important;
    top:auto!important;left:auto!important;box-shadow:none!important;margin:24px auto}
  *,*::before,*::after{transition:none!important;animation:none!important}
`;

async function mount(page: import("@playwright/test").Page, bodyHtml: string) {
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8"></head><body>${bodyHtml}</body></html>`);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: primitivesCss });
  await page.addStyleTag({ content: modalCss });
  await page.addStyleTag({ content: appCss });
  await page.addStyleTag({ content: NEUTRALISE });
}

// Returns the vertical gap (px) between the bottom of `a` and the top of `b`.
async function gapBetween(page: import("@playwright/test").Page, aSel: string, bSel: string) {
  return page.evaluate(([a, b]) => {
    const ra = document.querySelector(a)!.getBoundingClientRect();
    const rb = document.querySelector(b)!.getBoundingClientRect();
    return Math.round(rb.top - ra.bottom);
  }, [aSel, bSel]);
}

// ── The first-publish surface: one fixture per phase ───────────────────────
//
// The modal no longer swaps a "setup step" for a "verifying step" — it is ONE
// form that grows through email → awaiting → site → publishing, with the title
// and the email row as fixed anchors. That is a SPACING claim, which is exactly
// what this file can measure and jsdom cannot: the anchors' `top` must not move
// when the form grows beneath them.
//
// Fixtures mirror `app/workflows/deploy/publish-form.ts` and carry the
// same `.moss-modal--publish-form` modifier the modal adds at construction.

/** The single loader node, rendered into whichever status line is waiting. */
const LOADER = `<span class="fp-loader" aria-hidden="true"><span></span><span></span><span></span></span>`;

const phaseFixture = (phase: string, opts: { adviceOpen?: boolean } = {}) => `
  <div class="moss-modal moss-modal--publish moss-modal--publish-form">
    <div class="first-publish-modal">
      <div class="first-publish-form moss-stack" data-phase="${phase}">
        <h2 class="fp-title">Set up your site</h2>
        <div class="fp-email-row">
          <input type="email" class="moss-input fp-email-input" value="you@example.com" ${phase === "email" ? "" : "readonly"} />
          <span class="fp-seal" data-state="${phase === "email" || phase === "awaiting" ? "none" : "confirmed"}" aria-hidden="true"></span>
        </div>
        <div class="fp-status"${phase === "site" || phase === "publishing" ? " hidden" : ""}>
          <div class="fp-caption" role="status">Check your email. Waiting for confirmation.</div>
          ${phase === "awaiting" ? LOADER : ""}
        </div>
        <div class="fp-disclosure"${phase === "awaiting" ? "" : " hidden"}>
          <button type="button" class="moss-link--subtle fp-disclosure-toggle" aria-expanded="${opts.adviceOpen ? "true" : "false"}">Didn't get it?</button>
          <div class="fp-advice" id="fp-advice"${opts.adviceOpen ? "" : " hidden"}>
            <p class="fp-advice-text">Check spam, and confirm the address is right.</p>
            <div class="fp-advice-actions">
              <button type="button" class="moss-btn moss-btn--small moss-btn-secondary moss-resend-btn" data-action="resend" style="font-variant-numeric:tabular-nums;text-align:center">Resend</button>
              <button type="button" class="moss-link--subtle fp-other-address">Use a different address</button>
            </div>
          </div>
        </div>
        <div class="fp-subdomain"${phase === "site" || phase === "publishing" ? "" : " hidden"}>
          <div class="moss-field fp-subdomain-field">
            <div class="moss-inline-edit moss-inline-edit--slug" data-state="idle">
              <input class="moss-inline-edit__input" value="my-blog" />
              <span class="moss-inline-edit__suffix" aria-hidden="true">.mosspub.com</span>
              <button type="button" class="moss-inline-edit__save">Save</button>
              <div class="moss-inline-edit__status" role="status"></div>
            </div>
          </div>
          <div class="fp-status fp-site-status">
            <div class="fp-caption fp-site-caption" role="status">${phase === "publishing" ? "Setting up your site..." : "Pick the address your site will live at."}</div>
            ${phase === "publishing" ? LOADER : ""}
          </div>
        </div>
        <button type="button" class="moss-btn moss-btn-primary fp-primary"${phase === "awaiting" ? " hidden" : ""}>Publish</button>
        <div class="fp-notice" role="status"></div>
      </div>
    </div>
  </div>`;

const PHASES = ["email", "awaiting", "site", "publishing"] as const;

// The highest-value assertion in this file, generalised: run it against EVERY
// phase. A morph that grows the form must never let two rows meet at 0px.
for (const phase of PHASES) {
  test(`${phase}: every stacked child clears the previous one (no zero-gap collisions)`, async ({ page }) => {
    await mount(page, phaseFixture(phase, { adviceOpen: phase === "awaiting" }));
    const overlaps = await page.evaluate(() => {
      const root = document.querySelector(".first-publish-form")!;
      // Only children that actually generate a box; `hidden`/`display:none`
      // rows are not on screen and cannot collide.
      const kids = Array.from(root.children).filter(
        (el) => getComputedStyle(el).display !== "none",
      );
      const bad: string[] = [];
      for (let i = 1; i < kids.length; i++) {
        const prev = kids[i - 1].getBoundingClientRect();
        const cur = kids[i].getBoundingClientRect();
        const gap = cur.top - prev.bottom;
        if (gap < 4) bad.push(`${kids[i - 1].className || kids[i - 1].tagName} -> ${kids[i].className || kids[i].tagName}: ${Math.round(gap)}px`);
      }
      return bad;
    });
    expect(overlaps).toEqual([]);
  });
}

// ── The anchor claim, measured ─────────────────────────────────────────────
// "As little as possible changes": the title and the email row hold their
// screen position across every phase, and the form grows DOWNWARD beneath
// them.

async function topOf(page: import("@playwright/test").Page, sel: string) {
  return page.evaluate((s) => document.querySelector(s)!.getBoundingClientRect().top, sel);
}

test("ANCHOR: the title and the email row do not move between email, awaiting and site", async ({ page }) => {
  const tops: Record<string, { title: number; row: number; height: number }> = {};
  for (const phase of ["email", "awaiting", "site"]) {
    await mount(page, phaseFixture(phase));
    tops[phase] = {
      title: await topOf(page, ".fp-title"),
      row: await topOf(page, ".fp-email-row"),
      height: await page.evaluate(
        () => document.querySelector(".first-publish-form")!.getBoundingClientRect().height,
      ),
    };
  }
  expect(Math.abs(tops.awaiting.title - tops.email.title)).toBeLessThanOrEqual(1);
  expect(Math.abs(tops.site.title - tops.email.title)).toBeLessThanOrEqual(1);
  expect(Math.abs(tops.awaiting.row - tops.email.row)).toBeLessThanOrEqual(1);
  expect(Math.abs(tops.site.row - tops.email.row)).toBeLessThanOrEqual(1);
  // Growth is downward-only, which the two assertions above already prove; this
  // one proves there IS growth to be downward.
  expect(tops.site.height).toBeGreaterThan(tops.awaiting.height);
});

test("ONE COMMIT POINT: the InlineEdit Save button is suppressed inside the form", async ({ page }) => {
  // Two commit points (Save + Publish) on one field is the bug this re-scope
  // fixes; the modal's Publish button is the only way to commit a subdomain.
  await mount(page, phaseFixture("site"));
  const display = await page.evaluate(
    () => getComputedStyle(document.querySelector(".first-publish-form .moss-inline-edit__save")!).display,
  );
  expect(display).toBe("none");
});

test("FLUSH LEFT: every row starts at the same edge", async ({ page }) => {
  // The address row must not be indented by a 16px status marker in front of the
  // input, which would hang it — and the status line under it — inboard of the title,
  // the disclosure and the CTA. One left edge is the whole point; measure it,
  // because a stray gutter, marker or padding is invisible in a DOM assertion.
  await mount(page, phaseFixture("awaiting", { adviceOpen: true }));
  const lefts = await page.evaluate(() =>
    [
      ".fp-title",
      ".fp-email-input",
      ".fp-caption",
      ".fp-disclosure-toggle",
      // The advice block too. An inset under its toggle to read as
      // subordinate is redundant: the type size already says that, and the inset is the
      // one thing on the surface breaking the single edge.
      ".fp-advice-text",
      ".moss-resend-btn",
    ].map((sel) =>
      Math.round(document.querySelector(sel)!.getBoundingClientRect().left),
    ),
  );
  expect(new Set(lefts).size).toBe(1);
});

test("LOADER: trails its sentence and sits centred on it", async ({ page }) => {
  await mount(page, phaseFixture("awaiting"));
  const geom = await page.evaluate(() => {
    const cap = document.querySelector(".fp-caption")!.getBoundingClientRect();
    const dots = document.querySelector(".fp-loader")!.getBoundingClientRect();
    return {
      after: Math.round(dots.left - cap.right),
      centreOffset: Math.abs((dots.top + dots.bottom) / 2 - (cap.top + cap.bottom) / 2),
      visible: dots.width > 0,
    };
  });
  expect(geom.visible).toBe(true);
  // Immediately after the text, not floating across the row.
  expect(geom.after).toBeGreaterThanOrEqual(0);
  expect(geom.after).toBeLessThanOrEqual(16);
  // Vertically centred on the line it belongs to.
  expect(geom.centreOffset).toBeLessThanOrEqual(1);
});

test("PUBLISHING: the status reads under the subdomain field, not on the address row", async ({ page }) => {
  // It narrates the name being registered, so it belongs beside that name — in
  // the slot the field's hint occupies the rest of the time — and the address
  // row's own status line collapses out rather than sitting blank above it.
  await mount(page, phaseFixture("publishing"));
  const geom = await page.evaluate(() => {
    const top = document.querySelector(".fp-status:not(.fp-site-status)")!;
    const site = document.querySelector(".fp-site-status")!.getBoundingClientRect();
    const field = document.querySelector(".moss-inline-edit")!.getBoundingClientRect();
    const dots = document.querySelector(".fp-loader")!;
    return {
      topDisplay: getComputedStyle(top).display,
      below: site.top >= field.bottom,
      loaderInSiteRow: dots.parentElement!.classList.contains("fp-site-status"),
    };
  });
  expect(geom.topDisplay).toBe("none");
  expect(geom.below).toBe(true);
  expect(geom.loaderInSiteRow).toBe(true);
});

test("HIERARCHY: the status line outranks the fine print, and Resend outranks the escape hatch", async ({ page }) => {
  await mount(page, phaseFixture("awaiting", { adviceOpen: true }));
  const type = await page.evaluate(() => {
    const px = (s: string) => parseFloat(getComputedStyle(document.querySelector(s)!).fontSize);
    return { caption: px(".fp-caption"), advice: px(".fp-advice-text"), toggle: px(".fp-disclosure-toggle") };
  });
  // One flat size for every sentence below the title is what made the surface
  // read as a list of equally-important statements.
  expect(type.caption).toBeGreaterThan(type.advice);
  expect(type.caption).toBeGreaterThan(type.toggle);

  // Resend is a bounded control; "Use a different address" is bare text. Losing
  // the border means it reverted to a link and the two choices look identical
  // again — which is the flatness this gate exists to catch.
  const box = await page.evaluate(() => {
    const of = (s: string) => {
      const cs = getComputedStyle(document.querySelector(s)!);
      return { border: parseFloat(cs.borderTopWidth), pad: parseFloat(cs.paddingInlineStart) };
    };
    return { resend: of(".moss-resend-btn"), other: of(".fp-other-address") };
  });
  expect(box.resend.border).toBeGreaterThan(0);
  expect(box.other.border).toBe(0);
  expect(box.resend.pad).toBeGreaterThan(box.other.pad);
});

// ── Regression: the reservation must be MEASURED, not guessed ──────────────
//
// The static fixture above cannot run the control's measurement, so the
// no-reflow promise is checked here against the SHIPPED
// `createResendControl()` (harness/resend-control-harness.ts), under a wide
// font and both zh countdown strings — the two things the old fixed-`ch`
// reservation could not see. That reservation overflowed on Linux Chromium
// (|counting - idle| = 4.3px against 1px) while a fixture copy of it stayed
// green on the Mac; the fixture's copy of the check was deleted with it.
const resendHarnessBundle = buildSync({
  entryPoints: [resolve(HERE, "harness", "resend-control-harness.ts")],
  bundle: true,
  format: "iife",
  platform: "browser",
  target: "safari15",
  write: false,
}).outputFiles[0].text;

async function mountResendHarness(
  page: import("@playwright/test").Page,
  opts: { wideFont?: boolean } = {},
): Promise<void> {
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>`);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: primitivesCss });
  await page.addStyleTag({ content: appCss });
  if (opts.wideFont) {
    // Verdana ships with macOS, so this reproduces the Linux-Chromium-only
    // failure on the Mac that green-lit the original implementation.
    await page.addStyleTag({
      content: `.moss-resend-btn{font-family: Verdana, "DejaVu Sans", sans-serif !important}`,
    });
  }
  await page.addScriptTag({ content: resendHarnessBundle });
  // requestAnimationFrame is real here (a real browser, not jsdom); flush one
  // frame so the mount's measurement has applied before anything is read.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(r)));
}

/** idle width vs. width right after arm() paints the widest countdown label. */
async function resendReflowOnArm(page: import("@playwright/test").Page): Promise<number> {
  return page.evaluate(() => {
    const control = (window as any).__resend.control;
    const idle = (control.el as HTMLElement).getBoundingClientRect().width;
    control.arm();
    const counting = (control.el as HTMLElement).getBoundingClientRect().width;
    return Math.abs(counting - idle);
  });
}

test("NO REFLOW (regression): a wide font does not grow the resend button", async ({ page }) => {
  await mountResendHarness(page, { wideFont: true });
  expect(await resendReflowOnArm(page)).toBeLessThanOrEqual(1);
});

test("NO REFLOW (regression): the zh-hant countdown label does not grow the resend button", async ({ page }) => {
  await mountResendHarness(page);
  await page.evaluate(() => (window as any).__resend.mount("zh-hant"));
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(r)));
  expect(await resendReflowOnArm(page)).toBeLessThanOrEqual(1);
});

test("NO REFLOW (regression): the zh-hans countdown label does not grow the resend button", async ({ page }) => {
  await mountResendHarness(page);
  await page.evaluate(() => (window as any).__resend.mount("zh-hans"));
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(r)));
  expect(await resendReflowOnArm(page)).toBeLessThanOrEqual(1);
});

// ── Success step with a custom domain (the latent sibling bug) ──────────────
const SUCCESS_DOMAIN = `
  <div class="moss-modal moss-modal--publish">
    <div class="first-publish-modal">
      <div class="first-publish-success moss-stack">
        <h2>Your site is live</h2>
        <p class="first-publish-success-subline">Published</p>
        <p class="first-publish-site-url"><a href="#">email-journey.staging.mosspub.com</a><button class="moss-copy-btn" type="button">Copy</button></p>
        <p class="first-publish-domain-connecting">Connecting your domain mira-vale.example. This can take a few minutes.</p>
        <div class="first-publish-success-buttons">
          <button class="moss-btn moss-btn-primary" type="button">Visit site</button>
          <button class="moss-link--subtle" type="button">Later</button>
        </div>
      </div>
    </div>
  </div>`;

test("success: the domain-connecting note clears the URL above and buttons below (was 0px)", async ({ page }) => {
  await mount(page, SUCCESS_DOMAIN);
  const aboveNote = await gapBetween(page, ".first-publish-site-url", ".first-publish-domain-connecting");
  const belowNote = await gapBetween(page, ".first-publish-domain-connecting", ".first-publish-success-buttons");
  // Container-owned rhythm is --moss-space-md (24px); assert it's a real gap, not
  // a cramped fraction that a stray negative margin could sneak under a looser bar.
  expect(aboveNote).toBeGreaterThanOrEqual(16);
  expect(belowNote).toBeGreaterThanOrEqual(16);
});

// Common path: success WITHOUT a custom domain — the domain note is absent, so
// the URL sits directly above the buttons. If the stack were dropped here these
// two would collide at 0px (the domain note can't mask it in this variant).
const SUCCESS_NO_DOMAIN = `
  <div class="moss-modal moss-modal--publish">
    <div class="first-publish-modal">
      <div class="first-publish-success moss-stack">
        <h2>Your site is live</h2>
        <p class="first-publish-success-subline">Published</p>
        <p class="first-publish-site-url"><a href="#">my-blog.mosspub.com</a><button class="moss-copy-btn" type="button">Copy</button></p>
        <div class="first-publish-success-buttons">
          <button class="moss-btn moss-btn-primary" type="button">Visit site</button>
          <button class="moss-link--subtle" type="button">Later</button>
        </div>
      </div>
    </div>
  </div>`;

test("success (no domain): the URL clears the buttons directly below it", async ({ page }) => {
  await mount(page, SUCCESS_NO_DOMAIN);
  const gap = await gapBetween(page, ".first-publish-site-url", ".first-publish-success-buttons");
  expect(gap).toBeGreaterThanOrEqual(16);
});

// ── OnionPress success cluster — the .first-publish-cta-cluster tenant ──────
// FirstPublishModal no longer uses this class, but OnionPress still builds its
// success CTA + dismiss out of it. The bug (a helper rendering flush
// against the primary button at 0px) is a property of the CLASS, so the gate
// follows the class to its remaining consumer instead of being deleted with the
// markup it once measured.
const ONIONPRESS_SUCCESS = `
  <div class="moss-modal moss-modal--publish">
    <div class="first-publish-modal">
      <div class="first-publish-success moss-stack">
        <h2 class="moss-modal-title">Your site is live on Tor</h2>
        <p class="onionpress-success-caption">Share this address to let people visit over Tor.</p>
        <div class="first-publish-cta-cluster">
          <button class="moss-btn moss-btn-primary" type="button">View on Tor</button>
          <button class="moss-btn moss-btn-secondary" type="button">Later</button>
        </div>
      </div>
    </div>
  </div>`;

test("onionpress success: the dismiss control clears the primary button (was 0px)", async ({ page }) => {
  await mount(page, ONIONPRESS_SUCCESS);
  // Production builds this cluster with createElement/appendChild, so there is
  // NO whitespace text node between the two buttons. A fixture written as
  // indented HTML has one, and an inline-level pair separated by a space gets a
  // free ~4px of horizontal clearance that production never gets — which is
  // exactly how the old `margin-block-start`-only rule passed this gate while
  // shipping two flush buttons. Strip the whitespace so the measurement is of
  // the DOM the app actually renders.
  await page.evaluate(() => {
    const cluster = document.querySelector(".first-publish-cta-cluster")!;
    for (const n of Array.from(cluster.childNodes)) {
      if (n.nodeType === Node.TEXT_NODE && !n.textContent!.trim()) n.remove();
    }
  });
  const clearance = await page.evaluate(() => {
    const a = document.querySelector(".first-publish-cta-cluster > .moss-btn-primary")!.getBoundingClientRect();
    const b = document.querySelector(".first-publish-cta-cluster > .moss-btn-secondary")!.getBoundingClientRect();
    return { vertical: Math.round(b.top - a.bottom), horizontal: Math.round(b.left - a.right) };
  });
  // The cluster is a column flex with a real gap, which is what the comment at
  // onionpress-publish-modal.ts:850 always claimed. Assert the direction too:
  // "stacked" is the design intent, and a silent revert to a row is the
  // regression this gate exists to catch.
  expect(clearance.vertical).toBeGreaterThanOrEqual(4);
});

// The onion address is CENTRED, and it is the only copy line that is: every
// other host of `.moss-copy-line` is a left-aligned settings row whose value
// sits over a left-aligned caption. The default is therefore left and this one
// dialog opts in — the reverse of how it started, when the dialog owned the
// default and each settings row opted back out.
test("onionpress success: the onion address is centred in its dialog", async ({ page }) => {
  await mount(page, `
    <div class="moss-modal moss-modal--publish">
      <div class="onionpress-success moss-stack" style="width:420px">
        <p class="moss-copy-line"><code data-slot="onion-address">abc123.onion</code></p>
      </div>
    </div>`);
  const centred = await page.evaluate(() => {
    const line = document.querySelector(".moss-copy-line")!.getBoundingClientRect();
    const code = document.querySelector("[data-slot='onion-address']")!.getBoundingClientRect();
    return Math.round((code.left - line.left) - (line.right - code.right));
  });
  expect(Math.abs(centred)).toBeLessThanOrEqual(1);
});

// ── Reverify confirm modal (was entirely unstyled) ──────────────────────────
const REVERIFY_CONFIRM = `
  <div class="moss-modal moss-modal--confirm moss-modal--reverify">
    <div class="moss-reverify-modal moss-stack">
      <h2 class="moss-modal-title">Re-verify folder of harbor.mosspub.com?</h2>
      <p class="moss-modal-body">This folder will become the sole control of harbor.mosspub.com. Other devices and folders currently linked to this site will lose access.</p>
      <div class="reverify-error-slot" style="visibility:hidden;min-height:18px;font-size:12px;color:var(--moss-color-danger);"></div>
      <div class="moss-modal-actions">
        <button type="button" class="moss-btn moss-btn-secondary">Cancel</button>
        <button type="button" class="moss-btn moss-btn-danger">Re-verify this site</button>
      </div>
    </div>
  </div>`;

test("reverify: title/body are spaced and the title is not UA-sized (was 2em)", async ({ page }) => {
  await mount(page, REVERIFY_CONFIRM);
  const gap = await gapBetween(page, ".moss-modal-title", ".moss-modal-body");
  expect(gap).toBeGreaterThanOrEqual(8);
  const titlePx = await page.evaluate(
    () => parseFloat(getComputedStyle(document.querySelector(".moss-modal-title")!).fontSize),
  );
  // 1.125rem = 18px. UA <h2> would be ~32px.
  expect(titlePx).toBeLessThanOrEqual(22);
});

test("reverify: the Cancel / Re-verify buttons have a gap between them", async ({ page }) => {
  await mount(page, REVERIFY_CONFIRM);
  const gap = await page.evaluate(() => {
    const btns = document.querySelectorAll(".moss-modal-actions .moss-btn");
    const a = btns[0].getBoundingClientRect();
    const b = btns[1].getBoundingClientRect();
    return Math.round(b.left - a.right);
  });
  // Lower bound: a real gap (not flush). Upper bound: catches a stray
  // justify-content:space-between blowing the pair apart across the dialog.
  expect(gap).toBeGreaterThanOrEqual(4);
  expect(gap).toBeLessThanOrEqual(20);
});

// ── Shared InlineEdit slug: editable segment + suffix read as ONE hostname ───
// HORIZONTAL geometry guard for the shared `.moss-inline-edit` primitive (used
// by BOTH the first-publish subdomain field AND the email composer). The bug:
// `.moss-inline-edit__input { width: 100% }` is a *definite* width
// that suppresses `field-sizing: content`, so the input filled the whole flex
// line and `flex-wrap: wrap` pushed the suffix onto a SECOND row — rendering
// "[my-blog]" and ".staging.mosspub.com" on separate lines. jsdom can't see
// this (no layout engine); it needs a real browser measuring box positions.
// The status line is wrapped in `.moss-inline-edit__status-row` (`flex-basis:
// 100%` in primitives.css), matching what `inline-edit.ts` always builds —
// without that wrapper the row only wraps when the status text happens to
// overflow, which is font-metric-dependent rather than guaranteed.
const INLINE_EDIT_SLUG = `
  <div class="moss-modal moss-modal--publish">
    <div class="first-publish-modal">
      <div class="first-publish-form moss-stack" data-phase="site">
        <div class="moss-field">
          <div class="moss-inline-edit moss-inline-edit--slug" data-state="error">
            <input class="moss-inline-edit__input" value="my-blog" />
            <span class="moss-inline-edit__suffix" aria-hidden="true">.staging.mosspub.com</span>
            <div class="moss-inline-edit__status-row">
              <div class="moss-inline-edit__status --error" role="status">That ID is already taken.</div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>`;

test("inline-edit slug: editable input + domain suffix render on ONE line", async ({ page }) => {
  await mount(page, INLINE_EDIT_SLUG);
  const geom = await page.evaluate(() => {
    const input = document.querySelector(".moss-inline-edit__input")!.getBoundingClientRect();
    const suffix = document.querySelector(".moss-inline-edit__suffix")!.getBoundingClientRect();
    const status = document.querySelector(".moss-inline-edit__status")!.getBoundingClientRect();
    return {
      inputWidth: input.width,
      sameLine: Math.abs(input.top - suffix.top),        // ~0 when on one line
      gapToSuffix: suffix.left - input.right,             // small positive = adjacent
      statusDrop: status.top - input.bottom,              // status wraps below (>=0)
    };
  });
  // Input is content-sized (short slug ≈ a few dozen px), NOT stretched to the
  // ~40ch container. A regression to width:100% blows this past 200px.
  expect(geom.inputWidth).toBeLessThan(140);
  // Editable segment and suffix share a line (top edges coincide).
  expect(Math.abs(geom.sameLine)).toBeLessThanOrEqual(4);
  // Suffix sits immediately after the input (one small flex gap, not a new row).
  expect(geom.gapToSuffix).toBeGreaterThanOrEqual(0);
  expect(geom.gapToSuffix).toBeLessThanOrEqual(16);
  // The validation status still wraps to its own line below the hostname.
  expect(geom.statusDrop).toBeGreaterThanOrEqual(-2);
});

// ── Published addresses: a plugin's own labels and values in moss's box ──────
// The window that opens on a first publish lists every address the deploy
// returned. Its labels and values are the PLUGIN's — any length, and a value
// that is as often one 59-character unbreakable token as a short URL — so this
// is a horizontal-geometry claim, not a spacing one, and it is the shape that
// actually broke: the modal declared no box of its own, the label
// column was a fixed 90px sized for moss's own three labels, and nothing let a
// row body shrink below its content, so the CID ran off the side. Mirrors
// `showPublishedAddresses` in app/workflows/deploy/deploy-addresses.ts.
const CID = "bafybeiexamplecidexamplecidexamplecidexamplecidexamplecidex";
const IPNS = "k51qzi5uqu5dexamplenameexamplenameexamplenameexamplenameexam";
const addressLink = (label: string, url: string, note?: string) => `
  <div class="moss-field moss-field--inline" data-field="deploy-address">
    <span class="moss-label">${label}</span>
    <div class="moss-field-body">
      <button type="button" class="moss-link" data-slot="deploy-address-link">${url}</button>
      ${note ? `<p class="moss-field-caption">${note}</p>` : ""}
    </div>
  </div>`;
const addressValue = (label: string, value: string) => `
  <div class="moss-field moss-field--inline" data-field="deploy-address">
    <span class="moss-label">${label}</span>
    <div class="moss-field-body">
      <p class="moss-copy-line"><code data-slot="deploy-address-value">${value}</code><button type="button" class="moss-copy-btn" aria-label="Copy"></button></p>
    </div>
  </div>`;
// Mounted inside a fixed 560px viewport, because every claim here is about what
// the box does with a width it does not choose: uncapped, the modal simply grew
// to the widest row and nothing looked wrong at 1280px.
const PUBLISHED_ADDRESSES = `
  <div style="width:560px">
  <div class="moss-modal moss-modal--addresses">
    <div class="moss-published-addresses moss-stack">
      <h2 class="moss-modal-title" id="addr-title">Published to IPFS</h2>
      <div class="moss-info-grid">
        ${addressLink("Local gateway", `${CID}.ipfs.localhost:8081`, "Served by the IPFS node on this computer — reachable only while it runs.")}
        ${addressLink("filebase.io (direct)", `ipfs.filebase.io/ipfs/${CID}`)}
        ${addressValue("CID", CID)}
        ${addressValue("IPNS name", IPNS)}
      </div>
      <div class="moss-modal-actions">
        <button type="button" class="moss-setup-btn moss-setup-btn--primary" data-action="done">Done</button>
      </div>
    </div>
  </div>
  </div>`;

test("addresses: the box is moss's, not the longest CID's", async ({ page }) => {
  await mount(page, PUBLISHED_ADDRESSES);
  const geom = await page.evaluate(() => {
    const modal = document.querySelector(".moss-modal--addresses")!.getBoundingClientRect();
    const title = document.querySelector(".moss-modal-title")!.getBoundingClientRect();
    return { modalWidth: modal.width, padLeft: title.left - modal.left, padTop: title.top - modal.top };
  });
  // Capped, not content-sized: without a width the box grew to its widest row.
  expect(geom.modalWidth).toBeLessThanOrEqual(520);
  // And padded on every side, rather than text flush against the border.
  expect(geom.padLeft).toBeGreaterThanOrEqual(16);
  expect(geom.padTop).toBeGreaterThanOrEqual(16);
});

test("addresses: nothing overflows, however long the plugin's value", async ({ page }) => {
  await mount(page, PUBLISHED_ADDRESSES);
  const overflowing = await page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>(".moss-modal--addresses *")]
      .filter((el) => el.clientWidth > 0 && el.scrollWidth > el.clientWidth + 1)
      .map((el) => `${el.tagName}.${el.className}`));
  expect(overflowing).toEqual([]);
});

test("addresses: the label column fits the plugin's own labels, on one line each", async ({ page }) => {
  await mount(page, PUBLISHED_ADDRESSES);
  const labels = await page.evaluate(() =>
    [...document.querySelectorAll(".moss-info-grid .moss-label")].map((el) => {
      const r = el.getBoundingClientRect();
      return { x: Math.round(r.left), h: Math.round(r.height) };
    }));
  // One column: every label starts at the same edge.
  expect(new Set(labels.map((l) => l.x)).size).toBe(1);
  // And none of them wraps — "CID" cannot, so every label matching its height
  // is every label on one line. A fixed 90px put "filebase.io (direct)" on three.
  expect(new Set(labels.map((l) => l.h)).size).toBe(1);
});

test("addresses: the label rides the first line of the address it names", async ({ page }) => {
  await mount(page, PUBLISHED_ADDRESSES);
  const drops = await page.evaluate(() =>
    [...document.querySelectorAll(".moss-info-grid > .moss-field")].map((row) => {
      const label = row.querySelector(".moss-label")!.getBoundingClientRect();
      const body = row.querySelector(".moss-field-body")!.getBoundingClientRect();
      return Math.round(label.top - body.top);
    }));
  // The row aligns label and value on their baselines, and a <button> is
  // inline-block, whose baseline is its LAST line — so once an address wrapped,
  // its label dropped onto the wrapped line, 37px below the address it names.
  // The link is a block for that reason; this is what would notice its loss.
  for (const drop of drops) expect(drop).toBeLessThanOrEqual(4);
});

// ── Reduced motion: the modal's own fade+scale jump-cuts ────────────────────
//
// The shared open/close transition collapses
// to a static end state under `prefers-reduced-motion: reduce`, same as
// every other animated surface. Emulated via `page.emulateMedia` and NOT
// through this file's own `mount()` helper — `mount()`'s NEUTRALISE block
// force-disables every transition with `transition:none!important` on
// `*,*::before,*::after` so every OTHER test in this file can measure a
// stable box, which would make this test pass whether or not the actual
// `@media (prefers-reduced-motion: reduce)` rule in modal.css exists at all.
// Per busy-affordance.spec.ts's own note, the config-level `use.reducedMotion`
// key does not reach the page under this config; `page.emulateMedia` does.

async function mountReducedMotion(page: import("@playwright/test").Page) {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8"></head><body>
    <div class="moss-modal-backdrop visible"></div>
    <div class="moss-modal moss-modal--confirm visible">
      <div class="moss-stack">
        <h2 class="moss-modal-title">Reduced motion</h2>
        <p class="moss-modal-body">The open/close transition is removed.</p>
      </div>
    </div>
  </body></html>`);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: primitivesCss });
  await page.addStyleTag({ content: modalCss });
  await page.addStyleTag({ content: appCss });
}

test("reduced motion: the modal's fade+scale transition is removed, the end state is not", async ({ page }) => {
  await mountReducedMotion(page);

  const computed = await page.evaluate(() => {
    const of = (sel: string) => {
      const cs = getComputedStyle(document.querySelector(sel)!);
      return { transitionProperty: cs.transitionProperty, opacity: cs.opacity, transform: cs.transform };
    };
    return { backdrop: of(".moss-modal-backdrop"), modal: of(".moss-modal") };
  });

  // The animated PATH is gone...
  expect(computed.backdrop.transitionProperty).toBe("none");
  expect(computed.modal.transitionProperty).toBe("none");
  // ...but the `.visible` end state — the whole point of a jump-cut — still
  // applies: full opacity and the centred, unscaled transform, not the
  // resting `opacity: 0` / `scale(0.95)` the transition used to animate FROM.
  expect(computed.backdrop.opacity).toBe("1");
  expect(computed.modal.opacity).toBe("1");
  expect(computed.modal.transform).not.toBe("none");
});

// `.moss-btn` sets `display: inline-block`, which beats the UA's
// `[hidden] { display: none }`. Once shipped: "Continue in the
// background" (hidden in every first-publish phase but `publishing`) showed
// under the email field, and the InlineEdit Save button ignored `hidden`.
// jsdom cannot see it — it has no cascade for UA vs author `display`.
test("a hidden .moss-btn is not rendered, whatever its variant", async ({ page }) => {
  await mount(
    page,
    `<button class="moss-btn moss-btn-secondary fp-background" hidden>Continue in the background</button>
     <button class="moss-btn moss-btn--small moss-inline-edit__save" hidden>Save</button>`,
  );
  for (const sel of [".fp-background", ".moss-inline-edit__save"]) {
    expect(await page.locator(sel).evaluate((el) => getComputedStyle(el).display), sel).toBe("none");
  }
});
