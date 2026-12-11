/**
 * Playwright's `test`, with a bound on opening a page. Specs import `test`
 * (and anything else from `@playwright/test`) from here.
 *
 * On macOS, a Playwright WebKit sometimes never finishes opening a page: the
 * new web process waits on a network-process connection that never comes, so
 * `newPage` neither resolves nor fails and the test sits in its fixture setup
 * until its timeout. Most stalls hit a browser's first page, and every later
 * page in that browser stalls too; a fresh browser usually opens at once.
 *
 * - `holder` owns the worker's browser. It proves one page in a throwaway
 *   context when the worker starts, relaunching (up to RELAUNCHES times) if that
 *   page does not open in time. It counts the main-frame navigations in the
 *   contexts it opens, and before a test starts it replaces the browser once
 *   the count reaches `relaunchAfter` (default 100, MOSS_PW_RELAUNCH_AFTER
 *   overrides): WebKit stops loading pages at about its 120th navigation in
 *   one process, whatever the routing. The `context` fixture comes from it. A
 *   spec that needs its own context calls `holder.newContext(options)`, never
 *   `browser.newContext`, which would reach a browser that may be gone.
 * - `newPage(context)`, which the `page` fixture uses too, bounds a page open, tries once more (which recovers a browser that
 *   had opened pages before), and then fails at once with "newPage stalled"
 *   instead of at the test's timeout. A spec opening its own pages calls it in
 *   place of `.newPage()`.
 *
 * Every stall, retry and relaunch is written to stderr with the
 * `[newpage-stall]` prefix. MOSS_PW_NO_RECOVERY=1 keeps the bounds but never
 * retries or relaunches, for a run whose green must not depend on either. `wedgeNextBrowser()` and
 * `injectStalls(n)` fake both kinds of stall for the guard's own spec
 * (playwright/newpage-stall.config.ts).
 */
import { test as base, type Browser, type BrowserContext, type BrowserContextOptions, type Page } from '@playwright/test';

export * from '@playwright/test';

const PROOF_MS = 10_000;
const PAGE_MS = 15_000;
const CLOSE_MS = 8_000;
const RELAUNCHES = 2;
// One WebKit process stops loading pages at about its 120th main-frame navigation.
const NAVIGATIONS_PER_BROWSER = 100;

const noRecovery = process.env.MOSS_PW_NO_RECOVERY === '1';
let injected = 0;
let wedged: Browser | 'next' | undefined;

/** Every page open stalls in the next browser that opens one, as in a real stall. */
export const wedgeNextBrowser = () => { wedged = 'next'; };
/** The next `n` page opens stall, in whatever browser. */
export const injectStalls = (n: number) => { injected = n; };

const note = (msg: string) => process.stderr.write(`[newpage-stall] ${msg}\n`);

const within = <T>(work: Promise<T>, ms: number): Promise<T | undefined> =>
  Promise.race([work, new Promise<undefined>((r) => setTimeout(r, ms))]);

const browserOf = (from: Browser | BrowserContext) => ('pages' in from ? from.browser() : from);

/** A page from `from`, or undefined if it does not open within `ms`. */
function tryOpen(from: Browser | BrowserContext, options: BrowserContextOptions | undefined, ms: number): Promise<Page | undefined> {
  const browser = browserOf(from);
  if (wedged === 'next') wedged = browser ?? undefined;
  if (injected > 0 || (wedged && wedged === browser)) {
    injected = Math.max(0, injected - 1);
    return within(new Promise<never>(() => {}), ms);
  }
  return within('pages' in from ? from.newPage() : from.newPage(options), ms);
}

