/**
 * Where each plugin is drawn (`homeOf`), for every contribution moss files and
 * for the plugins moss and the registry ship, and that a link naming a plugin
 * lands on that page.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { emit: vi.fn(), on: vi.fn().mockReturnValue(vi.fn()) },
  Events: { SETTINGS_MODAL_OPENED: "settings-modal:opened", SETTINGS_MODAL_CLOSED: "settings-modal:closed" },
}));

import { SettingsModal } from "../settings-modal";
import type { SettingsSection } from "../sections/base-section";
import { CATALOG, CHANNELS_PART, HOME_OF, NO_SEGMENT, SEGMENT_OF, homeOf } from "../sections/plugin-catalog/views";

describe("HOME_OF", () => {
  it("names every contribution the catalog files, once, and no other", () => {
    const filed = [...Object.keys(SEGMENT_OF), ...NO_SEGMENT].sort();
    const homed = HOME_OF.map(([name]) => name).sort();
    expect(homed).toEqual(filed);
    expect(new Set(homed).size).toBe(homed.length);
  });
});

/** `contributions` as the backend reads them from each shipped manifest (`contributes` keys, with a legacy `capabilities` list folded in: process → processor). */
const SHIPPED: { id: string; contributions: string[]; home: string }[] = [
  // plugins/*/assets/manifest.json
  { id: "github", contributions: ["deploy_target"], home: "deployment" },
  { id: "map-layers", contributions: ["processor"], home: CATALOG },
  { id: "matters", contributions: ["channel", "jobs"], home: CHANNELS_PART },
  { id: "onionpress", contributions: ["deploy_target", "stack"], home: "deployment" },
  { id: "terrarium", contributions: ["processor"], home: CATALOG },
  // moss-registry/plugins/*/assets/manifest.json
  { id: "bluesky", contributions: ["channel", "site_settings", "identity"], home: CHANNELS_PART },
  { id: "booking", contributions: ["blocks", "public_data", "site_settings"], home: "booking" },
  { id: "ipfs", contributions: ["deploy_target"], home: "deployment" },
  { id: "linkedin", contributions: ["channel"], home: CHANNELS_PART },
  { id: "mastodon", contributions: ["channel", "site_settings", "identity"], home: CHANNELS_PART },
  { id: "pdf-ocr", contributions: ["derivations"], home: CATALOG },
  { id: "threads", contributions: ["channel"], home: CHANNELS_PART },
  { id: "xcom", contributions: ["channel"], home: CHANNELS_PART },
];

const filed = (id: string, contributions: string[]) => ({ plugin_id: id, contributions, provider: [] });

describe("homeOf", () => {
  it.each(SHIPPED)("files $id on $home", ({ id, contributions, home }) => {
    expect(homeOf(filed(id, contributions))).toBe(home);
  });

  it("files a provider in its declared part, and one with no page of its own in the catalog", () => {
    expect(homeOf({ ...filed("email", []), provider: [{ part: "newsletter" }] })).toBe("email");
    expect(homeOf({ ...filed("cloud", ["deploy_target"]), provider: [{ part: "newsletter" }] })).toBe("email");
    expect(homeOf({ ...filed("lens", []), provider: [{ part: "other" }] })).toBe(CATALOG);
  });
});

describe("a link that names a plugin", () => {
  let modal: SettingsModal;
  const reveals = new Map<string, ReturnType<typeof vi.fn>>();

  const page = (id: string): SettingsSection => {
    const reveal = vi.fn();
    reveals.set(id, reveal);
    return { id, mount: vi.fn().mockResolvedValue(undefined), unmount: vi.fn(), reveal };
  };

  beforeEach(() => {
    document.body.innerHTML = "";
    reveals.clear();
    modal = new SettingsModal();
    for (const id of ["deployment", CHANNELS_PART, "email", "channels"]) modal.registerSection(page(id));
    for (const { id, home } of SHIPPED) if (home === id) modal.registerSection(page(id));
    modal.setHomes(new Map(SHIPPED.map(({ id, contributions }) => [id, homeOf(filed(id, contributions))])));
  });

  afterEach(() => {
    modal.destroy();
    document.body.innerHTML = "";
  });

  it.each(SHIPPED)("activates the page that draws $id and reveals it there", async ({ id, home }) => {
    await modal.open("deployment");
    await modal.activateSection(id);

    expect(document.querySelector(".moss-settings-content")!.getAttribute("aria-labelledby")).toBe(`moss-settings-tab-${home}`);
    // A plugin with a page of its own is that page; any other is one thing on it.
    if (home === id) expect(reveals.get(home)).not.toHaveBeenCalled();
    else expect(reveals.get(home)).toHaveBeenCalledWith(id);
  });
});

describe("the rail's name for a plugin's page", () => {
  it("is the page's row, the plugin's own row, or none when the catalog draws it", () => {
    const modal = new SettingsModal();
    modal.registerSection({ id: CHANNELS_PART, mount: vi.fn().mockResolvedValue(undefined), unmount: vi.fn() });
    modal.registerSection({ id: "booking", tabLabel: "Booking", mount: vi.fn().mockResolvedValue(undefined), unmount: vi.fn() });
    modal.setHomes(new Map([["bluesky", CHANNELS_PART], ["booking", "booking"], ["pdf-ocr", CATALOG]]));
    expect(modal.homeLabel("bluesky")).toBe("Channels");
    expect(modal.homeLabel("booking")).toBe("Booking");
    expect(modal.homeLabel("pdf-ocr")).toBeNull();
  });
});
