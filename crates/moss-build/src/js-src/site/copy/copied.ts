/**
 * Copying that answers on the press: the pressed element is marked
 * `data-copied` before the clipboard replies, and the mark is taken back if it
 * refuses. Screen readers hear the word only once the text is on the clipboard.
 */
import { langBucket } from "../subscribe/i18n";

const WORDS = {
  en: ["Copy", "Copied"],
  de: ["Kopieren", "Kopiert"],
  "zh-hans": ["复制", "已复制"],
  "zh-hant": ["複製", "已複製"],
} as const;

/** "Copy" and "Copied" in the page's language. */
export const copyWords = (): readonly [string, string] => WORDS[langBucket(document.documentElement.lang)];

/** False over plain http, where browsers offer pages no clipboard. */
export const canCopy = (): boolean => Boolean(navigator.clipboard?.writeText);

const timers = new WeakMap<HTMLElement, number>();
let status: HTMLElement | undefined;

function announce(word: string): void {
  if (!status?.isConnected) {
    status = document.createElement("span");
    status.className = "visually-hidden";
    status.setAttribute("role", "status");
    document.body.append(status);
  }
  // A live region is read when its text changes, so it is emptied first.
  const region = status;
  region.textContent = "";
  requestAnimationFrame(() => (region.textContent = word));
}

export function copyFrom(pressed: HTMLElement, text: string): void {
  if (!canCopy()) return;
  const clear = (): void => {
    clearTimeout(timers.get(pressed));
    delete pressed.dataset.copied;
  };
  clearTimeout(timers.get(pressed));
  pressed.dataset.copied = "";
  const asked = navigator.clipboard.writeText(text);
  // Asking can hold the page for a second with nothing drawn, so the mark's time starts after it.
  timers.set(pressed, window.setTimeout(clear, 1600));
  asked.then(() => announce(copyWords()[1]), clear);
}
