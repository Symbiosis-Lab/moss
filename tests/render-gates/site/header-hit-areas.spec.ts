/**
 * Render gate: six under-44px header icon controls get an invisible hit
 * area reaching 44px without moving the visible pill or glyph, and the
 * reading-size control gets the same `:focus-visible` ring every sibling
 * header control has.
 *
 * Both halves need a real engine and cannot be read off the emitted HTML:
 *
 *   1. Hit area. Each `::before` pseudo-element's reach is an `inset`
 *      resolved against the control's OWN laid-out box — a cascade + layout
 *      question across two stylesheets (site.css, search.css) that only a
 *      real engine answers. `elementFromPoint` at a point outside the
 *      visible box is the one test that actually proves a click there
 *      ACTIVATES the right control rather than just proving a box exists at
 *      that size on paper.
 *
 *      `.nav-theme-btn` and `.nav-search-btn` sit in `.nav-icons` with a
 *      fixed 4px `gap` between adjacent toggles (site.css). Two adjacent
 *      36px boxes sharing a 4px gap can each reach AT MOST 2px into it
 *      without overlapping — 18px (half the visible box) + 2px = 20px from
 *      centre, which is the mathematical ceiling, not a point safely inside
 *      it. A point tested at exactly that ceiling lands on a closed/open
 *      boundary that different sub-pixel layouts (this fixture's own
 *      breadcrumb trail shifts the cluster by a fraction of a px between
 *      1440 and 390) resolve to either side of. The inward/constrained
 *      assertions below therefore probe 19px — provably inside the 2px
 *      split — and the free/outward sides, which reach the full 22px
 *      (44px box), probe the full 20px the spec asks for.
 *
 *      `.nav-lang-link` (present whenever the fixture ships a translation)
 *      sits between those two and is smaller still. Alone in its toggle it
 *      takes the whole toggle; beside another link it reaches only into the
 *      toggle's own gaps. See its CSS comment for why.
 *
 *      Every header control is also checked against every other: no two hit
 *      areas overlap, at rest or in the returning row, with two languages or
 *      three, at four widths.
 *
 *   2. Focus ring. `getComputedStyle` after `.focus()` resolves the
 *      `var(--moss-color-ui-accent)` the outline paints with, which
 *      `outline-color` on an un-focused element would not show at all —
 *      exactly the kind of cascade+state resolution `no-important-cascade`
 *      and its siblings exist to check with a real engine rather than by
 *      grepping the emitted CSS text.
 *
 * Run via:
 *   npx playwright test -c playwright/header-hit-areas.config.ts
 */
import { test, expect, type Page } from "../../support/browser-test";
import { animationsDone } from "../../support/settled";
import { gatePort } from "../../../playwright/gate-ports";

async function setTheme(page: Page, theme: "light" | "dark") {
  await page.evaluate((t) => localStorage.setItem("moss-theme", t), theme);
  await page.reload({ waitUntil: "load" });
}

/** `elementFromPoint` `dx,dy` from `sel`'s centre; returns the hit element's class (or tag). */
async function hitAt(page: Page, sel: string, dx: number, dy: number) {
  return page.evaluate(
    ({ sel, dx, dy }) => {
      const el = document.querySelector(sel);
      if (!el) return null;
      const r = el.getBoundingClientRect();
      const cx = r.left + r.width / 2 + dx;
      const cy = r.top + r.height / 2 + dy;
      const hit = document.elementFromPoint(cx, cy);
      return hit ? hit.className || hit.tagName : null;
    },
    { sel, dx, dy },
  );
}

/**
 * Scroll to `y` and wait two animation frames — nav-island.ts reads scroll
 * direction from a running total, so a step it never actually saw a
 * dispatched `scroll` event for reads as the opposite direction on the
 * next one. Mirrors footnote-target.spec.ts's own `scrollAndSettle`.
 */
async function scrollAndSettle(page: Page, y: number): Promise<void> {
  await page.evaluate(
    (target) =>
      new Promise<void>((resolve) => {
        window.scrollTo(0, target);
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
      }),
    y,
  );
}

