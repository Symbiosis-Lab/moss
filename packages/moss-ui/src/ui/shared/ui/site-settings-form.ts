/**
 * site-settings-form.ts — a plugin's `site_settings`, drawn from its manifest
 * and written into the plugin's own table of the site's config.
 *
 * The form holds no copy to save from: every commit sends the key paths it
 * changed, and the host writes them into the file as it is on disk, so
 * another writer's edit between two commits is kept. The table passed in is
 * updated only after a write lands, so `when` reads what the file holds.
 */

import { createFieldRow, currencyAmong, drawFieldInput, whenMatches, type FieldInput, type SiteSettingField as SettingField, type SettingValue } from "./setting-field-input";
import { createPillInput } from "./pill-select";
import { createToggle } from "./toggle";
import { bindAction } from "./run-action";
import { createDisclosureRow, type DisclosureRow } from "../settings-controls/disclosure-row";
import { storedProblem, summaryLine } from "../settings-controls/setting-summary";
import { areTimeRanges, createTimeRanges } from "../settings-controls/time-ranges";
import { t } from "../../i18n/index";

export type SettingTable = { [key: string]: SettingValue };

/** A key path below the plugin's table, and its new value or `null` to remove it. */
export type SettingChange = [string[], SettingValue | null];

/** A button the manifest declares; what it calls is the host's business. */
export interface SiteSettingAction {
  id: string;
  label: string;
  group?: string | null;
}

/** A credential the manifest declares; the host keeps it and hands it to the service. */
export interface SiteSettingSecret {
  id: string;
  label: string;
  group?: string | null;
  placeholder?: string | null;
  pattern_message?: string | null;
}

/** The service's state of a secret, never its value. */
export interface SiteSecretState {
  connected: boolean;
  host: string | null;
  read_at: number | null;
  error: string | null;
}

export interface SiteSettingsFormOptions {
  /** Write every change in one save; resolves false when it failed and nothing was written. */
  write(changes: SettingChange[]): Promise<boolean>;
  /**
   * Add `entry` to the map at `path` under a name; the host makes the id,
   * keeps the name where the manifest says, and answers the id in one save.
   * Without it, or for a map the manifest names no member for, an id is typed.
   */
  add?(path: string[], name: string, entry: SettingValue): Promise<string>;
  actions?: SiteSettingAction[];
  /** Run an action's call; a rejection or an error result is shown by the button. */
  run?(action: SiteSettingAction): Promise<unknown>;
  secrets?: SiteSettingSecret[];
  /** Ask the host for a secret's state, or send a new value (`null` disconnects). */
  secret?: {
    status(id: string): Promise<SiteSecretState>;
    set(id: string, value: string | null): Promise<SiteSecretState>;
  };
}

const SAVED_MS = 2000;

export interface SiteSettingsForm {
  /**
   * Show what `read` finds in the file, if it differs. Text that is typed and
   * not saved stays: the form waits while the person is in it, and puts back
   * what a redraw would lose.
   */
  reread(read: () => Promise<SettingTable | null>): Promise<void>;
}

/** The same settings, whatever order they are in and whether an empty table is written or left out. */
export function sameSettings(a: SettingValue | undefined, b: SettingValue | undefined): boolean {
  const [x, y] = [asTable(a), asTable(b)];
  if (x || y) return [...new Set([...Object.keys(x ?? {}), ...Object.keys(y ?? {})])].every((key) => sameSettings(x?.[key], y?.[key]));
  return JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
}

