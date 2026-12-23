/**
 * SchemaFieldRenderer — the settings page drawing a plugin's declared
 * `settings[]` and credentials, and writing config.toml.
 *
 * What is worth pinning: the field vocabulary draws (string, select, number,
 * boolean), a save is typed by the value it writes, `when` and `hidden`
 * decide visibility without losing values, `pattern` blocks a save, and a
 * secret never gets near the file the vault syncs.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const {
  mockWritePluginFile,
  mockRefreshSlotContent,
  mockEmit,
  mockSetPluginSecret,
  mockClearPluginSecret,
  mockOpenUrl,
} = vi.hoisted(() => ({
  mockWritePluginFile: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  mockRefreshSlotContent: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  mockEmit: vi.fn().mockResolvedValue(undefined),
  mockSetPluginSecret: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  mockClearPluginSecret: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  mockOpenUrl: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../../bindings", () => ({
  commands: {
    writePluginFile: mockWritePluginFile,
    refreshSlotContent: mockRefreshSlotContent,
    setPluginSecret: mockSetPluginSecret,
    clearPluginSecret: mockClearPluginSecret,
  },
}));

vi.mock("../../platform/listen", () => ({
  emit: mockEmit,
}));

vi.mock("@symbiosis-lab/moss-ui/ui/utils/open-external", () => ({ openExternal: mockOpenUrl }));

import { SchemaFieldRenderer } from "../schema-field-renderer";
import type { PluginConfigInfo, SettingField } from "../../bindings";

/** A declared field, in the wire shape the fold always fills. */
function field(over: Partial<SettingField> & { key: string }): SettingField {
  return {
    type: "string",
    label: over.key,
    options: [],
    when: {},
    ...over,
  };
}

function makeConfig(overrides: Partial<PluginConfigInfo> = {}): PluginConfigInfo {
  return {
    plugin_id: "test-plugin",
    plugin_name: "Test Plugin",
    account: null, provider: [],
    contributions: [],
    settings: [],
    config_values: {},
    declared_credentials: [],
    login_capable: false,
    runs_binaries: [],
    runs_any_binary: false,
    site_settings: null,
    translations: {},
    ...overrides,
  };
}

// `data-field` lives on the row wrapper (`.moss-field`); the actual
// input/select is the one place a value can be set or read, except a
// credential's password field, which carries `data-field` itself (its
// wrapper carries `data-credential` instead — schema-field-renderer.ts).
const fieldControl = (key: string): Element => {
  const el = document.querySelector(`[data-field="${key}"]`)!;
  return el.matches("input, select") ? el : el.querySelector("input, select")!;
};
const input = (key: string) => fieldControl(key) as HTMLInputElement;
const select = (key: string) => fieldControl(key) as HTMLSelectElement;
const lastToml = () => mockWritePluginFile.mock.calls.at(-1)?.[2] as string;
const blurWith = async (key: string, value: string) => {
  input(key).value = value;
  input(key).dispatchEvent(new Event("blur"));
  await vi.runAllTimersAsync();
};