async function visibleBox(page: Page, sel: string) {
  return page.evaluate((s) => {
    const el = document.querySelector(s);
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return { w: r.width, h: r.height };
  }, sel);
}

for (const width of [1440, 390]) {
  test(`.nav-theme-btn and .nav-search-btn reach a 44px hit area at ${width}px without moving the 36px pill`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/", { waitUntil: "load" });

    // Visible box unmoved: the ::before is absolutely positioned, so it can
    // never grow the button's own layout size, but a regression that
    // resized the button itself (rather than adding a hit-area pseudo)
    // would still slip past a click-only test.
    for (const sel of [".nav-theme-btn", ".nav-search-btn"]) {
      const box = await visibleBox(page, sel);
      expect(box, `${sel} must exist`).not.toBeNull();
      expect(box!.w, `${sel} visible width`).toBeCloseTo(36, 0);
      expect(box!.h, `${sel} visible height`).toBeCloseTo(36, 0);
    }

    // Outward (free) sides: the full 44px box, tested at the spec's 20px.
    expect(
      await hitAt(page, ".nav-theme-btn", 20, 0),
      "20px outward (right) of .nav-theme-btn must still hit it",
    ).toBe("nav-theme-btn");
    expect(
      await hitAt(page, ".nav-search-btn", -20, 0),
      "20px outward (left) of .nav-search-btn must still hit it",
    ).toBe("nav-search-btn");

    // Inward (shared-gap) sides: the split's provable 2px ceiling, tested at
    // 19px — see the file header for why not 20px.
    expect(
      await hitAt(page, ".nav-theme-btn", -19, 0),
      "19px inward (left, toward the toggle cluster) of .nav-theme-btn must still hit it, not a neighbour",
    ).toBe("nav-theme-btn");
    expect(
      await hitAt(page, ".nav-search-btn", 19, 0),
      "19px inward (right, toward the toggle cluster) of .nav-search-btn must still hit it, not a neighbour",
    ).toBe("nav-search-btn");

    // The vertical (block) sides are unconstrained on both buttons — full 20px.
    for (const sel of [".nav-theme-btn", ".nav-search-btn"]) {
      expect(await hitAt(page, sel, 0, 20), `${sel} +20px down`).toBe(
        sel.slice(1),
      );
      expect(await hitAt(page, sel, 0, -20), `${sel} -20px up`).toBe(
        sel.slice(1),
      );
    }
  });
}

