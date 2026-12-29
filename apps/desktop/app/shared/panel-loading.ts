import type { ActionPanelOpened, PanelTaskWire } from "@symbiosis-lab/moss-ui";
import { host } from "@symbiosis-lab/moss-ui/ui/host";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { OverlaySlot, renderScreen } from "@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot";
import { actionButton, actionsRow, applyScreenValues, meter, metaLineOf, screenShell } from "@symbiosis-lab/moss-ui/ui/preview/screen/shell";

// A task tick can precede either the sign-in panel or the transfer panel.
// Only a panel event can raise the cover over the native slot.
export class PanelLoading {
  private grid = new OverlaySlot();
  private task?: PanelTaskWire;
  private slot?: HTMLElement;

  raise(panel: ActionPanelOpened): void {
    const el = document.getElementById("moss-panel-loading");
    if (!el) return;
    this.reset();
    this.grid.raise(el);
    if (panel.login === "ghost" || (panel.login == null && panel.title === "Ghost")) {
      this.slot = el;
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
    const seconds = task ? Math.floor(task.started_at_ms / 1000) : 0;
    const fraction = state?.fraction == null ? undefined : { value: Math.round(state.fraction * 100), max: 100 };
    const values = {
      title: message,
      // Without the clock, so it is read on change and not once a second.
      spoken: message,
      meta: task ? `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}` : "",
      fraction,
    };
    if (!slot.querySelector(".moss-waiting-screen") || !applyScreenValues(slot, values, true)) {
      // Carried over, so a new screen keeps a pressed Stop pressed.
      const actions = slot.querySelector(".moss-waiting-screen__actions");
      const bar = meter(fraction ? "live" : "unknown", fraction, message);
      renderScreen(slot, screenShell({ title: message, meter: bar, below: metaLineOf(values.meta), crossing: true }));
      applyScreenValues(slot, values, true);
      if (actions) slot.querySelector(".moss-waiting-screen__stack--below")!.append(actions);
      slot.setAttribute("aria-hidden", "false");
    }
    // The shell can recover a loading panel before its first task update.
    const cancel = host.cancelTask;
    if (task && cancel && !slot.querySelector("button")) {
      slot.querySelector(".moss-waiting-screen__stack--below")!
        .insertAdjacentHTML("beforeend", actionsRow([actionButton("moss-waiting-stop", t("progress.stop_import"))]));
      const stop = slot.querySelector("button")!;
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
  }
}