/** Draw `fields` over `values` into `container`, which gets the settings row grammar. */
export function drawSiteSettings(
  container: HTMLElement,
  fields: SettingField[],
  values: SettingTable,
  options: SiteSettingsFormOptions,
): SiteSettingsForm {
  container.classList.add("moss-info-grid");
  // A choice that adds or removes keys redraws from the live table, so every
  // input shows what was just written; what was open stays open, and the
  // control in use keeps the keyboard.
  const draw = () => {
    const at = document.activeElement?.closest<HTMLElement>("[data-path]")?.dataset.path;
    container.replaceChildren();
    drawTable(container, fields, values, [], ctx, () => {
      drawActions(container, options);
      drawSecrets(container, options);
    }).refresh(true);
    if (at !== undefined) focusIn(container, at);
  };
  // The one place a landed save reaches `values`, before any caller hears of it.
  const landed = (changes: SettingChange[]) => {
    for (const [path, value] of changes) {
      setAt(values, path, value);
      for (const input of began.keys()) if (pathOf(input) === pathId(path)) began.delete(input);
    }
  };
  let writing = Promise.resolve<unknown>(undefined);
  const write: Ctx["write"] = async (changes) => {
    const saving = options.write(changes).catch(() => false);
    writing = saving;
    const ok = await saving;
    if (ok) landed(changes);
    return ok;
  };
  const add = options.add;
  const addEntry: Ctx["add"] = add && (async (path, name, entry) => {
    const id = await add(path, name, entry);
    landed([[[...path, id], entry]]);
    return id;
  });
  const ctx: Ctx = { write, add: addEntry, redraw: draw, open: new Set(), currency: null };
  draw();

  // What each input held when the person came to it: one that holds something else is a draft.
  const began = new Map<HTMLInputElement, string>();
  const pathOf = (input: HTMLElement) => input.closest<HTMLElement>("[data-path]")?.dataset.path;
  const drafts = () => [...began].filter(([input, start]) => input.isConnected && input.value !== start);
  container.addEventListener("focusin", ({ target }) => {
    if (target instanceof HTMLInputElement && !began.has(target)) began.set(target, target.value);
  });

  let newest = 0;
  const reread: SiteSettingsForm["reread"] = async (read) => {
    const mine = ++newest;
    for (;;) {
      await writing;
      if (mine !== newest) return;
      const active = document.activeElement;
      if (drafts().some(([input]) => input === active)) {
        await new Promise((left) => active!.addEventListener("blur", left, { once: true }));
        // The save that leaving starts comes after this event.
        await new Promise((next) => setTimeout(next));
        continue;
      }
      const saving = writing;
      const next = await read();
      if (mine !== newest) return;
      if (saving !== writing || drafts().some(([input]) => input === document.activeElement)) continue;
      if (!next || sameSettings(next, values)) return;
      const kept = drafts().map(([input]) => [pathOf(input), input.value] as const);
      for (const key of Object.keys(values)) delete values[key];
      Object.assign(values, next);
      began.clear();
      draw();
      for (const [path, text] of kept) {
        const input = path && container.querySelector<HTMLInputElement>(`[data-path="${CSS.escape(path)}"] input`);
        if (!input) continue;
        began.set(input, input.value);
        input.value = text;
      }
      return;
    }
  };
  return { reread };
}

function focusIn(container: HTMLElement, path: string): void {
  const row = container.querySelector(`[data-path="${CSS.escape(path)}"]`);
  const control = row?.matches("button") ? (row as HTMLElement) : row?.querySelector<HTMLElement>('[tabindex="0"], input, select, button');
  control?.focus();
}

interface Ctx {
  write(changes: SettingChange[]): Promise<boolean>;
  add: SiteSettingsFormOptions["add"];
  redraw(): void;
  /** The paths of the rows that are open. */
  open: Set<string>;
  /** The nearest currency chosen above the table being drawn. */
  currency: string | null;
}

/** Put `value` at `path`, making the tables on the way; `null` takes the key out. */
function setAt(values: SettingTable, path: string[], value: SettingValue | null): void {
  let table = values;
  for (const key of path.slice(0, -1)) table = asTable(table[key]) ?? ((table[key] = {}) as SettingTable);
  const key = path[path.length - 1]!;
  if (value === null) delete table[key];
  else table[key] = value;
}

const pathId = (path: string[]) => path.join("/");

/**
 * A manifest's strings in the reader's language. `translations` is keyed by
 * locale and then by the English text; `zh-hans` falls back to `zh`.
 */
export function translateFields(
  fields: SettingField[],
  translations: Record<string, Record<string, string>> | undefined,
  locale: string,
): SettingField[] {
  const tr = manifestWords(translations, locale);
  const one = (f: SettingField): SettingField => ({
    ...f,
    label: tr(f.label),
    description: tr(f.description),
    group: tr(f.group),
    placeholder: tr(f.placeholder),
    pattern_message: tr(f.pattern_message),
    unit: tr(f.unit),
    add_label: tr(f.add_label),
    suggest: f.suggest?.map((v) => ({ ...v, label: tr(v.label) })),
    options: f.options?.map((o) => ({ ...o, label: tr(o.label) ?? o.label, description: tr(o.description) })),
    fields: f.fields?.map(one),
    items: f.items ? one(f.items) : f.items,
  });
  return fields.map(one);
}

/** One manifest string in the reader's language, or as written. */
export function manifestWords(
  translations: Record<string, Record<string, string>> | undefined,
  locale: string,
): <T extends string | null | undefined>(text: T) => T {
  const table = translations?.[locale] ?? translations?.[locale.split("-")[0] ?? ""] ?? {};
  return (text) => (text ? ((table[text] ?? text) as typeof text) : text);
}

/** A value there to keep: an empty table standing in for an absent object is not. */
function filled(v: SettingValue | undefined): boolean {
  if (v === undefined || v === null) return false;
  return typeof v !== "object" || Array.isArray(v) || Object.keys(v).length > 0;
}

function asTable(v: SettingValue | undefined): SettingTable | null {
  return v && typeof v === "object" && !Array.isArray(v) ? v : null;
}