// 660px: both engines place these names the same way from 600px to 720px; they part at 740px.
// Links that leave the name's row end under the toggles, a clearance below them; links that fit beside a second name line sit before them. Either way a touch link's hit area stays out of the toggles'.
const SHORT_LAST_LINE = "Header Hit Areas With A Much Longer Name That Fills Row One Across";
const FULL_LAST_LINE = "Header Hit Areas With A Much Longer Name That Fills Row One Across And Then Runs On Over Most Of A Second Row";
test.describe("on a touch screen with a long name", () => {
  test.use({ hasTouch: true });
  for (const [width, name, place] of [
    [390, SHORT_LAST_LINE, "under"],
    [660, FULL_LAST_LINE, "under"],
    [660, SHORT_LAST_LINE, "before"],
  ] as const) {
    test(`a tap anywhere on the toggles' 44px hit area is theirs with the links ${place} them, at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto("/", { waitUntil: "load" });
      await page.evaluate((text) => {
        document.querySelector(".site-name")!.textContent = text;
      }, name);
      const where = await page.evaluate(() => {
        const icons = document.querySelector(".nav-icons")!.getBoundingClientRect();
        const links = [...document.querySelectorAll(".nav-links a")].map((a) => a.getBoundingClientRect());
        const under = links.some((r) => r.top >= icons.bottom && r.left < icons.right && r.right > icons.left);
        const before = links.every((r) => r.right <= icons.left || r.left >= icons.right);
        return under ? "under" : before ? "before" : "other";
      });
      expect(where).toBe(place);
      for (const sel of [".nav-search-btn", ".nav-lang-link", ".nav-theme-btn"]) {
        for (let dy = -20; dy <= 20; dy += 2) {
          expect(await hitAt(page, sel, 0, dy), `${sel} ${dy}px`).toBe(sel.slice(1));
        }
      }
    });
  }
});

test(".nav-lang-link reaches a 44px hit area without leaving .nav-lang-toggle's own box, and without overlapping .nav-search-btn or .nav-theme-btn", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/", { waitUntil: "load" });

  // Visible box unmoved — the smallest control in the cluster, well under 44px
  // on both axes, which is exactly why it needs this test at all.
  const box = await visibleBox(page, ".nav-lang-link");
  expect(box, ".nav-lang-link must exist on a translated build").not.toBeNull();
  expect(box!.w, ".nav-lang-link visible width").toBeLessThan(20);
  expect(box!.h, ".nav-lang-link visible height").toBeLessThan(30);

  // Both inline sides stay inside .nav-lang-toggle's own footprint (see the
  // CSS comment) — probed well short of the CSS's own -35px/-7px insets so
  // the assertion doesn't hug that exact boundary, only proves real reach.
  expect(
    await hitAt(page, ".nav-lang-link", -30, 0),
    "30px toward .nav-search-btn must still hit .nav-lang-link, not .nav-search-btn",
  ).toBe("nav-lang-link");
  expect(
    await hitAt(page, ".nav-lang-link", 6, 0),
    "6px toward .nav-theme-btn must still hit .nav-lang-link, not .nav-theme-btn",
  ).toBe("nav-lang-link");

  // Block sides are unconstrained, like the two button siblings — same 20px probe.
  expect(await hitAt(page, ".nav-lang-link", 0, 20), ".nav-lang-link +20px down").toBe(
    "nav-lang-link",
  );
  expect(await hitAt(page, ".nav-lang-link", 0, -20), ".nav-lang-link -20px up").toBe(
    "nav-lang-link",
  );

  // Neither neighbour's own hit area moved to make room — this rule doesn't
  // need them to, since it never leaves .nav-lang-toggle's own box.
  expect(await hitAt(page, ".nav-search-btn", -20, 0)).toBe("nav-search-btn");
  expect(await hitAt(page, ".nav-search-btn", 19, 0)).toBe("nav-search-btn");
  expect(await hitAt(page, ".nav-theme-btn", 20, 0)).toBe("nav-theme-btn");
  expect(await hitAt(page, ".nav-theme-btn", -19, 0)).toBe("nav-theme-btn");
});

test("bilingual cluster: a click just outside each of the three controls' own visible box activates that control, not its neighbour", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/", { waitUntil: "load" });

  // 3px past each control's own rendered edge — deliberately small, unlike
  // the 44px-reach tests above, to answer a narrower question: does the
  // language toggle's hit area (or either button's) leak onto a neighbour
  // right at the boundary where the three controls actually meet.
  const searchW = (await visibleBox(page, ".nav-search-btn"))!.w;
  const themeW = (await visibleBox(page, ".nav-theme-btn"))!.w;
  const linkBox = (await visibleBox(page, ".nav-lang-link"))!;

  expect(
    await hitAt(page, ".nav-search-btn", -(searchW / 2 + 3), 0),
    "just outside .nav-search-btn's free (outward) edge",
  ).toBe("nav-search-btn");
  expect(
    await hitAt(page, ".nav-theme-btn", themeW / 2 + 3, 0),
    "just outside .nav-theme-btn's free (outward) edge",
  ).toBe("nav-theme-btn");
  expect(
    await hitAt(page, ".nav-lang-link", -(linkBox.w / 2 + 3), 0),
    "just outside .nav-lang-link's left edge, toward .nav-search-btn",
  ).toBe("nav-lang-link");
  expect(
    await hitAt(page, ".nav-lang-link", linkBox.w / 2 + 3, 0),
    "just outside .nav-lang-link's right edge, toward .nav-theme-btn",
  ).toBe("nav-lang-link");
  expect(
    await hitAt(page, ".nav-lang-link", 0, -(linkBox.h / 2 + 3)),
    "just outside .nav-lang-link's top edge",
  ).toBe("nav-lang-link");
  expect(
    await hitAt(page, ".nav-lang-link", 0, linkBox.h / 2 + 3),
    "just outside .nav-lang-link's bottom edge",
  ).toBe("nav-lang-link");
});

/**
 * Each header control's hit rectangles — its own boxes plus an absolutely
 * positioned `::before`/`::after`, placed against its containing block, all
 * cut to the ancestors that clip them — and every pair of controls whose
 * rectangles overlap by more than half a pixel. Geometry rather than
 * `elementFromPoint`, which reports only the control painted on top and so
 * cannot see an overlap.
 */
async function hitAreaOverlaps(page: Page) {
  return page.evaluate(() => {
    const header = document.querySelector("body > header")!;
    const shown = (el: Element) => {
      if (el.closest("[inert], [hidden]")) return false;
      for (let p: Element | null = el; p; p = p.parentElement) {
        const cs = getComputedStyle(p);
        if (cs.display === "none" || cs.visibility === "hidden" || cs.opacity === "0") return false;
      }
      const r = el.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && getComputedStyle(el).pointerEvents !== "none";
    };
    const controls = [...header.querySelectorAll("a[href], button, summary, input")].filter(shown);
    const name = (el: Element) => `${el.className || el.tagName} "${el.textContent!.trim().slice(0, 12)}"`;
    type Rect = { l: number; t: number; r: number; b: number; of: string };
    // A box is hit only where every ancestor that clips its overflow shows it.
    const clip = (rect: Rect, from: Element | null): Rect => {
      for (let p = from; p; p = p.parentElement) {
        const cs = getComputedStyle(p);
        if (cs.overflowX === "visible" && cs.overflowY === "visible") continue;
        const c = p.getBoundingClientRect();
        if (cs.overflowX !== "visible") rect = { ...rect, l: Math.max(rect.l, c.left), r: Math.min(rect.r, c.right) };
        if (cs.overflowY !== "visible") rect = { ...rect, t: Math.max(rect.t, c.top), b: Math.min(rect.b, c.bottom) };
      }
      return rect;
    };
    const rects = (el: Element) => {
      const out = [...el.getClientRects()].map((r) => clip({ l: r.left, t: r.top, r: r.right, b: r.bottom, of: "" }, el.parentElement));
      for (const ps of ["::before", "::after"]) {
        const cs = getComputedStyle(el, ps);
        if (cs.content === "none" || cs.display === "none" || cs.position !== "absolute" || cs.pointerEvents === "none") continue;
        let cb: Element = el;
        while (cb.parentElement && getComputedStyle(cb).position === "static") cb = cb.parentElement;
        const box = cb.getBoundingClientRect();
        const cbs = getComputedStyle(cb);
        const left = box.left + parseFloat(cbs.borderLeftWidth);
        const top = box.top + parseFloat(cbs.borderTopWidth);
        const l = left + parseFloat(cs.left);
        const t = top + parseFloat(cs.top);
        // An absolute box escapes the clipping of everything between it and its containing block.
        out.push(clip({ l, t, r: l + parseFloat(cs.width), b: t + parseFloat(cs.height), of: ps }, cb));
      }
      return out;
    };
    const all = controls.map((el) => ({ el, rs: rects(el) }));
    const overlaps: string[] = [];
    all.forEach((a, i) =>
      all.slice(i + 1).forEach((b) => {
        if (a.el.contains(b.el) || b.el.contains(a.el)) return;
        for (const x of a.rs)
          for (const y of b.rs) {
            const w = Math.min(x.r, y.r) - Math.max(x.l, y.l);
            const h = Math.min(x.b, y.b) - Math.max(x.t, y.t);
            if (w > 0.5 && h > 0.5) overlaps.push(`${name(a.el)}${x.of} × ${name(b.el)}${y.of}: ${w.toFixed(1)}×${h.toFixed(1)}px`);
          }
      }),
    );
    return { count: controls.length, overlaps };
  });
}

/** Each shown language link takes a click at its own centre. */
async function langLinksAtCentre(page: Page) {
  return page.evaluate(() =>
    [...document.querySelectorAll("body > header .nav-lang-link")]
      .filter((a) => a.getBoundingClientRect().width > 0 && getComputedStyle(a).visibility !== "hidden")
      .map((a) => {
        const r = a.getBoundingClientRect();
        const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return `${a.textContent} → ${hit === a ? "itself" : hit?.textContent?.trim() || hit?.className}`;
      }),
  );
}

const SITES = [
  ["two languages", gatePort("header-hit-areas"), 1],
  ["four languages", gatePort("header-hit-areas:multilingual"), 3],
] as const;

for (const touch of [false, true]) {
  test.describe(touch ? "on a touch screen" : "with a mouse", () => {
    test.use({ hasTouch: touch });
    for (const [languages, port, links] of SITES) {
      for (const width of [1440, 1100, 768, 375]) {
        test(`with ${languages} at ${width}px, no two header controls' hit areas overlap, and each language link takes a click at its centre`, async ({ page }) => {
          await page.setViewportSize({ width, height: 900 });
          await page.goto(`http://localhost:${port}/field-reports/long-form-dispatch/`, { waitUntil: "load" });

          const atRest = await hitAreaOverlaps(page);
          expect(atRest.count, "the header's controls were found").toBeGreaterThan(3);
          expect(atRest.overlaps, "at rest").toEqual([]);
          const centres = await langLinksAtCentre(page);
          expect(centres).toHaveLength(links);
          for (const c of centres) expect(c).toMatch(/→ itself$/);

          await scrollAndSettle(page, 600);
          await scrollAndSettle(page, 400);
          await expect(page.locator("body > header")).toHaveAttribute("data-row", "shown");
          await page.waitForFunction(
            () => document.querySelector("body > header > .main-nav")!.getBoundingClientRect().top === 0,
          );
          expect((await hitAreaOverlaps(page)).overlaps, "in the row").toEqual([]);
          for (const c of await langLinksAtCentre(page)) expect(c).toMatch(/→ itself$/);
        });
      }
    }
  });
}

