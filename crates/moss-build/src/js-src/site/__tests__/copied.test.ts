// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { copyFrom } from "../copy/copied";

let button: HTMLElement;
const marked = () => button.hasAttribute("data-copied");

/** A clipboard that holds the page for `ms` before it returns. */
function clipboard(ms: number): void {
  const writeText = () => {
    vi.advanceTimersByTime(ms);
    return Promise.resolve();
  };
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
}

beforeEach(() => {
  vi.useFakeTimers();
  button = document.body.appendChild(document.createElement("button"));
});

afterEach(() => {
  button.remove();
  vi.useRealTimers();
});

it("a clipboard that holds the page takes nothing from the mark's time", () => {
  clipboard(1200);
  copyFrom(button, "text");
  vi.advanceTimersByTime(1599);
  expect(marked()).toBe(true);
  vi.advanceTimersByTime(1);
  expect(marked()).toBe(false);
});

it("a second press gets its full time", () => {
  clipboard(0);
  copyFrom(button, "text");
  vi.advanceTimersByTime(1000);
  copyFrom(button, "text");
  vi.advanceTimersByTime(1599);
  expect(marked()).toBe(true);
  vi.advanceTimersByTime(1);
  expect(marked()).toBe(false);
});
