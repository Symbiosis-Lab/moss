import { langBucket, type Lang } from "./i18n";

/** Names the modal for screen readers while the check runs. */
export const VERIFYING: Record<Lang, string> = {
  en: "Verifying…",
  de: "Wird überprüft …",
  "zh-hans": "验证中…",
  "zh-hant": "驗證中…",
};

/**
 * The bot check a hosted service asks for before it accepts a post. The
 * service's captcha page (`pageUrl`, ending in a slash) loads in a hidden
 * frame: on the service's own origin it renders Turnstile and verifies the
 * token itself, so moss never sees the site key or the token, and clears the
 * visitor's IP. `quiet=1` asks the page to render the widget only when
 * Turnstile needs the visitor; it then tells this window `interactive`, the
 * only time the frame shows, as a modal in the top layer, so it opens over a
 * page's own modal dialog, and later `passed`.
 *
 * A person always gets through: when the check cannot finish (the page says
 * `failed`, says nothing within `QUIET_MS`, or nothing within `OPEN_MS` of
 * `interactive`, as when an in-app browser blocks the frame), this reports it
 * to the page's `report`, which lets the visitor's next request through, and
 * resolves true. Resolves false only when the visitor closes the modal
 * (backdrop click, or Escape in this page or in the frame).
 *
 * Early checks still running (`checkEarly`) are waited for first, `STALL_MS`
 * at most. The press loads a check of its own when none runs, when the only
 * one has been silent for `RETRY_MS`, or when one wants the visitor.
 */
export const QUIET_MS = 20000;
export const OPEN_MS = 60000;
/** When the service's page gives up on a silent check. It must match that page: see `isStall`. */
export const STALL_MS = 15000;
/** Silence after which a second check starts beside the first. */
export const RETRY_MS = 8000;

export function solveCaptcha(pageUrl: string): Promise<boolean> {
  const label = VERIFYING[langBucket(document.documentElement.lang)];
  return new Promise<boolean>((resolve) => {
    // A pass on the service's main page also clears a post sent to its lighter one, never the other way.
    const early = running?.listening() && pageUrl.startsWith(running.pageUrl) ? running : null;
    let dialog: HTMLDialogElement | null = null;
    let frame: HTMLIFrameElement | null = null;
    let retry = 0;

    // Removes every listener and timer, so it runs at most once.
    const finish = (act: () => void): void => {
      window.clearTimeout(timer);
      window.clearTimeout(retry);
      window.removeEventListener("message", onMessage);
      early?.end();
      if (dialog) {
        dialog.removeEventListener("click", onClick);
        dialog.removeEventListener("close", cancel);
        // Closing, not removing, is what gives focus back.
        if (dialog.open) dialog.close();
        dialog.remove();
      }
      act();
    };
    const cancel = (): void => finish(() => resolve(false));
    // A no-cors form post: the service hears it from any page, and its answer is not needed.
    const failOpen = (): void => finish(() => {
      fetch(pageUrl + "report", { method: "POST", mode: "no-cors", body: new URLSearchParams({ reason: "frame" }) })
        .catch(() => {})
        .then(() => resolve(true));
    });
    const onClick = (ev: Event): void => {
      if (ev.target === dialog) cancel();
    };
    const onMessage = (ev: MessageEvent): void => {
      if (!dialog || !frame || ev.source !== frame.contentWindow) return;
      const state = said(ev);
      if (state === "interactive") {
        // A puzzle the visitor is solving gets the long wait, and only its own check ends it.
        window.clearTimeout(timer);
        timer = window.setTimeout(failOpen, OPEN_MS);
        early?.end();
        dialog.style.visibility = "";
        dialog.showModal();
        frame.focus();
      } else if (state === "passed") finish(() => resolve(true));
      else if (state === "failed") failOpen();
      // Escape pressed inside the frame, where this window cannot hear it.
      else if (state === "cancelled") cancel();
    };
    const open = (): void => {
      if (dialog) return;
      dialog = document.createElement("dialog");
      dialog.setAttribute("aria-label", label);
      // Laid out while still closed, which the browser would hide, so the frame has its size from the start.
      dialog.style.cssText =
        "position:fixed;inset:0;width:100%;height:100%;max-width:none;max-height:none;margin:0;padding:0;border:0;" +
        "display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,.45);visibility:hidden";
      frame = document.createElement("iframe");
      frame.title = label;
      frame.src = pageUrl + "?quiet=1&t=" + Date.now();
      frame.style.cssText =
        "width:340px;max-width:92vw;height:240px;border:0;border-radius:12px;" +
        "background:var(--moss-color-surface,#fff);box-shadow:var(--moss-elevation-3)";
      dialog.appendChild(frame);
      document.body.appendChild(dialog);
      dialog.addEventListener("click", onClick);
      dialog.addEventListener("close", cancel);
    };

    window.addEventListener("message", onMessage);
    // The lighter page gives up sooner than an early check does, so there the press asks at once as well.
    const joins = early?.pending() && pageUrl === early.pageUrl;
    let timer = window.setTimeout(failOpen, joins ? STALL_MS : QUIET_MS);
    if (early) early.heard = (news) => {
      if (news === "passed") finish(() => resolve(true));
      else if (news === "wants the visitor") {
        // The check that asked had its time; the one that shows the box needs its own.
        window.clearTimeout(timer);
        timer = window.setTimeout(failOpen, QUIET_MS);
        open();
      }
      // The last one stalled, and its report lets the post through; a check of the press's own is still to answer.
      else if (!early.pending() && !dialog) finish(() => resolve(true));
    };
    if (!early || !joins) return open();
    const wait = early.takeRetry();
    if (wait !== null) retry = window.setTimeout(open, wait);
  });
}