test("the two toggles' hit areas paint nothing — no fill, no border, no outline of their own", async ({
  page,
}) => {
  await page.goto("/", { waitUntil: "load" });
  for (const sel of [".nav-theme-btn", ".nav-search-btn", ".nav-lang-link"]) {
    const before = await page.evaluate((s) => {
      const cs = getComputedStyle(document.querySelector(s)!, "::before");
      return {
        background: cs.backgroundColor,
        borderStyle: cs.borderStyle,
        outlineStyle: cs.outlineStyle,
      };
    }, sel);
    expect(before.background, `${sel}::before must be transparent`).toBe(
      "rgba(0, 0, 0, 0)",
    );
    expect(before.borderStyle, `${sel}::before must paint no border`).toBe(
      "none",
    );
    expect(before.outlineStyle, `${sel}::before must paint no outline`).toBe(
      "none",
    );
  }
});

test("dark theme does not move either toggle's hit area", async ({
  page,
}) => {
  await page.goto("/", { waitUntil: "load" });
  await setTheme(page, "dark");
  expect(
    await page.evaluate(() =>
      document.documentElement.getAttribute("data-theme"),
    ),
  ).toBe("dark");

  expect(await hitAt(page, ".nav-theme-btn", 20, 0)).toBe("nav-theme-btn");
  expect(await hitAt(page, ".nav-search-btn", -20, 0)).toBe("nav-search-btn");
  expect(await hitAt(page, ".nav-theme-btn", -19, 0)).toBe("nav-theme-btn");
  expect(await hitAt(page, ".nav-search-btn", 19, 0)).toBe("nav-search-btn");
});