/** A new page from a context, or from a browser with these context options, bounded as the file header says. */
export async function newPage(from: Browser | BrowserContext, options?: BrowserContextOptions): Promise<Page> {
  const engine = browserOf(from)?.browserType().name() ?? 'browser';
  let page = await tryOpen(from, options, PAGE_MS);
  if (!page && !noRecovery) {
    note(`${engine}: newPage did not open in ${PAGE_MS} ms; trying once more`);
    page = await tryOpen(from, options, PAGE_MS);
  }
  if (!page) throw new Error(`${engine} newPage stalled (${noRecovery ? 1 : 2} tries, ${PAGE_MS} ms each)`);
  return page;
}

/** Whether `browser` opens a page in a throwaway context. A stalled browser takes about 5 s to close, so its close is bounded too. */
async function opensPage(browser: Browser): Promise<boolean> {
  const context = await browser.newContext();
  const ok = (await tryOpen(context, undefined, PROOF_MS)) !== undefined;
  await within(ok ? context.close() : browser.close(), CLOSE_MS);
  return ok;
}

/** Where the worker's browser lives, so it can be replaced while the worker runs. */
export interface BrowserHolder {
  /** The current browser. Read it again after every test; never keep it across one. */
  readonly browser: Browser;
  /** How many times the navigation budget has replaced the browser. */
  readonly relaunches: number;
  /** Called by the `renewHolder` fixture before each test; a spec never calls it. */
  renewIfSpent(): Promise<void>;
  /** A context in the current browser (Playwright fills in the project's `use` options, as for `browser.newContext`), whose main-frame navigations count toward the budget. */
  newContext(options?: BrowserContextOptions): Promise<BrowserContext>;
}

export const test = base.extend<{ renewHolder: void }, { holder: BrowserHolder; relaunchAfter: number }>({
  relaunchAfter: [Number(process.env.MOSS_PW_RELAUNCH_AFTER) || NAVIGATIONS_PER_BROWSER, { option: true, scope: 'worker' }],

  holder: [async ({ browser: first, playwright, browserName, launchOptions, headless, channel, relaunchAfter }, use) => {
    /** The one launch path: a browser that opens a page, relaunched up to RELAUNCHES times if it does not. */
    const open = async (current?: Browser): Promise<Browser> => {
      for (let attempt = 0; ; attempt++) {
        current ??= await playwright[browserName].launch({ ...launchOptions, headless, channel });
        if (await opensPage(current)) return current;
        if (noRecovery || attempt === RELAUNCHES) throw new Error(`${browserName} newPage stalled in a fresh browser (${attempt + 1} tries, ${PROOF_MS} ms each)`);
        note(`${browserName}: a new browser's first page did not open in ${PROOF_MS} ms; relaunching (${attempt + 1} of ${RELAUNCHES})`);
        current = undefined;
      }
    };
    let navigations = 0;
    const state = { browser: await open(first), relaunches: 0 };
    const holder: BrowserHolder = {
      get browser() { return state.browser; },
      get relaunches() { return state.relaunches; },
      async newContext(options) {
        const context = await state.browser.newContext(options);
        context.on('page', (page) => page.on('framenavigated', (frame) => { if (!frame.parentFrame()) navigations++; }));
        return context;
      },
      /** Replace the browser once it has loaded its budget of pages; a context still open in it is closed with it. */
      async renewIfSpent() {
        if (navigations < relaunchAfter) return;
        note(`${browserName}: ${navigations} navigations in one browser; relaunching`);
        await within(state.browser.close(), CLOSE_MS);
        state.browser = await open();
        state.relaunches++;
        navigations = 0;
      },
    };
    await use(holder);
    if (state.browser !== first) await within(state.browser.close(), CLOSE_MS);
  }, { scope: 'worker', timeout: 120_000 }],

  // Before every test, whatever fixtures it asks for: a spec that only calls holder.newContext fills the browser too.
  renewHolder: [async ({ holder }, use) => {
    await holder.renewIfSpent();
    await use();
  }, { auto: true }],

  context: async ({ holder }, use) => {
    const context = await holder.newContext();
    await use(context);
    await context.close();
  },

  page: async ({ context }, use) => {
    await use(await newPage(context));
  },
});
