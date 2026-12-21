/**
 * The probe modal: the plugin's own readiness, turned into something clickable.
 *
 * What is worth pinning is the conversation — a submit re-asks the plugin
 * with the blocker's id and the form's values, and the answer replaces what
 * is on screen — plus the things that make it safe: a failing pattern blocks
 * the submit locally, `field_errors` land on their fields, and a cancelled
 * probe tells the caller rather than leaving a publish waiting on a gone
 * modal.
 */
import { vi, describe, it, expect, beforeEach, afterEach } from "vitest";

import {
  CREDENTIALS_ACTION,
  STACK_ACTION,
  SetupProbeModal,
  probeFailure,
  probeModalIfNotReady,
} from "../setup-probe-modal";
import type { SetupBlocker } from "../../../bindings";

/** A zero-field form is a button. */
const daemon: SetupBlocker = {
  id: "start",
  message: "The IPFS daemon isn't running. Keeps running after moss quits.",
  form: { fields: [], submit: "Start it" },
};

const claimName: SetupBlocker = {
  id: "claim_name",
  message: "Choose a site name.",
  form: {
    fields: [
      {
        key: "onion_name",
        type: "string",
        label: "Site name",
        options: [],
        when: {},
        pattern: "^[a-z0-9-]{3,30}$",
        pattern_message: "3–30 characters; lowercase letters, digits, hyphens.",
      },
    ],
    submit: "Claim name",
  },
};

const action = (name: string) =>
  document.querySelector(`[data-action="${name}"]`) as HTMLButtonElement;
const blockerRow = (id: string) => document.querySelector(`[data-need="${id}"]`);
// `data-field` lives on the row wrapper (`.moss-field`), drawn by the shared
// setting-field-input.ts renderer — drill into the actual control.
const field = (key: string) => {
  const el = document.querySelector(`[data-field="${key}"]`)!;
  return (el.matches("input, select") ? el : el.querySelector("input, select")) as HTMLInputElement;
};
const errorText = () =>
  (document.querySelector('[data-slot="error"]') as HTMLElement).textContent;