// The contents button in the header's returning row, with and without the
// contents ruler. At 900px the ruler has no room; at 1440px a site has
// switched it off with CSS (it would otherwise be on screen and the row would
// hide this button on purpose — contents-ruler.spec.ts). Either way the
// button must be there, and 20px from its icon's centre must still hit it, or
// a neighbouring control in the row, never the reading line or the page.
for (const [width, rulerOff] of [
  [390, false],
  [900, false],
  [1440, true],
] as const) {
  test(`.moss-nav-island-sections reaches a 44px hit area in the returning row, at ${width}px${rulerOff ? " with the ruler switched off" : ""}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/field-reports/long-form-dispatch/", { waitUntil: "load" });
    if (rulerOff) await page.addStyleTag({ content: ".moss-contents-ruler { display: none; }" });
    // The row returns only on an upward scroll once the header has left.
    await scrollAndSettle(page, 600);
    await scrollAndSettle(page, 400);
    await expect(page.locator("body > header")).toHaveAttribute("data-row", "shown");
    await expect(page.locator(".moss-nav-island-sections")).toBeVisible();
    // The row slides in; probe once it stands at the window's top.
    await page.waitForFunction(
      () => document.querySelector("body > header > .main-nav")!.getBoundingClientRect().top === 0,
    );

    const icon = await visibleBox(page, ".moss-nav-island-sections svg");
    expect(icon!.w, "icon width").toBeCloseTo(20, 0);
    for (const [name, dx, dy, alone] of [
      ["up", 0, -20, true],
      ["down", 0, 20, true],
      ["right", 20, 0, false],
      ["left", -20, 0, false],
    ] as const) {
      const hit = await hitAt(page, ".moss-nav-island-sections svg", dx, dy);
      if (alone) expect(hit, `${name}: 20px from the icon's centre must hit the button, not the reading line`).toBe("moss-nav-island-sections");
      else expect(hit, `${name}: the button or its neighbour in the row`).toMatch(/^(moss-nav-island-sections|nav-[a-z-]+-btn|nav-lang-toggle|mobile-menu-button)$/);
    }
  });
}

