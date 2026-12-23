// FullWindowScreen: the one full-window surface every state of the preview window renders
// through. This file also covers the unavailable screen, the welcome overlay and the
// threshold `checking` mode through that surface.
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { FullWindowScreen, buildOverdueAdvisoryReason } from "@symbiosis-lab/moss-ui/ui/preview/screen/surface";
import { UI_STRINGS } from "@symbiosis-lab/moss-ui/ui/i18n/ui-strings";

describe("FullWindowScreen", () => {
  let container: HTMLElement;
  let revealFolder: ReturnType<typeof vi.fn>;
  let chooseFolder: ReturnType<typeof vi.fn>;
  let cancelChecking: ReturnType<typeof vi.fn>;
  let surface: FullWindowScreen;

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    revealFolder = vi.fn();
    chooseFolder = vi.fn();
    cancelChecking = vi.fn();
    surface = new FullWindowScreen({ revealFolder, chooseFolder, cancelChecking });
  });

  afterEach(() => {
    surface.drop();
    container.remove();
    document.body.classList.remove("home-gate-active");
  });

  describe("starting", () => {
    // The first frame of every launch is this screen, written out in
    // index.html so it paints before any script, and the app then renders the
    // same state over it. Any difference between the two is a visible jump in
    // the first second.
    const shipped = readFileSync(resolve(__dirname, "../../../index.html"), "utf8");
    const markup = (root: ParentNode) =>
      root.querySelector(".moss-waiting-screen")!.outerHTML.replace(/>\s+</g, "><").trim();

    it("index.html's static first frame is the rendered starting screen", () => {
      const page = new DOMParser().parseFromString(shipped, "text/html");
      surface.show(container, { kind: "starting" });
      expect(markup(page.getElementById("moss-preview-overlay")!)).toBe(markup(container));
    });

    it("the static frame's title is translated by the string table's own entry", () => {
      // vite.config.js replaces this placeholder with every locale's value.
      expect(shipped).toContain("/*moss:starting-titles*/ {}");
      expect(shipped).toContain(`data-title>${UI_STRINGS.en["preview.starting_title"]}</p>`);
    });
  });

  describe("unreachable", () => {
    it("shows a full-window screen with both ways out wired", () => {
      surface.show(container, { kind: "unreachable" });

      expect(container.querySelector("[data-folder-unavailable]")).not.toBeNull();
      // The title says what is wrong; the hint says moss keeps checking.
      expect(container.textContent).toContain("moss can’t reach this folder");
      // The body marker is what hides the right control column — a publish
      // pill clickable over this screen would offer to ship a site moss
      // cannot see.
      expect(document.body.classList.contains("home-gate-active")).toBe(true);

      container
        .querySelector<HTMLButtonElement>("#moss-waiting-reveal-folder")!
        .click();
      container
        .querySelector<HTMLButtonElement>("#moss-waiting-choose-folder")!
        .click();
      expect(revealFolder).toHaveBeenCalledTimes(1);
      expect(chooseFolder).toHaveBeenCalledTimes(1);
    });

    it("re-showing while up is a no-op (the sweep would repaint nothing)", () => {
      surface.show(container, { kind: "unreachable" });
      const screen = container.querySelector(".moss-waiting-screen");
      surface.show(container, { kind: "unreachable" });
      expect(container.querySelector(".moss-waiting-screen")).toBe(screen);
    });

    it("drop takes the body marker down with the screen", () => {
      surface.show(container, { kind: "unreachable" });
      surface.drop();
      expect(document.body.classList.contains("home-gate-active")).toBe(false);
    });

  });

  // `drop()` no longer clears `container`'s own markup/`visible` class — with
  // every reason now sharing ONE surface instance (`PreviewManager.waitingScreen`),
  // that cleanup is the caller's job (`hideOverlay`/`showOverlay` in
  // preview-manager.ts, which always calls `dropWaitingScreen()` immediately
  // before writing over the overlay). `drop()` only owns what IT started:
  // the alignment observer, the escape timer and the shared body marker.
  // The blueprint grid is the overlay's — see screen/shell.ts.
  it("drop leaves the container's own markup alone (the caller's job)", () => {
    surface.show(container, { kind: "unreachable" });
    surface.drop();
    expect(container.querySelector("[data-folder-unavailable]")).not.toBeNull();
  });

  describe("building", () => {
    it("shows the stage label with no buttons wired", () => {
      surface.show(container, { kind: "building", stageText: "Compiling…" });
      expect(container.textContent).toContain("Compiling…");
      expect(container.querySelector("#moss-waiting-reveal-folder")).toBeNull();
    });

    it("says what it is doing when no stage is known yet", () => {
      // The same sentence the cloud wait's second phase uses, because it is the
      // same wait, so the screen names what it is doing, not only its title.
      surface.show(container, { kind: "building", stageText: "" });
      expect(container.textContent).toContain("Building your site");
    });

    it("moves the stage sentence in place rather than rebuilding the screen", () => {
      // The stage label changes on nearly every progress event. A re-render
      // per change would restart the crossing glow and recreate the live region,
      // so the stage sentence is moved in place.
      surface.show(container, { kind: "building", stageText: "Formatting your writing… (1 / 9)" });
      const screen = container.querySelector(".moss-waiting-screen");
      const line = container.querySelector("[data-meta]");

      surface.show(container, { kind: "building", stageText: "Generating pages… (3 / 9)" });

      expect(container.querySelector(".moss-waiting-screen")).toBe(screen);
      expect(container.querySelector("[data-meta]")).toBe(line);
      expect(line!.textContent).toContain("Generating pages… (3 / 9)");
    });
  });

  // The consolidation's load-bearing claim: a build wait and a cloud wait are
  // the same screen. The meter is the lit run of the screen's grid line, so a
  // wait without one shows no line at all — which is exactly how "Building your site" ended up looking like a
  // different design from "Preparing your site".
  describe("one vocabulary", () => {
    const waits = [
      { kind: "downloading", downloaded: 2, total: 9 },
      { kind: "building", stageText: "Compiling…" },
      { kind: "page-pending", stageText: "" },
      { kind: "opening" },
      { kind: "checking" },
    ] as const;

    it.each(waits.map((c) => [c.kind, c] as const))(
      "%s draws a meter on the grid and a glow crossing it",
      (_kind, content) => {
        surface.show(container, content);
        expect(container.querySelector(".moss-waiting-screen__meter")).not.toBeNull();
        expect(container.querySelector("[data-crossing]")).not.toBeNull();
      },
    );

    it.each([
      ["unreachable", { kind: "unreachable" } as const],
      ["failed", { kind: "failed", folderName: "my-blog", detail: "Failed to build: boom" } as const],
      ["stalled", { kind: "stalled", downloaded: 2, total: 9 } as const],
    ])("%s shows no glow — nothing is arriving", (_kind, content) => {
      surface.show(container, content);
      expect(container.querySelector("[data-crossing]")).toBeNull();
    });

    it("a verdict draws no meter — there is nothing to measure", () => {
      surface.show(container, { kind: "unreachable" });
      expect(container.querySelector(".moss-waiting-screen__meter")).toBeNull();
      // …but the stack still has something to snap to the grid.
      expect(container.querySelector("[data-title]")).not.toBeNull();
    });

    it("the cloud's phase-1 → phase-2 crossing is new markup, not a new value", () => {
      // The last file landing turns a determinate meter indeterminate and
      // changes what the sentence means. Moving it in place would hold
      // "4 of 4 downloaded" up while the build blocks would be dishonest, and the
      // screen is built to be honest about that.
      surface.show(container, { kind: "downloading", downloaded: 1, total: 4 });
      const meter = container.querySelector(".moss-waiting-screen__meter")!;
      expect(meter.hasAttribute("role")).toBe(true);

      surface.show(container, { kind: "downloading", downloaded: 4, total: 4 });

      const after = container.querySelector(".moss-waiting-screen__meter")!;
      expect(after).not.toBe(meter);
      expect(after.hasAttribute("role")).toBe(false);
      expect(container.textContent).toContain("Building your site");
    });

    it("the build wait draws the indeterminate meter, never a full bar", () => {
      // A determinate bar during a build would invent a fraction moss does
      // not have; a full one would read as "done" — the claim the gate is
      // contradicting.
      surface.show(container, { kind: "building", stageText: "Compiling…" });
      const meter = container.querySelector(".moss-waiting-screen__meter")!;
      expect(meter.getAttribute("data-mode")).toBe("unknown");
      expect(meter.hasAttribute("role")).toBe(false);
    });
  });

  describe("page-pending", () => {
    it("names the page, not the site, and says the wait ends with the build", () => {
      surface.show(container, { kind: "page-pending", stageText: "" });
      expect(container.querySelector(".moss-waiting-screen")).not.toBeNull();
      expect(container.textContent).toContain("Preparing this page");
      expect(container.textContent).toContain("as soon as moss finishes building");
    });

    it("offers a working retry in the stalled page area while preserving the chrome", () => {
      const retryPage = vi.fn();
      const stalled = new FullWindowScreen({ revealFolder, chooseFolder, retryPage });
      stalled.show(container, { kind: "page-pending", stageText: "", stalled: true });
      expect(container.textContent).toContain("taking longer than expected");
      (container.querySelector("#moss-waiting-retry-page") as HTMLButtonElement).click();
      expect(retryPage).toHaveBeenCalledOnce();
      expect(document.body.classList.contains("home-gate-active")).toBe(false);
      stalled.drop();
    });

    it("carries the build stage when one is known — the corner panel is silent", () => {
      surface.show(container, { kind: "page-pending", stageText: "Generating pages… (3 / 9)" });
      expect(container.textContent).toContain("Generating pages… (3 / 9)");
    });

    it("leaves the whole window's chrome alone — both markers, not one", () => {
      // The one reason that opts out: it is up for a couple of seconds while a
      // single page builds, and flashing the chrome out and back would trade
      // one flash for another. Both markers, because they are one claim
      // wearing two class names — the container's undoes the chrome inset (it
      // is what covers the titlebar), <body>'s removes the right control
      // column. Half-applied, this screen blanked the nav pill, back/forward
      // and Edit while leaving the publish pill live.
      container.classList.add("home-gate-active");
      surface.show(container, { kind: "page-pending", stageText: "" });
      expect(document.body.classList.contains("home-gate-active")).toBe(false);
      expect(container.classList.contains("home-gate-active")).toBe(false);
    });

    it("hands the chrome back when another screen replaces it", () => {
      // `ownsWindow` is per-state, and page-pending is the only one that opts
      // out — so the marker has to come back the moment a state that does own
      // the window is drawn over it, not merely be absent from this one.
      surface.show(container, { kind: "page-pending", stageText: "" });
      surface.show(container, { kind: "building", stageText: "" });
      expect(document.body.classList.contains("home-gate-active")).toBe(true);
      expect(container.classList.contains("home-gate-active")).toBe(true);
    });
  });

  it("opening shows the base screen with nothing more to say", () => {
    surface.show(container, { kind: "opening" });
    expect(container.querySelector(".moss-waiting-screen")).not.toBeNull();
  });

  describe("failed", () => {
    // A failure stays in the same window, with why, Try again and Send logs.
    it("names the site, says why, and wires its three ways on", () => {
      const retryOpen = vi.fn();
      const sendLogs = vi.fn();
      surface = new FullWindowScreen({ revealFolder, chooseFolder, retryOpen, sendLogs });
      surface.show(container, { kind: "failed", folderName: "my-blog", detail: "Failed to build: boom" });

      expect(container.querySelector("[data-title]")!.textContent).toBe("moss could not open my-blog");
      // A sentence a person can act on; the program's words fold under Details.
      expect(container.querySelector(".moss-waiting-screen__hint")!.textContent).toContain("The build stopped before the site was ready.");
      const details = container.querySelector("details")!;
      expect(details.open).toBe(false);
      expect(details.querySelector("summary")!.textContent).toBe("Details");
      expect(details.querySelector("p")!.textContent).toBe("Failed to build: boom");
      const labels = [...container.querySelectorAll("button")].map((b) => b.textContent);
      expect(labels).toEqual(["Try again", "Send logs", "Choose a different folder"]);
      container.querySelector<HTMLButtonElement>("#moss-waiting-retry-open")!.click();
      container.querySelector<HTMLButtonElement>("#moss-waiting-send-logs")!.click();
      container.querySelector<HTMLButtonElement>("#moss-waiting-choose-folder")!.click();
      expect(retryOpen).toHaveBeenCalledOnce();
      expect(sendLogs).toHaveBeenCalledOnce();
      expect(chooseFolder).toHaveBeenCalledOnce();
    });
  });

  describe("checking", () => {
    it("holds the escape back, then reveals it without a re-render", () => {
      vi.useFakeTimers();
      try {
        surface.show(container, { kind: "checking" });
        const escape = container.querySelector("[data-checking-escape]")!;
        expect(escape.hasAttribute("hidden")).toBe(true);

        vi.advanceTimersByTime(10_000);

        expect(escape.hasAttribute("hidden")).toBe(false);
        expect(container.querySelector("[data-checking-escape]")).toBe(escape);
      } finally {
        vi.useRealTimers();
      }
    });

    it("answers the parked question rather than just opening a picker", () => {
      // The backend is awaiting a decision for this walk. Wiring the escape to
      // `chooseFolder` would open a picker and leave the guard hanging.
      surface.show(container, { kind: "checking" });
      container.querySelector<HTMLButtonElement>("#moss-waiting-choose-folder")!.click();

      expect(cancelChecking).toHaveBeenCalled();
      expect(chooseFolder).not.toHaveBeenCalled();
    });
  });

  // The wait/loading screen names the folder it is opening
  // The title
  // says which folder, a quiet line under it says where. `folderName` is
  // threaded from Rust's `VaultRoot::name()` (`describe_vault_location`);
  // this screen never re-derives it.
  describe("naming the folder", () => {
    it.each([
      ["opening", { kind: "opening", folderName: "潮汐" } as const, "Opening 潮汐"],
      ["downloading", { kind: "downloading", downloaded: 1, total: 4, folderName: "潮汐" } as const, "Opening 潮汐"],
      ["building", { kind: "building", stageText: "", folderName: "潮汐" } as const, "Building 潮汐"],
    ])("%s titles itself with the folder name", (_kind, content, expectedTitle) => {
      surface.show(container, content);
      expect(container.querySelector("[data-title]")!.textContent).toBe(expectedTitle);
    });

    it.each([
      ["opening", { kind: "opening" } as const],
      ["downloading", { kind: "downloading", downloaded: 1, total: 4 } as const],
      ["checking", { kind: "checking" } as const],
      ["building", { kind: "building", stageText: "" } as const],
    ])("%s falls back to the generic title when no name has arrived yet", (_kind, content) => {
      surface.show(container, content);
      const title = container.querySelector("[data-title]")!.textContent;
      expect(title).not.toBe("");
      expect(title).not.toContain("undefined");
      expect(container.querySelector("[data-location]")).toBeNull();
    });

    it("stalled and unreachable never grow a name-based title (they already own their own)", () => {
      surface.show(container, { kind: "unreachable" });
      expect(container.querySelector("[data-title]")!.textContent).toBe("moss can’t reach this folder");
      surface.show(container, { kind: "stalled", downloaded: 1, total: 4 });
      expect(container.querySelector("[data-title]")!.textContent).toBe("Files aren't arriving.");
    });

    it("renders the location line with the parent path, once, with no tooltip repeating it", () => {
      surface.show(container, {
        kind: "opening",
        folderName: "blog",
        parentDisplay: "~/Documents/Sites",
      });
      const text = container.querySelector<HTMLElement>(".moss-waiting-screen__location-text")!;
      expect(text.textContent).toBe("~/Documents/Sites");
      expect(text.hasAttribute("data-tooltip")).toBe(false);
      expect(text.hasAttribute("title")).toBe(false);
    });

    it("reads a detected cloud provider as a friendly location, not the raw path", () => {
      surface.show(container, {
        kind: "opening",
        folderName: "Obsidian Vault",
        parentDisplay: "~/Library/Mobile Documents/iCloud~md~obsidian/Documents",
        cloudProviderLabel: "iCloud Drive",
      });
      const text = container.querySelector(".moss-waiting-screen__location-text")!;
      expect(text.textContent).toBe("iCloud Drive › Obsidian Vault");
    });

    it("names Finder on macOS and a plain folder elsewhere on the reveal button", () => {
      const cases: Array<[string, string]> = [
        ["Win32", "Show in folder"],
        ["Linux aarch64", "Show in folder"],
        ["MacIntel", "Reveal in Finder"],
      ];
      try {
        for (const [platform, label] of cases) {
          Object.defineProperty(navigator, "platform", { value: platform, configurable: true });
          surface.show(container, { kind: "opening", folderName: "blog", parentDisplay: "~/Sites" });
          expect(container.querySelector("#moss-waiting-reveal-folder")!.textContent).toBe(label);
          surface.drop();
        }
      } finally {
        delete (navigator as { platform?: string }).platform;
      }
    });

    it("offers to reveal the folder next to the location line", () => {
      surface.show(container, { kind: "opening", folderName: "blog", parentDisplay: "~/Sites" });
      const button = container.querySelector<HTMLButtonElement>(
        ".moss-waiting-screen__location #moss-waiting-reveal-folder",
      );
      expect(button).not.toBeNull();
      button!.click();
      expect(revealFolder).toHaveBeenCalledTimes(1);
    });

    it("never duplicates the reveal button on stalled (which already has one)", () => {
      surface.show(container, {
        kind: "stalled",
        downloaded: 1,
        total: 4,
        // Even if a caller mistakenly attached location fields, stalled's
        // spec does not read them — no second #moss-waiting-reveal-folder.
      } as const);
      expect(container.querySelectorAll("#moss-waiting-reveal-folder")).toHaveLength(1);
    });
  });


  // Lives beside the screen it is NOT: the sweep's other verdict (a build past
  // its 300s watchdog) is an advisory, never a window grab.
  describe("buildOverdueAdvisoryReason", () => {
    it("carries the head/detail delimiter groupNotices splits on", () => {
      const reason = buildOverdueAdvisoryReason();
      expect(reason).toContain(" — ");
      expect(reason.split(" — ")[0].length).toBeGreaterThan(0);
    });
  });
});
