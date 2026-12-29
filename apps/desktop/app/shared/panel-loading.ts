import type { ActionPanelOpened, PanelTaskWire } from "@symbiosis-lab/moss-ui";
import { host } from "@symbiosis-lab/moss-ui/ui/host";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { OverlaySlot, renderScreen } from "@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot";
import { actionButton, actionsRow, meter, metaLineOf, screenShell } from "@symbiosis-lab/moss-ui/ui/preview/screen/shell";

// A page load has no percentage, so the sign-in line measures the wait against
// the usual one and stops short of the end: only the form arriving finishes it.
const SIGN_IN_USUAL_SECONDS = 15;
const SIGN_IN_HOLD = 0.9;

// A task tick can precede either the sign-in panel or the transfer panel.
// Only a panel event can raise the cover over the native slot.
export class PanelLoading {
  private grid = new OverlaySlot();
  private task?: PanelTaskWire;
  private slot?: HTMLElement;
  private signIn = false;

  raise(panel: ActionPanelOpened): void {
    const el = document.getElementById("moss-panel-loading");
    if (!el) return;
    this.reset();
    this.grid.raise(el);
    if (panel.login === "ghost" || (panel.login == null && panel.title === "Ghost")) {
      this.slot = el;
      this.signIn = panel.login === "ghost";
      if (this.task || panel.login === "ghost") this.render();
    }
  }

  clear(): void {
    this.reset();
    this.task = undefined;
    this.grid.clear(document.getElementById("moss-panel-loading"));
  }

  update(wire: PanelTaskWire): void {
    if (wire.scope !== "preview" || wire.kind !== "import" || wire.window_id !== "main") return;
    if (wire.title !== "Ghost" && this.task?.id !== wire.id) return;
    if (wire.state.state !== "running") {
      if (wire.id === this.task?.id) {
        this.task = undefined;
        this.reset();
      }
      return;
    }
    if (this.task && this.task.id !== wire.id) return;
    this.task = wire;
    this.render();
  }

  private reset(): void {
    if (this.slot) renderScreen(this.slot, "");
    this.slot?.setAttribute("aria-hidden", "true");
    this.slot = undefined;
  }

  private render(): void {
    const { slot, task } = this;
    const state = task?.state;
    if (!slot || (state && state.state !== "running")) return;
    const message = state?.message || `Ghost · ${t("progress.working")}`;
    let view = slot.querySelector<HTMLElement>(".moss-waiting-screen");
    if (!view) {
      // The placeholder keeps the meta line and its live region in the markup.
      renderScreen(slot, screenShell({ title: message, meter: meter("unknown"), below: metaLineOf(" "), crossing: true }));
      view = slot.querySelector<HTMLElement>(".moss-waiting-screen")!;
      slot.setAttribute("aria-hidden", "false");
    }
    // The shell can recover a loading panel before its first task update.
    const cancel = host.cancelTask;
    if (task && cancel && !view.querySelector("button")) {
      view.querySelector(".moss-waiting-screen__stack--below")!
        .insertAdjacentHTML("beforeend", actionsRow([actionButton("moss-waiting-stop", t("progress.stop_import"))]));
      const stop = view.querySelector("button")!;
      stop.onclick = async () => {
        stop.disabled = true;
        try {
          const result = await cancel(task.id);
          if (result.status === "error") throw new Error(result.error);
        } catch (error) {
          stop.disabled = false;
          console.warn("Could not stop import", error);
        }
      };
    }

    const seconds = task ? Math.floor(task.started_at_ms / 1000) : 0;
    const expected = !task || !this.signIn ? ""
      : seconds > SIGN_IN_USUAL_SECONDS ? t("progress.longer_than_usual")
      : t("progress.usual_wait", { seconds: SIGN_IN_USUAL_SECONDS });
    const clock = task ? `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}` : "";
    setText(view, "[data-title]", message);
    setText(view, "[data-meta]", [clock, expected].filter(Boolean).join(" · "));
    // Without the clock, so it is read on change and not once a second.
    setText(view, "[data-meta-live]", [message, expected].filter(Boolean).join(" · "));

    const real = state?.fraction;
    const fraction = real ?? (task && this.signIn
      ? Math.min(task.started_at_ms / (SIGN_IN_USUAL_SECONDS * 1000), 1) * SIGN_IN_HOLD
      : null);
    const track = view.querySelector<HTMLElement>(".moss-waiting-screen__meter")!;
    track.dataset.mode = fraction == null ? "unknown" : "live";
    track.querySelector<HTMLElement>(".moss-waiting-screen__meter-fill")!.style.width = `${((fraction ?? 0) * 100).toFixed(2)}%`;
    track.setAttribute("role", "progressbar");
    track.setAttribute("aria-label", message);
    // Only a counted fraction is announced as a value; elapsed time is not progress.
    if (real == null) track.removeAttribute("aria-valuenow");
    else track.setAttribute("aria-valuenow", String(Math.round(real * 100)));
  }
}

function setText(view: HTMLElement, selector: string, text: string): void {
  const el = view.querySelector(selector)!;
  if (el.textContent !== text) el.textContent = text;
}
