/**
 * The launcher's import door: one form that every launcher way in fills (New
 * site… > From an existing site, File > Import from URL…, `moss://import`, a
 * pasted or dropped address, a dropped export file).
 *
 * Show the host before fetching. A pasted site goes straight to the picker
 * unless recognition finds another host or sign-in origin.
 */
import type { ImportSource, WaitingChoice } from "../platform/site-creation";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

export interface ImportDoorDeps {
  available(): boolean;
  onClose?(): void;
  exclusive<T>(action: () => Promise<T>): Promise<T | undefined>;
  /** `typed`: the person typed, pasted or edited the address; false when a link filled it. */
  inspect(source: string, typed: boolean): Promise<ImportSource>;
  pickTarget(): Promise<string | null>;
  /** The system file picker for an export, or null when nothing was chosen. */
  pickFile(): Promise<string | null>;
  /** `waiting` asks the person what to do with readers an earlier import left. */
  start(source: string, typed: boolean, path: string, found: ImportSource, waiting: (readers: number) => Promise<WaitingChoice>): Promise<void>;
}

// Ghost and WordPress are names, the same in every language.
const kindName = (kind: ImportSource["kind"]): string => ({
  ghost: "Ghost",
  wordpress: "WordPress",
  site: t("launcher.import.kind_site"),
  file: t("launcher.import.kind_file"),
})[kind];

/** A bare host gets `https://`; anything but http(s) to a dotted host (or
 *  localhost) without user info is refused, so a pasted word is not an address. */
export function importAddress(value: string): URL {
  const source = value.trim();
  const url = new URL(source.includes(":") ? source : `https://${source}`);
  const host = url.hostname;
  if (!["http:", "https:"].includes(url.protocol) || !(host.includes(".") || host === "localhost")
    || url.username || url.password) {
    throw new Error(t("launcher.import.bad_address"));
  }
  return url;
}

/** A single dropped `.zip` or `.xml` (a WordPress export) is a candidate
 *  export; Rust decides what it holds. */
export function importDropSource(paths: string[]): string | null {
  const [path] = paths;
  return paths.length === 1 && /(?:^\/|^[a-z]:[\\/]).*\.(?:zip|xml)$/i.test(path) ? path : null;
}

const fileName = (path: string): string => path.split(/[\\/]/).pop() || path;

/** What `source` is, as the door says it. */
export function describeSource(found: ImportSource, source: string): string {
  const parts = [found.host || found.title || fileName(source), kindName(found.kind)];
  if (found.local) parts.push(t("launcher.import.local"));
  const admin = found.admin ? new URL(found.admin) : null;
  if (admin && (admin.hostname !== found.host || admin.origin !== new URL(source).origin)) {
    parts.push(t("launcher.import.admin_host", { host: admin.origin }));
  }
  return parts.join(" · ");
}

/** One state at a time. `inspecting` and `starting` are waits; `waiting`
 *  holds the answer to the readers question an import is paused on. */
type Phase =
  | { at: "editing" }
  | { at: "inspecting" }
  | { at: "recognised"; found: ImportSource }
  | { at: "starting" }
  | { at: "waiting"; answer: (choice: WaitingChoice) => void };