describe("SetupProbeModal", () => {
  let done: ReturnType<typeof vi.fn>;
  let reprobe: ReturnType<typeof vi.fn>;
  /** Resolves `null` for saved, a string for a reason to stay put. */
  let collect: ReturnType<typeof vi.fn>;
  let startStack: ReturnType<typeof vi.fn>;
  let modal: SetupProbeModal;

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    done = vi.fn();
    reprobe = vi.fn().mockResolvedValue({ status: "ready" });
    collect = vi.fn().mockResolvedValue(null);
    startStack = vi.fn().mockResolvedValue(undefined);
  });

  afterEach(() => modal?.close());

  it("asks the plugin again with the blocker's id, and resumes when it says ready", async () => {
    modal = new SetupProbeModal("IPFS", [daemon], reprobe, done, collect, startStack);
    modal.open();

    action("start").click();
    await vi.waitFor(() => expect(done).toHaveBeenCalled());

    expect(reprobe).toHaveBeenCalledWith("start", {});
    expect(done).toHaveBeenCalledWith(true);
  });

  it("submits what was typed into the blocker's form", async () => {
    modal = new SetupProbeModal("OnionPress", [claimName], reprobe, done, collect, startStack);
    modal.open();

    field("onion_name").value = "my-site";
    action("claim_name").click();
    await vi.waitFor(() => expect(done).toHaveBeenCalledWith(true));

    expect(reprobe).toHaveBeenCalledWith("claim_name", { onion_name: "my-site" });
  });

  it("submits an amount in the decimals of the currency chosen beside it", async () => {
    const priced: SetupBlocker = {
      id: "price",
      message: "Set a price.",
      form: {
        fields: [
          { key: "currency", type: "string", label: "Currency", format: "currency", default: "usd", when: {},
            options: [{ value: "usd", label: "USD" }, { value: "jpy", label: "JPY" }] },
          { key: "price", type: "number", label: "Price", format: "money", options: [], when: {} },
        ],
        submit: "Save",
      },
    };
    modal = new SetupProbeModal("Shop", [priced], reprobe, done, collect, startStack);
    modal.open();

    field("currency").value = "jpy";
    field("currency").dispatchEvent(new Event("change"));
    field("price").value = "4000";
    action("price").click();
    await vi.waitFor(() => expect(done).toHaveBeenCalledWith(true));

    expect(reprobe).toHaveBeenCalledWith("price", { currency: "jpy", price: 4000 });
  });

  it("keeps an amount typed before its currency is chosen, with the error on it", async () => {
    const priced: SetupBlocker = {
      id: "price",
      message: "Set a price.",
      field_errors: { price: "Too low." },
      form: {
        fields: [
          { key: "currency", type: "string", label: "Currency", format: "currency", when: {},
            options: [{ value: "usd", label: "USD" }, { value: "jpy", label: "JPY" }] },
          { key: "price", type: "number", label: "Price", format: "money", options: [], when: {} },
          { key: "fee", type: "number", label: "Fee", format: "money", default: 250, options: [], when: {} },
        ],
        submit: "Save",
      },
    };
    modal = new SetupProbeModal("Shop", [priced], reprobe, done, collect, startStack);
    modal.open();

    field("price").value = "4000";
    field("currency").value = "jpy";
    field("currency").dispatchEvent(new Event("change"));
    expect(document.body.textContent).toContain("Too low.");
    action("price").click();
    await vi.waitFor(() => expect(done).toHaveBeenCalledWith(true));

    expect(reprobe).toHaveBeenCalledWith("price", { currency: "jpy", price: 4000, fee: 250 });
  });

  /** The local gate: a failing `pattern` never reaches the plugin. */
  it("blocks the submit while the pattern fails, and says why at the field", async () => {
    modal = new SetupProbeModal("OnionPress", [claimName], reprobe, done, collect, startStack);
    modal.open();

    field("onion_name").value = "NOT VALID";
    action("claim_name").click();
    await Promise.resolve();

    expect(reprobe).not.toHaveBeenCalled();
    const feedback = document.querySelector('[data-feedback-for="onion_name"]')!;
    expect(feedback.textContent).toContain("lowercase");
  });

  /** The server's per-field verdict lands on the field it names. */
  it("shows field_errors on a re-asked blocker's fields", async () => {
    reprobe.mockResolvedValue({
      status: "blocked",
      blockers: [
        { ...claimName, field_errors: { onion_name: "That name is taken." } },
      ],
    });
    modal = new SetupProbeModal("OnionPress", [claimName], reprobe, done, collect, startStack);
    modal.open();

    field("onion_name").value = "my-site";
    action("claim_name").click();
    await vi.waitFor(() => {
      const feedback = document.querySelector('[data-feedback-for="onion_name"]')!;
      expect(feedback.textContent).toContain("taken");
    });
    expect(done).not.toHaveBeenCalled();
  });

  /**
   * The submit awaits, and Cancel stays clickable while it does. A publish the
   * user dropped must not restart because the plugin answered late.
   */
  it("tells the caller once, even when the plugin answers after the cancel", async () => {
    let answer!: (v: { status: string }) => void;
    reprobe.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    modal = new SetupProbeModal("IPFS", [daemon], reprobe, done, collect, startStack);
    modal.open();

    action("start").click();
    action("cancel").click();
    expect(done).toHaveBeenCalledExactlyOnceWith(false);

    answer({ status: "ready" });
    await vi.waitFor(() => expect(reprobe).toHaveBeenCalled());
    expect(done).toHaveBeenCalledExactlyOnceWith(false);
  });

  /** The answer is the next state, not an addition to the current one. */
  it("replaces the blockers when the plugin answers with different ones", async () => {
    reprobe.mockResolvedValue({
      status: "blocked",
      blockers: [{ id: "port", message: "Port 8080 is taken by moss's preview." }],
    });
    modal = new SetupProbeModal("IPFS", [daemon], reprobe, done, collect, startStack);
    modal.open();

    action("start").click();
    await vi.waitFor(() => expect(blockerRow("port")).not.toBeNull());

    expect(blockerRow("start")).toBeNull();
    expect(done).not.toHaveBeenCalled();
  });

  it("keeps the modal open and shows why when the submit fails", async () => {
    reprobe.mockRejectedValue(new Error("ipfs: address already in use"));
    modal = new SetupProbeModal("IPFS", [daemon], reprobe, done, collect, startStack);
    modal.open();

    action("start").click();
    await vi.waitFor(() => expect(errorText()).toContain("address already in use"));

    expect(done).not.toHaveBeenCalled();
    expect(blockerRow("start")).not.toBeNull();
  });

  it("tells the caller a cancelled publish is not resuming", () => {
    modal = new SetupProbeModal("IPFS", [daemon], reprobe, done, collect, startStack);
    modal.open();

    action("cancel").click();

    expect(done).toHaveBeenCalledWith(false);
  });

  /**
   * The canonical dead end: the probe got a 401 and says so, and the only
   * button re-probes. Without a reserved id it returns the same blocker
   * forever — the declared-credentials gate never fires either, because it
   * asks only for what is MISSING and the bad token is stored.
   */
  describe("the reserved moss: prefix", () => {
    const rejected: SetupBlocker = {
      id: CREDENTIALS_ACTION,
      message: "Pinata rejected your token.",
      form: { fields: [], submit: "Enter a new token" },
    };

    it("collects the credential itself and re-probes from the top", async () => {
      modal = new SetupProbeModal("IPFS", [rejected], reprobe, done, collect, startStack);
      modal.open();

      action(CREDENTIALS_ACTION).click();
      await vi.waitFor(() => expect(done).toHaveBeenCalled());

      expect(collect).toHaveBeenCalled();
      // Never dispatched to the plugin, and the re-probe is a FRESH one: a new
      // credential invalidates the whole verdict, not the one blocker clicked.
      expect(reprobe).toHaveBeenCalledExactlyOnceWith(null, null);
      expect(done).toHaveBeenCalledWith(true);
    });

    it("stays put, without asking the plugin, when the user cancels", async () => {
      collect.mockResolvedValue("");
      modal = new SetupProbeModal("IPFS", [rejected], reprobe, done, collect, startStack);
      modal.open();

      action(CREDENTIALS_ACTION).click();
      await vi.waitFor(() => expect(collect).toHaveBeenCalled());
      await vi.waitFor(() => expect(action(CREDENTIALS_ACTION).disabled).toBe(false));

      expect(reprobe).not.toHaveBeenCalled();
      expect(done).not.toHaveBeenCalled();
      expect(blockerRow(CREDENTIALS_ACTION)).not.toBeNull();
      expect(errorText()).toBe("");
    });

    /**
     * A plugin id under moss's prefix is refused where the user can see it,
     * not forwarded. Forwarding is the silent shadowing the prefix exists to
     * prevent: the plugin's own `moss:restart` would work until the day moss
     * defines one, and then quietly mean something else.
     */
    it("refuses an id it does not implement instead of forwarding it", async () => {
      modal = new SetupProbeModal(
        "IPFS",
        [{ id: "moss:restart", message: "?", form: { fields: [], submit: "Restart" } }],
        reprobe,
        done,
        collect,
        startStack
      );
      modal.open();

      action("moss:restart").click();
      await vi.waitFor(() => expect(errorText()).toContain("moss:restart"));

      expect(reprobe).not.toHaveBeenCalled();
      expect(done).not.toHaveBeenCalled();
    });

    /**
     * The collector can refuse — a contribution that declares no credential
     * has nothing to put in the modal — and the reason has to reach the user.
     * Reporting a save that never happened would re-probe into the same
     * blocker, which is the loop this action exists to break.
     */
    it("shows the collector's refusal instead of re-probing", async () => {
      collect.mockResolvedValue("IPFS declares no credential moss could ask for.");
      modal = new SetupProbeModal("IPFS", [rejected], reprobe, done, collect, startStack);
      modal.open();

      action(CREDENTIALS_ACTION).click();
      await vi.waitFor(() => expect(errorText()).toContain("declares no credential"));

      expect(reprobe).not.toHaveBeenCalled();
      expect(done).not.toHaveBeenCalled();
    });

    /**
     * The host's own blocker: a failed `stack` need renders through this same
     * modal, and its button runs moss's stack bring-up — then re-probes from
     * the top (`null`), because the host re-evaluates the need, not the plugin.
     */
    it("starts the stack for moss:stack and re-probes from the top", async () => {
      modal = new SetupProbeModal(
        "OnionPress",
        [{ id: STACK_ACTION, message: "Stack is down.", form: { fields: [], submit: "Start the stack" } }],
        reprobe,
        done,
        collect,
        startStack
      );
      modal.open();

      action(STACK_ACTION).click();
      await vi.waitFor(() => expect(done).toHaveBeenCalledWith(true));

      expect(startStack).toHaveBeenCalled();
      expect(reprobe).toHaveBeenCalledWith(null, null);
    });
  });

  /** A probe that cannot answer is still shown — with nothing to submit. */
  it("renders a failed probe as a blocker with no form", () => {
    modal = new SetupProbeModal("IPFS", [probeFailure("engine did not start")], reprobe, done, collect, startStack);
    modal.open();

    expect(blockerRow("probe_failed")!.textContent).toContain("engine did not start");
    expect(action("start")).toBeNull();
  });
});

