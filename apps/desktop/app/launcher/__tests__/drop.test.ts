import { describe, test, expect, vi, beforeEach } from "vitest";
import type { DropVerdict } from "../../platform/launcher-window";
import { mountDrop, verdictText, type DropDeps } from "../drop";

const flush = () => new Promise((r) => setTimeout(r, 0));

function setup(verdict: DropVerdict, home = true) {
  document.body.innerHTML = `<div id="launcher-drop" class="launcher__drop" hidden></div>`;
  const overlay = document.getElementById("launcher-drop")!;
  let release: () => void = () => {};
  const deps: DropDeps = {
    classify: vi.fn(async () => verdict),
    open: vi.fn(() => new Promise<void>((r) => { release = r; })),
    importSource: vi.fn(async () => {}),
    dragAddress: vi.fn(async () => null),
    isHome: () => home,
    setStatus: vi.fn(),
  };
  return { overlay, deps, drop: mountDrop(overlay, deps), release: () => release() };
}

describe("the drop overlay", () => {
  beforeEach(() => { document.body.innerHTML = ""; });

  test("says what the held item will do, before the drop", async () => {
    const { overlay, drop } = setup({ kind: "InsideSite", site: "Garden", folder: "posts" });
    drop.handle({ type: "enter", paths: ["/x/Garden/posts"], position: { x: 0, y: 0 } });
    await flush();
    expect(overlay.hidden).toBe(false);
    expect(overlay.querySelector(".launcher__drop-title")!.textContent).toBe("Open Garden");
    expect(overlay.querySelector(".launcher__drop-detail")!.textContent).toBe("“posts” is a folder inside this site");
  });

  test("leaving hides it", async () => {
    const { overlay, drop } = setup({ kind: "Document", name: "a.md" });
    drop.handle({ type: "enter", paths: ["/x/a.md"], position: { x: 0, y: 0 } });
    await flush();
    drop.handle({ type: "leave" });
    expect(overlay.hidden).toBe(true);
  });

  test("a refused drop opens nothing", async () => {
    const { overlay, deps, drop } = setup({ kind: "Unsupported", name: "poster.pdf" });
    drop.handle({ type: "enter", paths: ["/x/poster.pdf"], position: { x: 0, y: 0 } });
    await flush();
    expect(overlay.classList.contains("launcher__drop--refused")).toBe(true);
    drop.handle({ type: "drop", paths: ["/x/poster.pdf"], position: { x: 0, y: 0 } });
    await flush();
    expect(deps.open).not.toHaveBeenCalled();
  });

  test("a second drop while the first is opening is ignored", async () => {
    const { deps, drop, release } = setup({ kind: "Site", name: "Garden", location: "Sites" });
    drop.handle({ type: "enter", paths: ["/x/Garden"], position: { x: 0, y: 0 } });
    await flush();
    drop.handle({ type: "drop", paths: ["/x/Garden"], position: { x: 0, y: 0 } });
    drop.handle({ type: "enter", paths: ["/x/Garden"], position: { x: 0, y: 0 } });
    drop.handle({ type: "drop", paths: ["/x/Garden"], position: { x: 0, y: 0 } });
    await flush();
    expect(deps.open).toHaveBeenCalledTimes(1);
    release();
  });

  test("drops are ignored away from the home view", async () => {
    const { overlay, deps, drop } = setup({ kind: "Site", name: "Garden", location: "Sites" }, false);
    drop.handle({ type: "enter", paths: ["/x/Garden"], position: { x: 0, y: 0 } });
    drop.handle({ type: "drop", paths: ["/x/Garden"], position: { x: 0, y: 0 } });
    await flush();
    expect(overlay.hidden).toBe(true);
    expect(deps.open).not.toHaveBeenCalled();
  });
});

describe("what each verdict says", () => {
  test("every verdict has a title, and the refused ones are marked", () => {
    const cases: Array<[DropVerdict, string, boolean]> = [
      [{ kind: "Site", name: "Garden", location: "iCloud Drive" }, "Open Garden", false],
      [{ kind: "NewSite", name: "Zine" }, "Preview “Zine” as a site", false],
      [{ kind: "Document", name: "a.md" }, "Open “a.md” on its own", false],
      [{ kind: "DocumentInOpenSite", name: "a.md", site: "Garden" }, "Open “a.md” in Garden", false],
      [{ kind: "Several", count: 3 }, "Drop one folder or file at a time", true],
    ];
    for (const [v, title, refused] of cases) {
      expect(verdictText(v).title).toBe(title);
      expect(verdictText(v).refused).toBe(refused);
    }
  });
});

test('zip drops offer confirmation and never enter the folder opener; stale held paths are ignored', async () => {
  const { overlay, deps, drop } = setup({ kind: 'Unsupported', name: 'site.zip' });
  drop.handle({ type: 'enter', paths: ['/tmp/site.zip'], position: { x: 0, y: 0 } });
  expect(deps.classify).not.toHaveBeenCalled();
  expect(overlay.textContent).not.toContain('Ghost');
  drop.handle({ type: 'drop', paths: ['/tmp/different.zip'], position: { x: 0, y: 0 } });
  expect(deps.importSource).not.toHaveBeenCalled();
  drop.handle({ type: 'drop', paths: ['/tmp/site.zip'], position: { x: 0, y: 0 } });
  await flush();
  expect(deps.importSource).toHaveBeenCalledExactlyOnceWith('/tmp/site.zip');
  expect(deps.open).not.toHaveBeenCalled();
});

test('a link dragged from a browser offers the import door; a drag with nothing usable shows nothing', async () => {
  const { overlay, deps, drop } = setup({ kind: 'Several', count: 0 });
  vi.mocked(deps.dragAddress).mockResolvedValue('https://writer.example/');
  drop.handle({ type: 'enter', paths: [], position: { x: 0, y: 0 } });
  await flush();
  expect(overlay.textContent).toContain('writer.example');
  expect(deps.classify).not.toHaveBeenCalled();
  drop.handle({ type: 'drop', paths: [], position: { x: 0, y: 0 } });
  await flush();
  expect(deps.importSource).toHaveBeenCalledExactlyOnceWith('https://writer.example/');

  vi.mocked(deps.dragAddress).mockResolvedValue(null);
  drop.handle({ type: 'enter', paths: [], position: { x: 0, y: 0 } });
  await flush();
  expect(overlay.hidden).toBe(true);
  drop.handle({ type: 'drop', paths: [], position: { x: 0, y: 0 } });
  await flush();
  expect(deps.importSource).toHaveBeenCalledTimes(1);
  expect(deps.open).not.toHaveBeenCalled();
});
