import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

const invokeMock = vi.fn();
vi.mock("../../../platform/invoke", () => ({ invoke: (...a: unknown[]) => invokeMock(...a) }));

// Capture listen callbacks so tests can fire synthetic moss-events.
let listenCallbacks: Map<string, Array<(event: any) => void>>;

vi.mock("../../../platform/listen", () => ({
  listen: vi.fn(async (eventName: string, cb: any) => {
    const list = listenCallbacks.get(eventName) ?? [];
    list.push(cb);
    listenCallbacks.set(eventName, list);
    return () => {};
  }),
}));

const { showToastMock, showAckMock } = vi.hoisted(() => ({
  showToastMock: vi.fn(),
  showAckMock: vi.fn(),
}));
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", async () => {
  const actual = await vi.importActual<typeof import("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager")>(
    "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager"
  );
  return { ...actual, showToast: showToastMock, showAck: showAckMock };
});

const triggerCommentSyncMock = vi.fn();
const getCommentSyncStateMock = vi.fn();
const getAttachmentFolderSettingMock = vi.fn();
const saveAttachmentFolderSettingMock = vi.fn();
const attachmentFolderDialogStartMock = vi.fn();
const getSiteHeaderMock = vi.fn();
const saveSiteHeaderMock = vi.fn();
const installedPluginsMock = vi.fn(async () => ({ status: "ok", data: [] as unknown[] }));
vi.mock("../../../bindings", () => ({
  commands: {
    getInstalledPluginConfigs: () => installedPluginsMock(),
    analyticsPlugin: async () => ({ status: "ok", data: null }),
    triggerCommentSync: (...a: unknown[]) => triggerCommentSyncMock(...a),
    getCommentSyncState: (...a: unknown[]) => getCommentSyncStateMock(...a),
    getAttachmentFolderSetting: (...a: unknown[]) => getAttachmentFolderSettingMock(...a),
    saveAttachmentFolderSetting: (...a: unknown[]) => saveAttachmentFolderSettingMock(...a),
    attachmentFolderDialogStart: (...a: unknown[]) => attachmentFolderDialogStartMock(...a),
    getSiteHeader: (...a: unknown[]) => getSiteHeaderMock(...a),
    saveSiteHeader: (...a: unknown[]) => saveSiteHeaderMock(...a),
  },
}));

import { SERVICES, ServicesSection } from "../services";

const flush = () => new Promise((r) => setTimeout(r, 0));

/** Fire a synthetic moss-event through the listen callback wiring. */
function fireMossEvent(payload: any) {
  for (const cb of listenCallbacks.get("moss-event") ?? []) {
    cb({ payload });
  }
}

