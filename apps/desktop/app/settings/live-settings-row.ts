/**
 * One line above a plugin's settings saying whether its service has them:
 * live, saved but not live yet and what to do, or not accepted and which
 * field. When the question itself failed, such as on a settings file that cannot be
 * read, it shows that error. When the service holds settings this computer never sent, it shows
 * both and the person picks.
 */
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { bindAction } from "@symbiosis-lab/moss-ui/ui/shared/ui/run-action";

type Table = Record<string, unknown>;

// The app's answer, as the section that makes the call passes it in: only that side may import the bindings.
export type LiveStatus =
  | { state: "live" }
  | { state: "pending"; reason: string }
  | { state: "refused"; field: string | null; detail: string }
  | { state: "conflict"; folder: unknown; service: unknown; hash: string };

export type Keep = { keep: "folder" | "service"; hash: string };

/** What the row needs of a drawn field to name it: the manifest's words, already translated. */
interface NamedField {
  key: string;
  label?: string | null;
  fields?: NamedField[];
}

export interface LiveSettingsOptions {
  fields: NamedField[];
  /** Ask where the settings stand, sending what is unsent; `null` when the plugin has none to send. */
  status(keep: Keep | null): Promise<LiveStatus | null>;
  /** Words for a reason only the host knows; an error comes back as it is. */
  reason(key: string): string;
  /** The folder took the service's settings, so what is drawn is stale. */
  adopted(): void;
}

const RETRY_MS = 30_000;
/** How long "live" may stand while a save is still on its way. */
const SLOW_MS = 1_000;
const PASSING = new Set(["offline", "unavailable"]);

const isTable = (v: unknown): v is Table => typeof v === "object" && v !== null && !Array.isArray(v);

/** "Opening hours, Monday" for `open.mon`. */
function nameOf(fields: NamedField[], path: string): string {
  const names: string[] = [];
  let level: NamedField[] = fields;
  for (const step of path.split(".")) {
    const field = level.find((f) => f.key === step);
    names.push(field?.label || step);
    level = field?.fields ?? [];
  }
  return names.join(", ");
}

function shown(fields: NamedField[], path: string, value: unknown): string {
  if (Array.isArray(value)) return value.join(", ");
  if (isTable(value)) {
    const inside = path.split(".").reduce<NamedField[]>((level, step) => level.find((f) => f.key === step)?.fields ?? [], fields);
    const order = (key: string) => { const at = inside.findIndex((f) => f.key === key); return at < 0 ? inside.length : at; };
    const days = Object.keys(value).sort((a, b) => order(a) - order(b));
    return days.map((key) => `${nameOf(inside, key)} ${shown(inside, key, value[key])}`).join("; ");
  }
  return value === undefined ? "–" : String(value);
}

/** One side of a conflict: the keys the two copies differ in. */
function side(title: string, own: Table, other: Table, fields: NamedField[]): HTMLElement {
  const box = document.createElement("div");
  const head = document.createElement("strong");
  head.textContent = title;
  const list = document.createElement("dl");
  for (const key of new Set([...Object.keys(own), ...Object.keys(other)])) {
    const [mine, theirs] = [shown(fields, key, own[key]), shown(fields, key, other[key])];
    if (mine === theirs) continue;
    const name = document.createElement("dt");
    name.textContent = nameOf(fields, key);
    const value = document.createElement("dd");
    value.textContent = mine;
    list.append(name, value);
  }
  box.append(head, list);
  return box;
}

/** The row, and `refresh` to call after a save. */
export function createLiveSettingsRow(options: LiveSettingsOptions): { element: HTMLElement; refresh: (keep?: Keep) => Promise<void> } {
  const element = document.createElement("div");
  element.className = "moss-live-settings";
  element.hidden = true;
  const line = document.createElement("p");
  line.setAttribute("role", "status");
  const choice = document.createElement("div");
  choice.className = "moss-live-settings__choice";
  element.append(line, choice);

  let asked = 0;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let slow: ReturnType<typeof setTimeout> | undefined;

  const draw = (now: LiveStatus | null) => {
    element.hidden = now === null;
    choice.replaceChildren();
    if (!now) return;
    element.dataset.state = now.state;
    if (now.state === "live") line.textContent = t("live_settings.live");
    if (now.state === "pending") line.textContent = `${t("live_settings.pending")} ${options.reason(now.reason)}`;
    if (now.state === "refused") {
      line.textContent = t("live_settings.refused", { field: now.field ? nameOf(options.fields, now.field) : now.detail });
    }
    if (now.state === "conflict") {
      line.textContent = t("live_settings.conflict");
      const [folder, service] = [isTable(now.folder) ? now.folder : {}, isTable(now.service) ? now.service : {}];
      const pick = (keep: Keep["keep"], label: string) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "moss-btn";
        button.dataset.action = `keep-${keep}`;
        button.textContent = label;
        bindAction(button, { name: "settings.live-keep", run: () => refresh({ keep, hash: now.hash }) });
        return button;
      };
      const here = side(t("live_settings.here"), folder, service, options.fields);
      here.append(pick("folder", t("live_settings.keep_here")));
      const there = side(t("live_settings.there"), service, folder, options.fields);
      there.append(pick("service", t("live_settings.keep_there")));
      choice.append(here, there);
    }
  };

  const refresh = async (keep?: Keep): Promise<void> => {
    const mine = ++asked;
    clearTimeout(retry);
    clearTimeout(slow);
    if (element.dataset.state === "live") {
      slow = setTimeout(() => {
        element.dataset.state = "pending";
        line.textContent = t("live_settings.pending");
      }, SLOW_MS);
    }
    let now: LiveStatus | null;
    try {
      now = await options.status(keep ?? null);
    } catch (error) {
      if (mine !== asked) return;
      clearTimeout(slow);
      element.hidden = false;
      element.dataset.state = "refused";
      choice.replaceChildren();
      line.textContent = options.reason(error instanceof Error ? error.message : String(error));
      return;
    }
    if (keep?.keep === "service" && now?.state === "live") options.adopted();
    if (mine !== asked) return;
    clearTimeout(slow);
    draw(now);
    if (now?.state === "pending" && PASSING.has(now.reason)) {
      retry = setTimeout(() => { if (element.isConnected) void refresh(); }, RETRY_MS);
    }
  };
  return { element, refresh };
}
