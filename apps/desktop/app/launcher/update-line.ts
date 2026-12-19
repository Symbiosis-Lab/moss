// The quiet update line: "moss update ready · Restart" at the foot of the
// launcher's home while an update waits, and under the settings rows always,
// starting with the running version ("moss 0.15.19 · 0.15.21 ready ·
// Restart"). Rust words it (`../../crates/moss-desktop/src/updater/line.rs`); this module only
// draws it, and asks again when Rust signals a change.
import {
  onUpdateLineChanged, readUpdateLine, runUpdateAction, type UpdateLine,
} from "../platform/launcher-window";

export interface UpdateLineDeps {
  read: () => Promise<UpdateLine | null>;
  run: (key: string) => Promise<void>;
  onChanged: (handler: () => void) => Promise<() => void>;
}

const DEFAULT_DEPS: UpdateLineDeps = { read: readUpdateLine, run: runUpdateAction, onChanged: onUpdateLineChanged };

export interface UpdateLineController {
  refresh(): Promise<void>;
  destroy(): void;
}

export function mountUpdateLine(
  host: HTMLElement,
  where: "home" | "settings",
  deps: UpdateLineDeps = DEFAULT_DEPS,
): UpdateLineController {
  host.classList.add("launcher__update");
  let alive = true;

  const draw = (line: UpdateLine | null): void => {
    host.replaceChildren();
    const text = line === null ? null : where === "home" ? line.home : line.settings;
    host.hidden = text === null;
    if (line === null || text === null) return;
    host.append(text);
    const action = line.action;
    if (!action) return;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "moss-link launcher__update-action";
    button.textContent = action.label;
    button.addEventListener("click", () => {
      button.disabled = true;
      void deps.run(action.event).catch(() => { button.disabled = false; });
    });
    host.append(" · ", button);
  };

  const refresh = async (): Promise<void> => {
    const line = await deps.read().catch(() => null);
    if (alive) draw(line);
  };

  let unlisten: (() => void) | null = null;
  void deps.onChanged(() => void refresh()).then((off) => {
    if (alive) unlisten = off;
    else off();
  }, () => {});
  void refresh();

  return {
    refresh,
    destroy() {
      alive = false;
      unlisten?.();
      host.replaceChildren();
    },
  };
}