/**
 * The table as `when` reads it. A closed select with no stored value is read
 * from the fields it reveals: the one option whose fields hold values, else
 * its default, else the first. A table written before the select existed
 * draws as what it is. An absent switch is read as its default.
 */
function effective(fields: SettingField[], table: SettingTable): SettingTable {
  const out: SettingTable = { ...table };
  for (const select of fields) {
    const choices = select.options ?? [];
    if (filled(table[select.key])) continue;
    if (select.type === "boolean" && filled(select.default ?? undefined)) out[select.key] = select.default!;
    if (choices.length === 0) continue;
    const revealing = choices.filter((o) => fields.some((f) => f.when?.[select.key] === o.value && filled(table[f.key])));
    out[select.key] = revealing.length === 1 ? revealing[0]!.value : (select.default ?? choices[0]!.value);
  }
  return out;
}

const shows = (field: SettingField, fields: SettingField[], table: SettingTable) => whenMatches(field, effective(fields, table));

/** A new table's starting values: each member's default, under the choices those defaults make. */
function seed(fields: SettingField[]): SettingTable {
  const out: SettingTable = {};
  for (const f of fields) {
    if (!shows(f, fields, out)) continue;
    const start = f.type === "object" && !f.optional ? seed(f.fields ?? []) : f.default;
    if (filled(start ?? undefined)) out[f.key] = start as SettingValue;
  }
  return out;
}

function heading(text: string): HTMLElement {
  const h = document.createElement("h3");
  h.className = "moss-settings-section-title";
  h.textContent = text;
  return h;
}

function feedbackSlot(key: string): HTMLElement {
  const span = document.createElement("span");
  span.className = "moss-input-feedback";
  span.setAttribute("data-feedback-for", key);
  return span;
}

/** Say how a save went in `slot`; "Saved" fades, a failure stays. */
function report(slot: HTMLElement | null, ok: boolean, message?: string): void {
  if (!slot) return;
  slot.textContent = message ?? t(ok ? "schema.saved" : "schema.failed_to_save");
  slot.className = `moss-input-feedback moss-input-feedback--${ok ? "success" : "error"}`;
  if (ok) {
    setTimeout(() => {
      slot.textContent = "";
      slot.className = "moss-input-feedback";
    }, SAVED_MS);
  }
}

const slotIn = (el: HTMLElement, key: string) => el.querySelector<HTMLElement>(`[data-feedback-for="${CSS.escape(key)}"]`);

interface Drawn {
  /** Show or hide every element this table drew, re-answering each `when`. */
  refresh(visible: boolean): void;
}

type Place = (el: HTMLElement) => void;

interface Member {
  field: SettingField;
  els: HTMLElement[];
  /** The member's own nested table, refreshed with it. */
  inner?: Drawn;
}

/** `between` draws after the fields that stand open and before the folded ones. */
function drawTable(host: HTMLElement, fields: SettingField[], table: SettingTable, path: string[], outer: Ctx, between?: () => void): Drawn {
  const ctx: Ctx = { ...outer, currency: currencyAmong(fields, table) ?? outer.currency };
  const members: Member[] = [];
  let shown = true;
  const drawn: Drawn = {
    refresh(visible) {
      shown = visible;
      for (const m of members) {
        const on = visible && shows(m.field, fields, table);
        for (const el of m.els) el.hidden = !on;
        m.inner?.refresh(on && (!m.field.optional || table[m.field.key] !== undefined));
      }
    },
  };
  const refresh = () => drawn.refresh(shown);

  let previousGroup: string | null = null;
  const draw = (field: SettingField) => {
    const els: HTMLElement[] = [];
    const group = field.group || null;
    // Each element goes in once, in drawing order: an object draws its rows after its own heading.
    const place: Place = (el) => {
      els.push(host.appendChild(el));
    };
    if (group && group !== previousGroup) place(heading(group));
    previousGroup = group;
    const member: Member = { field, els };
    const at = [...path, field.key];
    const map = field.type === "map";
    if (field.fold || (map && path.length > 0)) place(drawFolded(field, fields, table, at, ctx));
    else if (isLine(field)) place(drawLine(field, table, at, ctx));
    else if (field.type === "object") drawObject(host, member, table, at, ctx, place);
    else if (map) {
      place(heading(field.label ?? field.key));
      place(drawMap(field, fields, table, at, ctx));
    } else if (field.type === "array") place(drawArray(field, table, at, ctx));
    else place(drawScalar(field, fields, table, at, ctx, refresh).el);
    members.push(member);
  };
  const named = new Set(fields.map((f) => f.names_in).filter(Boolean));
  const drawnHere = fields.filter((f) => !f.from && !named.has(f.key));
  drawnHere.filter((f) => !f.fold).forEach(draw);
  between?.();
  previousGroup = null;
  drawnHere.filter((f) => f.fold).forEach(draw);
  return drawn;
}

