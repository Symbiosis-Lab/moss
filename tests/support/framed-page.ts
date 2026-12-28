/**
 * Open a page the way moss's preview shows it: in a frame that fills the
 * viewport, under a parent on the same origin with no script of its own.
 *
 * The preview bridge works only in a framed page; in a plain tab it does
 * nothing but reload on a rebuild. A gate that tests the bridge opens its page
 * here. The test serves the parent itself, so this works against any server.
 */
import { test, type Frame, type Page } from "@playwright/test";

export async function gotoFramed(
  page: Page,
  url: string,
  waitUntil: "load" | "domcontentloaded" = "load",
): Promise<Frame> {
  const target = new URL(url, test.info().project.use.baseURL);
  const parent = new URL("/__framed-parent__", target);
  await page.route(parent.href, (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<!doctype html><style>body{margin:0}iframe{display:block;border:0;width:100vw;height:100vh}</style><iframe src="${target.href}"></iframe>`,
    }),
  );
  await page.goto(parent.href, { waitUntil: "commit" });
  const frame = (await (await page.waitForSelector("iframe", { state: "attached" })).contentFrame())!;
  await frame.waitForURL(target.href, { waitUntil });
  return frame;
}

/**
 * Measure a framed page at every width in one round trip. The frame is resized
 * from inside, so a state entered once (a hover, a focus) holds at each width,
 * and a busy machine has no round trip per width to slow down. `measure` runs
 * in the page and sees nothing from the spec.
 */
export async function atWidths<T>(frame: Frame, widths: number[], measure: () => T): Promise<T[]> {
  return frame.evaluate(
    ({ widths, source }) => {
      const run = (0, eval)(`(${source})`) as () => unknown;
      const box = (window.frameElement as HTMLElement).style;
      const measured = widths.map((width) => {
        box.width = `${width}px`;
        if (window.innerWidth !== width) throw new Error(`asked for ${width}px, the page has ${window.innerWidth}px`);
        return run();
      });
      box.width = "";
      return measured;
    },
    { widths, source: measure.toString() },
  ) as Promise<T[]>;
}