test(".font-trigger reaches a 44px hit area without moving the pill or overlapping the heading above it", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/field-reports/long-form-dispatch/", { waitUntil: "load" });

  const box = await visibleBox(page, ".font-trigger");
  expect(box, ".font-trigger must exist on a dated article page").not.toBeNull();
  // The visible pill is short (~29px) and close to 44px wide already; only
  // the height needed real headroom, which `.date-line`'s own 24px clearance
  // to the H1 above supplies.
  expect(box!.h).toBeLessThan(32);

  for (const [name, dx, dy] of [
    ["up", 0, -20],
    ["down", 0, 20],
    ["left", -20, 0],
    ["right", 20, 0],
  ] as const) {
    const hit = await hitAt(page, ".font-trigger", dx, dy);
    expect(
      hit,
      `${name}: 20px from .font-trigger's centre must still hit it`,
    ).toContain("font-trigger");
  }
});

test(".mobile-menu-button reaches a 44px hit area below the hamburger breakpoint", async ({
  page,
}) => {
  // .mobile-menu-button only renders `display: block` under the 20rem
  // (320px) hamburger breakpoint (site.css) — neither 1440 nor 390 shows it
  // at all, so this is the one control in the set that needs its own,
  // narrower viewport to be reachable.
  await page.setViewportSize({ width: 300, height: 700 });
  await page.goto("/", { waitUntil: "load" });

  const box = await visibleBox(page, ".mobile-menu-button");
  expect(box!.w, "visible width").toBeCloseTo(32, 0);
  expect(box!.h, "visible height").toBeCloseTo(32, 0);

  // .nav-right's own gap (24px, --moss-space-md) clears both .nav-left and
  // .nav-icons well past the 44px box, so all four directions reach 20px.
  for (const [name, dx, dy] of [
    ["right", 20, 0],
    ["left", -20, 0],
    ["up", 0, -20],
    ["down", 0, 20],
  ] as const) {
    expect(
      await hitAt(page, ".mobile-menu-button", dx, dy),
      `${name}: 20px from .mobile-menu-button's centre must still hit it`,
    ).toBe("mobile-menu-button");
  }
});