/**
 * Save one scalar the person committed, with whatever else the change
 * implies (`also`), as one write; the table changes only once it landed.
 */
async function saveScalar(
  input: FieldInput,
  table: SettingTable,
  key: string,
  path: string[],
  ctx: Ctx,
  also: (next: SettingTable) => SettingChange[] = () => [],
): Promise<boolean> {
  if (!input.valid()) return false;
  const value = input.value();
  if (JSON.stringify(value) === JSON.stringify(table[key] ?? null)) return false;
  const next: SettingTable = { ...table };
  if (value === null) delete next[key];
  else next[key] = value;
  const ok = await ctx.write([[path, value], ...also(next)]);
  report(slotIn(input.el, key), ok);
  return ok;
}

function drawScalar(
  field: SettingField,
  fields: SettingField[],
  table: SettingTable,
  path: string[],
  ctx: Ctx,
  refresh: () => void,
): FieldInput {
  const key = field.key;
  const dependents = fields.filter((f) => f.when && key in f.when);
  const initial = dependents.length > 0 ? effective(fields, table)[key] : table[key];
  const input = drawFieldInput(field, initial, { onCommit: () => void save(), among: fields, values: table, currency: ctx.currency });
  input.el.dataset.path = pathId(path);
  const parent = path.slice(0, -1);
  // A choice that reveals other fields removes the keys of the fields it now
  // hides and starts the ones it shows at their defaults, in the same write,
  // so the table never holds two kinds at once.
  const consequences = (next: SettingTable): SettingChange[] => {
    const removed = dependents
      .filter((d) => !shows(d, fields, next) && filled(next[d.key]))
      .map((d): SettingChange => [[...parent, d.key], null]);
    const started = dependents
      .filter((d) => shows(d, fields, next) && !filled(next[d.key]))
      .map((d): SettingChange => [[...parent, d.key], d.type === "object" ? seed(d.fields ?? []) : (d.default ?? null)])
      .filter(([, v]) => filled(v ?? undefined));
    return [...removed, ...started];
  };
  const save = async () => {
    if (!(await saveScalar(input, table, key, path, ctx, consequences))) return;
    // An amount is drawn in its currency's decimals, so a new one redraws it.
    if (dependents.length > 0 || field.format === "currency") ctx.redraw();
    else refresh();
  };
  return input;
}

/** The switch that makes a table, at its starting values, or takes it out. */
function optionalToggle(field: SettingField, table: SettingTable, path: string[], ctx: Ctx, row: HTMLElement): HTMLElement {
  const key = field.key;
  return createToggle({
    checked: table[key] !== undefined,
    ariaLabel: field.label ?? key,
    onChange: async (on) => {
      const value = on ? seed(field.fields ?? []) : null;
      const ok = await ctx.write([[path, value]]);
      report(slotIn(row, key), ok);
      if (ok) ctx.redraw();
    },
  });
}

function drawObject(host: HTMLElement, member: Member, table: SettingTable, path: string[], ctx: Ctx, place: Place): void {
  const { field } = member;
  const key = field.key;
  const inner = asTable(table[key]) ?? {};
  if (field.optional) {
    const { row, body } = createFieldRow({ label: field.label ?? key, switch: true, dataset: { field: key, path: pathId(path) } });
    body.append(optionalToggle(field, table, path, ctx, row), feedbackSlot(key));
    place(row);
  } else {
    place(heading(field.label ?? key));
    // Members of an absent table draw empty; the first write creates it.
    if (table[key] === undefined) table[key] = inner;
  }
  member.inner = drawTable(host, field.fields ?? [], inner, path, ctx);
}

const isScalar = (f: SettingField) => f.type !== "object" && f.type !== "map" && f.type !== "array";

/** A small object of plain values reads as one line under its own label. */
function isLine(field: SettingField): boolean {
  const members = field.fields ?? [];
  return field.type === "object" && members.length > 0 && members.length <= 3 && members.every((f) => isScalar(f) && !f.from && Object.keys(f.when ?? {}).length === 0);
}

function drawLine(field: SettingField, table: SettingTable, path: string[], ctx: Ctx): HTMLElement {
  const members = field.fields ?? [];
  const { row, body } = createFieldRow({ label: field.label ?? field.key, dataset: { field: field.key, path: pathId(path) } });
  const line = document.createElement("div");
  line.className = "moss-setting-line";
  const on = table[field.key] !== undefined;
  if (field.optional) line.appendChild(optionalToggle(field, table, path, ctx, row));
  if (on || !field.optional) {
    const inner = asTable(table[field.key]) ?? (table[field.key] = {});
    const own: Ctx = { ...ctx, currency: currencyAmong(members, inner) ?? ctx.currency };
    for (const member of members) {
      // Each control keeps its own label and feedback, so nothing joins them into a sentence no language shares.
      const drawn = drawScalar(member, members, inner, [...path, member.key], own, () => {}).el;
      drawn.className = "moss-setting-part";
      line.appendChild(drawn);
    }
  }
  body.append(line, feedbackSlot(field.key));
  return row;
}

