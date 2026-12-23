import type { ActionPanelOpened, PanelTaskWire } from "@symbiosis-lab/moss-ui";
import { host } from "@symbiosis-lab/moss-ui/ui/host";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { OverlaySlot } from "@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot";
import { applyProgressBar } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-dom";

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
    this.slot?.querySelector(".moss-import-progress")?.remove();
    this.slot?.setAttribute("aria-hidden", "true");
    this.slot = undefined;
  }

  private render(): void {
    const { slot, task } = this;
    const state = task?.state;
    if (!slot || (state && state.state !== "running")) return;
    let view = slot.querySelector<HTMLElement>(".moss-import-progress");
    if (!view) {
      view = document.createElement("div");
      view.className = "moss-import-progress";
      view.innerHTML = '<p role="status"></p><div role="progressbar"></div>';
      slot.append(view);
      slot.setAttribute("aria-hidden", "false");
    }
    // The shell can recover a loading panel before its first task update.
    if (task && !view.querySelector("time")) {
      view.append(document.createElement("time"));
      const cancel = host.cancelTask;
      if (cancel) {
        const stop = document.createElement("button");
        stop.type = "button";
        stop.className = "moss-quiet-button";
        stop.textContent = t("progress.stop_import");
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
        view.append(stop);
      }
    }
    const message = state?.message || `Ghost · ${t("progress.working")}`;
    const label = view.querySelector("p")!;
    if (label.textContent !== message) label.textContent = message;
    const track = view.querySelector<HTMLElement>("[role=progressbar]")!;
    track.setAttribute("aria-label", message);
    const fraction = state?.fraction;
    const percent = fraction == null ? -1 : Math.round(fraction * 100);
    if (percent < 0) track.removeAttribute("aria-valuenow");
    else track.setAttribute("aria-valuenow", String(percent));
    applyProgressBar(track, percent);
    if (!task) return;
    const seconds = Math.floor(task.started_at_ms / 1000);
    const clock = view.querySelector("time")!;
    clock.dateTime = `PT${seconds}S`;
    clock.textContent = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  }
}
