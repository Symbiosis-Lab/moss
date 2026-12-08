/**
 * Unit tests for UIUtils
 *
 * A toast IS an Advisory rendered ephemerally. `showToast`
 * takes an Advisory-shaped `{ what, severity, action? }`; `showAck` is the
 * separate success-styled confirmation surface; `showOrUpdateToast` is the
 * coalescing info/progress status line.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { UIUtils } from "../app";
import { configureToastRuntime, _resetToastRuntime } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";

// Mock Tauri opener plugin - uses openUrl (not open) per actual API
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

describe("UIUtils", () => {
  let container: HTMLElement;

  beforeEach(() => {
    // Create toast container
    container = document.createElement("div");
    container.id = "moss-toast-container";
    document.body.appendChild(container);

    // Clear mocks
    vi.clearAllMocks();
  });

  afterEach(() => {
    _resetToastRuntime();
    // Cleanup tracked toasts
    UIUtils._clearTrackedToasts();

    // Cleanup DOM
    if (container.parentNode) {
      container.parentNode.removeChild(container);
    }
  });

  describe("showToast / showAck", () => {
    test("showAck creates a success-styled confirmation", () => {
      UIUtils.showAck("Test message");

      const toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();
      expect(toast?.classList.contains("success")).toBe(true);
      expect(toast?.textContent).toContain("Test message");
    });

    test("Blocking advisory creates an error toast", () => {
      UIUtils.showToast({ what: "Error message", severity: "Blocking" });

      const toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();
      expect(toast?.classList.contains("error")).toBe(true);
    });

    test("showAck accepts duration via options", () => {
      vi.useFakeTimers();

      UIUtils.showAck("Test", { duration: 5000 });

      const toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();

      // Fast forward past duration
      vi.advanceTimersByTime(5100);

      // Toast should have fade-out class (starts removal animation)
      expect(container.querySelector(".moss-toast.fade-out")).toBeTruthy();

      vi.useRealTimers();
    });

    test("advisory durationMs sets the auto-dismiss timer", () => {
      vi.useFakeTimers();

      UIUtils.showToast({ what: "Test", severity: "NeedsAction", durationMs: 2000 });

      const toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();

      vi.advanceTimersByTime(2100);

      expect(container.querySelector(".moss-toast.fade-out")).toBeTruthy();

      vi.useRealTimers();
    });

    test("renders action link with arrow when action provided", () => {
      const actionUrl = "https://example.github.io/repo";
      UIUtils.showToast({
        what: "Deployed!",
        severity: "ShippedDegraded",
        action: { label: "View site", url: actionUrl },
      });

      const toast = container.querySelector(".moss-toast");
      const action = toast?.querySelector(".moss-toast-action") as HTMLAnchorElement;

      expect(action).toBeTruthy();
      expect(action?.dataset.url).toBe(actionUrl);
      expect(action?.textContent).toContain("View site");
      expect(action?.textContent).toContain("→");
    });

    test("close button removes toast", async () => {
      UIUtils.showAck("Test message");

      const toast = container.querySelector(".moss-toast");
      const closeBtn = toast?.querySelector(".moss-toast-close") as HTMLButtonElement;

      expect(toast).toBeTruthy();
      expect(closeBtn).toBeTruthy();

      // Simulate close click
      closeBtn.click();

      // Should add fade-out class
      expect(toast?.classList.contains("fade-out")).toBe(true);
    });

    test("does nothing if container not found", () => {
      // Remove container
      container.parentNode?.removeChild(container);

      // Should not throw
      expect(() => {
        UIUtils.showAck("Test");
      }).not.toThrow();
    });

    test("action link opens in system browser via the injected opener", async () => {
      const actionUrl = "https://example.github.io/site";
      const openUrlSpy = vi.fn().mockResolvedValue(undefined);
      configureToastRuntime({ openUrl: openUrlSpy });
      UIUtils.showToast({
        what: "Success!",
        severity: "ShippedDegraded",
        action: { label: "View site", url: actionUrl },
      });

      const actionLink = container.querySelector(".moss-toast-action") as HTMLAnchorElement;
      expect(actionLink).toBeTruthy();
      expect(actionLink?.dataset.url).toBe(actionUrl);

      // Create click event
      const clickEvent = new MouseEvent("click", { bubbles: true });
      const preventDefaultSpy = vi.spyOn(clickEvent, "preventDefault");

      actionLink.dispatchEvent(clickEvent);

      expect(preventDefaultSpy).toHaveBeenCalled();

      // The opener is injected (toast-manager imports no Tauri module); the
      // shell installs the real one at startup. Here we assert the click
      // reaches whatever runtime is installed.
      await vi.waitFor(() => {
        expect(openUrlSpy).toHaveBeenCalledWith(actionUrl);
      });
    });

    test("showAck defaults to 3000ms duration", () => {
      vi.useFakeTimers();

      UIUtils.showAck("Test");

      const toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();

      // Should still exist before 3s
      vi.advanceTimersByTime(2900);
      expect(container.querySelector(".moss-toast:not(.fade-out)")).toBeTruthy();

      // Should be fading out after 3s
      vi.advanceTimersByTime(200);
      expect(container.querySelector(".moss-toast.fade-out")).toBeTruthy();

      vi.useRealTimers();
    });

    test("ack toast has SVG checkmark icon", () => {
      UIUtils.showAck("Success!");

      const toast = container.querySelector(".moss-toast");
      const icon = toast?.querySelector(".moss-toast-icon");

      expect(icon).toBeTruthy();
      expect(icon?.querySelector("svg")).toBeTruthy();
    });

    test("Blocking (error) toast does not have checkmark icon", () => {
      UIUtils.showToast({ what: "Error!", severity: "Blocking" });

      const toast = container.querySelector(".moss-toast");
      const icon = toast?.querySelector(".moss-toast-icon");

      expect(icon).toBeNull();
    });

    test("ShippedDegraded (info) toast does not have icon", () => {
      UIUtils.showToast({ what: "Loading...", severity: "ShippedDegraded" });

      const toast = container.querySelector(".moss-toast");
      const icon = toast?.querySelector(".moss-toast-icon");

      expect(icon).toBeNull();
    });

    test("ShippedDegraded maps to the info class", () => {
      UIUtils.showToast({ what: "Processing...", severity: "ShippedDegraded" });

      const toast = container.querySelector(".moss-toast");
      expect(toast?.classList.contains("info")).toBe(true);
    });

    test("NeedsAction maps to the warning class", () => {
      UIUtils.showToast({ what: "Watch out!", severity: "NeedsAction" });

      const toast = container.querySelector(".moss-toast");
      expect(toast?.classList.contains("warning")).toBe(true);
    });

    test("NeedsAction (warning) toast has SVG warning icon", () => {
      UIUtils.showToast({ what: "Watch out!", severity: "NeedsAction" });

      const toast = container.querySelector(".moss-toast");
      const icon = toast?.querySelector(".moss-toast-icon");

      expect(icon).toBeTruthy();
      expect(icon?.querySelector("svg")).toBeTruthy();
    });

    test("NeedsAction (warning) toast does not have error or success class", () => {
      UIUtils.showToast({ what: "Watch out!", severity: "NeedsAction" });

      const toast = container.querySelector(".moss-toast");
      expect(toast?.classList.contains("error")).toBe(false);
      expect(toast?.classList.contains("success")).toBe(false);
    });

    test("close button is the last element in toast", () => {
      UIUtils.showAck("Test message");

      const toast = container.querySelector(".moss-toast") as HTMLElement;
      const lastChild = toast.lastElementChild;
      expect(lastChild?.classList.contains("moss-toast-close")).toBe(true);
    });

    test("icon is the first element in toast", () => {
      UIUtils.showToast({ what: "Test message", severity: "NeedsAction" });

      const toast = container.querySelector(".moss-toast") as HTMLElement;
      const firstChild = toast.firstElementChild;
      expect(firstChild?.classList.contains("moss-toast-icon")).toBe(true);
    });

    test("tracks toast by ID when provided", () => {
      UIUtils.showAck("First", { id: "test-toast" });

      const toast1 = container.querySelector(".moss-toast");
      expect(toast1).toBeTruthy();

      // Creating another toast with same ID replaces the first
      UIUtils.showAck("Second", { id: "test-toast" });

      const toasts = container.querySelectorAll(".moss-toast");
      expect(toasts.length).toBe(1);
      expect(toasts[0]?.textContent).toContain("Second");
    });
  });

  describe("showOrUpdateToast", () => {
    test("creates new toast when ID does not exist", () => {
      UIUtils.showOrUpdateToast("New message", { id: "progress-toast" });

      const toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();
      expect(toast?.textContent).toContain("New message");
    });

    test("updates existing toast message when ID matches", () => {
      // Create initial toast
      UIUtils.showOrUpdateToast("Initial", { id: "progress-toast" });

      let toast = container.querySelector(".moss-toast");
      expect(toast?.textContent).toContain("Initial");

      // Update with same ID
      UIUtils.showOrUpdateToast("Updated", { id: "progress-toast" });

      // Should still be only one toast
      const toasts = container.querySelectorAll(".moss-toast");
      expect(toasts.length).toBe(1);

      // Message should be updated
      toast = container.querySelector(".moss-toast");
      expect(toast?.textContent).toContain("Updated");
    });

    test("resets timeout when updating existing toast", () => {
      vi.useFakeTimers();

      // Create toast with 5s duration
      UIUtils.showOrUpdateToast("First", { id: "test", duration: 5000 });

      // Advance 4 seconds (almost to timeout)
      vi.advanceTimersByTime(4000);

      // Update the toast - this should reset the timeout
      UIUtils.showOrUpdateToast("Second", { id: "test", duration: 5000 });

      // Advance another 4 seconds (would be past original timeout)
      vi.advanceTimersByTime(4000);

      // Toast should still exist (not faded out)
      const toast = container.querySelector(".moss-toast:not(.fade-out)");
      expect(toast).toBeTruthy();
      expect(toast?.textContent).toContain("Second");

      vi.useRealTimers();
    });

    test("an info status line carries the info class", () => {
      UIUtils.showOrUpdateToast("Progress...", { id: "test" });

      const toast = container.querySelector(".moss-toast");
      expect(toast?.classList.contains("info")).toBe(true);
    });
  });

  describe("updateToast", () => {
    test("persistent toast becomes auto-dismissing when updated with duration", () => {
      vi.useFakeTimers();

      // Create a persistent info status line (simulates "Sending logs...")
      UIUtils.showOrUpdateToast("Sending logs...", {
        id: "send-logs",
        persistent: true,
      });

      let toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();
      expect(toast?.textContent).toContain("Sending logs...");
      expect(toast?.classList.contains("info")).toBe(true);

      // Wait a while — toast should NOT auto-dismiss (it's persistent)
      vi.advanceTimersByTime(10000);
      expect(container.querySelector(".moss-toast:not(.fade-out)")).toBeTruthy();

      // Update the toast with success and a duration (simulates async completion)
      UIUtils.updateToast("send-logs", {
        message: "Logs sent successfully",
        type: "success",
        duration: 3000,
      });

      toast = container.querySelector(".moss-toast");
      expect(toast?.textContent).toContain("Logs sent successfully");
      expect(toast?.classList.contains("success")).toBe(true);
      expect(toast?.classList.contains("info")).toBe(false);

      // Should still be visible before duration
      vi.advanceTimersByTime(2900);
      expect(container.querySelector(".moss-toast:not(.fade-out)")).toBeTruthy();

      // Should auto-dismiss after duration
      vi.advanceTimersByTime(200);
      // removeToastById adds fade-out class, then removes after 300ms
      expect(container.querySelector(".moss-toast.fade-out")).toBeTruthy();

      vi.useRealTimers();
    });

    test("persistent toast updated with error variant and duration", () => {
      vi.useFakeTimers();

      // Create persistent info status line
      UIUtils.showOrUpdateToast("Sending logs...", {
        id: "send-logs",
        persistent: true,
      });

      // Update with error
      UIUtils.updateToast("send-logs", {
        message: "Failed to send logs: network error",
        type: "error",
        duration: 5000,
      });

      const toast = container.querySelector(".moss-toast");
      expect(toast?.textContent).toContain("Failed to send logs: network error");
      expect(toast?.classList.contains("error")).toBe(true);

      // Should auto-dismiss after 5 seconds
      vi.advanceTimersByTime(5100);
      expect(container.querySelector(".moss-toast.fade-out")).toBeTruthy();

      vi.useRealTimers();
    });
  });

  describe("removeToastById", () => {
    test("removes existing toast by ID", async () => {
      vi.useFakeTimers();

      // Create tracked toast
      UIUtils.showOrUpdateToast("Test", { id: "removable" });

      const toast = container.querySelector(".moss-toast");
      expect(toast).toBeTruthy();

      // Remove by ID
      UIUtils.removeToastById("removable");

      // Should add fade-out class
      expect(toast?.classList.contains("fade-out")).toBe(true);

      // After animation duration, should be removed from DOM
      vi.advanceTimersByTime(400);
      expect(container.querySelector(".moss-toast")).toBeNull();

      vi.useRealTimers();
    });

    test("does nothing if ID does not exist", () => {
      // Should not throw
      expect(() => {
        UIUtils.removeToastById("nonexistent");
      }).not.toThrow();
    });

    test("clears timeout when removing toast", () => {
      vi.useFakeTimers();

      // Create toast with long duration
      UIUtils.showOrUpdateToast("Test", { id: "test", duration: 60000 });

      // Remove immediately
      UIUtils.removeToastById("test");

      // Advance past original timeout
      vi.advanceTimersByTime(61000);

      // Should not throw or cause issues
      vi.useRealTimers();
    });
  });
});
