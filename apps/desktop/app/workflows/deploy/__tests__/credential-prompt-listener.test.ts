/**
 * A plugin's hook is parked on this modal, so the property that matters is not
 * what the modal looks like — that is `credential-modal.test.ts` — but that
 * every request leaves with exactly one answer. A path out of the modal that
 * forgets to answer hangs a plugin until the watchdog is the only thing left,
 * and the watchdog is deliberately held off while the modal is open.
 */
import { vi, describe, it, expect, beforeEach } from "vitest";

vi.mock("@symbiosis-lab/moss-ui/ui/utils/open-external", () => ({ openExternal: vi.fn() }));

// Captured so a request can be delivered the way the backend delivers one.
const { listeners } = vi.hoisted(() => ({
  listeners: [] as ((msg: unknown) => void)[],
}));
vi.mock("@symbiosis-lab/moss-ui/ui/utils/moss-events", () => ({
  onMossEvent: async (_kind: string, handler: (msg: unknown) => void) => {
    listeners.push(handler);
    return () => {};
  },
}));

import {
  CredentialModal,
  answerCredentialRequest,
  mountCredentialPromptListener,
  type CredentialRequest,
} from "../credential-modal";

const request = (overrides: Partial<CredentialRequest> = {}): CredentialRequest => ({
  token: 7,
  plugin: "ipfs",
  plugin_name: "IPFS",
  key: "pinata_jwt",
  label: "Pinata API token",
  help_url: null,
  detail: "Pinata says this token is no longer valid.",
  ...overrides,
});

const field = (key: string) =>
  document.querySelector(`input[data-field="${key}"]`) as HTMLInputElement;
const action = (name: string) =>
  document.querySelector(`[data-action="${name}"]`) as HTMLButtonElement;

describe("the credential re-prompt", () => {
  let answer: ReturnType<typeof vi.fn>;
  let store: ReturnType<typeof vi.fn>;

  const ask = (req = request(), stored = true) => {
    store = vi.fn().mockResolvedValue(stored);
    answer = vi.fn();
    answerCredentialRequest(req, { store, answer, open: (m) => m.open() });
  };

  beforeEach(() => {
    document.body.innerHTML = "";
    listeners.length = 0;
    vi.clearAllMocks();
  });

  const mount = async () => {
    const submitCredentialPrompt = vi.fn().mockResolvedValue(null);
    await mountCredentialPromptListener({
      setPluginSecret: vi.fn().mockResolvedValue({ status: "ok" }),
      submitCredentialPrompt,
      abandonCredentialPrompts: vi.fn().mockResolvedValue(null),
    });
    const emit = (req: CredentialRequest) =>
      listeners[0]({ kind: "CredentialRequest", payload: req });
    return { submitCredentialPrompt, emit };
  };

  it("hands the plugin back the value the user typed", async () => {
    ask();
    field("pinata_jwt").value = "tok-2";
    action("save").click();

    await vi.waitFor(() => expect(answer).toHaveBeenCalled());
    expect(store).toHaveBeenCalledWith("ipfs", "pinata_jwt", "tok-2");
    expect(answer).toHaveBeenCalledWith(7, "tok-2");
  });

  it("answers null on cancel rather than leaving the hook parked", () => {
    ask();
    action("cancel").click();
    expect(answer).toHaveBeenCalledWith(7, null);
  });

  it("shows the plugin's reason, as text", () => {
    ask(request({ detail: "<b>revoked</b>" }));
    const reason = document.querySelector('[data-slot="detail"]') as HTMLElement;
    expect(reason.textContent).toBe("<b>revoked</b>");
    expect(reason.querySelector("b")).toBeNull();
  });

  it("asks for the one key the plugin rejected, under the manifest's label", () => {
    ask(request({ key: "w3_token", label: "web3.storage token" }));
    expect(document.querySelectorAll("input.moss-input")).toHaveLength(1);
    expect(field("w3_token")).not.toBeNull();
    expect(document.body.textContent).toContain("web3.storage token");
  });

  it("asks a second plugin's question after the first, never behind it", async () => {
    // Only one modal of a class can hold the screen, so a second request opened
    // straight away would be refused and its plugin would wait forever.
    const { submitCredentialPrompt, emit } = await mount();
    emit(request({ token: 1 }));
    emit(request({ token: 2, key: "w3_token", label: "web3.storage token" }));

    // The queue hands over on a microtask, so the first modal appears here.
    await vi.waitFor(() => expect(field("pinata_jwt")).not.toBeNull());
    expect(document.querySelectorAll("input.moss-input")).toHaveLength(1);

    action("cancel").click();
    await vi.waitFor(() => expect(field("w3_token")).not.toBeNull());
    action("cancel").click();

    await vi.waitFor(() => expect(submitCredentialPrompt).toHaveBeenCalledTimes(2));
    expect(submitCredentialPrompt.mock.calls.map((c) => c[0])).toEqual([1, 2]);
  });

  it("answers rather than hangs when another modal already holds the screen", () => {
    // moss's own first-publish credential modal is up: this request cannot be
    // drawn, and an undrawn question is a plugin parked with the watchdog off.
    new CredentialModal(
      { plugin_name: "IPFS", credentials: [{ key: "other", label: "Other", help_url: null }] },
      async () => true,
      () => {}
    ).open();

    const answer = vi.fn();
    answerCredentialRequest(request(), { store: vi.fn(), answer, open: (m) => m.open() });
    expect(answer).toHaveBeenCalledWith(7, null);
  });

  it("abandons whatever was parked before it starts listening", async () => {
    // A reload takes the modal with it while the plugin's hook stays parked,
    // and nothing else ever ends that wait.
    const abandonCredentialPrompts = vi.fn().mockResolvedValue(null);
    await mountCredentialPromptListener({
      setPluginSecret: vi.fn(),
      submitCredentialPrompt: vi.fn(),
      abandonCredentialPrompts,
    });
    expect(abandonCredentialPrompts).toHaveBeenCalled();
  });
});