/** A list inside an entry, or a field the manifest folds: its label, how many, and the rest on demand. */
function drawFolded(field: SettingField, fields: SettingField[], table: SettingTable, path: string[], ctx: Ctx): HTMLElement {
  const count = () => {
    const held = Object.values(asTable(table[field.key]) ?? {}).filter((v) => filled(v)).length;
    return field.type === "map" || field.type === "object" && held > 0 ? String(held) : "";
  };
  const own = after(ctx, () => row.set({ summary: count() }));
  const row: DisclosureRow = createDisclosureRow({
    name: field.label ?? field.key,
    summary: count(),
    open: ctx.open.has(pathId(path)),
    problem: () => (shows(field, fields, table) ? storedProblem([field], table, shows) : null),
    onToggle: (open) => remember(ctx, path, open),
    draw: (body) => {
      if (field.type === "map") return void body.appendChild(drawMap(field, fields, table, path, own));
      const grid = body.appendChild(document.createElement("div"));
      grid.className = "moss-info-grid";
      if (field.type !== "object") drawTable(grid, [{ ...field, fold: false }], table, path.slice(0, -1), own).refresh(true);
      else drawTable(grid, field.fields ?? [], asTable(table[field.key]) ?? (table[field.key] = {}), path, own).refresh(true);
    },
  });
  row.el.classList.add("moss-disclosure--group");
  row.el.dataset.field = field.key;
  row.el.dataset.path = pathId(path);
  return row.el;
}

function remember(ctx: Ctx, path: string[], open: boolean): void {
  if (open) ctx.open.add(pathId(path));
  else ctx.open.delete(pathId(path));
}

/** `ctx` with `then` run once a save has landed. */
function after(ctx: Ctx, then: () => void): Ctx {
  const landed = async <T>(work: Promise<T>) => {
    const answer = await work;
    then();
    return answer;
  };
  const add = ctx.add;
  return { ...ctx, write: (changes) => landed(ctx.write(changes)), add: add && ((path, name, entry) => landed(add(path, name, entry))) };
}

/** A map's ids in the order its manifest keeps, the ones it does not list last. */
function inOrder(field: SettingField, entries: SettingTable, table: SettingTable): string[] {
  const order = field.order_in ? table[field.order_in] : null;
  const listed = (Array.isArray(order) ? order : []).filter((id): id is string => typeof id === "string" && id in entries);
  return [...new Set([...listed, ...Object.keys(entries)])];
}

/** One map: where it is kept, and what its rows share. */
interface MapView {
  field: SettingField;
  items: SettingField;
  table: SettingTable;
  path: string[];
  ctx: Ctx;
  /** Each drawn entry's row, by id. */
  rows: Map<string, DisclosureRow>;
}

function drawMap(field: SettingField, fields: SettingField[], table: SettingTable, path: string[], ctx: Ctx): HTMLElement {
  const host = document.createElement("div");
  host.className = "moss-site-settings-map";
  host.dataset.map = field.key;
  const items = field.items;
  if (!items) return host;
  const view: MapView = { field, items, table, path, ctx, rows: new Map() };
  const entries: SettingTable = asTable(table[field.key]) ?? (table[field.key] = {});
  // A map of plain values keeps the label column its rows had.
  if (items.type !== "object") host.classList.add("moss-info-grid");
  for (const id of inOrder(field, entries, table)) host.appendChild(drawMapEntry(view, entries, id));
  const start = (): SettingValue => (items.type === "object" ? seed(items.fields ?? []) : (items.default ?? items.options?.[0]?.value ?? ""));
  const named = ctx.add && (field.key_from || field.names_in);
  const placed = (id: string, entry: SettingValue, name?: string) => {
    if (name !== undefined && field.names_in) (asTable(table[field.names_in]) ?? (table[field.names_in] = {}) as SettingTable)[id] = name;
    if (name !== undefined && field.key_from) (entry as SettingTable)[field.key_from] = name;
    const order = field.order_in ? table[field.order_in] : null;
    if (Array.isArray(order)) order.push(id);
    const el = drawMapEntry(view, entries, id);
    host.insertBefore(el, host.lastElementChild);
    view.rows.get(id)?.setOpen(true);
    openOnly(view, id);
    const next = items.type === "object" ? items.fields?.find((f) => f.key !== field.key_from && !f.from && !f.fold) : undefined;
    focusIn(host, pathId([...path, id, ...(next ? [next.key] : [])]));
  };
  host.appendChild(named ? nameToAdd(view, start, placed) : idToAdd(view, entries, start, placed));
  return host;
}

