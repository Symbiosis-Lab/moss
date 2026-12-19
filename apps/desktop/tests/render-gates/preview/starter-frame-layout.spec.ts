import { test, expect, type Page } from "../../support/browser-test";
import { execFileSync } from "node:child_process";
import { createServer, type Server } from "node:http";
import { existsSync, mkdtempSync, readFileSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { buildSync } from "esbuild";
import { designViewport, frameSize, mobileFrameSize, MOBILE_VIEWPORT, POSTER_VIEWPORT_WIDTH } from "../../../app/shared/starters/grid-layout";

/**
 * RENDER GATE for the starter picker's poster -> live hand-off.
 *
 * jsdom has no layout, so no unit test can see this: the live preview iframe
 * used to fill the frame, so the starter's own responsive CSS re-flowed the
 * page at whatever width the frame had, while the poster (a 1600px screenshot,
 * moss-registry `scripts/make-posters.cjs`) was cover-cropped. Every hand-off
 * moved the page. The iframe is now laid out at the poster's 1600px width and
 * scaled down, and the poster is drawn at that same scale.
 *
 * This loads the real essays preview in the real `.moss-starter-frame` markup
 * with the branch's style.css, at two frame shapes, and asks where the home
 * page's main heading is: in the live iframe, against where the poster puts it
 * (the heading's box in a 1600x1000 render, which is what a poster is a picture
 * of, scaled by the poster's own drawn width). Run:
 *   npx playwright test -c playwright/starter-frame-layout.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../..");
const ZIP = resolve(ROOT, "../../crates/moss-desktop/tests/fixtures/starters-registry/essays-1.0.0-preview.zip");
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
const appCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8").replace(/@import\s+['"][^'"]*tokens\.css['"];/, "");

const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8", ".css": "text/css", ".js": "text/javascript", ".json": "application/json",
  ".woff2": "font/woff2", ".woff": "font/woff", ".png": "image/png", ".jpg": "image/jpeg", ".webp": "image/webp", ".svg": "image/svg+xml",
};

/** A guest page that answers `moss-capture-request` like the preview bridge does, with a real canvas bitmap of its viewport (one dark block at a known place). */
const CAPTURE_FIXTURE = `<!doctype html><body style="margin:0;background:#fff"><div id="block" style="position:absolute;left:20px;top:300px;width:300px;height:80px;background:#111"></div><script>
addEventListener("message", async (e) => {
  if (e.source !== parent || e.data?.type !== "moss-capture-request") return;
  const c = document.createElement("canvas"); c.width = innerWidth; c.height = innerHeight;
  const x = c.getContext("2d"); x.fillStyle = "#fff"; x.fillRect(0, 0, c.width, c.height);
  const b = document.getElementById("block").getBoundingClientRect(); x.fillStyle = "#111"; x.fillRect(b.x, b.y, b.width, b.height);
  const bitmap = await createImageBitmap(c);
  parent.postMessage({ type: "moss-capture-response", id: e.data.id, ok: true, width: c.width, height: c.height, bitmap }, "*", [bitmap]);
});
</script>`;
/** The app's own request/placement code (page-capture.ts), bundled to run in the page. */
const pageCaptureJs = buildSync({ entryPoints: [resolve(ROOT, "app/preview/starters/page-capture.ts")], bundle: true, format: "iife", globalName: "PageCapture", write: false }).outputFiles[0].text;

let server: Server;
let origin: string;

test.beforeAll(async () => {
  const dir = mkdtempSync(join(tmpdir(), "essays-preview-"));
  execFileSync("unzip", ["-q", ZIP, "-d", dir]);
  server = createServer((req, res) => {
    if (req.url === "/__capture-fixture.html") { res.writeHead(200, { "content-type": TYPES[".html"] }).end(CAPTURE_FIXTURE); return; }
    let file = join(dir, decodeURIComponent((req.url ?? "/").split("?")[0]));
    if (existsSync(file) && statSync(file).isDirectory()) file = join(file, "index.html");
    if (!file.startsWith(dir) || !existsSync(file)) { res.writeHead(404).end(); return; }
    res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(readFileSync(file));
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  origin = `http://127.0.0.1:${(server.address() as { port: number }).port}/`;
});
test.afterAll(() => server.close());

interface Box { x: number; y: number; width: number; height: number }

/** The heading's box in a render at `height` CSS px tall and the posters' width: at the posters' own height that is what a poster is a picture of. */
async function headingAtViewport(page: Page, height: number): Promise<Box> {
  const ref = await page.context().newPage();
  await ref.setViewportSize({ width: POSTER_VIEWPORT_WIDTH, height });
  await ref.goto(origin);
  await ref.evaluate(() => document.fonts.ready);
  await ref.waitForTimeout(300);
  const box = await ref.locator("h1").first().boundingBox();
  await ref.close();
  return box!;
}

/** The frame markup `starter-frame.ts` builds, with the three custom properties it sets on the frame; returns the design viewport it applied. */
async function mountFrame(page: Page, frameW: number, frameH: number) {
  await page.setViewportSize({ width: frameW + 120, height: frameH + 120 });
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8"><style>${tokensCss}\n${appCss}\nhtml,body{margin:0;background:#faf8f5}</style></head><body>
    <div class="moss-starter-frame" style="width:${frameW}px;height:${frameH}px">
      <div class="moss-starter-guest" data-state="active">
        <iframe class="moss-starter-guest__iframe" src="${origin}"></iframe>
        <img class="moss-starter-guest__poster" alt="" style="visibility:hidden">
      </div>
    </div></body></html>`);
  const inner = await page.evaluate(() => {
    const f = document.querySelector(".moss-starter-frame") as HTMLElement;
    return { w: f.clientWidth, h: f.clientHeight };
  });
  const view = designViewport(inner.w, inner.h);
  await page.evaluate((v) => {
    const f = document.querySelector(".moss-starter-frame") as HTMLElement;
    f.style.setProperty("--moss-starter-scale", String(v.scale));
    f.style.setProperty("--moss-starter-design-w", `${v.width}px`);
    f.style.setProperty("--moss-starter-design-h", `${v.height}px`);
  }, view);
  const guest = page.frameLocator("iframe").locator("h1").first();
  await guest.waitFor();
  await guest.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(300); // let the page settle after fonts, like the poster script does
  return view;
}

/** Where a poster drawn into the frame lands: `.moss-starter-guest__poster` with a 1600x1000 picture, as the real ones are. */
async function posterBox(page: Page): Promise<Box> {
  return page.evaluate(async () => {
    const img = document.querySelector(".moss-starter-guest__poster") as HTMLImageElement;
    img.src = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="1000"/>')}`;
    await img.decode();
    img.style.visibility = "visible";
    const r = img.getBoundingClientRect();
    img.style.visibility = "hidden";
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  });
}

const within = (a: Box, b: Box) => {
  expect(Math.abs(a.x - b.x)).toBeLessThanOrEqual(2);
  expect(Math.abs(a.y - b.y)).toBeLessThanOrEqual(2);
  expect(Math.abs(a.width - b.width)).toBeLessThanOrEqual(2);
  expect(Math.abs(a.height - b.height)).toBeLessThanOrEqual(2);
};

// Frames whose inside is exactly the posters' 1.6:1, so the design viewport IS the posters' 1600x1000: the live heading
// must be where the poster draws it, at either size.
for (const [frameW, frameH] of [[1002, 627], [642, 402]]) {
  test(`the live heading sits where the poster draws it, in a ${frameW}x${frameH} frame`, async ({ page }) => {
    const view = await mountFrame(page, frameW, frameH);
    expect(view.height).toBe(1000);
    const ref = await headingAtViewport(page, 1000);
    const poster = await posterBox(page);
    const scale = poster.width / POSTER_VIEWPORT_WIDTH;
    const live = (await page.frameLocator("iframe").locator("h1").first().boundingBox())!;
    within(live, { x: poster.x + ref.x * scale, y: poster.y + ref.y * scale, width: ref.width * scale, height: ref.height * scale });
  });
}

// A frame of another shape: the page is laid out at 1600 x (frame height at that scale), exactly as a browser window of
// that size would, then scaled. A page that sizes itself by viewport height (the essays hero does) lands differently
// from the poster's 1000px-tall render, which no scaling can fix; but never re-flowed sideways.
test("in a taller frame the live heading is the heading of a 1600px-wide window of that height, scaled", async ({ page }) => {
  const view = await mountFrame(page, 642, 802);
  const ref = await headingAtViewport(page, view.height);
  const poster = await posterBox(page);
  const scale = poster.width / POSTER_VIEWPORT_WIDTH;
  const live = (await page.frameLocator("iframe").locator("h1").first().boundingBox())!;
  within(live, { x: poster.x + ref.x * scale, y: poster.y + ref.y * scale, width: ref.width * scale, height: ref.height * scale });
});

// The device toggle. `starter-frame.ts` sizes the frame with `frameSize` / `mobileFrameSize` and sets the same custom
// properties; this mounts the real markup under the real mobile-mode classes, applies those helpers the way
// `placeFrame()` does, and asks the browser what it laid out.
const PANE = { w: 1400, h: 1000 };

async function mountPane(page: Page, src = origin) {
  await page.setViewportSize({ width: PANE.w, height: PANE.h });
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8"><style>${tokensCss}\n${appCss}\nhtml,body{margin:0;background:#faf8f5}</style></head>
    <body class="starter-picker-active"><div class="moss-preview-container" style="position:relative;width:${PANE.w}px;height:${PANE.h}px">
      <div class="moss-starter-frame">
        <div class="moss-starter-guest" data-state="active">
          <iframe class="moss-starter-guest__iframe" src="${src}"></iframe>
          <img class="moss-starter-guest__poster" alt="">
        </div>
      </div></div></body></html>`);
}

async function placeFrame(page: Page, mobile: boolean) {
  const layout = mobile ? mobileFrameSize(PANE.w, PANE.h) : { ...frameSize(PANE.w, PANE.h), frameLeft: undefined, frameTop: undefined };
  await page.evaluate(({ layout, mobile }) => {
    document.querySelector(".moss-preview-container")!.classList.toggle("mobile-mode", mobile);
    const f = document.querySelector(".moss-starter-frame") as HTMLElement;
    f.style.width = `${layout.frameWidth}px`;
    f.style.height = `${layout.frameHeight}px`;
    f.style.left = layout.frameLeft === undefined ? "" : `${layout.frameLeft}px`;
    f.style.top = layout.frameTop === undefined ? "" : `${layout.frameTop}px`;
  }, { layout, mobile });
  const inner = await page.evaluate(() => {
    const f = document.querySelector(".moss-starter-frame") as HTMLElement;
    return { w: f.clientWidth, h: f.clientHeight };
  });
  const view = designViewport(inner.w, inner.h, mobile ? MOBILE_VIEWPORT.width : undefined);
  await page.evaluate((v) => {
    const f = document.querySelector(".moss-starter-frame") as HTMLElement;
    f.style.setProperty("--moss-starter-scale", String(v.scale));
    f.style.setProperty("--moss-starter-design-w", `${v.width}px`);
    f.style.setProperty("--moss-starter-design-h", `${v.height}px`);
  }, view);
  await page.waitForTimeout(300); // the guest re-lays itself out for its new width
}

const frameBox = (page: Page) => page.locator(".moss-starter-frame").boundingBox() as Promise<Box>;
const liveWidth = (page: Page) => page.frameLocator("iframe").locator("body").evaluate(() => window.innerWidth);

test("the device toggle makes the frame a phone and the live page 390px wide, and back", async ({ page }) => {
  await mountPane(page);
  await placeFrame(page, false);
  await page.frameLocator("iframe").locator("h1").first().waitFor();
  const desktop = await frameBox(page);
  expect(desktop.width / desktop.height).toBeCloseTo((PANE.w - 80) / (PANE.h - 80), 1);
  expect(await liveWidth(page)).toBe(POSTER_VIEWPORT_WIDTH);

  await placeFrame(page, true);
  const phone = await frameBox(page);
  expect(phone.width / phone.height).toBeCloseTo(MOBILE_VIEWPORT.width / MOBILE_VIEWPORT.height, 1);
  expect(phone.width).toBeCloseTo(MOBILE_VIEWPORT.width + 2, 0);
  expect(phone.x + phone.width / 2).toBeCloseTo(PANE.w / 2, 0); // centred
  expect(await liveWidth(page)).toBe(MOBILE_VIEWPORT.width);
  // the page fills the phone: scaled iframe box == the frame's inside
  const live = (await page.locator("iframe").boundingBox())!;
  expect(Math.abs(live.width - (phone.width - 2))).toBeLessThanOrEqual(1);
  // no desktop poster in the phone: the element is a plain surface
  const surface = await page.locator(".moss-starter-guest__poster").evaluate((el) => {
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return { bg: cs.backgroundColor, w: r.width, h: r.height };
  });
  expect(surface.bg).not.toBe("rgba(0, 0, 0, 0)");
  expect(Math.abs(surface.w - (phone.width - 2))).toBeLessThanOrEqual(1);
  expect(Math.abs(surface.h - (phone.height - 2))).toBeLessThanOrEqual(1);

  await placeFrame(page, false);
  const back = await frameBox(page);
  expect(back).toEqual(desktop);
  expect(await liveWidth(page)).toBe(POSTER_VIEWPORT_WIDTH);
});

test("in a pane too short for the phone, it scales down to fit and the page is still laid out 390px wide", async ({ page }) => {
  await mountPane(page);
  await page.setViewportSize({ width: PANE.w, height: 600 });
  await page.evaluate(() => { (document.querySelector(".moss-preview-container") as HTMLElement).style.height = "600px"; });
  const layout = mobileFrameSize(PANE.w, 600);
  expect(layout.frameHeight).toBeLessThan(600 - 2 * 40 + 1);
  await page.evaluate((l) => {
    document.querySelector(".moss-preview-container")!.classList.add("mobile-mode");
    const f = document.querySelector(".moss-starter-frame") as HTMLElement;
    f.style.width = `${l.frameWidth}px`; f.style.height = `${l.frameHeight}px`; f.style.left = `${l.frameLeft}px`; f.style.top = `${l.frameTop}px`;
  }, layout);
  const inner = await page.evaluate(() => { const f = document.querySelector(".moss-starter-frame") as HTMLElement; return { w: f.clientWidth, h: f.clientHeight }; });
  const view = designViewport(inner.w, inner.h, MOBILE_VIEWPORT.width);
  await page.evaluate((v) => {
    const f = document.querySelector(".moss-starter-frame") as HTMLElement;
    f.style.setProperty("--moss-starter-scale", String(v.scale));
    f.style.setProperty("--moss-starter-design-w", `${v.width}px`);
    f.style.setProperty("--moss-starter-design-h", `${v.height}px`);
  }, view);
  await page.waitForTimeout(300);
  const box = await frameBox(page);
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.y + box.height).toBeLessThanOrEqual(600);
  expect(box.width / box.height).toBeCloseTo(MOBILE_VIEWPORT.width / MOBILE_VIEWPORT.height, 1);
  expect(await liveWidth(page)).toBe(MOBILE_VIEWPORT.width);
});

// The in-page print (page-capture.ts): the guest's own bitmap, placed in a print the size of the frame. The block the
// fixture guest draws must be where the live page shows it, relative to the frame's border box, in the print's pixels.
for (const mobile of [false, true]) {
  test(`the in-page print puts the guest's block where the live page shows it, ${mobile ? "in the phone" : "on the desktop"}`, async ({ page }) => {
    await mountPane(page, `${origin}__capture-fixture.html`);
    await placeFrame(page, mobile);
    await page.frameLocator("iframe").locator("#block").waitFor();
    await page.addScriptTag({ content: pageCaptureJs });
    const printed = await page.evaluate(async () => {
      const { requestPageBitmap, paintPagePrint } = (window as unknown as { PageCapture: typeof import("../../../app/preview/starters/page-capture") }).PageCapture;
      const frame = document.querySelector(".moss-starter-frame") as HTMLElement;
      const page = await requestPageBitmap(document.querySelector("iframe")!);
      if (!page.ok) throw new Error(page.error);
      const cs = getComputedStyle(frame);
      const box = frame.getBoundingClientRect();
      const canvas = paintPagePrint(page.bitmap, box.width, box.height, parseFloat(cs.borderTopWidth), cs.borderTopColor);
      // the dark block's bounds in the print
      const { data, width, height } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
      let x0 = width, y0 = height, x1 = -1, y1 = -1;
      for (let y = 2; y < height - 2; y++) for (let x = 2; x < width - 2; x++) {
        if (data[(y * width + x) * 4] < 60 && data[(y * width + x) * 4 + 3] > 200) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x + 1); y1 = Math.max(y1, y + 1); }
      }
      return { designW: page.width, print: { x: x0, y: y0, width: x1 - x0, height: y1 - y0 } };
    });
    expect(printed.designW).toBe(mobile ? MOBILE_VIEWPORT.width : POSTER_VIEWPORT_WIDTH);
    const frame = await frameBox(page);
    const live = (await page.frameLocator("iframe").locator("#block").boundingBox())!;
    within(printed.print, { x: live.x - frame.x, y: live.y - frame.y, width: live.width, height: live.height });
  });
}