describe("ServicesSection — toggle-only", () => {
  let container: HTMLElement;
  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    listenCallbacks = new Map();
    invokeMock.mockReset();
    triggerCommentSyncMock.mockReset();
    triggerCommentSyncMock.mockResolvedValue({ status: "ok", data: null });
    getCommentSyncStateMock.mockReset();
    getAttachmentFolderSettingMock.mockReset();
    saveAttachmentFolderSettingMock.mockReset();
    getAttachmentFolderSettingMock.mockResolvedValue({ status: "ok", data: "" });
    // The backend answers the stored form; a typed relative folder is its own.
    saveAttachmentFolderSettingMock.mockImplementation((value: string) =>
      Promise.resolve({ status: "ok", data: { kind: "stored", folder: value } }));
    showToastMock.mockClear();
    showAckMock.mockClear();
    // Default: healthy — no prior failure, so the quiet design renders nothing.
    getCommentSyncStateMock.mockResolvedValue({
      last_success_at: null,
      last_attempt_at: null,
      last_error: null,
    });
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_features_toggle")
        return Promise.resolve({ comments: false, rss_footer: false });
      return Promise.resolve(undefined);
    });
    getSiteHeaderMock.mockReset().mockResolvedValue({ status: "ok", data: "brand" });
    saveSiteHeaderMock.mockReset().mockResolvedValue({ status: "ok", data: null });
  });
  afterEach(() => { container.remove(); });

  test("an installed analytics plugin with a key sign-in puts its key field in the Analytics row", async () => {
    installedPluginsMock.mockResolvedValueOnce({ status: "ok", data: [
      { plugin_id: "cloudflare", plugin_name: "Cloudflare", account: { kind: "key" }, provider: [{ part: "analytics", needs: null }] },
    ] });
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    await flush();
    const row = container.querySelector('[data-service="analytics"]')!;
    expect(row.querySelector(".moss-toggle")).toBeNull();
    expect(row.textContent).toContain("Cloudflare");
    expect(row.querySelector('input[type="password"]')).not.toBeNull();
  });

  test("with no analytics plugin installed there is no Analytics row", async () => {
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    await flush();
    expect(container.querySelector('[data-service="analytics"]')).toBeNull();
  });

  test("a toggle row per service + header and attachments rows, no config inputs, no config-values fetch", async () => {
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    const rows = container.querySelectorAll(".moss-services-row");
    expect(rows.length).toBe(SERVICES.length + 2); // + the header and asset-path rows
    expect(container.querySelectorAll(".moss-toggle").length).toBe(SERVICES.length);
    // Search graduated out of experimental.preview_features:
    // the row is unconditionally present, like RSS.
    expect(container.querySelector('[data-service="search"]')).not.toBeNull();
    expect(container.querySelector(".moss-services-config")).toBeNull();
    // Service rows carry no config inputs; the attachments row's radio group
    // and folder field are the deliberate exception.
    expect(
      container.querySelector(".moss-services-row:not(.moss-attachments-row) input")
    ).toBeNull();
    // Never gated on hosting method or deploy state.
    for (const row of Array.from(rows)) {
      expect(row.querySelector(".moss-toggle--disabled")).toBeNull();
    }
    expect(container.textContent).not.toContain("Available with moss hosting.");
    expect(container.textContent).not.toContain("Services activate after first deploy.");
  });

  describe("Asset path ([editor].attachment_folder)", () => {
    /** Mount and hand back the pieces every test below pokes at. */
    async function mountRow(options: Partial<ConstructorParameters<typeof ServicesSection>[0]> = {}) {
      const section = new ServicesSection({ projectPath: "/p", ...options });
      await section.mount(container);
      const row = container.querySelector(".moss-attachments-row")!;
      const select = row.querySelector<HTMLSelectElement>("select.moss-attachments__mode")!;
      return {
        section,
        row,
        select,
        field: row.querySelector<HTMLInputElement>('input[type="text"]')!,
        error: row.querySelector<HTMLElement>(".moss-attachments__error")!,
        example: row.querySelector<HTMLElement>(".moss-attachments__example")!,
        /** Pick a placement the way a real selection does. */
        choose: async (i: number) => {
          select.selectedIndex = i;
          select.dispatchEvent(new Event("change"));
          await flush();
        },
        /** Type into the folder field and commit (blur/Enter). */
        type: async (value: string, commit = true) => {
          const field = row.querySelector<HTMLInputElement>('input[type="text"]')!;
          field.value = value;
          field.dispatchEvent(new Event("input"));
          if (commit) field.dispatchEvent(new Event("change"));
          await flush();
        },
      };
    }

    test("three placements in one select, ONE folder field, default selected", async () => {
      const { row, select, field, example } = await mountRow();
      expect(select.options.length).toBe(3);
      expect(select.value).toBe("page");
      // One field for both named placements — they ask the same question.
      expect(row.querySelectorAll('input[type="text"]').length).toBe(1);
      expect(example.textContent).toBe("posts/on-gardens.md → posts/photo.png");
      // The default placement takes no folder, so there is no field showing.
      expect(field.hidden).toBe(true);
    });

    test("changing the placement rebuilds NOTHING — the row's boxes are the same boxes", async () => {
      // This is the whole redesign. The predecessor REPARENTED a reveal block
      // under whichever radio was checked, while that block's min-height
      // animated 0 <-> 3.75rem, so reading the three options moved the modal
      // twice per click. Identity here is the jsdom-side half of the claim;
      // the pixel half is the render gate (tests/render-gates/app/
      // attachment-row-geometry.spec.ts), which is the only place a "did it
      // move" question can actually be answered.
      const { row, field, select, error, example, choose } = await mountRow();
      const shape = () => Array.from(row.children).map((c) => c.className);
      const before = shape();

      for (const i of [1, 2, 0, 2]) {
        await choose(i);
        expect(shape()).toEqual(before);
        // Same nodes, never rebuilt ones — a replaced field would drop focus
        // and selection even if the markup looked identical.
        expect(row.querySelector("select")).toBe(select);
        expect(row.querySelector('input[type="text"]')).toBe(field);
        expect(field.parentElement).toBe(select.parentElement);
        // Hidden for the fieldless placement, never detached — a rebuilt
        // field would drop focus, selection and the remembered name.
        expect(field.isConnected).toBe(true);
        expect(error.isConnected && example.isConnected).toBe(true);
      }
    });

    test("the fieldless placement hides the field and empties it", async () => {
      // "Next to the page" names no folder, so a box asking for one is a
      // control that does nothing; empty keeps it honest besides, since a
      // folder name showing under that placement reads as a setting in force.
      const { field, choose, type } = await mountRow();
      await choose(1);
      await type("media");
      expect(field.hidden).toBe(false);
      expect(field.value).toBe("media");

      await choose(0);
      expect(field.hidden).toBe(true);
      expect(field.value).toBe("");

      // ...and the name comes back with the next placement that wants one.
      await choose(1);
      expect(field.value).toBe("media");
    });

    test("the field's name follows the placement, and is readable by more than sight", async () => {
      // There is no visible label: one would be a fourth box in a row built
      // to hold still. A placeholder alone names nothing to a screen reader.
      const { field, choose } = await mountRow();
      await choose(1);
      const named = field.getAttribute("aria-label");
      expect(named).toBeTruthy();
      expect(field.placeholder).toBe(named);

      await choose(2);
      expect(field.getAttribute("aria-label")).toBeTruthy();
      expect(field.getAttribute("aria-label")).not.toBe(named);
      expect(field.placeholder).toBe(field.getAttribute("aria-label"));
    });

    test("selecting a placement does not steal focus off the select", async () => {
      // Keyboard users browse a select's options with the arrow keys, which
      // fires `change` on every option passed. Moving focus to the field there
      // ends the browse on the first keypress.
      const { select, field, choose } = await mountRow();
      select.focus();
      await choose(1);
      expect(document.activeElement).not.toBe(field);
    });

    test("a typed folder name carries across the two named placements", async () => {
      const { field, choose, type } = await mountRow();
      await choose(1);
      await type("media");
      expect(saveAttachmentFolderSettingMock).toHaveBeenCalledWith("./media");

      // Same word, different anchor — the encoding flips, the name survives.
      await choose(2);
      expect(field.value).toBe("media");
      expect(saveAttachmentFolderSettingMock).toHaveBeenLastCalledWith("media");

      await choose(1);
      expect(field.value).toBe("media");
      expect(saveAttachmentFolderSettingMock).toHaveBeenLastCalledWith("./media");
    });

    test("'next to the page' stores '' but remembers the name for this session", async () => {
      const { field, choose, type } = await mountRow();
      await choose(2);
      await type("figures");
      expect(saveAttachmentFolderSettingMock).toHaveBeenLastCalledWith("figures");

      await choose(0);
      expect(saveAttachmentFolderSettingMock).toHaveBeenLastCalledWith("");

      await choose(2);
      expect(field.value).toBe("figures");
      expect(saveAttachmentFolderSettingMock).toHaveBeenLastCalledWith("figures");
    });

    test("clearing the field saves nothing and says so — empty is not a default", async () => {
      const { field, error, example, choose, type } = await mountRow();
      await choose(1);
      await type("media");
      saveAttachmentFolderSettingMock.mockClear();

      await type("");
      expect(saveAttachmentFolderSettingMock).not.toHaveBeenCalled();
      expect(error.textContent).toBeTruthy();
      expect(field.getAttribute("aria-invalid")).toBe("true");
      // The line keeps describing what IS stored, never the unstorable input.
      expect(example.textContent).toBe("posts/on-gardens.md → posts/media/photo.png");
    });

    test("an escaping subfolder name is refused instantly, without a round-trip", async () => {
      const { field, error, choose, type } = await mountRow();
      await choose(1);
      saveAttachmentFolderSettingMock.mockClear();

      for (const bad of ["../escape", "/tmp/assets"]) {
        await type(bad);
        expect(saveAttachmentFolderSettingMock).not.toHaveBeenCalled();
        expect(error.textContent).toBeTruthy();
      }
      // Correcting it clears the error and saves.
      await type("media");
      expect(saveAttachmentFolderSettingMock).toHaveBeenCalledWith("./media");
      expect(error.textContent).toBe("");
      expect(field.getAttribute("aria-invalid")).toBe("false");
    });

    test("without a folder dialog the site-wide folder is typed, and the backend judges it", async () => {
      const { row, field, error, example, choose, type } = await mountRow();
      await choose(2);
      expect(field.hidden).toBe(false);
      expect(row.querySelector<HTMLElement>(".moss-attachments__pick")!.hidden).toBe(true);

      saveAttachmentFolderSettingMock.mockResolvedValueOnce({ status: "ok", data: { kind: "outside" } });
      await type("../escape");
      expect(saveAttachmentFolderSettingMock).toHaveBeenLastCalledWith("../escape");
      expect(error.textContent).toBe("Choose a folder inside p.");
      expect(example.textContent).toBe("posts/on-gardens.md → assets/photo.png");
    });

    describe("with the host's folder dialog", () => {
      const pickFolder = vi.fn();
      beforeEach(() => {
        pickFolder.mockReset();
        attachmentFolderDialogStartMock.mockReset();
        attachmentFolderDialogStartMock.mockResolvedValue({ status: "ok", data: "/Sites/Garden/Bilder" });
        getAttachmentFolderSettingMock.mockResolvedValue({ status: "ok", data: "Bilder" });
      });
      async function mountPicked() {
        const parts = await mountRow({ projectPath: "/Sites/Garden", pickFolder });
        const pick = parts.row.querySelector<HTMLButtonElement>("button.moss-attachments__pick")!;
        const press = async () => { pick.click(); await flush(); };
        return { ...parts, pick, press };
      }

      test("the site-wide folder is a button showing the stored path, in the field's place", async () => {
        const { field, pick, choose } = await mountPicked();
        expect(field.hidden).toBe(true);
        expect(pick.hidden).toBe(false);
        expect(pick.textContent).toBe("Bilder");
        // A subfolder next to the page is a name, so it stays typed.
        await choose(1);
        expect(field.hidden).toBe(false);
        expect(pick.hidden).toBe(true);
      });

      test("a press opens the dialog where the backend says, and stores what it answers", async () => {
        const { pick, example, press } = await mountPicked();
        pickFolder.mockResolvedValue("/Sites/Garden/media/photos");
        saveAttachmentFolderSettingMock.mockResolvedValueOnce({
          status: "ok", data: { kind: "stored", folder: "media/photos" },
        });
        await press();
        expect(pickFolder).toHaveBeenCalledWith("/Sites/Garden/Bilder");
        expect(saveAttachmentFolderSettingMock).toHaveBeenCalledWith("/Sites/Garden/media/photos");
        expect(pick.textContent).toBe("media/photos");
        expect(example.textContent).toBe("posts/on-gardens.md → media/photos/photo.png");
      });

      test("a folder outside the site leaves the row as it was and says so", async () => {
        const { pick, error, example, press } = await mountPicked();
        pickFolder.mockResolvedValue("/Users/a/Desktop");
        saveAttachmentFolderSettingMock.mockResolvedValueOnce({ status: "ok", data: { kind: "outside" } });
        await press();
        expect(pick.textContent).toBe("Bilder");
        expect(example.textContent).toBe("posts/on-gardens.md → Bilder/photo.png");
        expect(error.textContent).toBe("Choose a folder inside Garden.");
        expect(pick.getAttribute("aria-describedby")).toContain(error.id);
      });

      test("with nothing stored, choosing site-wide stores nothing until a folder is picked", async () => {
        getAttachmentFolderSettingMock.mockResolvedValue({ status: "ok", data: "" });
        const { pick, example, choose, press } = await mountPicked();
        await choose(2);
        expect(saveAttachmentFolderSettingMock).not.toHaveBeenCalled();
        expect(pick.hidden).toBe(false);
        expect(pick.textContent).toBe("Choose folder…");
        expect(example.textContent).toBe("posts/on-gardens.md → posts/photo.png");

        pickFolder.mockResolvedValue("/Sites/Garden/Bilder");
        saveAttachmentFolderSettingMock.mockResolvedValueOnce({ status: "ok", data: { kind: "stored", folder: "Bilder" } });
        await press();
        expect(pick.textContent).toBe("Bilder");
      });

      test("the button is named by the row's label and the path it shows", async () => {
        const { row, pick } = await mountPicked();
        const names = pick.getAttribute("aria-labelledby")!.split(" ").map((id) => row.querySelector(`#${id}`)?.textContent);
        expect(names).toEqual(["Asset path", "Bilder"]);
      });

      test("a cancelled dialog saves nothing", async () => {
        const { pick, error, press } = await mountPicked();
        pickFolder.mockResolvedValue(null);
        await press();
        expect(saveAttachmentFolderSettingMock).not.toHaveBeenCalled();
        expect(pick.textContent).toBe("Bilder");
        expect(error.textContent).toBe("");
      });
    });

    test("a save the backend refuses is shown, and the row goes back to what is stored", async () => {
      const { select, field, error, choose } = await mountRow();
      saveAttachmentFolderSettingMock.mockResolvedValue({
        status: "error",
        error: "attachment_folder must be a relative path",
      });
      await choose(1);
      expect(error.textContent).toContain("attachment_folder must be a relative path");
      // Nothing was stored, so the default placement is the one that is true —
      // and the reason has to survive the rollback, which puts the row back
      // into its fieldless state.
      expect(select.value).toBe("page");
      expect(field.hidden).toBe(true);
      expect(error.hidden).toBe(false);
    });

    test("the example line tracks typing and uses the open page when there is one", async () => {
      const { example, choose, type } = await mountRow({
        openPagePath: () => "/p/notes/2026/deep.md",
      });
      expect(example.textContent).toBe("notes/2026/deep.md → notes/2026/photo.png");

      await choose(1);
      expect(example.textContent).toBe("notes/2026/deep.md → notes/2026/assets/photo.png");

      // Uncommitted keystrokes preview too.
      await type("img", false);
      expect(example.textContent).toBe("notes/2026/deep.md → notes/2026/img/photo.png");

      await choose(2);
      expect(example.textContent).toBe("notes/2026/deep.md → assets/photo.png");
    });

    test("an existing './figures' value loads as the subfolder choice with its name", async () => {
      getAttachmentFolderSettingMock.mockResolvedValue({ status: "ok", data: "./figures" });
      const { select, field, example } = await mountRow();
      expect(select.value).toBe("beside");
      expect(field.value).toBe("figures");
      expect(field.hidden).toBe(false);
      expect(example.textContent).toBe("posts/on-gardens.md → posts/figures/photo.png");
    });

    test("the select is named by its visible heading, and described by the example line", async () => {
      const { row, select, field } = await mountRow();
      const heading = row.querySelector(".moss-attachments__label")!;
      expect(heading.id).toBeTruthy();
      expect(select.getAttribute("aria-labelledby")).toBe(heading.id);

      const example = row.querySelector(".moss-attachments__example")!;
      for (const el of [select, field]) {
        expect(el.getAttribute("aria-describedby")).toContain(example.id);
      }
      // Recomputed on every keystroke — a live region would read the whole
      // line out on each one.
      expect(example.hasAttribute("aria-live")).toBe(false);
    });
  });

  test("toggle change persists via save_features_toggle", async () => {
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    // Comments is the first row and starts OFF.
    const switches = container.querySelectorAll(".moss-toggle__switch");
    (switches[0] as HTMLElement).click();
    await flush();
    expect(invokeMock).toHaveBeenCalledWith("save_features_toggle", {
      folderPath: "/p",
      key: "comments",
      value: true,
    });
  });

  test("floating nav reads OFF when the site never set it, and writes the key when turned on", async () => {
    // Opt-in. The backend map omits
    // `floating_nav` for a site that has never touched it, and the row must
    // read off — a row that says "on" while no island is on screen is the bug
    // this guards, and it is the direction the default now runs.
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    const row = container.querySelector('[data-service="floating_nav"]');
    expect(row).not.toBeNull();
    const sw = row!.querySelector(".moss-toggle__switch") as HTMLElement;
    expect(sw.getAttribute("aria-checked")).toBe("false");

    sw.click();
    await flush();
    expect(invokeMock).toHaveBeenCalledWith("save_features_toggle", {
      folderPath: "/p",
      key: "floating_nav",
      value: true,
    });
  });

  test("Quote cards reads OFF when the site never set it, and writes the key when turned on", async () => {
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    const row = container.querySelector('[data-service="selection_tools"]');
    expect(row?.textContent).toContain("Quote cards");
    expect(row?.textContent).toContain("Readers select a passage to copy it or share it as a picture");
    const sw = row!.querySelector(".moss-toggle__switch") as HTMLElement;
    expect(sw.getAttribute("aria-checked")).toBe("false");

    sw.click();
    await flush();
    expect(invokeMock).toHaveBeenCalledWith("save_features_toggle", {
      folderPath: "/p",
      key: "selection_tools",
      value: true,
    });
  });

  test("the header row shows the folder's choice and saves the one picked", async () => {
    getSiteHeaderMock.mockResolvedValue({ status: "ok", data: "none" });
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    const select = container.querySelector('[data-service="header"] select') as HTMLSelectElement;
    expect(select.value).toBe("none");
    expect(Array.from(select.options).map((o) => o.value)).toEqual(["brand", "nav", "none"]);
    select.value = "nav";
    select.dispatchEvent(new Event("change"));
    await flush();
    expect(saveSiteHeaderMock).toHaveBeenCalledWith("/p", "nav");
    expect(select.value).toBe("nav");
  });

  test("a header save the backend refuses puts the stored choice back", async () => {
    saveSiteHeaderMock.mockResolvedValue({ status: "error", error: "Unknown header mode" });
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    const select = container.querySelector('[data-service="header"] select') as HTMLSelectElement;
    select.value = "none";
    select.dispatchEvent(new Event("change"));
    await flush();
    expect(select.value).toBe("brand");
  });

  test("the moss credit switch shows the folder's state and writes colophon when turned off", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_features_toggle") return Promise.resolve({ colophon: true });
      return Promise.resolve(undefined);
    });
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    const sw = container.querySelector('[data-service="colophon"] .moss-toggle__switch') as HTMLElement;
    expect(sw.getAttribute("aria-checked")).toBe("true");
    sw.click();
    await flush();
    expect(invokeMock).toHaveBeenCalledWith("save_features_toggle", { folderPath: "/p", key: "colophon", value: false });
  });

  test("failed save snaps the switch back to the stored state", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_features_toggle")
        return Promise.resolve({ comments: false, rss_footer: false });
      if (cmd === "save_features_toggle") return Promise.reject(new Error("disk full"));
      return Promise.resolve(undefined);
    });
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    const switches = container.querySelectorAll(".moss-toggle__switch");
    (switches[0] as HTMLElement).click(); // Comments OFF → ON, save rejects
    await flush();
    // Row re-rendered from the reverted state: Comments switch is OFF again.
    const after = container.querySelectorAll(".moss-toggle__switch");
    expect(after[0].classList.contains("active")).toBe(false);
    expect(after[0].getAttribute("aria-checked")).toBe("false");
  });

  test("the comments helper line is hidden while comments are disabled", async () => {
    // The enabled case is covered by "healthy state renders no sync row at
    // all — helper only" below.
    const section = new ServicesSection({ projectPath: "/p" });
    await section.mount(container);
    expect(container.querySelector(".moss-services-row__helper")).toBeNull();
  });

  // ── Quiet comment-sync status: failure-only line + Retry ───────────────────

  describe("comment-sync status (failure-only)", () => {
    const DAY = 86_400;
    const nowSec = () => Date.now() / 1000;

    function syncState(state: {
      last_success_at?: number | null;
      last_error?: { kind: "offline" | "server" | "internal"; detail: string } | null;
    }) {
      getCommentSyncStateMock.mockResolvedValue({
        last_success_at: state.last_success_at ?? null,
        last_attempt_at: nowSec(),
        last_error: state.last_error ?? null,
      });
    }

    /** Set up a section with comments enabled and return it mounted. */
    async function mountWithCommentsOn(projectPath = "/proj") {
      invokeMock.mockImplementation((cmd: string) => {
        if (cmd === "get_features_toggle")
          return Promise.resolve({ comments: true, rss_footer: false });
        return Promise.resolve(undefined);
      });
      const section = new ServicesSection({ projectPath });
      await section.mount(container);
      await flush(); // allow subscription + state fetch to resolve
      return section;
    }

    function fireCommentSyncCompleted() {
      fireMossEvent({
        kind: "BackgroundProgress",
        payload: { task: "comment-sync", message: "", current: 1, total: 1, completed: true, advisories: [] },
      });
    }

    test("healthy state renders no sync row at all — helper only", async () => {
      await mountWithCommentsOn();
      expect(container.textContent).toContain("hover any comment to hide it");
      expect(container.querySelector(".moss-services-row__sync")).toBeNull();
      expect(container.textContent).not.toContain("Retry");
    });

    test("failure with prior success: 'Last synced {time} — {reason}.' + Retry", async () => {
      syncState({
        last_success_at: nowSec() - 2 * DAY,
        last_error: { kind: "offline", detail: "comment server unreachable: dns" },
      });
      await mountWithCommentsOn();
      const row = container.querySelector(".moss-services-row__sync");
      expect(row).not.toBeNull();
      const statusEl = row!.querySelector(".moss-services-row__sync-status")!;
      expect(statusEl.textContent).toBe("Last synced 2d ago — no internet connection.");
      const retryBtn = row!.querySelector("button")!;
      expect(retryBtn.textContent).toBe("Retry");
      expect(retryBtn.classList.contains("moss-link--subtle")).toBe(true);
      // The visible text names the control; a duplicate aria-label is noise.
      expect(retryBtn.hasAttribute("aria-label")).toBe(false);
      // Raw transport detail never reaches the UI.
      expect(container.textContent).not.toContain("dns");
    });

    test("failure with no prior success: never-synced wording, server reason", async () => {
      syncState({ last_error: { kind: "server", detail: "HTTP 500" } });
      await mountWithCommentsOn();
      const statusEl = container.querySelector(".moss-services-row__sync-status")!;
      expect(statusEl.textContent).toBe(
        "Comments haven't synced yet — comment server unreachable."
      );
    });

    test("internal failures render cause-neutral copy, not a network/server blame", async () => {
      // Corrupt local archive (iCloud-dataless etc.) classifies as internal —
      // "comment server unreachable" would misdirect the user.
      syncState({ last_error: { kind: "internal", detail: "not overwriting local archive" } });
      await mountWithCommentsOn();
      const statusEl = container.querySelector(".moss-services-row__sync-status")!;
      expect(statusEl.textContent).toBe(
        "Comments haven't synced yet — a problem with comment data."
      );
    });

    test("healthy completion events do not rebuild the row (no focus churn)", async () => {
      await mountWithCommentsOn(); // healthy default
      const rowBefore = container.querySelectorAll(".moss-services-row")[0];
      fireCommentSyncCompleted();
      await flush();
      // Same node by identity: comment sync completes after every build, and
      // a healthy→healthy rebuild would drop keyboard focus for no visible
      // change.
      expect(container.querySelectorAll(".moss-services-row")[0]).toBe(rowBefore);
    });

    test("save-failure revert lands on the live row even when a sync event replaced it mid-save", async () => {
      // Interleaving hazard: onChange captures `row`, suspends on the save
      // await; a sync-completion event replaces the row meanwhile; the
      // continuation must then target the LIVE row (data-service lookup), not
      // silently replaceWith() on the detached capture.
      syncState({ last_error: { kind: "offline", detail: "x" } });
      await mountWithCommentsOn();
      let rejectSave!: (e: Error) => void;
      invokeMock.mockImplementation((cmd: string) => {
        if (cmd === "get_features_toggle")
          return Promise.resolve({ comments: true, rss_footer: false });
        if (cmd === "save_features_toggle")
          return new Promise((_, rej) => { rejectSave = rej; });
        return Promise.resolve(undefined);
      });

      // Click comments OFF — onChange sets the optimistic value and suspends.
      const switches = container.querySelectorAll(".moss-toggle__switch");
      (switches[0] as HTMLElement).click();
      // While suspended, a completion event rebuilds the row (comments now
      // optimistically OFF → no sync line).
      fireCommentSyncCompleted();
      await flush();
      expect(container.querySelector(".moss-services-row__sync")).toBeNull();

      // Save fails → toggle state reverts to ON; the revert must be visible
      // even though onChange's captured row is detached.
      rejectSave(new Error("disk full"));
      await flush();
      const after = container.querySelectorAll(".moss-toggle__switch");
      expect(after[0].classList.contains("active")).toBe(true);
      expect(container.querySelector(".moss-services-row__sync")).not.toBeNull();
    });

    test("completed sync event refetches state; recovery removes the line", async () => {
      syncState({ last_error: { kind: "offline", detail: "x" } });
      await mountWithCommentsOn();
      expect(container.querySelector(".moss-services-row__sync")).not.toBeNull();

      // Backend now reports success — the event is a pure change signal.
      syncState({ last_success_at: nowSec(), last_error: null });
      fireCommentSyncCompleted();
      await flush();
      expect(container.querySelector(".moss-services-row__sync")).toBeNull();
      // Toggle + helper survive the row rebuild.
      expect(container.textContent).toContain("hover any comment to hide it");
      expect(container.querySelectorAll(".moss-toggle").length).toBe(SERVICES.length);
    });

    test("completed sync event surfaces a fresh failure", async () => {
      await mountWithCommentsOn();
      expect(container.querySelector(".moss-services-row__sync")).toBeNull();

      syncState({ last_error: { kind: "offline", detail: "x" } });
      fireCommentSyncCompleted();
      await flush();
      const statusEl = container.querySelector(".moss-services-row__sync-status")!;
      expect(statusEl.textContent).toBe(
        "Comments haven't synced yet — no internet connection."
      );
    });

    test("only a completed comment-sync event refetches", async () => {
      await mountWithCommentsOn();
      const callsAfterMount = getCommentSyncStateMock.mock.calls.length;
      // In-progress comment-sync, and another task's completion.
      fireMossEvent({
        kind: "BackgroundProgress",
        payload: { task: "comment-sync", message: "syncing…", current: 0, total: 1, completed: false, advisories: [] },
      });
      fireMossEvent({
        kind: "BackgroundProgress",
        payload: { task: "images", message: "", current: 1, total: 1, completed: true, advisories: [] },
      });
      await flush();
      expect(getCommentSyncStateMock.mock.calls.length).toBe(callsAfterMount);
    });

    test("sync row is absent when comments are disabled even while failing", async () => {
      syncState({ last_error: { kind: "offline", detail: "x" } });
      // comments: false (default beforeEach toggles)
      const section = new ServicesSection({ projectPath: "/proj" });
      await section.mount(container);
      await flush();
      expect(container.querySelector(".moss-services-row__sync")).toBeNull();
    });

    // ── Retry: instant feedback
    //
    // The status line is the in-progress surface. These pin the three
    // obligations at this call site: paint before the work, tell the user when
    // it fails, and release the guard so a retry is possible.

    const statusText = () =>
      container.querySelector(".moss-services-row__sync-status")?.textContent ?? null;
    const retryButton = () =>
      container.querySelector(".moss-services-row__sync button") as HTMLButtonElement;

    /**
     * Mount a failing comments row and return its Retry button. Each call gets
     * its own project path: runAction's re-entrancy guard is keyed on it and
     * lives in module state, so a shared path would leak a held guard from one
     * test into the next.
     */
    let projectSeq = 0;
    let projectPath = "/proj";
    async function mountFailing() {
      projectPath = `/proj${++projectSeq}`;
      syncState({
        last_success_at: nowSec() - 2 * DAY,
        last_error: { kind: "offline", detail: "x" },
      });
      await mountWithCommentsOn(projectPath);
      return retryButton();
    }

    test("Retry says it is syncing in the click's own frame, before the command resolves", async () => {
      let resolveTrigger!: (v: unknown) => void;
      triggerCommentSyncMock.mockReturnValue(new Promise((r) => { resolveTrigger = r; }));
      const retryBtn = await mountFailing();

      retryBtn.click();
      // No await: the paint must already have happened.
      expect(statusText()).toBe("Syncing comments…");
      expect(retryBtn.getAttribute("aria-busy")).toBe("true");
      // Never the `disabled` property — that would unfocus a focused control.
      expect(retryBtn.disabled).toBe(false);
      expect(triggerCommentSyncMock).toHaveBeenCalledWith(projectPath);

      resolveTrigger({ status: "ok", data: null });
    });

    test("the syncing line stays up until the sync itself finishes, not just the spawn", async () => {
      const retryBtn = await mountFailing();
      retryBtn.click();
      await flush();
      // trigger_comment_sync returns as soon as the worker is spawned; going
      // back to the stale failure here is what a dead button looks like.
      expect(statusText()).toBe("Syncing comments…");

      // Completion event = the sync really finished, and it worked.
      syncState({ last_success_at: nowSec(), last_error: null });
      fireCommentSyncCompleted();
      await flush();
      expect(container.querySelector(".moss-services-row__sync")).toBeNull();
      expect(showToastMock).not.toHaveBeenCalled();
    });

    test("a repeat click while syncing does not spawn a second sync", async () => {
      const retryBtn = await mountFailing();
      retryBtn.click();
      await flush();
      retryBtn.click();
      await flush();
      expect(triggerCommentSyncMock).toHaveBeenCalledTimes(1);
      // The repeat click still registers rather than doing nothing visible.
      expect(statusText()).toBe("Syncing comments…");
      expect(retryBtn.getAttribute("aria-busy")).toBe("true");
    });

    test("a config the backend cannot read is reported, and Retry works again", async () => {
      triggerCommentSyncMock.mockResolvedValue({ status: "error", error: "bad config" });
      const retryBtn = await mountFailing();
      retryBtn.click();
      await flush();

      expect(showToastMock).toHaveBeenCalledWith(
        expect.objectContaining({
          what: "Couldn't sync comments: bad config",
          severity: "NeedsAction",
        })
      );
      // Terminal UI state: the line is back and the button is live again.
      expect(statusText()).toBe("Last synced 2d ago — no internet connection.");
      expect(retryBtn.hasAttribute("aria-busy")).toBe(false);

      triggerCommentSyncMock.mockResolvedValue({ status: "ok", data: null });
      retryBtn.click();
      await flush();
      expect(triggerCommentSyncMock).toHaveBeenCalledTimes(2);
    });

    test("a sync that finishes still broken says so in words", async () => {
      // Without this the row is merely re-rendered with the same sentence, and
      // the click looks like it did nothing at all.
      const retryBtn = await mountFailing();
      retryBtn.click();
      await flush();

      syncState({ last_error: { kind: "server", detail: "HTTP 500" } });
      fireCommentSyncCompleted();
      await flush();
      expect(showToastMock).toHaveBeenCalledWith(
        expect.objectContaining({
          what: "Couldn't sync comments: comment server unreachable",
          severity: "NeedsAction",
        })
      );
      // Raw transport detail never reaches the user.
      expect(showToastMock.mock.calls[0][0].what).not.toContain("500");
    });

    // ── The mirror-image lie: asserting a failure that never happened ────────
    //
    // Retry only exists BECAUSE the last sync failed, so `last_error` is always
    // populated. Any path that ends the wait without a fresh refetch must say
    // "released, outcome unknown" — settling it as "completed" makes the retry
    // read that stale error and toast a failure while the sync is still
    // running and about to succeed.

    test("closing Settings mid-retry claims nothing — the sync is still running", async () => {
      projectPath = `/proj${++projectSeq}`;
      syncState({
        last_success_at: nowSec() - 2 * DAY,
        last_error: { kind: "server", detail: "HTTP 500" },
      });
      const section = await mountWithCommentsOn(projectPath);
      retryButton().click();
      await flush();
      expect(statusText()).toBe("Syncing comments…");

      // The user closes Settings. unmount() does no IPC, so nothing here knows
      // how the sync turned out.
      section.unmount();
      await flush();
      expect(showToastMock).not.toHaveBeenCalled();
    });

    test("a completion whose refetch fails claims nothing either", async () => {
      const retryBtn = await mountFailing();
      retryBtn.click();
      await flush();

      // Completion arrives, but the state read fails — `commentSyncState` still
      // holds the OLD failure, which is not this sync's verdict.
      getCommentSyncStateMock.mockRejectedValueOnce(new Error("ipc down"));
      fireCommentSyncCompleted();
      await flush();
      expect(showToastMock).not.toHaveBeenCalled();
      // Terminal state: previous line back, button live again.
      expect(statusText()).toBe("Last synced 2d ago — no internet connection.");
      expect(retryBtn.hasAttribute("aria-busy")).toBe(false);
    });

    test("a sync that outruns the timeout says it is still going, not nothing", async () => {
      const retryBtn = await mountFailing();
      vi.useFakeTimers();
      try {
        retryBtn.click();
        await vi.advanceTimersByTimeAsync(61_000);
        // Restoring the identical old failure line after a minute of spinner is
        // a dead click, just a slower one.
        expect(statusText()).toBe(
          "Still syncing in the background — this one is taking longer than usual."
        );
        expect(showToastMock).not.toHaveBeenCalled();
        expect(retryBtn.hasAttribute("aria-busy")).toBe(false);
      } finally {
        vi.useRealTimers();
      }
    });

    test("toggling comments OFF removes the failure line; back ON restores it", async () => {
      // Regression guard: after toggle-OFF, a comment-sync event
      // must not resurrect status text via a stale detached node.
      syncState({ last_error: { kind: "offline", detail: "x" } });
      await mountWithCommentsOn();
      expect(container.querySelector(".moss-services-row__sync")).not.toBeNull();

      // Toggle comments OFF (the first switch).
      const switchesOff = container.querySelectorAll(".moss-toggle__switch");
      (switchesOff[0] as HTMLElement).click();
      await flush();
      expect(container.querySelector(".moss-services-row__sync")).toBeNull();

      expect(() => fireCommentSyncCompleted()).not.toThrow();
      await flush();
      expect(container.querySelector(".moss-services-row__sync-status")).toBeNull();
      expect(container.textContent).not.toContain("Last synced");

      // Toggle back ON — still failing, so the line returns.
      const switchesOn = container.querySelectorAll(".moss-toggle__switch");
      (switchesOn[0] as HTMLElement).click();
      await flush();
      expect(container.querySelector(".moss-services-row__sync")).not.toBeNull();
    });

    test("unmount tears down the event subscription", async () => {
      const section = await mountWithCommentsOn();
      section.unmount();
      const callsAfterUnmount = getCommentSyncStateMock.mock.calls.length;
      expect(() => fireCommentSyncCompleted()).not.toThrow();
      await flush();
      expect(getCommentSyncStateMock.mock.calls.length).toBe(callsAfterUnmount);
    });
  });
});
