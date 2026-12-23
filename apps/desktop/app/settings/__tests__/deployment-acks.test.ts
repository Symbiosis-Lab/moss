/**
 * Tests that in-flow completion confirmations stay inline.
 *
 * email-verified & domain-purchased confirm via their own inline state
 * transitions; they MUST NOT emit a redundant shelf ack.
 */

import { beforeEach, describe, expect, it, vi } from "vitest";

// Mock all external deps up front (vitest hoists these).
vi.mock("../../bindings", () => ({
  commands: {
    saveDomainSelection: vi.fn().mockResolvedValue({ status: "ok" }),
    getDomainStatus: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    getDeploymentStatus: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    getDomainStatusForHost: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    getIdentity: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    getAssignableDomains: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    linkEmailToIdentity: vi.fn().mockResolvedValue({ status: "ok" }),
    checkEmailVerification: vi.fn().mockResolvedValue({ status: "ok", data: { status: "verified" } }),
    checkSubscriptionStatus: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  },
}));

vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", () => ({
  showToast: vi.fn(),
  showAck: vi.fn(),
  showOrUpdateToast: vi.fn(),
  removeToastById: vi.fn(),
}));

vi.mock("../../identity/reconcile-store", () => ({
  reconcileStore: {
    getSnapshot: vi.fn().mockReturnValue(null),
    subscribe: vi.fn().mockReturnValue(() => {}),
  },
}));

vi.mock("./deployment/reverify-modal", () => ({
  ReverifyConfirmModal: vi.fn().mockImplementation(() => ({
    open: vi.fn(),
    destroy: vi.fn(),
  })),
}));

vi.mock("./deployment/setup-panel", () => ({
  SetupPanel: vi.fn().mockImplementation(() => ({
    mount: vi.fn(),
    update: vi.fn(),
    unmount: vi.fn(),
  })),
}));

vi.mock("./deployment/combo-search-controller", () => ({
  ComboSearchController: vi.fn().mockImplementation(() => ({
    open: vi.fn(),
    close: vi.fn(),
    destroy: vi.fn(),
  })),
}));

vi.mock("./deployment/caption", () => ({
  computeDomainCaption: vi.fn().mockReturnValue({ text: "", warning: null }),
  isWaitingForDns: vi.fn().mockReturnValue(false),
  escapeHtml: (s: string) => s,
}));

vi.mock("./domain-flow-state", () => ({
  initialState: { phase: "empty" },
  selectForPurchase: vi.fn().mockReturnValue({ phase: "empty" }),
  paymentSucceeded: vi.fn().mockReturnValue({ phase: "empty" }),
  cancelCheckout: vi.fn().mockReturnValue({ phase: "empty" }),
  paymentFailed: vi.fn().mockReturnValue({ phase: "empty" }),
  isInCheckout: vi.fn().mockReturnValue(false),
}));

import { showAck, showToast } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { DeploymentSection } from "../sections/deployment";

describe("purchase/verify confirm INLINE, never the shelf", () => {
  let section: DeploymentSection;

  beforeEach(() => {
    vi.clearAllMocks();
    document.body.innerHTML = "";
    section = new DeploymentSection("/test/folder");
  });

  describe("handlePurchaseSuccess → inline (no shelf ack)", () => {
    it("does NOT call showAck/showToast; runs the inline path (closePurchaseFlow + refresh)", async () => {
      const refresh = vi.fn().mockResolvedValue(undefined);
      const closePurchaseFlow = vi.fn();
      (section as any).refresh = refresh;
      (section as any).closePurchaseFlow = closePurchaseFlow;
      (section as any).folderPath = "/test/folder";

      await (section as any).handlePurchaseSuccess("my-domain.com");

      // The connecting job and the terminal "is live" ack are the feedback; the
      // purchase step itself confirms inline via the refreshed domain row.
      expect(showAck).not.toHaveBeenCalled();
      expect(showToast).not.toHaveBeenCalled();
      expect(closePurchaseFlow).toHaveBeenCalled();
      expect(refresh).toHaveBeenCalled();
    });
  });

  describe("email verification → inline verified state (no shelf ack)", () => {
    it("onInlineVerified moves to the verified state and fires NO shelf ack", () => {
      const container = document.createElement("div");
      container.innerHTML = `
        <div class="moss-settings__grid"></div>
        <div data-slot="domain-body"></div>
      `;
      document.body.appendChild(container);
      (section as any).container = container;
      (section as any).grid = container.querySelector(".moss-settings__grid");
      (section as any).domainBodySlot = container.querySelector('[data-slot="domain-body"]');
      const closePurchaseFlow = vi.fn();
      (section as any).closePurchaseFlow = closePurchaseFlow;

      (section as any).onInlineVerified("alice@example.com");

      // The inline confirmation IS the verified-state transition: the
      // widget disappears and the caption/checkout paths take over.
      expect((section as any).emailState).toEqual({ kind: "verified", email: "alice@example.com" });
      expect(closePurchaseFlow).toHaveBeenCalled();
      // No double-signal on the shelf.
      expect(showAck).not.toHaveBeenCalled();
      expect(showToast).not.toHaveBeenCalled();
    });
  });
});