describe("probeModalIfNotReady", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  /** The common case, and the one the whole declared-check design protects. */
  it("does not interrupt a plugin that says it is ready", async () => {
    expect(await probeModalIfNotReady("IPFS", async () => ({ status: "ready" }), vi.fn(), vi.fn(), vi.fn())).toBeNull();
  });

  /** No verdict at all (no deploy plugin, or no hook) is not an interruption. */
  it("does not interrupt a plugin with no verdict to give", async () => {
    expect(await probeModalIfNotReady("IPFS", async () => null, vi.fn(), vi.fn(), vi.fn())).toBeNull();
  });

  it("opens on a blocker, carrying it into the modal", async () => {
    const modal = await probeModalIfNotReady(
      "IPFS",
      async () => ({ status: "blocked", blockers: [daemon] }),
      vi.fn(),
      vi.fn(),
      vi.fn()
    );
    modal!.open();

    expect(blockerRow("start")).not.toBeNull();
    modal!.close();
  });

  /** A probe that cannot answer blocks, and says why, rather than publishing. */
  it("turns a failed probe into a blocker with no form", async () => {
    const modal = await probeModalIfNotReady(
      "IPFS",
      async () => {
        throw new Error("engine did not start");
      },
      vi.fn(),
      vi.fn(),
      vi.fn()
    );
    modal!.open();

    expect(blockerRow("probe_failed")!.textContent).toContain("engine did not start");
    modal!.close();
  });
});
