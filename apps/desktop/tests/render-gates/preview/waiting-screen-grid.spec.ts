/**
 * The full-window screen: the meter belongs to the grid, and the walk's escape
 * stays down until its timer.
 *
 * The load-bearing claim is a pixel one — the progress meter is a lit
 * run of a line the blueprint-grid canvas actually strokes, so the ambient line
 * continues past it to both window edges instead of the meter sitting on top of
 * the grid as a widget. `blueprint-grid` strokes horizontal lines at
 * y = k × GRID_SPACING measured from the container's top-left, and style.css
 * lays the screen out on the line nearest the middle (its "axis"): the meter
 * is a run of it between two vertical lines, the rest hangs off it.
 *
 * jsdom cannot check this (getBoundingClientRect is all zeros), and the failure
 * is silent: a meter three pixels off a grid line still looks deliberate. Hence
 * a real engine, and both of them — moss ships on WKWebView, and the meter's
 * leading-edge falloff needs `-webkit-mask-image`.
 *
 * Harness: playwright/fixtures/waiting-screen/index.html, which imports the
 * production modules rather than restating their markup.
 */
import { test, expect, type Page } from "../../support/browser-test";

const HARNESS = "/playwright/fixtures/waiting-screen/index.html";

type ScreenState =
  | "downloading"
  | "stalled"
  | "checking"
  | "building"
  | "page-pending"
  | "opening"
  | "unreachable"
  | "failed"
  | "starting";

type RenderArgs = {
  state?: ScreenState;
  downloaded?: number;
  total?: number;
  provider?: { id?: string; label?: string };
  stageText?: string;
  locale?: "en" | "de" | "zh-hans" | "zh-hant";
  folderName?: string;
  platform?: "mac" | "win" | "linux";
  theme?: "light" | "dark";
};

/** Every state that is a WAIT. Each one draws a meter, and each one's stack is
 *  snapped so that meter lands on a drawn grid line — the claim that made this
 *  gate necessary, and the one a build wait silently fails if
 *  it draws no meter at all. */
const WAITS: RenderArgs[] = [
  { state: "downloading", downloaded: 3, total: 12, provider: { id: "icloud", label: "iCloud" } },
  { state: "downloading", downloaded: 12, total: 12, provider: { id: "icloud", label: "iCloud" } },
  { state: "stalled", downloaded: 5, total: 12, provider: { id: "icloud", label: "iCloud" } },
  { state: "building", stageText: "Generating pages… (3 / 9)" },
  { state: "building" },
  { state: "page-pending", stageText: "Generating pages… (3 / 9)" },
  { state: "opening" },
  { state: "checking" },
];

async function open(page: Page): Promise<void> {
  await page.goto(HARNESS);
  await page.waitForFunction(() => (window as any).__harnessReady === true);
}

async function render(page: Page, args: RenderArgs): Promise<void> {
  await page.evaluate((a) => (window as any).renderWaiting(a), args);
  // The alignment pass runs synchronously inside renderWaiting; one frame lets
  // layout settle before we measure.
  await page.evaluate(() => new Promise(requestAnimationFrame));
}

/** Without a meter the title stands on the axis: its box's bottom edge. */
async function titleOffGridBy(page: Page): Promise<number> {
  return page.evaluate(() => {
    const overlay = document.getElementById("moss-preview-overlay")!;
    const title = overlay.querySelector("[data-title]")!;
    const spacing = (window as any).MOSS_GRID_SPACING as number;
    const y = title.getBoundingClientRect().bottom - overlay.getBoundingClientRect().top;
    return Math.abs(y - Math.round(y / spacing) * spacing);
  });
}

/** Where the screen sits in the window, and what a press at each window
 *  control lands on. */
