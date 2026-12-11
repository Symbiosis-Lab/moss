import { describe, it, expect, vi, beforeEach } from "vitest";
import type { CarriedPlugin, FolderTrust } from "../../../bindings";

const { getFolderTrust, setFolderTrust } = vi.hoisted(() => ({
  getFolderTrust: vi.fn(),
  setFolderTrust: vi.fn(),
}));
vi.mock("../../../bindings", () => ({ commands: { getFolderTrust, setFolderTrust } }));

const { showToast } = vi.hoisted(() => ({ showToast: vi.fn() }));
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", () => ({ showToast }));

import { mossConfirm } from "@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert";
import {
  applyPublishWait,
  askAtOpen,
  askTrustFromPreview,
  initFolderTrust,
  publishWaitClick,
  resetFolderTrust,
  trustBeforeInstall,
  trustRow,
} from "../folder-trust";

const plugin = (id: string, display_name: string, over: Partial<CarriedPlugin> = {}): CarriedPlugin => ({
  id,
  display_name,
  deploys: false,
  waiting: true,
  ...over,
});
const substack = plugin("substack", "Substack");
const host = plugin("host", "Host", { deploys: true });

const title = () => document.querySelector(".moss-modal-title")?.textContent ?? null;
const body = () => document.querySelector(".moss-modal-body")?.textContent ?? null;
const press = (action: "confirm" | "cancel") =>
  document.querySelector<HTMLButtonElement>(`.moss-modal-actions [data-action="${action}"]`)!.click();
const chip = () => document.getElementById("moss-plugins-chip")!;

/** The backend after an answer: the folder's plugins run when it is trusted. */
function backendAnswers(plugins: CarriedPlugin[]): void {
  setFolderTrust.mockImplementation(async (trusted: boolean) => {
    getFolderTrust.mockResolvedValue({
      status: "ok",
      data: { answer: trusted, plugins: plugins.map((p) => ({ ...p, waiting: !trusted })) } satisfies FolderTrust,
    });
    return { status: "ok", data: null };
  });
}

beforeEach(() => {
  document.body.innerHTML = `<button id="moss-plugins-chip" hidden></button>`;
  getFolderTrust.mockReset();
  setFolderTrust.mockReset();
  showToast.mockReset();
  initFolderTrust(() => "/Users/a/Sites/潮汐");
  resetFolderTrust();
});

describe("the question at first open", () => {
  it("asks once, names the folder and its plugins, and Trust runs them with no further question", async () => {
    backendAnswers([substack, host]);
    askAtOpen({ answer: null, plugins: [substack, host] });
    expect(title()).toBe("Trust “潮汐”?");
    expect(body()).toBe("Its plugins run code on this computer: Substack and Host.");
    expect(chip().hidden).toBe(true);

    press("confirm");
    await vi.waitFor(() => expect(setFolderTrust).toHaveBeenCalledWith(true));
    await vi.waitFor(() => expect(getFolderTrust).toHaveBeenCalled());
    expect(chip().hidden).toBe(true);
    expect(title()).toBeNull();
    const button = document.createElement("button");
    expect(applyPublishWait(button, false)).toBe(false);
  });

  it("Open without plugins records the answer, so it is not asked again, and the chip asks it", async () => {
    backendAnswers([substack]);
    askAtOpen({ answer: null, plugins: [substack] });
    press("cancel");
    await vi.waitFor(() => expect(setFolderTrust).toHaveBeenCalledWith(false));
    await vi.waitFor(() => expect(chip().hidden).toBe(false));
    expect(chip().textContent).toBe("Plugins off");
    expect(chip().dataset.tooltip).toBe("Off until you trust this folder");

    askAtOpen({ answer: false, plugins: [substack] });
    expect(title()).toBeNull();

    chip().click();
    expect(title()).toBe("Trust “潮汐”?");
    press("cancel");
    await Promise.resolve();
    expect(setFolderTrust).toHaveBeenCalledTimes(1);
  });

  it("leaves the folder unasked, not answered no, while another question holds the screen", async () => {
    backendAnswers([substack]);
    const other = mossConfirm("Replace the footer?", { confirmLabel: "Replace" });
    askAtOpen({ answer: null, plugins: [substack] });
    await new Promise((r) => setTimeout(r, 0));
    expect(setFolderTrust).not.toHaveBeenCalled();
    expect(title()).toBe("Replace the footer?");

    press("cancel");
    await other;
    expect(chip().hidden).toBe(false);
    chip().click();
    expect(title()).toBe("Trust “潮汐”?");
  });

  it("closes the question when its folder closes, and records nothing for the next one", async () => {
    backendAnswers([substack]);
    askAtOpen({ answer: null, plugins: [substack] });
    expect(title()).toBe("Trust “潮汐”?");

    resetFolderTrust();
    expect(title()).toBeNull();
    await new Promise((r) => setTimeout(r, 0));
    expect(setFolderTrust).not.toHaveBeenCalled();
  });

  it("does not ask a folder with nothing waiting, or one already trusted", () => {
    askAtOpen({ answer: null, plugins: [] });
    askAtOpen({ answer: true, plugins: [{ ...substack, waiting: false }] });
    expect(title()).toBeNull();
  });

  it("an answer that cannot be saved says so and changes nothing", async () => {
    setFolderTrust.mockResolvedValue({ status: "error", error: "disk full" });
    askAtOpen({ answer: null, plugins: [substack] });
    press("confirm");
    await vi.waitFor(() => expect(showToast).toHaveBeenCalled());
    expect(showToast.mock.calls[0][0].what).toBe("Couldn't save your answer for “潮汐”.");
    expect(getFolderTrust).not.toHaveBeenCalled();
  });
});