/** One entry open at a time: the others close, what was typed in them kept. */
function openOnly(view: MapView, id: string): void {
  remember(view.ctx, [...view.path, id], true);
  for (const [other, its] of view.rows) {
    if (other === id) continue;
    its.setOpen(false);
    remember(view.ctx, [...view.path, other], false);
  }
}

function addButtonFor(field: SettingField): HTMLButtonElement {
  return linkButton(field.add_label ?? t("site_settings.add"), "add");
}

/** Add an entry by what it is called; the host makes its id. */
function nameToAdd(view: MapView, start: () => SettingValue, placed: (id: string, entry: SettingValue, name: string) => void): HTMLElement {
  const { field, items, path, ctx } = view;
  const add = document.createElement("div");
  add.className = "moss-site-settings-add";
  const button = addButtonFor(field);
  const slot = feedbackSlot(`${field.key}:add`);
  const label = items.fields?.find((f) => f.key === field.key_from)?.label ?? field.add_label ?? t("site_settings.add");
  const rest = () => add.replaceChildren(button, slot);
  button.addEventListener("click", () => {
    const input = createPillInput({ type: "text", value: "", placeholder: label, ariaLabel: label });
    let sent = false;
    const commit = async () => {
      if (sent) return;
      const name = input.value.trim();
      if (name === "") return rest();
      sent = true;
      const entry = start();
      try {
        const id = await ctx.add!(path, name, entry);
        slot.textContent = "";
        rest();
        placed(id, entry, name);
      } catch (err) {
        sent = false;
        report(slot, false, err instanceof Error ? err.message : undefined);
      }
    };
    input.addEventListener("blur", () => void commit());
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        void commit();
      } else if (e.key === "Escape") {
        e.stopPropagation();
        input.value = "";
        rest();
        button.focus();
      }
    });
    add.replaceChildren(input, slot);
    input.focus();
  });
  rest();
  return add;
}

/** Add an entry under an id the person types. */
function idToAdd(view: MapView, entries: SettingTable, start: () => SettingValue, placed: (id: string, entry: SettingValue) => void): HTMLElement {
  const { field, path, ctx } = view;
  const add = document.createElement("div");
  add.className = "moss-site-settings-add";
  const idInput = createPillInput({ type: "text", value: "", placeholder: field.placeholder ?? undefined, ariaLabel: field.add_label ?? t("site_settings.add") });
  const addButton = addButtonFor(field);
  const addSlot = feedbackSlot(`${field.key}:add`);
  add.append(idInput, addButton, addSlot);
  // The manifest reader gives every map its `key_pattern`.
  const pattern = new RegExp(field.key_pattern ?? "^$");
  const tryAdd = async () => {
    const id = idInput.value.trim();
    const problem = !pattern.test(id) ? t("site_settings.id_invalid") : id in entries ? t("site_settings.id_taken", { id }) : null;
    if (problem) return report(addSlot, false, problem);
    const entry = start();
    if (!(await ctx.write([[[...path, id], entry]]))) return report(addSlot, false);
    addSlot.textContent = "";
    idInput.value = "";
    placed(id, entry);
  };
  addButton.addEventListener("click", () => void tryAdd());
  idInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      void tryAdd();
    }
  });
  return add;
}

function drawMapEntry(view: MapView, entries: SettingTable, id: string): HTMLElement {
  const { field, items, table, ctx } = view;
  const path = [...view.path, id];
  const marked = (drawn: HTMLElement) => {
    drawn.dataset.entry = `${field.key}:${id}`;
    return drawn;
  };
  let el: HTMLElement;
  const remove = linkButton(t("site_settings.remove"), "remove");
  remove.addEventListener("click", async () => {
    if (!(await ctx.write([[path, null]]))) return;
    // The host takes the id out of the order and the names in the same save.
    if (field.names_in) delete asTable(table[field.names_in])?.[id];
    const order = field.order_in ? table[field.order_in] : null;
    if (field.order_in && Array.isArray(order)) table[field.order_in] = order.filter((other) => other !== id);
    view.rows.delete(id);
    el.remove();
  });

  if (items.type !== "object") {
    el = drawPlainEntry(view, entries, id, path, remove);
    return marked(el);
  }

  const entry = asTable(entries[id]) ?? (entries[id] = {});
  const members = items.fields ?? [];
  const line = () => {
    const name = entry[field.key_from ?? "name"];
    return {
      name: typeof name === "string" && name !== "" ? name : id,
      summary: summaryLine(field.summary ?? [], members, entry, currencyAmong(members, entry) ?? ctx.currency, shows),
    };
  };
  const own = after(ctx, () => row.set(line()));
  const row: DisclosureRow = createDisclosureRow({
    ...line(),
    open: ctx.open.has(pathId(path)),
    problem: () => storedProblem(members, entry, shows),
    onToggle: (open) => (open ? openOnly(view, id) : remember(ctx, path, false)),
    draw: (body) => {
      const grid = body.appendChild(document.createElement("div"));
      grid.className = "moss-info-grid";
      drawTable(grid, members, entry, path, own).refresh(true);
      const foot = body.appendChild(document.createElement("div"));
      foot.className = "moss-site-settings-entry__foot";
      if (field.order_in) foot.append(moveButton(view, entries, id, -1), moveButton(view, entries, id, 1));
      foot.append(remove);
    },
  });
  view.rows.set(id, row);
  el = row.el;
  return marked(el);
}