export function mountImportDoor(host: HTMLElement, deps: ImportDoorDeps) {
  host.innerHTML = `<form class="launcher__import" hidden>
    <label><span></span><input class="moss-input" type="text" autocomplete="off" spellcheck="false"></label>
    <button type="button" class="launcher__cta launcher__choose-file"></button>
    <p class="launcher__status" aria-live="polite"></p>
    <div class="launcher__actions"><button type="submit" class="launcher__cta"></button>
    <button type="button" class="launcher__cta"></button></div>
  </form>`;
  const form = host.querySelector("form")!;
  const label = host.querySelector("label span")!;
  const input = host.querySelector("input")!;
  const status = host.querySelector("p")!;
  const submit = host.querySelector<HTMLButtonElement>("button[type=submit]")!;
  const cancel = host.querySelector<HTMLButtonElement>(".launcher__actions button[type=button]")!;
  const choose = host.querySelector<HTMLButtonElement>(".launcher__choose-file")!;
  choose.textContent = t("launcher.import.choose_file");

  // Bumped on every edit, offer and close, so a late answer for an earlier
  // source is dropped instead of being shown or acted on.
  let revision = 0;
  let phase: Phase = { at: "editing" };
  // A link's address is not the person's own site until they edit it.
  let linked = false;

  // The source can still be changed: not while starting or answering a question.
  const editable = (p: Phase): boolean => p.at === "editing" || p.at === "recognised";
  const isFile = (): boolean => input.readOnly;
  const source = (): string => (isFile() ? input.value : importAddress(input.value).href);
  const enter = (next: Phase): void => {
    phase = next;
    submit.disabled = next.at === "inspecting" || next.at === "starting";
    cancel.disabled = next.at === "starting";
    input.disabled = next.at === "starting" || next.at === "waiting";
    choose.hidden = !editable(next);
    submit.textContent = next.at === "recognised" || next.at === "starting" ? t("launcher.import.bring_in")
      : next.at === "waiting" ? t("panel.discard") : t("launcher.import.continue");
    cancel.textContent = next.at === "waiting" ? t("launcher.import.public_only") : t("dialog.cancel");
  };
  const preview = (): void => {
    enter({ at: "editing" });
    try { status.textContent = isFile() ? fileName(input.value) : importAddress(input.value).host; }
    catch { status.textContent = ""; }
  };
  const close = (): void => {
    if (phase.at === "starting") return;
    if (phase.at === "waiting") phase.answer(null);
    revision++;
    form.hidden = true;
    enter({ at: "editing" });
    deps.onClose?.();
  };
  const fill = (value: string, isFile: boolean, fromLink: boolean): void => {
    revision++;
    input.value = value;
    input.readOnly = isFile;
    linked = fromLink;
    preview();
  };
  // Shown while an import is paused on readers an earlier import left.
  const waiting = (readers: number): Promise<WaitingChoice> => new Promise((answer) => {
    status.textContent = readers === 1 ? t("launcher.import.readers_waiting_one")
      : t("launcher.import.readers_waiting_other", { count: readers });
    enter({ at: "waiting", answer: (choice) => { enter({ at: "starting" }); answer(choice); } });
  });

  input.addEventListener("input", () => { revision++; linked = false; preview(); });
  choose.addEventListener("click", () => {
    if (!editable(phase)) return;
    void deps.pickFile().then((path) => { if (path && !form.hidden) fill(path, true, false); });
  });
  cancel.addEventListener("click", () => (phase.at === "waiting" ? phase.answer("public") : close()));
  form.addEventListener("keydown", (event) => { if (event.key === "Escape") close(); });
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (phase.at === "waiting") return phase.answer("discard");
    if (!editable(phase) || !deps.available()) return;
    const mine = revision;
    const typed = !linked;
    let from: string;
    try { from = source(); }
    catch { status.textContent = t("launcher.import.bad_address"); return; }
    let found = phase.at === "recognised" ? phase.found : null;
    enter({ at: found ? "starting" : "inspecting" });
    const stale = (): boolean => revision !== mine || form.hidden;
    void deps.exclusive(async () => {
      if (!found) {
        found = await deps.inspect(from, typed);
        if (stale()) return;
        status.textContent = describeSource(found, from);
        const site = typed && !isFile() ? new URL(from) : null;
        if (!site || site.hostname !== found.host || (found.admin && new URL(found.admin).origin !== site.origin)) {
          return enter({ at: "recognised", found });
        }
        enter({ at: "starting" });
      }
      const path = await deps.pickTarget();
      if (!path || stale()) return enter({ at: "recognised", found });
      await deps.start(from, typed, path, found, waiting);
      form.hidden = true;
    }).catch((error: unknown) => {
      if (stale()) return;
      status.textContent = typeof error === "string" ? error : t("launcher.import.failed");
      enter(found ? { at: "recognised", found } : { at: "editing" });
    }).finally(() => {
      if (form.hidden) {
        enter({ at: "editing" });
        deps.onClose?.();
      } else if (phase.at === "inspecting" || phase.at === "starting") {
        enter({ at: "editing" });
      }
    });
  });

  return {
    get isOpen() { return !form.hidden; },
    /** Show `value` (an address, or a file path when `isFile`; `fromLink` when a
     *  `moss://import` link gave it); false when busy. */
    offer(value = "", isFile = false, fromLink = false): boolean {
      if (!editable(phase)) return false;
      if (!deps.available()) return false;
      label.textContent = t("launcher.import.address");
      form.hidden = false;
      fill(value, isFile, fromLink);
      input.focus();
      return true;
    },
  };
}