describe("the publish button", () => {
  it("waits while a deploy plugin is off, and its click asks the question", () => {
    askAtOpen({ answer: false, plugins: [host] });
    const button = document.createElement("button");
    expect(applyPublishWait(button, false)).toBe(true);
    expect(button.dataset.tooltip).toBe("Publishing waits until you trust this folder");
    expect(publishWaitClick()).toBe(true);
    expect(title()).toBe("Trust “潮汐”?");
  });

  it("does not wait for a plugin that only syndicates", () => {
    askAtOpen({ answer: false, plugins: [substack] });
    expect(applyPublishWait(document.createElement("button"), false)).toBe(false);
    expect(publishWaitClick()).toBe(false);
  });
});

describe("installing a plugin moss did not ship", () => {
  /** The folder as opened, and as the backend reads it now. */
  function opened(trust: FolderTrust): void {
    askAtOpen(trust);
    getFolderTrust.mockResolvedValue({ status: "ok", data: trust });
  }

  it("asks nothing in a trusted folder, or in a folder never asked that carries nothing else", async () => {
    opened({ answer: true, plugins: [] });
    expect(await trustBeforeInstall("Substack")).toBe(true);
    opened({ answer: null, plugins: [] });
    expect(await trustBeforeInstall("Substack")).toBe(true);
    expect(title()).toBeNull();
  });

  it("asks, naming the new plugin too, in a folder answered no or carrying unasked plugins; a no cancels", async () => {
    opened({ answer: false, plugins: [host] });
    backendAnswers([host]);
    const declined = trustBeforeInstall("Substack");
    await vi.waitFor(() => expect(body()).toBe("Its plugins run code on this computer: Host and Substack."));
    press("cancel");
    expect(await declined).toBe(false);

    // Never asked, carrying a plugin refused for another reason.
    opened({ answer: null, plugins: [{ ...host, waiting: false }] });
    const accepted = trustBeforeInstall("Substack");
    await vi.waitFor(() => expect(title()).not.toBeNull());
    press("confirm");
    expect(await accepted).toBe(true);
    expect(setFolderTrust).toHaveBeenLastCalledWith(true);
  });
});

describe("Settings → Plugins", () => {
  it("says the answer and offers the opposite", async () => {
    backendAnswers([substack]);
    expect(trustRow()).toBeNull();

    askAtOpen({ answer: true, plugins: [{ ...substack, waiting: false }] });
    const trusted = trustRow()!;
    expect(trusted.textContent).toBe("Trusted · Stop trusting");
    trusted.querySelector("button")!.click();
    await vi.waitFor(() => expect(setFolderTrust).toHaveBeenCalledWith(false));
    await vi.waitFor(() => expect(trustRow()?.textContent).toBe("Not trusted · Trust"));
    expect(chip().hidden).toBe(false);

    trustRow()!.querySelector("button")!.click();
    expect(title()).toBe("Trust “潮汐”?");
  });
});

describe("the preview's Trust notice", () => {
  it("opens the question only while plugins wait, and never answers it", async () => {
    backendAnswers([substack]);
    askTrustFromPreview();
    expect(title()).toBeNull();

    askAtOpen({ answer: false, plugins: [substack] });
    askTrustFromPreview();
    expect(title()).toBe("Trust “潮汐”?");
    expect(body()).toBe("Its plugins run code on this computer: Substack.");
    await Promise.resolve();
    expect(setFolderTrust).not.toHaveBeenCalled();
  });
});