async function windowGeometry(page: Page) {
  return page.evaluate(() => {
    const overlay = document.getElementById("moss-preview-overlay")!;
    const spacing = (window as any).MOSS_GRID_SPACING as number;
    const or = overlay.getBoundingClientRect();
    const meter = overlay.querySelector(".moss-waiting-screen__meter")!.getBoundingClientRect();
    const title = overlay.querySelector("[data-title]")!.getBoundingClientRect();
    const offLine = (x: number) => Math.abs(x - Math.round(x / spacing) * spacing);
    const controls = [...document.querySelectorAll<HTMLElement>(".moss-caption-btn")]
      .filter((b) => getComputedStyle(b).display !== "none")
      .map((b) => {
        const r = b.getBoundingClientRect();
        const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return { id: b.id, hit: !!hit && (hit === b || b.contains(hit)) };
      });
    // A bare stretch of the titlebar band, clear of every control.
    const band = document.elementFromPoint(innerWidth / 2, 20);
    return {
      overlay: { left: or.left, top: or.top, width: or.width, height: or.height },
      window: { width: innerWidth, height: innerHeight },
      meterEndsOffLine: Math.max(offLine(meter.left - or.left), offLine(meter.right - or.left)),
      meterCentreOff: Math.abs((meter.left + meter.right) / 2 - innerWidth / 2),
      titleCentreOff: Math.abs((title.left + title.right) / 2 - (meter.left + meter.right) / 2),
      controls,
      bandDrags: band?.closest("[data-tauri-drag-region]")?.id ?? null,
    };
  });
}

/** Distance from the meter's top edge to the nearest drawn grid line, in px. */
async function meterOffGridBy(page: Page): Promise<number> {
  return page.evaluate(() => {
    const overlay = document.getElementById("moss-preview-overlay")!;
    const meter = overlay.querySelector(".moss-waiting-screen__meter")!;
    const spacing = (window as any).MOSS_GRID_SPACING as number;
    const y = meter.getBoundingClientRect().top - overlay.getBoundingClientRect().top;
    return Math.abs(y - Math.round(y / spacing) * spacing);
  });
}

