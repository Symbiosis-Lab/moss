import { describe, test, expect, vi } from "vitest";
import type { UpdateLine } from "../../platform/launcher-window";
import { mountUpdateLine, type UpdateLineDeps } from "../update-line";

const flush = () => new Promise((r) => setTimeout(r, 0));

const ready: UpdateLine = { home: "moss update ready", settings: "moss 0.15.19 · 0.15.21 ready", action: { label: "Restart", event: "update:install", variant: null } };
const failing: UpdateLine = { home: null, settings: "moss 0.15.19 · couldn't check for updates", action: { label: "Retry", event: "update:check", variant: null } };
const idle: UpdateLine = { home: null, settings: "moss 0.15.19", action: null };

function setup(where: "home" | "settings", first: UpdateLine | null) {
  document.body.innerHTML = `<p id="line" hidden></p>`;
  const host = document.getElementById("line")!;
  let line = first;
  let changed: () => void = () => {};
  const deps: UpdateLineDeps = {
    read: vi.fn(async () => line),
    run: vi.fn(async () => {}),
    onChanged: vi.fn(async (handler) => { changed = handler; return () => { changed = () => {}; }; }),
  };
  const controller = mountUpdateLine(host, where, deps);
  return { host, deps, controller, set: (next: UpdateLine | null) => { line = next; changed(); } };
}

describe("the quiet update line", () => {
  test("home says an update waits, settings which versions, both with its one button", async () => {
    const home = setup("home", ready);
    await flush();
    expect(home.host.hidden).toBe(false);
    expect(home.host.textContent).toBe("moss update ready · Restart");
    expect(home.host.querySelector("button")?.className).toContain("moss-link");
    const settings = setup("settings", ready);
    await flush();
    expect(settings.host.textContent).toBe("moss 0.15.19 · 0.15.21 ready · Restart");
  });

  test('shows separate interface, folder engine, installed engine and update diagnostics', async () => {
    const text = 'Interface 0.15.28 · Folder engine 0.15.23 · Installed engine 0.15.28 (bundled) · Available update 0.15.29';
    const { host } = setup('settings', { home: null, settings: text, action: null });
    await flush();
    expect(host.textContent).toBe(text);
    expect(host.querySelector('button')).toBeNull();
  });

  test("settings always names the version; home is empty with nothing waiting", async () => {
    const settings = setup("settings", idle);
    await flush();
    expect(settings.host.hidden).toBe(false);
    expect(settings.host.textContent).toBe("moss 0.15.19");
    expect(settings.host.querySelector("button")).toBeNull();
    const home = setup("home", idle);
    await flush();
    expect(home.host.hidden).toBe(true);
  });

  test("failing checks are said in settings, never on home", async () => {
    const home = setup("home", failing);
    await flush();
    expect(home.host.hidden).toBe(true);
    const settings = setup("settings", failing);
    await flush();
    expect(settings.host.textContent).toBe("moss 0.15.19 · couldn't check for updates · Retry");
  });

  test("the button sends its key once", async () => {
    const { host, deps } = setup("home", ready);
    await flush();
    const button = host.querySelector("button")!;
    button.click();
    button.click();
    expect(deps.run).toHaveBeenCalledTimes(1);
    expect(deps.run).toHaveBeenCalledWith("update:install");
  });

  test("redraws when Rust signals, and hides when there is nothing to say", async () => {
    const { host, set } = setup("home", null);
    await flush();
    expect(host.hidden).toBe(true);
    set(ready);
    await flush();
    expect(host.hidden).toBe(false);
    set(null);
    await flush();
    expect(host.hidden).toBe(true);
    expect(host.childNodes.length).toBe(0);
  });

  test("stops listening when destroyed", async () => {
    const { host, controller, set } = setup("home", null);
    await flush();
    controller.destroy();
    set(ready);
    await flush();
    expect(host.hidden).toBe(true);
  });
});