test(".font-trigger and .font-pill button share the header's own focus-visible ring, not the browser default", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/field-reports/long-form-dispatch/", { waitUntil: "load" });

  async function outlineOf(sel: string) {
    await page.locator(sel).focus();
    return page.locator(sel).evaluate((el) => {
      const cs = getComputedStyle(el);
      return {
        color: cs.outlineColor,
        style: cs.outlineStyle,
        width: cs.outlineWidth,
        offset: cs.outlineOffset,
      };
    });
  }

  const reference = await outlineOf(".nav-theme-btn");
  expect(reference.style, "sanity: the reference control must have a ring at all").toBe(
    "solid",
  );

  const trigger = await outlineOf(".font-trigger");
  expect(trigger, ".font-trigger's ring must match .nav-theme-btn's exactly").toEqual(
    reference,
  );

  // Open with the keyboard, not a click: theme.ts's own open() focuses a
  // pill button as part of the SAME handler that opens the pill, and a
  // browser's focus-visible heuristic tracks input modality page-wide — a
  // real mouse click anywhere flips it to "mouse" and the very next
  // programmatic focus() (this one included) then renders with no ring,
  // browser default included, regardless of what CSS asks for. That is
  // correct default behaviour for a mouse user and exactly why this test
  // stays on the keyboard for its whole run.
  await page.locator(".font-trigger").focus();
  await page.keyboard.press("Enter");
  await expect(page.locator(".font-pill")).toHaveClass(/visible/);

  const pillButton = await outlineOf('.font-pill button[data-scale=""]');
  expect(
    pillButton,
    ".font-pill button's ring must match .nav-theme-btn's exactly",
  ).toEqual(reference);
});

// The article scrolls under this viewport, so a scroll can close the sizes.
for (const reducedMotion of ["no-preference", "reduce"] as const) {
  test(`the keyboard opens the font sizes on the current one and returns to the button (motion: ${reducedMotion})`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion });
    await page.setViewportSize({ width: 1440, height: 400 });
    await page.goto("/field-reports/long-form-dispatch/", { waitUntil: "load" });
    const trigger = page.locator(".font-trigger");
    const pill = page.locator(".font-pill");
    const standard = pill.locator('[data-scale=""]');
    const large = pill.locator('[data-scale="large"]');

    await trigger.focus();
    await page.keyboard.press("Enter");
    await expect(standard).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(pill).not.toHaveClass(/visible/);
    await expect(trigger).toBeFocused();

    // Choosing keeps the sizes open to try another; the next open starts on the choice.
    await page.keyboard.press("Enter");
    await expect(standard).toBeFocused();
    await large.focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("html")).toHaveClass(/scale-large/);
    await expect(large).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(trigger).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(large).toBeFocused();

    await page.evaluate(() => window.scrollBy(0, 40));
    await expect(pill).not.toHaveClass(/visible/);
    await expect(trigger).toBeFocused();
  });

  test(`a pointer uses the font sizes without a focus ring, and Escape closes them (motion: ${reducedMotion})`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion });
    await page.setViewportSize({ width: 1440, height: 400 });
    await page.goto("/field-reports/long-form-dispatch/", { waitUntil: "load" });
    await page.locator(".font-trigger").click();
    const pill = page.locator(".font-pill");
    await expect(pill).toHaveClass(/visible/);
    await animationsDone(pill);
    await expect(pill.locator(":focus")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(pill).not.toHaveClass(/visible/);

    await page.locator(".font-trigger").click();
    await pill.locator('[data-scale="large"]').click();
    await expect(page.locator("html")).toHaveClass(/scale-large/);
    await expect(pill).toHaveClass(/visible/);

    await page.evaluate(() => window.scrollBy(0, 40));
    await expect(pill).not.toHaveClass(/visible/);
    await expect(page.locator(".font-anchor :focus-visible")).toHaveCount(0);
  });
}

/** Tab until `sel` holds focus, so it is the keyboard's (`:focus-visible`). */
async function tabTo(page: Page, sel: string, tab: string): Promise<void> {
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press(tab);
    if (await page.evaluate((s) => document.activeElement?.matches(s) ?? false, sel)) return;
  }
  throw new Error(`Tab never reached ${sel}`);
}

/** The focused element is drawn inside the window and is what a press there would hit. */
const focusedInView = (page: Page) =>
  page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    if (!el || el === document.body) return "nothing";
    const r = el.getBoundingClientRect();
    if (!r.width || r.bottom <= 0 || r.top >= innerHeight) return `${el.className || el.tagName} off-screen`;
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return hit && (el.contains(hit) || hit.contains(el)) ? "visible" : `${el.className || el.tagName} covered`;
  });