const said = (ev: MessageEvent): string | undefined => (ev.data as { moss_captcha?: string } | null)?.moss_captcha;

/**
 * The page says `passed` for a pass and, once it has given up, for the report it made: the word is
 * the same, so a first `passed` this late is read as a stall. It gives up once, so a later one is a pass.
 * A second of doubt counts as a stall: the wait goes on where another check still runs.
 */
const isStall = (began: number): boolean => performance.now() - began >= STALL_MS - 1000;

type News = "passed" | "stalled" | "wants the visitor";

interface Early {
  pageUrl: string;
  holder: HTMLElement;
  /** Whether a check here may still pass within its time. */
  pending(): boolean;
  /** Whether one may pass at all, as a check that stalled still can. */
  listening(): boolean;
  /** Leaves a second check to the press: how long until it is due, or null if it has begun. */
  takeRetry(): number | null;
  /** Stops them: a report they made now would take an ask that has been answered. */
  end(): void;
  /** What the press waiting on these checks is told. */
  heard: ((news: News) => void) | null;
}
let running: Early | null = null;

/**
 * Runs the check before anything asks for it, once a page: it takes seconds, and a pass clears the
 * visitor's next post. Silent for `RETRY_MS`, a second one starts beside it, and either may pass. One that
 * wants the visitor is dropped, since only a press may show it. `pageUrl` ends in a slash.
 */
export function checkEarly(pageUrl: string): void {
  if (running?.holder.isConnected) return;
  const holder = document.createElement("div");
  holder.setAttribute("aria-hidden", "true");
  holder.style.cssText = "position:fixed;inset:0 auto auto 0;width:340px;height:240px;visibility:hidden;pointer-events:none";
  const checks: { frame: HTMLIFrameElement; began: number; stalled: boolean }[] = [];
  const begin = (): void => {
    const frame = document.createElement("iframe");
    frame.src = `${pageUrl}?quiet=1&early=${checks.length + 1}`;
    frame.tabIndex = -1;
    frame.style.cssText = "position:absolute;inset:0;width:100%;height:100%;border:0";
    checks.push({ frame, began: performance.now(), stalled: false });
    holder.append(frame);
  };
  const end = (): void => {
    window.clearTimeout(retry);
    for (const check of checks) check.frame.remove();
  };

  const self: Early = {
    pageUrl,
    holder,
    pending: () => checks.some((c) => c.frame.isConnected && !c.stalled),
    listening: () => checks.some((c) => c.frame.isConnected),
    takeRetry: () => {
      window.clearTimeout(retry);
      return checks.length > 1 ? null : Math.max(0, checks[0].began + RETRY_MS - performance.now());
    },
    end,
    heard: null,
  };
  window.addEventListener("message", function onMessage(ev: MessageEvent): void {
    if (running !== self) return window.removeEventListener("message", onMessage);
    const check = checks.find((c) => c.frame.isConnected && c.frame.contentWindow === ev.source);
    const state = check && said(ev);
    if (!check || !state) return;
    if (state === "passed" && !check.stalled && isStall(check.began)) {
      check.stalled = true;
      self.heard?.("stalled");
    } else {
      end();
      self.heard?.(state === "passed" ? "passed" : "wants the visitor");
    }
  });
  running = self;
  document.body.append(holder);
  begin();
  const retry = window.setTimeout(begin, RETRY_MS);
}
