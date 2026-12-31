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
 */
export const QUIET_MS = 20000;
export const OPEN_MS = 60000;

export function solveCaptcha(pageUrl: string): Promise<boolean> {
  const label = VERIFYING[langBucket(document.documentElement.lang)];
  return new Promise<boolean>((resolve) => {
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
      const state = (ev.data as { moss_captcha?: string } | null)?.moss_captcha;
      if (ev.source !== frame.contentWindow) {
        // Begun first, the early check may pass first; its other answers are not this one's.
        if (state === "passed" && ev.source === earlyFrame(pageUrl)?.contentWindow) finish(() => resolve(true));
        return;
      }
      if (state === "interactive") {
        // A puzzle the visitor is solving gets the long wait.
        window.clearTimeout(timer);
        timer = window.setTimeout(failOpen, OPEN_MS);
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
  });
}

const earlySrc = (pageUrl: string): string => pageUrl + "?quiet=1";

/** The early check of this page, if one began. Another page's does not count: the service may take less from it. */
const earlyFrame = (pageUrl: string): HTMLIFrameElement | null =>
  document.querySelector(`iframe[src="${earlySrc(pageUrl)}"]`);

/**
 * Runs the check before anything asks for it, once a page: it takes seconds, and a pass clears the
 * visitor's next post. A check that fails, stalls or needs the visitor changes nothing: the post is
 * refused and `solveCaptcha` asks. `pageUrl` ends in a slash.
 */
export function checkEarly(pageUrl: string): void {
  if (earlyFrame(pageUrl)) return;
  const frame = document.createElement("iframe");
  frame.src = earlySrc(pageUrl);
  frame.tabIndex = -1;
  frame.setAttribute("aria-hidden", "true");
  frame.style.cssText =
    "position:fixed;inset:0 auto auto 0;width:340px;height:240px;border:0;visibility:hidden;pointer-events:none";
  document.body.append(frame);
}