describe("SchemaFieldRenderer", () => {
  let container: HTMLElement;
  let renderer: SchemaFieldRenderer;

  beforeEach(() => {
    document.body.innerHTML = "";
    container = document.createElement("div");
    document.body.appendChild(container);
    vi.clearAllMocks();
    vi.useFakeTimers();
  });

  afterEach(() => {
    renderer?.destroy();
    document.body.innerHTML = "";
    vi.useRealTimers();
  });

  it("a new currency redraws an amount in its decimals, and stores what is typed as that currency's", async () => {
    renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
    renderer.render(
      container,
      makeConfig({
        settings: [
          field({ key: "currency", format: "currency", options: [{ value: "usd", label: "USD" }, { value: "jpy", label: "JPY" }] }),
          field({ key: "price", type: "number", format: "money" }),
        ],
        config_values: { currency: "usd", price: 4000 },
      })
    );
    expect(input("price").value).toBe("40.00");

    select("currency").value = "jpy";
    select("currency").dispatchEvent(new Event("change"));
    await vi.runAllTimersAsync();
    expect(input("price").value).toBe("4000");

    await blurWith("price", "4500");
    expect(lastToml()).toContain("price = 4500");
  });

  describe("drawing the declared fields", () => {
    it("draws a string field with the manifest's label, placeholder and description", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({
              key: "api_key",
              label: "API Key",
              placeholder: "sk-…",
              description: "The service's key.",
            }),
          ],
          config_values: { api_key: "my-key" },
        })
      );

      const el = container.querySelector(".moss-field")!;
      expect(el.querySelector(".moss-label")!.textContent).toBe("API Key");
      expect(el.querySelector(".moss-field-caption")!.textContent).toBe(
        "The service's key."
      );
      expect(input("api_key").value).toBe("my-key");
      expect(input("api_key").placeholder).toBe("sk-…");
    });

    it("draws a number field as a numeric input showing its default", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [field({ key: "port", type: "number" })],
          config_values: { port: 22 },
        })
      );

      expect(input("port").type).toBe("number");
      expect(input("port").value).toBe("22");
    });

    it("draws a boolean as a toggle carrying the stored state", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [field({ key: "enabled", type: "boolean" })],
          config_values: { enabled: true },
        })
      );

      const row = container.querySelector('[data-field="enabled"]')!;
      expect(row.querySelector(".moss-toggle--active, .moss-toggle__switch")).not.toBeNull();
    });

    /**
     * The row's own `.moss-label` carries the name — the toggle
     * primitive must not draw a second one via its own body column.
     */
    it("draws a boolean row as a switch, with no .moss-toggle__body", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({ settings: [field({ key: "enabled", type: "boolean" })] })
      );

      const row = container.querySelector('[data-field="enabled"]')!;
      expect(row.classList.contains("moss-field--switch")).toBe(true);
      expect(row.querySelector(".moss-toggle__body")).toBeNull();
    });

    it("keeps a stored select value the plugin no longer offers, rather than silently rewriting it", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({
              key: "provider",
              options: [
                { value: "pinata", label: "Pinata" },
                { value: "local", label: "Local Kubo node" },
              ],
            }),
          ],
          config_values: { provider: "web3storage" },
        })
      );

      expect(select("provider").value).toBe("web3storage");
      expect(Array.from(select("provider").options).map((o) => o.value)).toEqual([
        "web3storage",
        "pinata",
        "local",
      ]);
    });

    it("labels each choice with the option's own label", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({
              key: "provider",
              options: [{ value: "local", label: "Local Kubo node" }],
            }),
          ],
        })
      );

      expect(select("provider").options[0].textContent).toBe("Local Kubo node");
    });

    /** Declared but never drawn — a stepped flow's key, not the user's. */
    it("does not draw a hidden field", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [field({ key: "site_ref", hidden: true })],
          config_values: { site_ref: "abc" },
        })
      );

      expect(container.querySelector('[data-field="site_ref"]')).toBeNull();
    });
  });

  describe("when — conditional visibility", () => {
    const conditional = () =>
      makeConfig({
        settings: [
          field({
            key: "provider",
            options: [
              { value: "pinata", label: "Pinata" },
              { value: "local", label: "Local" },
            ],
          }),
          field({ key: "gateway", when: { provider: "local" } }),
        ],
        config_values: { provider: "pinata" },
      });

    it("hides a field whose when does not match, keeping it mounted", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(container, conditional());

      expect(input("gateway").closest(".moss-field")!).toHaveProperty("hidden", true);
    });

    it("reveals the field when the discriminator changes, without a re-render", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(container, conditional());

      select("provider").value = "local";
      select("provider").dispatchEvent(new Event("change"));
      await vi.runAllTimersAsync();

      expect(input("gateway").closest(".moss-field")!).toHaveProperty("hidden", false);
    });
  });

  describe("group headings", () => {
    it("adds the row grammar's grid class to the container it is given", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(container, makeConfig({ settings: [field({ key: "api_key" })] }));

      expect(container.classList.contains("moss-info-grid")).toBe(true);
    });

    it("emits one heading per run of same-named groups, in manifest order", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({ key: "provider", group: "Provider" }),
            field({ key: "gateway", group: "Publishing" }),
            field({ key: "pin_name", group: "Publishing" }),
          ],
        })
      );

      const headings = container.querySelectorAll("h3.moss-settings-section-title");
      expect(headings).toHaveLength(2);
      expect(headings[0].textContent).toBe("Provider");
      expect(headings[1].textContent).toBe("Publishing");
      // Each heading sits right before its group's first row.
      expect(headings[0].nextElementSibling).toBe(input("provider").closest(".moss-field"));
      expect(headings[1].nextElementSibling).toBe(input("gateway").closest(".moss-field"));
    });

    it("draws no heading when no field declares a group", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(
        container,
        makeConfig({ settings: [field({ key: "a" }), field({ key: "b" })] })
      );

      expect(container.querySelectorAll(".moss-settings-section-title")).toHaveLength(0);
    });
  });

  describe("saving", () => {
    it("writes the config and refreshes the preview on blur", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({ settings: [field({ key: "api_key" })] })
      );

      await blurWith("api_key", 'my "key"');

      expect(mockWritePluginFile).toHaveBeenCalledWith(
        "test-plugin",
        "config.toml",
        'api_key = "my \\"key\\""'
      );
      expect(mockRefreshSlotContent).toHaveBeenCalled();
      expect(mockEmit).toHaveBeenCalledWith("refresh-preview");
    });

    it("serializes each value by its own type — bare numbers and booleans, quoted strings", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({ key: "port", type: "number" }),
            field({ key: "enabled", type: "boolean" }),
          ],
          config_values: { enabled: true },
        })
      );

      await blurWith("port", "8080");

      const toml = lastToml();
      expect(toml).toContain("port = 8080");
      expect(toml).toContain("enabled = true");
    });

    /**
     * A save must not drop what this page does not draw: a hidden field's
     * value, or a key a stepped flow wrote that no declaration names.
     */
    it("preserves hidden and undeclared values across a save", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({ key: "api_key" }),
            field({ key: "site_ref", hidden: true }),
          ],
          config_values: { site_ref: "abc", from_a_flow: ["a", "b"] },
        })
      );

      await blurWith("api_key", "k");

      const toml = lastToml();
      expect(toml).toContain('site_ref = "abc"');
      expect(toml).toContain('from_a_flow = ["a", "b"]');
    });

    it("does not save when nothing changed", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [field({ key: "api_key" })],
          config_values: { api_key: "same" },
        })
      );

      await blurWith("api_key", "same");
      input("api_key").dispatchEvent(new Event("blur"));
      await vi.runAllTimersAsync();

      expect(mockWritePluginFile).not.toHaveBeenCalled();
    });

    /** Blanking unsets the key — the declared default applies on the next read. */
    it("unsets the key when the user clears the value", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({
          settings: [field({ key: "api_key" })],
          config_values: { api_key: "old" },
        })
      );

      await blurWith("api_key", "");

      expect(lastToml()).not.toContain("api_key");
    });

    it("blocks the save while the pattern fails, and says why at the field", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "onionpress" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({
              key: "name",
              pattern: "^[a-z-]+$",
              pattern_message: "Lowercase letters and hyphens.",
            }),
          ],
        })
      );

      await blurWith("name", "NOT VALID");

      expect(mockWritePluginFile).not.toHaveBeenCalled();
      expect(
        container.querySelector('[data-feedback-for="name"]')!.textContent
      ).toContain("Lowercase");
    });

    it("shows Saved and fades it, and reports the save to onSave", async () => {
      const onSave = vi.fn();
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin", onSave });
      renderer.render(
        container,
        makeConfig({ settings: [field({ key: "api_key" })] })
      );

      input("api_key").value = "v";
      input("api_key").dispatchEvent(new Event("blur"));
      await vi.advanceTimersByTimeAsync(0);

      const feedback = container.querySelector('[data-feedback-for="api_key"]')!;
      expect(feedback.textContent).toBe("Saved");
      expect(onSave).toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(2100);
      expect(feedback.classList.contains("moss-input-feedback--fade-out")).toBe(true);
    });

    it("shows the failure and keeps the page open when the write fails", async () => {
      mockWritePluginFile.mockResolvedValueOnce({ status: "error", error: "no" });
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(
        container,
        makeConfig({ settings: [field({ key: "api_key" })] })
      );

      await blurWith("api_key", "v");

      expect(
        container.querySelector('[data-feedback-for="api_key"]')!.textContent
      ).toBe("Failed to save");
      expect(mockRefreshSlotContent).not.toHaveBeenCalled();
    });
  });

  describe("secrets never reach config.toml", () => {
    it("keeps a declared secret's key out of the serialized config, whatever holds it", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(
        container,
        makeConfig({
          settings: [
            field({ key: "provider" }),
            field({ key: "pinata_jwt", type: "secret" }),
          ],
          // A stray write put the token in config.toml once; a save from this
          // page must not carry it forward.
          config_values: { pinata_jwt: "leaked" },
        })
      );

      await blurWith("provider", "pinata");

      expect(lastToml()).not.toContain("pinata_jwt");
    });

    it("draws a declared secret only through its credential prompt", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(
        container,
        makeConfig({
          settings: [field({ key: "pinata_jwt", type: "secret", label: "Pinata API token" })],
          declared_credentials: [
            { key: "pinata_jwt", label: "Pinata API token", help_url: null, stored: false },
          ],
        })
      );

      expect(document.querySelectorAll('[data-field="pinata_jwt"]')).toHaveLength(1);
      expect(container.querySelector('[data-credential="pinata_jwt"]')).not.toBeNull();
    });

    it("draws no prompt for a declared secret the manifest hides", () => {
      // A plugin that signs in hides the token its sign-in stores.
      renderer = new SchemaFieldRenderer({ pluginName: "linkedin" });
      renderer.render(
        container,
        makeConfig({
          settings: [field({ key: "access_token", type: "secret", label: "Access token", hidden: true })],
          declared_credentials: [
            { key: "access_token", label: "Access token", help_url: null, stored: false },
          ],
        })
      );

      expect(container.querySelector('[data-credential="access_token"]')).toBeNull();
      expect(container.textContent).not.toContain("Access token");
    });
  });

  /**
   * The manifest's declared credentials — the declaration the publish gate
   * reads — reaching the page where a wrong one can be replaced.
   *
   * Before this they rendered nowhere: a token typed wrong once was stored,
   * never asked for again, and uncorrectable.
   */
  describe("declared setup credentials", () => {
    const pinata = {
      key: "pinata_jwt",
      label: "Pinata API token",
      help_url: "https://example.test/keys",
      stored: false,
    };

    it("renders one as a password field, labelled by the manifest, stored to the keystore", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(container, makeConfig({ declared_credentials: [pinata] }));

      const el = container.querySelector('[data-credential="pinata_jwt"]')!;
      expect(el.querySelector(".moss-label")!.textContent).toBe("Pinata API token");
      expect(input("pinata_jwt").type).toBe("password");

      await blurWith("pinata_jwt", "tok-2");
      expect(mockSetPluginSecret).toHaveBeenCalledWith("ipfs", "pinata_jwt", "tok-2");
      // Same rule as everywhere: never near config.toml.
      expect(mockWritePluginFile).not.toHaveBeenCalled();
      // Typed value never lingers in the DOM once it has been handed over.
      expect(input("pinata_jwt").value).toBe("");
    });

    it("offers the manifest's help link, so the field is not a dead end", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(container, makeConfig({ declared_credentials: [pinata] }));

      (container.querySelector('[data-action="help:pinata_jwt"]') as HTMLButtonElement).click();
      expect(mockOpenUrl).toHaveBeenCalledWith("https://example.test/keys");
    });

    /**
     * `stored` arrived with the declaration — no round trip — and a stored
     * one can be replaced or removed: the correction the publish gate cannot
     * ask for, because it asks only for what is missing.
     */
    it("paints a stored one as replaceable and removable", async () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(
        container,
        makeConfig({ declared_credentials: [{ ...pinata, stored: true }] })
      );

      const el = container.querySelector('[data-credential="pinata_jwt"]')!;
      // Stored says so without ever showing the value.
      expect(input("pinata_jwt").value).toBe("");
      const remove = el.querySelector(".moss-link") as HTMLButtonElement;
      expect(remove.hidden).toBe(false);

      remove.click();
      await vi.runAllTimersAsync();
      expect(mockClearPluginSecret).toHaveBeenCalledWith("ipfs", "pinata_jwt");
      expect(remove.hidden).toBe(true);
    });

    it("draws the field and nothing that explains it", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "ipfs" });
      renderer.render(container, makeConfig({ declared_credentials: [pinata] }));

      expect(container.querySelectorAll(":scope > p")).toHaveLength(0);
    });
  });

  describe("destroy", () => {
    it("does not throw on destroy", () => {
      renderer = new SchemaFieldRenderer({ pluginName: "test-plugin" });
      renderer.render(container, makeConfig({ settings: [field({ key: "api_key" })] }));

      expect(() => renderer.destroy()).not.toThrow();
    });
  });
});