function moveButton(view: MapView, entries: SettingTable, id: string, by: -1 | 1): HTMLButtonElement {
  const { field, table, path, ctx } = view;
  const action = by < 0 ? "move_up" : "move_down";
  const button = linkButton(t(`site_settings.${action}`), action);
  button.dataset.path = pathId([...path, id, action]);
  const ids = inOrder(field, entries, table);
  const at = ids.indexOf(id) + by;
  button.disabled = at < 0 || at >= ids.length;
  button.addEventListener("click", async () => {
    const next = inOrder(field, entries, table);
    const from = next.indexOf(id);
    if (from + by < 0 || from + by >= next.length) return;
    next.splice(from + by, 0, next.splice(from, 1)[0]!);
    if (!(await ctx.write([[[...path.slice(0, -1), field.order_in!], next]]))) return;
    ctx.redraw();
  });
  return button;
}

/** An entry that is one value: under its id, or under a name the person writes. */
function drawPlainEntry(view: MapView, entries: SettingTable, id: string, path: string[], remove: HTMLElement): HTMLElement {
  const { field, items, table, ctx } = view;
  const names = field.names_in ? (asTable(table[field.names_in]) ?? ((table[field.names_in] = {}) as SettingTable)) : null;
  const name = names?.[id];
  const label = typeof name === "string" && name !== "" ? name : id;
  // A blank entry keeps its value: removing one is the Remove button.
  const save = (input: FieldInput, held: SettingTable, at: string[]) => void (input.value() !== null && saveScalar(input, held, id, at, ctx));
  const value = drawFieldInput({ ...items, key: id, label }, entries[id], { onCommit: () => save(value, entries, path), currency: ctx.currency });
  if (!names) {
    value.el.dataset.path = pathId(path);
    value.el.querySelector(".moss-field-body")?.appendChild(remove);
    return value.el;
  }
  const at = [...view.path.slice(0, -1), field.names_in!, id];
  const question = drawFieldInput({ key: id, type: "string", label: field.label ?? id }, label, { onCommit: () => save(question, names, at) });
  const row = document.createElement("div");
  row.className = "moss-setting-line moss-setting-named";
  row.dataset.path = pathId(path);
  for (const part of [question, value]) {
    part.el.className = "moss-setting-part";
    part.el.querySelector(".moss-label")?.remove();
    row.appendChild(part.el);
  }
  row.appendChild(remove);
  return row;
}

function drawArray(field: SettingField, table: SettingTable, path: string[], ctx: Ctx): HTMLElement {
  const key = field.key;
  const { row, body } = createFieldRow({ label: field.label ?? key, dataset: { field: key, path: pathId(path) } });
  const current = Array.isArray(table[key]) ? (table[key] as SettingValue[]) : [];
  const slot = feedbackSlot(key);
  const item = field.items;
  const store = async (next: SettingValue[]) => {
    const ok = await ctx.write([[path, next]]);
    report(slot, ok);
    return ok;
  };
  if (item?.format === "time-range" && areTimeRanges(current)) {
    row.classList.add("moss-field--switch");
    const ranges = createTimeRanges({
      ranges: current,
      label: field.label ?? key,
      save: async (next, problem) => {
        if (problem) report(slot, false, problem);
        return !problem && store(next);
      },
    });
    body.append(ranges, slot);
    return row;
  }
  const input = createPillInput({ type: "text", value: current.join(", "), placeholder: field.placeholder ?? undefined, ariaLabel: field.label ?? key });
  // Wide enough for every value it holds; the grid caps it at the column.
  input.size = Math.max(20, input.value.length + 2);
  body.append(input, slot);
  const pattern = item?.pattern ? new RegExp(item.pattern) : null;

  const save = async () => {
    const parts = input.value.split(",").map((p) => p.trim()).filter((p) => p !== "");
    if (pattern && parts.some((p) => !pattern.test(p))) {
      input.setAttribute("aria-invalid", "true");
      return report(slot, false, item?.pattern_message ?? undefined);
    }
    input.removeAttribute("aria-invalid");
    const next: SettingValue[] = item?.type === "number" ? parts.map(Number) : parts;
    if (JSON.stringify(next) !== JSON.stringify(table[key] ?? [])) await store(next);
  };
  input.addEventListener("blur", () => void save());
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      input.blur();
    }
  });
  return row;
}

