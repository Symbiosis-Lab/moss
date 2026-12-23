/**
 * A script address the site serves: the theme's, or one of the site's own files. A morph never re-runs
 * such a script, so what it built would be erased; moss's own `/_moss/` scripts re-scan on
 * `moss-morph-patched` instead, and a cross-origin tag (analytics and the like) draws nothing.
 */
export function isAuthorAddress(src: string): boolean {
  if (/^([a-z][a-z0-9+.-]*:|\/\/)/i.test(src)) return false;
  return src.startsWith("/_moss/theme/") || !src.startsWith("/_moss/");
}

/**
 * Whether a call stack passes through a script of the site's own, on any frame: a library the site's
 * script calls still counts. An inline script has the page's own address and is not counted, nor is a
 * script of another origin. A stack with no frames cannot be read, and counts, so that it errs towards a reload.
 */
export function stackIsSite(stack: string, here: { origin: string; pathname: string }): boolean {
  const frames = stack.split("\n").map((l) => l.trim()).filter((l, i) => l && !(i === 0 && l === "Error"));
  if (frames.length === 0) return true;
  return frames.some((frame) => {
    const hit = /https?:\/\/[^\s()]+/.exec(frame);
    if (!hit) return false;
    try {
      const url = new URL(hit[0].replace(/(:\d+){1,2}$/, ""));
      return url.origin === here.origin && url.pathname !== here.pathname && isAuthorAddress(url.pathname);
    } catch { return false; }
  });
}
