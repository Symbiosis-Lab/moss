/**
 * The modal moss opens instead of letting a plugin draw a password field.
 *
 * The properties worth pinning are the two that make that division real: the
 * value goes to the credential store and nowhere else, and a Cancel tells the
 * caller so rather than leaving a publish waiting on a modal that is gone.
 */
import { vi, describe, it, expect, beforeEach, afterEach } from "vitest";

const { mockOpenUrl } = vi.hoisted(() => ({
  mockOpenUrl: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/utils/open-external", () => ({ openExternal: mockOpenUrl }));

import { CredentialModal, type CredentialNeeds } from "../credential-modal";

function needs(overrides: Partial<CredentialNeeds> = {}): CredentialNeeds {
  return {
    plugin_name: "IPFS",
    credentials: [
      { key: "pinata_jwt", label: "Pinata API token", help_url: "https://example.test/keys" },
    ],
    ...overrides,
  };
}

const field = (key: string) =>
  document.querySelector(`input[data-field="${key}"]`) as HTMLInputElement;
const action = (name: string) =>
  document.querySelector(`[data-action="${name}"]`) as HTMLButtonElement;
const errorText = () =>
  (document.querySelector('[data-slot="error"]') as HTMLElement).textContent;

describe("CredentialModal", () => {
  let done: ReturnType<typeof vi.fn>;
  let store: ReturnType<typeof vi.fn>;
  let modal: CredentialModal;

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    done = vi.fn();
    store = vi.fn().mockResolvedValue(true);
  });

  afterEach(() => modal?.close());

  it("stores what the user typed against the plugin, and resumes the publish", async () => {
    modal = new CredentialModal(needs(), store, done);
    modal.open();

    field("pinata_jwt").value = "tok-1";
    action("save").click();
    await vi.waitFor(() => expect(done).toHaveBeenCalled());

    expect(store).toHaveBeenCalledWith("pinata_jwt", "tok-1");
    expect(done).toHaveBeenCalledWith(true);
  });

  it("tells the caller a cancelled publish is not resuming", () => {
    modal = new CredentialModal(needs(), store, done);
    modal.open();

    action("cancel").click();

    expect(done).toHaveBeenCalledWith(false);
    expect(store).not.toHaveBeenCalled();
  });

  /**
   * The store write awaits, and Cancel stays clickable while it does. A publish
   * the user dropped must not restart because the write landed afterwards.
   */
  it("tells the caller once, even when the store answers after the cancel", async () => {
    let written!: (ok: boolean) => void;
    store.mockReturnValue(new Promise((resolve) => (written = resolve)));
    modal = new CredentialModal(needs(), store, done);
    modal.open();

    field("pinata_jwt").value = "tok";
    action("save").click();
    action("cancel").click();
    expect(done).toHaveBeenCalledExactlyOnceWith(false);

    written(true);
    await vi.waitFor(() => expect(store).toHaveBeenCalled());
    expect(done).toHaveBeenCalledExactlyOnceWith(false);
  });

  /**
   * The caller opens the NEXT modal from inside `done` — the deploy handler
   * re-runs the setup gate — and BaseModal holds one slot per class. So this
   * modal has to be gone by the time the caller hears, or the next one is
   * refused and the publish stalls on a window that never appears.
   */
  it("is gone from the DOM before the caller hears about it", () => {
    let stillOpen: boolean | null = null;
    done.mockImplementation(() => {
      stillOpen = document.querySelector('input[data-field="pinata_jwt"]') !== null;
    });
    modal = new CredentialModal(needs(), store, done);
    modal.open();

    action("cancel").click();

    expect(stillOpen).toBe(false);
  });

  /** All or nothing: a half-answered gate asks a different question next time. */
  it("refuses to store a partial answer", async () => {
    modal = new CredentialModal(
      needs({
        credentials: [
          { key: "a", label: "A", help_url: null },
          { key: "b", label: "B", help_url: null },
        ],
      }),
      store,
      done
    );
    modal.open();

    field("a").value = "only-this-one";
    action("save").click();
    await vi.waitFor(() => expect(errorText()).not.toBe(""));

    expect(store).not.toHaveBeenCalled();
    expect(done).not.toHaveBeenCalled();
  });

  it("asks for the credential without a sentence explaining it", () => {
    modal = new CredentialModal(needs(), store, done);
    modal.open();

    expect(document.querySelector(".moss-settings-description")).toBeNull();
  });

  it("links to where the credential comes from", () => {
    modal = new CredentialModal(needs(), store, done);
    modal.open();

    action("help:pinata_jwt").click();

    expect(mockOpenUrl).toHaveBeenCalledWith("https://example.test/keys");
  });

  it("omits the link when the plugin gave no source", () => {
    modal = new CredentialModal(
      needs({ credentials: [{ key: "k", label: "K", help_url: null }] }),
      store,
      done
    );
    modal.open();

    expect(action("help:k")).toBeNull();
  });
});