/** The manifest's buttons, under their group headings, after the fields. */
function drawActions(host: HTMLElement, options: SiteSettingsFormOptions): void {
  const run = options.run;
  if (!run) return;
  let previousGroup: string | null = null;
  for (const action of options.actions ?? []) {
    const group = action.group || null;
    if (group && group !== previousGroup) host.appendChild(heading(group));
    previousGroup = group;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "moss-btn moss-btn-secondary";
    button.dataset.action = action.id;
    button.textContent = action.label;
    bindAction(button, { name: `settings.plugin.${action.id}`, run: () => run(action) });
    const row = document.createElement("div");
    row.className = "moss-site-settings-actions";
    row.appendChild(button);
    host.appendChild(row);
  }
}

/** Each secret's row: a field and Connect, or what the service last did with it. */
function drawSecrets(host: HTMLElement, options: SiteSettingsFormOptions): void {
  const api = options.secret;
  if (!api) return;
  let previousGroup: string | null = null;
  for (const secret of options.secrets ?? []) {
    const group = secret.group || null;
    if (group && group !== previousGroup) host.appendChild(heading(group));
    previousGroup = group;
    const { row, body } = createFieldRow({ label: secret.label, dataset: { secret: secret.id } });
    host.appendChild(row);
    const show = (state: SiteSecretState | null, editing = false) => {
      body.replaceChildren(state?.connected && !editing ? connectedView(secret, state, api, show) : entryView(secret, api, show, state?.connected === true));
    };
    show(null);
    api.status(secret.id).then((state) => show(state), (err) => {
      show(null);
      report(body.querySelector<HTMLElement>(".moss-input-feedback"), false, err instanceof Error ? err.message : String(err));
    });
  }
}

type Show = (state: SiteSecretState | null, editing?: boolean) => void;

function linkButton(label: string, action: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "moss-link";
  button.dataset.action = action;
  button.textContent = label;
  return button;
}

function entryView(secret: SiteSettingSecret, api: NonNullable<SiteSettingsFormOptions["secret"]>, show: Show, replacing: boolean): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "moss-site-settings-secret";
  const input = createPillInput({ type: "password", placeholder: secret.placeholder ?? undefined, ariaLabel: secret.label });
  const connect = document.createElement("button");
  connect.type = "button";
  connect.className = "moss-btn moss-btn-primary";
  connect.dataset.action = "connect";
  connect.textContent = t("site_settings.secret.connect");
  const feedback = feedbackSlot(secret.id);
  bindAction(connect, {
    name: 'settings.secret-connect',
    run: async () => {
      const value = input.value.trim();
      if (!value) return;
      try {
        show(await api.set(secret.id, value));
      } catch (err) {
        const why = err instanceof Error ? err.message : String(err);
        report(feedback, false, why === "pattern" ? (secret.pattern_message ?? undefined) : why);
        throw err;
      }
    },
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") connect.click();
  });
  wrap.append(input, connect);
  if (replacing) {
    const cancel = linkButton(t("site_settings.secret.cancel"), "cancel");
    cancel.addEventListener("click", () => void api.status(secret.id).then((s) => show(s)));
    wrap.appendChild(cancel);
  }
  wrap.appendChild(feedback);
  return wrap;
}

function connectedView(secret: SiteSettingSecret, state: SiteSecretState, api: NonNullable<SiteSettingsFormOptions["secret"]>, show: Show): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "moss-site-settings-secret";
  const text = document.createElement("span");
  text.className = "moss-site-settings-secret__state";
  if (state.error) text.dataset.error = state.error;
  const read = state.error === "gone"
    ? t("site_settings.secret.gone")
    : state.error
      ? t("site_settings.secret.unreadable")
      : state.read_at == null
        ? t("site_settings.secret.not_read")
        : t("site_settings.secret.read", { when: ago(state.read_at) });
  text.textContent = [state.host ?? t("site_settings.secret.connected"), read].join(" · ");
  const replace = linkButton(t("site_settings.secret.replace"), "replace");
  replace.addEventListener("click", () => show(state, true));
  const disconnect = linkButton(t("site_settings.secret.disconnect"), "disconnect");
  bindAction(disconnect, { name: 'settings.secret-disconnect', run: async () => show(await api.set(secret.id, null)) });
  wrap.append(text, replace, disconnect);
  return wrap;
}

/** "3 minutes ago", in the reader's language. */
function ago(unixSeconds: number): string {
  const seconds = Math.round(unixSeconds - Date.now() / 1000);
  const format = new Intl.RelativeTimeFormat(document.documentElement.lang || undefined, { numeric: "auto" });
  for (const [unit, size] of [["day", 86400], ["hour", 3600], ["minute", 60]] as const) {
    if (Math.abs(seconds) >= size) return format.format(Math.round(seconds / size), unit);
  }
  return format.format(0, "minute");
}
