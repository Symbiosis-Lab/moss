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
 * Early checks still running (`checkEarly`) count too, so what they had done
 * before the press is not lost: a pass from one ends the wait, and so does the
 * last of them giving up, whose report lets the next request through.
 */
export const QUIET_MS = 20000;
export const OPEN_MS = 60000;
/** When the service's page gives up on a silent check. It must match that page: see `isStall`. */
const STALL_MS = 15000;
/** Silence after which a second check starts beside the first. */
const RETRY_MS = 8000;

export function solveCaptcha(pageUrl: string): Promise<boolean> {
  const label = VERIFYING[langBucket(document.documentElement.lang)];
  return new Promise<boolean>((resolve) => {
    // A pass on the service's main page also clears a post sent to its lighter one, never the other way.
    const early = running && pageUrl.startsWith(running.pageUrl) ? running : null;
    const dialog = document.createElement("dialog");
    dialog.setAttribute("aria-label", label);
    // Laid out while still closed, which the browser would hide, so the frame has its size from the start.
    dialog.style.cssText =
      "position:fixed;inset:0;width:100%;height:100%;max-width:none;max-height:none;margin:0;padding:0;border:0;" +
      "display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,.45);visibility:hidden";
    const frame = document.createElement("iframe");
    frame.title = label;
    frame.src = pageUrl + "?quiet=1&t=" + Date.now();
    frame.style.cssText =
      "width:340px;max-width:92vw;height:240px;border:0;border-radius:12px;" +
      "background:var(--moss-color-surface,#fff);box-shadow:var(--moss-elevation-3)";
    dialog.appendChild(frame);
    document.body.appendChild(dialog);

    // Removes every listener and the timer, so it runs at most once.
    const finish = (act: () => void): void => {
      window.clearTimeout(timer);
      window.removeEventListener("message", onMessage);
      early?.end();
      dialog.removeEventListener("click", onClick);
      dialog.removeEventListener("close", cancel);
      // Closing, not removing, is what gives focus back.
      if (dialog.open) dialog.close();
      dialog.remove();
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
      if (ev.source !== frame.contentWindow) return;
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
    window.addEventListener("message", onMessage);
    dialog.addEventListener("click", onClick);
    dialog.addEventListener("close", cancel);
    let timer = window.setTimeout(failOpen, QUIET_MS);
    if (early) early.heard = () => finish(() => resolve(true));
  });
}

const said = (ev: MessageEvent): string | undefined => (ev.data as { moss_captcha?: string } | null)?.moss_captcha;

/**
 * The page says `passed` for a pass and, once it has given up, for the report it made: the word is
 * the same, so a first `passed` this late is read as a stall. It gives up once, so a later one is a pass.
 * A second of doubt counts as a stall: the wait goes on where another check still runs.
 */
const isStall = (began: number): boolean => performance.now() - began >= STALL_MS - 1000;

interface Early {
  pageUrl: string;
  holder: HTMLElement;
  /** Stops them: a report they made now would take an ask that has been answered. */
  end(): void;
  /** Ends the wait of a press, once one passed or the last gave up. */
  heard: (() => void) | null;
}
let running: Early | null = null;

/**
 * Runs the check before anything asks for it, once a page: it takes seconds, and a pass clears the
 * visitor's next post. Silent for `RETRY_MS`, a second one starts beside it, and either may pass. One that
 * cannot finish, or wants the visitor, which only a press may show, ends both. `pageUrl` ends in a slash.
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

  const self: Early = { pageUrl, holder, end, heard: null };
  window.addEventListener("message", function onMessage(ev: MessageEvent): void {
    if (running !== self) return window.removeEventListener("message", onMessage);
    const check = checks.find((c) => c.frame.isConnected && c.frame.contentWindow === ev.source);
    const state = check && said(ev);
    if (!check || !state) return;
    if (state === "passed" && !check.stalled && isStall(check.began)) {
      check.stalled = true;
      if (checks.every((c) => c.stalled)) self.heard?.();
    } else {
      end();
      if (state === "passed") self.heard?.();
    }
  });
  running = self;
  document.body.append(holder);
  begin();
  // Not beside the check of a press, which is the second then.
  const retry = window.setTimeout(() => self.heard || begin(), RETRY_MS);
}
