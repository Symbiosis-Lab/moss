/**
 * One line above a plugin's settings saying whether its service has them:
 * which are live, saved but not live yet and what to do, or not accepted and
 * which field. When the question itself failed, such as on a settings file that cannot be
 * read, it shows that error. When the service holds settings this computer never sent, it shows
 * both and the person picks.
 */
import { getLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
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
  group?: string | null;
  unit?: string | null;
  placeholder?: string | null;
  fields?: NamedField[];
}

export interface LiveSettingsOptions {
  fields: NamedField[];
  /** The top-level keys the service applies. */
  keys: string[];
  /** Ask where the settings stand, sending what is unsent; `null` when the plugin has none to send. */
  status(keep: Keep | null): Promise<LiveStatus | null>;
  /** Words for a reason only the host knows; an error comes back as it is. */
  reason(key: string): string;
  /** The folder took the service's settings, so what is drawn is stale. */
  adopted(): void;
}

const RETRY_MS = 30_000;

const isTable = (v: unknown): v is Table => typeof v === "object" && v !== null && !Array.isArray(v);

/** The fields along `path`, a key the manifest does not draw standing for itself. */
function along(fields: NamedField[], path: string[]): NamedField[] {
  const steps: NamedField[] = [];
  let level = fields;
  for (const key of path) {
    const field = level.find((f) => f.key === key) ?? { key };
    steps.push(field);
    level = field.fields ?? [];
  }
  return steps;
}

const labelOf = (field: NamedField) => field.label || field.key;

/** What the service applies, by the headings the form shows: a group stands for its fields when all of them are. */
function liveNames(fields: NamedField[], keys: string[]): string {
  const live = (f: NamedField) => keys.includes(f.key);
  const whole = (group: string) => fields.every((f) => f.group !== group || live(f));
  const names = new Set(fields.filter(live).map((f) => (f.group && whole(f.group) ? f.group : labelOf(f))));
  return new Intl.ListFormat(getLocale(), { type: "unit" }).format(names);
}

function refusal(fields: NamedField[], path: string | null, detail: string): string {
  if (!path) return t("live_settings.refused", { field: detail });
  const steps = along(fields, path.split("."));
  const field = steps.map(labelOf).join(", ");
  const example = steps.at(-1)?.placeholder;
  return example ? t("live_settings.refused_like", { field, example }) : t("live_settings.refused", { field });
}

/** A value's parts, each kept on one line. */
function shown(value: unknown, unit?: string | null): string[] {
  if (Array.isArray(value)) return value.length > 0 ? value.map(String) : ["–"];
  if (typeof value === "boolean") return [t(value ? "chip.ui.on" : "chip.ui.off")];
  if (value === undefined) return ["–"];
  return [unit ? `${String(value)} ${unit}` : String(value)];
}

const inOrder = (keys: string[], fields: NamedField[]) => {
  const at = (key: string) => { const i = fields.findIndex((f) => f.key === key); return i < 0 ? fields.length : i; };
  return [...new Set(keys)].sort((a, b) => at(a) - at(b));
};

/** One side of a conflict: what the two copies differ in, in the form's order, so both sides have the same lines. */
function side(title: string, own: Table, other: Table, fields: NamedField[]): HTMLElement {
  const box = document.createElement("section");
  const head = document.createElement("strong");
  head.textContent = title;
  const list = document.createElement("dl");
  const differs = (a: unknown, b: unknown) => shown(a).join() !== shown(b).join();
  const say = (parts: string[], name?: string) => {
    const dd = document.createElement("dd");
    if (name) dd.append(Object.assign(document.createElement("span"), { textContent: name }));
    const value = document.createElement("span");
    parts.forEach((part, i) => value.append(...(i ? [", "] : []), Object.assign(document.createElement("bdi"), { textContent: part })));
    dd.append(value);
    return dd;
  };
  for (const key of inOrder([...Object.keys(own), ...Object.keys(other)], fields)) {
    const [mine, theirs] = [own[key], other[key]];
    const field = along(fields, [key])[0]!;
    const name = Object.assign(document.createElement("dt"), { className: "moss-settings-section-title", textContent: labelOf(field) });
    if (isTable(mine) || isTable(theirs)) {
      const [a, b] = [isTable(mine) ? mine : {}, isTable(theirs) ? theirs : {}];
      const inside = field.fields ?? [];
      const lines = inOrder([...Object.keys(a), ...Object.keys(b)], inside).filter((k) => differs(a[k], b[k]));
      if (lines.length > 0) list.append(name, ...lines.map((k) => { const at = along(inside, [k])[0]!; return say(shown(a[k], at.unit), labelOf(at)); }));
    } else if (differs(mine, theirs)) {
      list.append(name, say(shown(mine, field.unit)));
    }
  }
  box.append(head, list);
  return box;
}

export interface LiveSettingsRow {
  element: HTMLElement;
  /** Ask where the settings stand. */
  refresh(): Promise<void>;
  /** The folder's settings changed: they are not live until the service says so. */
  changed(): Promise<void>;
}

export function createLiveSettingsRow(options: LiveSettingsOptions): LiveSettingsRow {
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
  let drawn: string | undefined;

  const draw = (now: LiveStatus | null) => {
    // The same answer again leaves the buttons, and the keyboard on them, where they are.
    if (JSON.stringify(now) === drawn) return;
    drawn = JSON.stringify(now);
    element.hidden = now === null;
    choice.replaceChildren();
    if (!now) return;
    element.dataset.state = now.state;
    if (now.state === "live") line.textContent = t("live_settings.live", { names: liveNames(options.fields, options.keys) });
    if (now.state === "pending") line.textContent = `${t("live_settings.pending")} ${now.reason && options.reason(now.reason)}`.trim();
    if (now.state === "refused") line.textContent = refusal(options.fields, now.field, now.detail);
    if (now.state === "conflict") {
      line.textContent = t("live_settings.conflict");
      const [folder, service] = [isTable(now.folder) ? now.folder : {}, isTable(now.service) ? now.service : {}];
      const pick = (keep: Keep["keep"], label: string) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "moss-btn";
        button.dataset.action = `keep-${keep}`;
        button.textContent = label;
        bindAction(button, { name: "settings.live-keep", run: () => ask({ keep, hash: now.hash }) });
        return button;
      };
      const here = side(t("live_settings.here"), folder, service, options.fields);
      here.append(pick("folder", t("live_settings.keep_here")));
      const there = side(t("live_settings.there"), service, folder, options.fields);
      there.append(pick("service", t("live_settings.keep_there")));
      choice.append(here, there);
    }
  };

  const ask = async (keep?: Keep): Promise<void> => {
    const mine = ++asked;
    clearTimeout(retry);
    let now: LiveStatus | null;
    try {
      now = await options.status(keep ?? null);
    } catch (error) {
      if (mine !== asked) return;
      drawn = undefined;
      element.hidden = false;
      element.dataset.state = "refused";
      choice.replaceChildren();
      line.textContent = options.reason(error instanceof Error ? error.message : String(error));
      return;
    }
    if (keep?.keep === "service" && now?.state === "live") options.adopted();
    if (mine !== asked) return;
    draw(now);
    if (now?.state === "pending" && now.reason === "unavailable") {
      retry = setTimeout(() => { if (element.isConnected) void ask(); }, RETRY_MS);
    }
  };
  return {
    element,
    refresh: () => ask(),
    changed: () => {
      if (element.dataset.state === "live") draw({ state: "pending", reason: "" });
      return ask();
    },
  };
}