/** The page has stopped scrolling: two reads a frame apart agree. */
async function scrollSettled(page: Page): Promise<void> {
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const a = window.scrollY;
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        return window.scrollY === a;
      }),
    )
    .toBe(true);
}

/** Space on the focused language link, then Tab: focus lands on something visible. */
async function spaceThenTab(page: Page, tab: string): Promise<void> {
  const y = await page.evaluate(() => window.scrollY);
  await page.keyboard.press("Space");
  await expect.poll(() => page.evaluate(() => window.scrollY), { message: "Space scrolls the page" }).toBeGreaterThan(y);
  await scrollSettled(page);
  await page.keyboard.press(tab);
  await expect.poll(() => focusedInView(page)).toBe("visible");
}

/** The translated home page, lengthened so Space has somewhere to go. */
async function openLong(page: Page, width: number): Promise<void> {
  await page.setViewportSize({ width, height: 800 });
  await page.goto("/", { waitUntil: "load" });
  await page.locator("main").evaluate((main) => {
    for (let i = 0; i < 40; i++) main.append(Object.assign(document.createElement("p"), { textContent: "Lorem ipsum dolor sit amet." }));
    // Chromium scrolls by the page it last drew, and loses a Space pressed before the longer one is drawn.
    return new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
  });
}

/** Scroll down, then up, until the row shows. */
async function showRow(page: Page): Promise<void> {
  await scrollAndSettle(page, 400);
  await scrollAndSettle(page, 300);
  await expect(page.locator("body > header")).toHaveAttribute("data-row", "shown");
}

// WebKit's Tab skips links; Option+Tab doesn't.
const tabKey = (browserName: string) => (browserName === "webkit" ? "Alt+Tab" : "Tab");

for (const width of [1440, 390]) {
  test(`from the top at ${width}px, Space on the language link and then Tab lands on something visible`, async ({ page, browserName }) => {
    await openLong(page, width);
    await tabTo(page, ".nav-lang-link", tabKey(browserName));
    await spaceThenTab(page, tabKey(browserName));
  });
}

test("in the row at 1440px, Space on the language link and then Tab lands on something visible", async ({ page, browserName }) => {
  await openLong(page, 1440);
  await showRow(page);
  // Start inside the row: a Tab from the top of the document passes the skip link, which scrolls back to the top.
  await page.locator("body > header .nav-search-btn").focus();
  await page.keyboard.press(tabKey(browserName));
  await expect(page.locator("body > header .nav-lang-link")).toBeFocused();
  await spaceThenTab(page, tabKey(browserName));
});

test("at 1440 the row has room for its tools: nothing folds, and the language link and theme toggle show", async ({ page }) => {
  await openLong(page, 1440);
  await showRow(page);
  const header = page.locator("body > header");
  await expect(header).not.toHaveAttribute("data-fold", /\S/);
  await expect(page.locator("body > header .nav-lang-link")).toBeVisible();
  await expect(page.locator("body > header .nav-theme-btn")).toBeVisible();
});

test("at 1440 an open panel that reaches past the row's end does not fold its tools on a resize", async ({ page }) => {
  await openLong(page, 1440);
  await showRow(page);
  // This fixture has no menu group, so stand in an open one: an absolute
  // panel whose in-flow links run past the end of the row.
  await page.locator("body > header .nav-content").evaluate((content) => {
    const panel = Object.assign(document.createElement("ul"), { className: "moss-nav-sub" });
    panel.style.cssText = "position:absolute;top:100%;left:auto;right:-400px;width:600px;display:block";
    const link = Object.assign(document.createElement("a"), { href: "/", textContent: "Evening patrol rounds and incident reports" });
    link.style.display = "block";
    const item = document.createElement("li");
    item.append(link);
    panel.append(item);
    content.append(panel);
    // Synchronous, so the row has folded or not when the checks below run.
    window.dispatchEvent(new Event("resize"));
  });
  const header = page.locator("body > header");
  await expect(header).not.toHaveAttribute("data-fold", /\S/);
  await expect(page.locator("body > header .nav-theme-btn")).toBeVisible();
});
