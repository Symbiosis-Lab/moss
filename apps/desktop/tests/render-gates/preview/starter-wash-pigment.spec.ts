import { test, expect, type Page } from "../../support/browser-test";
import { createServer, type Server } from "node:http";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { buildSync, transformSync } from "esbuild";
import type { Sample } from "./harness/starter-wash-harness";

/**
 * RENDER GATE: the starter picker's wash between two real starters must never go blank, and must stay as quiet as a
 * plain crossfade: its middle frame close to the even blend of the two pages.
 *
 * A starter's page is mostly paper, and the engine's defaults (stirred to one film, spread over the sheet, rinsed
 * pale, then thinned to 35% by the transparent ground) leave its few per cent of ink invisible: the leg reads as the
 * page going blank and the next one appearing. Saturated test pages hide it, so this gate washes between two real
 * posters: essays (the sparsest) and vertical. Too loud fails as well: pale paper turns cyan, a photograph runs into
 * mud, and the middle of a leg is a pale sheet.
 *
 * The real `StarterFrame`, driver, recordings and engine run in the page with the app's stylesheet, minified the way the
 * release build minifies it: in the installed app every leg ended after one or two frames because the minifier writes
 * `500ms` as `.5s` and the leg length was read as 0.5 ms, which the raw stylesheet could never show. Only the native
 * snapshot is stood in for. Every frame of the canvas is read back while it is mounted. Run:
 *   npx playwright test -c playwright/starter-wash-pigment.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../..");
const POSTERS = [
  resolve(ROOT, "../../crates/moss-desktop/tests/fixtures/starters-registry/essays-1.1.0-poster-light.jpg"),
  resolve(ROOT, "playwright/fixtures/starter-wash/vertical-poster-light.jpg"),
];
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
const appCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8").replace(/@import\s+['"][^'"]*['"];/g, "");
const harnessJs = buildSync({ entryPoints: [resolve(HERE, "harness/starter-wash-harness.ts")], bundle: true, format: "iife", write: false, logLevel: "error" }).outputFiles[0].text;

// A leg several times the shipped length, for more frames to measure in its middle; playback depends only on the
// position, so the pictures are the same as at the shipped length. Vite minifies CSS with esbuild by default.
const pageCss = transformSync(`${tokensCss}\n${appCss}\n:root { --moss-starter-wash-ms: 1500ms; } html, body { margin: 0; background: var(--moss-color-bg); }`, { loader: "css", minify: true }).code;
const PAGE = `<!doctype html><html><head><meta charset="utf-8"><style>${pageCss}</style></head>
<body><div class="moss-preview-container" style="position:relative;width:1040px;height:960px;--moss-titlebar-height:0px;--action-panel-width:0px">
<div id="moss-preview-overlay"></div></div><script>${harnessJs}</script></body></html>`;
const guest = (i: number) => `<!doctype html><body style="margin:0"><img src="/poster/${i}.jpg" style="width:100%;display:block">
<script>parent.postMessage({ type: "moss-navigation", title: "s${i}" }, "*");</script>`;

let server: Server;
let origin: string;
test.beforeAll(async () => {
  server = createServer((req, res) => {
    const poster = /^\/poster\/(\d)\.jpg$/.exec(req.url ?? "");
    if (poster) return void res.writeHead(200, { "content-type": "image/jpeg" }).end(readFileSync(POSTERS[Number(poster[1])]));
    const page = /^\/guest\/(\d)$/.exec(req.url ?? "");
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(page ? guest(Number(page[1])) : PAGE);
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  origin = `http://127.0.0.1:${(server.address() as { port: number }).port}/`;
});
test.afterAll(() => server.close());

const harness = (page: Page, call: string) => page.evaluate(`window.__harness.${call}`);

test("a full wash between two real starters never goes blank and stays close to the plain blend mid-leg", async ({ page }) => {
  const lines: string[] = [];
  page.on("console", (m) => lines.push(m.text()));
  await page.setViewportSize({ width: 1040, height: 960 });
  await page.goto(origin);
  await test.step("record both real poster snapshots", async () => {
    // Start on vertical and visit essays once, so both guests have been photographed at rest; that first visit is
    // the one-sided leg (no print of essays yet).
    await harness(page, "start(1)");
    await page.waitForTimeout(2000);
    await harness(page, "quiet()");
    const frame = page.locator(".moss-starter-frame");
    // Keep the real one-sided capture path, but do not spend the full measured duration on setup frames.
    await frame.evaluate((el) => el.style.setProperty("--moss-starter-wash-ms", "100ms"));
    try {
      await harness(page, "switchTo(0)");
      await page.waitForFunction(() => !(window as any).__harness.washing(), null, { timeout: 30_000 });
    } finally {
      await frame.evaluate((el) => el.style.removeProperty("--moss-starter-wash-ms"));
    }
    const setup = lines.find((line) => line.startsWith("starter leg 1 -> 0:")) ?? "no setup leg logged";
    expect(setup).toContain("one-sided wash");
    const setupEnded = lines.find((line) => line.startsWith("starter leg 1 -> 0 ended:")) ?? "no setup leg end logged";
    const setupDuration = /over \d+ ms of a (\d+) ms leg/.exec(setupEnded);
    expect(setupDuration, setupEnded).not.toBeNull();
    expect(Number(setupDuration![1]), setupEnded).toBe(100);
    await page.waitForTimeout(1500); // the settle capture of essays
    await harness(page, "quiet()"); // and its recording, made in idle frames
    expect(await harness(page, "snapshotIndices()"), "the setup leg captures the incoming poster").toContain(0);
  });

  await test.step("advance the measured wash and verify every sampled frame", async () => {
    // Playwright processes every animation frame and timer inside this bounded fake-clock advance. Batches avoid
    // round-tripping through the driver for every 16ms frame and check for the closing canvas between batches.
    await page.clock.install();
    await page.clock.pauseAt(Date.now() + 1000); // installed time still flows with the wall clock until paused
    const before = lines.length;
    await harness(page, "beginMeasurement()");
    await harness(page, "switchTo(1)");
    for (let elapsed = 0; elapsed < 400 * 16; elapsed += 160) {
      await page.clock.runFor(160);
      if (!(await harness(page, "washing()"))) break;
    }
    const line = lines.slice(before).find((l) => l.startsWith("starter leg")) ?? "no leg logged";
    expect(line).toContain("0 -> 1: full wash");
    const samples = (await harness(page, "samples")) as Sample[];
    const middle = samples.filter((s) => s.t >= 0.3 && s.t <= 0.7);
    expect(middle.length, `frames sampled mid-leg (${samples.length} in all)`).toBeGreaterThanOrEqual(10);
    for (const s of middle) {
      // Never a blank sheet: the screen keeps at least this share of the blend's own contrast. The engine's defaults
      // (the near-clear canvas) fall far below it; the shipped look stays above 0.48 in both engines.
      expect(s.contrast, `contrast of the frame at t=${s.t.toFixed(2)}, as a share of the blend's`).toBeGreaterThan(0.35);
    }
    for (const s of samples.filter((x) => x.t >= 0.45 && x.t <= 0.55)) {
      // Quiet: the middle of the leg is close to the crossfade's even blend of the two pages, as mean colour distance
      // (0..1). The shipped look stays under 0.018; a loud look (dose 2, a short overlap) does not.
      expect(s.fromBlend, `frame at t=${s.t.toFixed(2)}, distance from the even blend`).toBeLessThan(0.03);
    }

    // The leg's closing log line says the same, so a person's log shows whether the wash drew.
    const ended = lines.slice(before).find((l) => l.startsWith("starter leg 0 -> 1 ended:")) ?? "no closing line";
    const m = /: (\d+) frames drawn over \d+ ms of a (\d+) ms leg, .*; canvas \d+x\d+ opacity 1, pigment over (\d+)% of the canvas/.exec(ended);
    expect(m, ended).not.toBeNull();
    expect(Number(m![1]), ended).toBeGreaterThanOrEqual(middle.length);
    expect(Number(m![2]), ended).toBe(1500);
  });
});