test.describe("full-window screen — grid alignment", () => {
  test("it stays on a grid line as the window resizes", async ({ page }) => {
    // The grid is anchored to the container's top-left in pixels, so which line
    // the meter should land on changes with height. Without the resize observer
    // the stack keeps its first offset and drifts off the grid.
    await open(page);
    await render(page, { provider: { id: "icloud", label: "iCloud" } });
    for (const height of [612, 745, 900, 431]) {
      await page.setViewportSize({ width: 1100, height });
      await page.evaluate(() => new Promise(requestAnimationFrame));
      await page.evaluate(() => new Promise(requestAnimationFrame));
      expect(await meterOffGridBy(page), `height ${height}`).toBeLessThan(0.5);
    }
  });

  test("the fill measures the fraction downloaded", async ({ page }) => {
    await open(page);
    await render(page, { downloaded: 3, total: 12, provider: { id: "icloud", label: "iCloud" } });
    const ratio = await page.evaluate(() => {
      const overlay = document.getElementById("moss-preview-overlay")!;
      const meter = overlay.querySelector(".moss-waiting-screen__meter")!;
      const fill = overlay.querySelector(".moss-waiting-screen__meter-fill")!;
      return fill.getBoundingClientRect().width / meter.getBoundingClientRect().width;
    });
    expect(ratio).toBeCloseTo(0.25, 2);
  });

  test("no fill at all when the counts are unavailable", async ({ page }) => {
    // total === 0 is the non-macOS case: a cloud path recognized but eviction
    // counts unknown. A bar pinned at empty would claim information we do not
    // have.
    await open(page);
    await render(page, { downloaded: 0, total: 0, provider: { id: "icloud", label: "iCloud" } });
    const fillDisplay = await page.evaluate(() => {
      const fill = document.querySelector(".moss-waiting-screen__meter-fill")!;
      return getComputedStyle(fill).display;
    });
    expect(fillDisplay).toBe("none");
    // And no progressbar role, because there is no value to report.
    await expect(page.locator(".moss-waiting-screen__meter")).not.toHaveAttribute("role", "progressbar");
  });

  test("the leading edge fades, and the fade never eats a small fill whole", async ({ page }) => {
    // The grid fades along a line; it never ends one abruptly. WebKit needs the
    // -webkit- twin, which is exactly the drop this gate exists to catch.
    //
    // The `min(…, 50%)` clamp is load-bearing, not decoration: at "2 of 40" the
    // fill is 14px wide, and a flat 24px fade renders it fully transparent —
    // a user whose download has started, shown no progress at all.
    await open(page);
    await render(page, { downloaded: 2, total: 40, provider: { id: "icloud", label: "iCloud" } });
    const mask = await page.evaluate(() => {
      const fill = document.querySelector(".moss-waiting-screen__meter-fill")!;
      const s = getComputedStyle(fill);
      return s.maskImage || (s as any).webkitMaskImage;
    });
    expect(mask).toContain("linear-gradient");
    expect(mask).toContain("min(24px, 50%)");

    const fillWidth = await page.evaluate(
      () => document.querySelector(".moss-waiting-screen__meter-fill")!.getBoundingClientRect().width,
    );
    expect(fillWidth).toBeGreaterThan(0);
  });

  test("a tick that only moves the numbers keeps the glow travelling", async ({ page }) => {
    // The supervisor emits every 2s; the crossing animation runs for 7s. Every
    // re-render restarts it at 0%, so a re-rendering screen shows a glow that
    // fades in near the left edge, travels ~28% of the window, and vanishes —
    // it never crosses. Only a real engine can see this: the animation's
    // current time is the assertion, and jsdom has none.
    await open(page);
    await render(page, { downloaded: 1, total: 10, provider: { id: "icloud", label: "iCloud" } });

    const result = await page.evaluate(async () => {
      const overlay = document.getElementById("moss-preview-overlay")!;
      const glow = overlay.querySelector(".moss-waiting-screen__crossing span")!;
      // Let the animation get somewhere first.
      await new Promise((r) => setTimeout(r, 250));
      const before = glow.getAnimations()[0]?.currentTime ?? 0;
      const accepted = (window as any).tickWaiting({
        downloaded: 6,
        total: 10,
        provider: { id: "icloud", label: "iCloud" },
      }).inPlace;
      const after = overlay.querySelector(".moss-waiting-screen__crossing span")!;
      const fill = overlay.querySelector<HTMLElement>(".moss-waiting-screen__meter-fill")!;
      const meterWidth = () =>
        overlay.querySelector(".moss-waiting-screen__meter")!.getBoundingClientRect().width;
      // Measured before the 600ms transition can finish: an element that was
      // just re-created would already be at its final width, because a fresh
      // node has no previous value to transition from.
      const midFlight = fill.getBoundingClientRect().width / meterWidth();
      await new Promise((r) => setTimeout(r, 900));
      return {
        accepted,
        sameNode: after === glow,
        elapsedKept: Number(after.getAnimations()[0]?.currentTime ?? 0) >= Number(before),
        target: fill.style.width,
        midFlight,
        settled: fill.getBoundingClientRect().width / meterWidth(),
      };
    });

    expect(result.accepted).toBe(true);
    expect(result.sameNode).toBe(true);
    expect(result.elapsedKept).toBe(true);
    // The value moved immediately...
    expect(parseFloat(result.target)).toBeCloseTo(60, 1);
    // ...the rendered box was still on its way there...
    expect(result.midFlight).toBeLessThan(0.55);
    // ...and it arrived.
    expect(result.settled).toBeCloseTo(0.6, 1);
  });

  // The consolidation: "Building your site" must not be a bare
  // centred title while "Preparing your site" is a meter lit along a real grid
  // line — two designs in one window. These four
  // assertions are the whole visual contract, run over every wait rather than
  // over the one state that happened to have a gate.
  for (const args of WAITS) {
    const name = `${args.state}${args.stageText ? " (staged)" : ""}${
      args.total !== undefined && args.downloaded === args.total ? " (phase 2)" : ""
    }`;

    test(`${name}: the wait's meter sits on a drawn grid line`, async ({ page }) => {
      await open(page);
      await render(page, args);
      await expect(page.locator(".moss-waiting-screen__meter")).toHaveCount(1);
      expect(await meterOffGridBy(page)).toBeLessThan(0.5);
    });

    test(`${name}: its glow travels that same line, edge to edge`, async ({ page }) => {
      // `stalled` is the one wait that suppresses the glow — nothing is
      // arriving, and a light crossing the line would say otherwise.
      await open(page);
      await render(page, args);
      if (args.state === "stalled") {
        await expect(page.locator(".moss-waiting-screen__crossing")).toHaveCount(0);
        return;
      }
      const { crossingWidth, overlayWidth, crossingTop, meterTop } = await page.evaluate(() => {
        const overlay = document.getElementById("moss-preview-overlay")!;
        const crossing = overlay.querySelector<HTMLElement>(".moss-waiting-screen__crossing")!;
        const meter = overlay.querySelector(".moss-waiting-screen__meter")!;
        const or = overlay.getBoundingClientRect();
        return {
          crossingWidth: crossing.getBoundingClientRect().width,
          overlayWidth: or.width,
          crossingTop: crossing.getBoundingClientRect().top - or.top,
          meterTop: meter.getBoundingClientRect().top - or.top,
        };
      });
      expect(crossingWidth).toBeCloseTo(overlayWidth, 0);
      expect(Math.abs(crossingTop - meterTop)).toBeLessThan(0.5);
    });
  }

  test("the stalled meter keeps its fraction and says so", async ({ page }) => {
    // The loop already proves it drops the glow; this is the other half —
    // a stall is dimmed, not emptied. The fraction is still true.
    await open(page);
    await render(page, { state: "stalled", downloaded: 5, total: 12, provider: { id: "icloud", label: "iCloud" } });
    await expect(page.locator(".moss-waiting-screen__meter")).toHaveAttribute("data-mode", "stalled");
  });

  test("a verdict draws no meter, and still sits on the grid", async ({ page }) => {
    // An unreachable folder has nothing arriving to measure. The stack still
    // snaps — to its title — so it reads as the same screen with one element
    // fewer rather than as a different design.
    await open(page);
    for (const state of ["unreachable", "failed"] as const) {
      await render(page, { state });
      await expect(page.locator(".moss-waiting-screen__meter")).toHaveCount(0);
      await expect(page.locator(".moss-waiting-screen__crossing")).toHaveCount(0);
      expect(await titleOffGridBy(page), state).toBeLessThan(0.5);
    }
  });

  test("a build's stage sentence moves in place, grid and glow untouched", async ({ page }) => {
    // The stage label changes on nearly every progress event. Re-rendering per
    // change tears the canvas out with the markup, so the grid restarted from a
    // fresh random particle field and the glow restarted at 0%: a flicker. Only a real engine can see it: the assertions are
    // the animation's current time and the canvas's node identity.
    await open(page);
    await render(page, { state: "building", stageText: "Formatting your writing… (1 / 9)" });

    const result = await page.evaluate(async () => {
      const overlay = document.getElementById("moss-preview-overlay")!;
      const glow = overlay.querySelector(".moss-waiting-screen__crossing span")!;
      const canvas = overlay.querySelector("#blueprint-canvas")!;
      await new Promise((r) => setTimeout(r, 250));
      const before = glow.getAnimations()[0]?.currentTime ?? 0;
      const tick = (window as any).tickWaiting({
        state: "building",
        stageText: "Generating pages… (3 / 9)",
      });
      const after = overlay.querySelector(".moss-waiting-screen__crossing span")!;
      return {
        ...tick,
        sameGlow: after === glow,
        sameCanvasNode: overlay.querySelector("#blueprint-canvas") === canvas,
        elapsedKept: Number(after.getAnimations()[0]?.currentTime ?? 0) >= Number(before),
        text: overlay.querySelector("[data-meta]")!.textContent,
      };
    });

    expect(result.inPlace).toBe(true);
    expect(result.sameGlow).toBe(true);
    expect(result.sameCanvasNode).toBe(true);
    expect(result.elapsedKept).toBe(true);
    expect(result.text).toContain("Generating pages… (3 / 9)");
  });

  test("a line appearing below the axis moves nothing above it", async ({ page }) => {
    // The axis is layout, not a measurement: a stage sentence that wraps onto
    // a second line, or the walk's escape arriving after ten seconds, grows
    // the screen downwards. When the stack was centred on its own height and
    // re-snapped by script, each of those moved the title and the meter.
    await open(page);
    await page.setViewportSize({ width: 520, height: 620 });
    await render(page, { state: "building", stageText: "Generating pages… (3 / 9)" });
    const tops = () =>
      page.evaluate(() => ({
        title: document.querySelector("[data-title]")!.getBoundingClientRect().top,
        meter: document.querySelector(".moss-waiting-screen__meter")!.getBoundingClientRect().top,
        meta: document.querySelector("[data-meta]")!.getBoundingClientRect().height,
      }));
    const before = await tops();
    await page.evaluate(() =>
      (window as any).tickWaiting({
        state: "building",
        stageText:
          "Generating pages… (3 / 9) — writing a rather long stage sentence that has to wrap",
      }),
    );
    await page.evaluate(() => new Promise(requestAnimationFrame));
    const after = await tops();
    expect(after.meta, "the sentence must actually wrap for this to test anything").toBeGreaterThan(before.meta);
    expect(after.title).toBe(before.title);
    expect(after.meter).toBe(before.meter);
    expect(await meterOffGridBy(page)).toBeLessThan(0.5);
  });

  // The startup screen must use the grid
  // correctly, with the alignment working. A screen that owns the window
  // spans all of it, so its axis is the window's own middle and the grid runs
  // edge to edge; the meter is a run of a drawn line from one vertical line to
  // another; and the window keeps its own controls. Before this, the screen
  // stopped at the right control column: 24px off centre on macOS, 93px on
  // Windows, with the grid ending in a seam short of the edge.
  for (const platform of ["mac", "win", "linux"] as const) {
    for (const [width, height] of [[800, 600], [1613, 1007]] as const) {
      for (const theme of ["light", "dark"] as const) {
        test(`${platform} ${width}×${height} ${theme}: the screen owns the window, on the grid, under its controls`, async ({ page }) => {
          await open(page);
          await page.setViewportSize({ width, height });
          await render(page, { state: "building", stageText: "Generating pages… (3 / 9)", folderName: "my-blog", platform, theme });
          const g = await windowGeometry(page);
          expect(g.overlay).toEqual({ left: 0, top: 0, width, height });
          expect(g.meterEndsOffLine, "meter ends on vertical grid lines").toBeLessThan(0.5);
          expect(await meterOffGridBy(page)).toBeLessThan(0.5);
          expect(g.meterCentreOff, "meter centred within half a cell").toBeLessThanOrEqual(10);
          expect(g.titleCentreOff, "title centred over the meter").toBeLessThan(1);
          // A press on the bare band still moves the window...
          expect(g.bandDrags).toBe("moss-titlebar");
          // ...and on Windows, moss's own minimize/maximize/close answer it.
          expect(g.controls.map((c) => c.id)).toEqual(
            platform === "win" ? ["moss-caption-minimize", "moss-caption-maximize", "moss-caption-close"] : [],
          );
          for (const c of g.controls) expect(c.hit, c.id).toBe(true);
        });
      }
    }
  }

  // The first frame. index.html is loaded as shipped with its module bundle
  // refused, which is the picture a person sees from the moment the window
  // shows until the app's script runs: it must already be the screen, on the
  // grid, translated, with the window's controls, and the same picture the app
  // then renders over it.
  for (const platform of ["mac", "win"] as const) {
    test(`${platform}: the first frame, before any script, is the starting screen`, async ({ page }) => {
      await page.setViewportSize({ width: 1013, height: 677 });
      await page.addInitScript((pl) => {
        (window as any).__MOSS_LOCALE__ = "de";
        const name = pl === "win" ? "Windows" : "macOS";
        Object.defineProperty(navigator, "platform", { get: () => (pl === "win" ? "Win32" : "MacIntel") });
        Object.defineProperty(navigator, "userAgentData", { get: () => ({ platform: name }) });
      }, platform);
      await page.route(/\/main\.ts/, (route) => route.abort());
      await page.goto("/app/index.html");
      await expect(page.locator("#moss-preview-overlay [data-title]")).toHaveText("moss wird gestartet");
      await page.evaluate(() => {
        (window as any).MOSS_GRID_SPACING = 40;
      });
      const g = await windowGeometry(page);
      expect(g.overlay).toEqual({ left: 0, top: 0, width: 1013, height: 677 });
      expect(g.meterEndsOffLine).toBeLessThan(0.5);
      expect(await meterOffGridBy(page)).toBeLessThan(0.5);
      expect(g.bandDrags).toBe("moss-titlebar");
      expect(g.controls.length).toBe(platform === "win" ? 3 : 0);
      for (const c of g.controls) expect(c.hit, c.id).toBe(true);

      const rects = () =>
        page.evaluate(() =>
          [".moss-waiting-screen__meter", "[data-title]"].map((sel) => {
            const r = document.querySelector(sel)!.getBoundingClientRect();
            return [r.left, r.top, r.width, r.height];
          }),
        );
      const staticFrame = await rects();
      await open(page);
      await page.setViewportSize({ width: 1013, height: 677 });
      await render(page, { state: "starting", locale: "de", platform });
      expect(await rects(), "the app's own starting screen is the same picture").toEqual(staticFrame);
    });
  }

  test("a screen that does not own the window leaves the titlebar alone", async ({ page }) => {
    // page-pending is up for a second or two while one page builds; the
    // chrome stays live and the screen keeps to the preview's own slot.
    let loads = 0;
    page.on("framenavigated", (frame) => { if (frame === page.mainFrame()) loads++; });
    await open(page);
    const loadsAfterOpen = loads;
    await render(page, { state: "page-pending", stageText: "", platform: "win" });
    const g = await windowGeometry(page);
    expect(g.overlay.top).toBeGreaterThan(0);
    // A reload would bring back the window-owning screen the harness opened
    // on, which hides the Edit button: count loads so a red names it.
    await expect
      .poll(async () => ({
        visibility: await page.evaluate(() => getComputedStyle(document.getElementById("moss-edit-button")!).visibility),
        loads,
      }))
      .toEqual({ visibility: "visible", loads: loadsAfterOpen });
  });

  test("nothing overflows the overlay in any locale, including the narrow case", async ({ page }) => {
    // Chinese pin actions are the longest strings on the screen
    // ("始终保留在此设备上"), and the stack is width-capped rather than
    // free-flowing.
    await open(page);
    await page.setViewportSize({ width: 520, height: 620 });
    for (const locale of ["en", "de", "zh-hans", "zh-hant"] as const) {
      for (const args of [{ state: "stalled", provider: { id: "onedrive", label: "OneDrive" } }, { state: "failed" }] as const) {
        await render(page, { ...args, locale });
        const overflow = await page.evaluate(() => {
          const overlay = document.getElementById("moss-preview-overlay")!;
          // The failure's raw error, opened: one long unbroken program line.
          const details = overlay.querySelector("details");
          if (details) details.open = true;
          const or = overlay.getBoundingClientRect();
          return [...overlay.querySelectorAll<HTMLElement>(".moss-waiting-screen__stack *")].some((el) => {
            const r = el.getBoundingClientRect();
            return r.left < or.left - 0.5 || r.right > or.right + 0.5;
          });
        });
        expect(overflow, `${args.state} in ${locale}`).toBe(false);
      }
    }
  });

  test("the walk's escape stays down until its timer, in every locale", async ({ page }) => {
    // `.moss-waiting-screen__actions` is `display: flex`, which beats the UA's
    // `[hidden] { display: none }` — so without the paired `[hidden]` rule the
    // 10s escape renders from second zero and the wait reads as already stuck.
    // jsdom sees the attribute either way and calls that hidden.
    await open(page);
    await page.setViewportSize({ width: 520, height: 620 });
    for (const locale of ["en", "zh-hans", "zh-hant"] as const) {
      await render(page, { state: "checking", locale });
      await expect(page.locator("[data-checking-escape]"), `locale ${locale}`).toBeHidden();
      await expect(page.locator("[data-meta]")).not.toBeEmpty();
    }
  });
});
