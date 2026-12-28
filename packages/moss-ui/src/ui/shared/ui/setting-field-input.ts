/**
 * setting-field-input.ts — one drawn field of the setup contract's vocabulary.
 *
 * The contract's promise is "same Field vocabulary, same renderer": a field
 * declared in `settings[]` and a field inside a `check_setup` blocker's form
 * are the same shape and must look the same. This module is that renderer —
 * the settings page wires save-on-commit around it, the probe modal collects
 * values on submit — so neither surface grows its own drawing code.
 *
 * What it does NOT draw: the `secret` custody UX of the settings page
 * (stored-state placeholder, Remove button, keystore round trips). That is
 * the page's own concern; inside a form a secret is just a password input
 * whose submitted value moss routes to the keystore.
 */

import { createToggle } from "./toggle";
import { createPillSelect, createPillInput } from "./pill-select";
import { createSegmented } from "../settings-controls/segmented";
import { createChooser, createSuggestions, currencyChoices, timeZoneChoices, type Suggestion } from "../settings-controls/setting-choosers";
import { currencyDecimals, currencySymbol } from "../settings-controls/money";

/**
 * Structural on purpose: shared/ imports nothing from the bindings seam, so
 * this module declares the vocabulary it consumes. The generated
 * `bindings.SettingField` is assignable to it, and the compiler checks that
 * at every call site a bindings value flows through — no sync comment needed.
 */
export type SettingValue =
  | null
  | boolean
  | number
  | string
  | SettingValue[]
  | { [key in string]: SettingValue };

export interface SettingFieldOption {
  value: string;
  label: string;
  description?: string | null;
}

export interface SettingField {
  key: string;
  type: "string" | "number" | "boolean" | "secret" | "acct" | "object" | "map" | "array";
  label?: string;
  description?: string | null;
  /** A heading the form draws above the first field of a run sharing it. */
  group?: string | null;
  default?: SettingValue | null;
  options?: SettingFieldOption[];
  placeholder?: string | null;
  pattern?: string | null;
  pattern_message?: string | null;
  when?: { [key in string]: string };
  /** On a `number`: the stored integer is the shown value times this. */
  scale?: number | null;
  /** On a `number`: the word drawn after the input. */
  unit?: string | null;
  /** How moss draws a string or number it knows; a name it does not is plain. */
  format?: string | null;
  /** On a `number`: values offered as choices, with "Other…" for the rest. */
  suggest?: Suggestion[];
  /** On an `acct` or a `string`: sign-in fills it, so the form does not draw it. */
  from?: "account" | null;
}

/**
 * A field of a plugin's `site_settings`: the flat vocabulary plus the nested
 * members `site-settings-form.ts` draws. Apart from `SettingField` because the
 * bindings seam carries `fields` and `items` as JSON.
 */
export interface SiteSettingField extends SettingField {
  fields?: SiteSettingField[];
  items?: SiteSettingField | null;
  optional?: boolean;
  key_pattern?: string | null;
  add_label?: string | null;
  /** On a map of objects: the members its closed line prints, as dotted paths. */
  summary?: string[];
  /** On a map of objects: the member a new entry is named by; the host makes its id. */
  key_from?: string | null;
  /** On a map: the sibling key holding its entries' ids in order. */
  order_in?: string | null;
  /** On a map of strings: the sibling map holding each entry's name. */
  names_in?: string | null;
  /** Rests as its label and a count, after everything that is not folded. */
  fold?: boolean;
}

export interface FieldInput {
  /** The `.moss-field` wrapper: label, widget, description, feedback slot. */
  el: HTMLElement;
  key: string;
  /**
   * The current value in the field's wire type — `number` fields answer a
   * number, `boolean` a boolean, everything else a string. `null` is a blank
   * input: nothing to submit, never "clear the stored value".
   */
  value(): SettingValue | null;
  /**
   * The `pattern` verdict, surfaced in the feedback slot as a side effect.
   * A blank value is valid — `pattern` narrows what may be typed, `required`
   * (the publish gate's question) decides whether blank is acceptable.
   */
  valid(): boolean;
  /** Show a message under the field (`field_errors`, save feedback), or clear it. */
  setError(message: string | null): void;
}

export interface FieldInputOptions {
  /** Called when the user commits a value: blur on text, change on a select or toggle. */
  onCommit?: () => void;
  /** The fields drawn beside this one: a choice they depend on is segmented, and an amount takes their currency. */
  among?: SettingField[];
  /** What those fields hold now. */
  values?: Record<string, SettingValue | undefined>;
  /** The currency of an amount with no currency field beside it. */
  currency?: string | null;
}

/** The currency the fields of one table hold, or `null` where none is chosen. */
export function currencyAmong(fields: SettingField[], values: Record<string, SettingValue | undefined>): string | null {
  const field = fields.find((f) => f.format === "currency");
  const code = field && (values[field.key] ?? field.default);
  return typeof code === "string" && code !== "" && currencyDecimals(code) !== null ? code : null;
}

/** The runtime mirror of `Field::when_matches` — same fail-closed answer. */
export function whenMatches(
  field: SettingField,
  values: Record<string, SettingValue | undefined>
): boolean {
  return Object.entries(field.when ?? {}).every(([key, want]) => {
    const got = values[key];
    if (got === undefined || got === null) return true;
    return typeof got === "string" ? got === want : JSON.stringify(got) === want;
  });
}

export interface FieldRowOptions {
  /** Text for the row's `.moss-label`. */
  label: string;
  /** Adds `moss-field--switch` alongside the base classes (boolean rows). */
  switch?: boolean;
  /** `data-${key}="value"` attributes set on the row, e.g. `{ field: field.key }`. */
  dataset?: Record<string, string>;
}

/**
 * The `.moss-field.moss-field--inline` row shell: a `.moss-label`, then a
 * `.moss-field-body` for the caller to fill with the control, an optional
 * caption, and the feedback slot. One factory because the settings page and
 * the shared field renderer were building this by hand, byte-for-byte
 * identically, in two places.
 */
export function createFieldRow(
  opts: FieldRowOptions
): { row: HTMLDivElement; body: HTMLDivElement; label: HTMLSpanElement } {
  const row = document.createElement("div");
  row.className = opts.switch
    ? "moss-field moss-field--inline moss-field--switch"
    : "moss-field moss-field--inline";
  for (const [name, value] of Object.entries(opts.dataset ?? {})) {
    row.setAttribute(`data-${name}`, value);
  }

  const label = document.createElement("span");
  label.className = "moss-label";
  label.textContent = opts.label;
  row.appendChild(label);

  const body = document.createElement("div");
  body.className = "moss-field-body";
  row.appendChild(body);

  return { row, body, label };
}

/**
 * Draw every amount again, in the decimals of the currency just chosen. An
 * amount that is `held` is drawn from what is held; one typed since keeps its text.
 */
export function redrawAmounts<F extends SettingField>(
  drawn: { field: F; input: FieldInput }[],
  held: (key: string) => SettingValue | undefined,
  draw: (field: F) => FieldInput,
): void {
  for (const one of drawn) {
    if (one.field.format !== "money") continue;
    const { el } = one.input;
    const next = draw(one.field);
    const [from, to] = [el, next.el].map((host) => host.querySelector("input"));
    if (from && to && JSON.stringify(one.input.value()) !== JSON.stringify(held(one.field.key) ?? null)) to.value = from.value;
    next.setError(el.querySelector(".moss-input-feedback--error")?.textContent ?? null);
    el.replaceWith(next.el);
    one.input = next;
  }
}

export function drawFieldInput(
  field: SettingField,
  initial: SettingValue | undefined,
  options: FieldInputOptions = {}
): FieldInput {
  const { row: el, body } = createFieldRow({
    label: field.label ?? field.key,
    switch: field.type === "boolean",
    dataset: { field: field.key },
  });

  const widget = buildWidget(field, initial, options);
  body.appendChild(widget.el);

  if (field.description) {
    const caption = document.createElement("p");
    caption.className = "moss-field-caption";
    caption.textContent = field.description;
    body.appendChild(caption);
  }

  const feedback = document.createElement("span");
  feedback.className = "moss-input-feedback";
  feedback.setAttribute("data-feedback-for", field.key);
  body.appendChild(feedback);

  const setError = (message: string | null) => {
    feedback.textContent = message ?? "";
    feedback.className = message
      ? "moss-input-feedback moss-input-feedback--error"
      : "moss-input-feedback";
  };

  const valid = () => {
    if (!field.pattern || widget.raw() === "") {
      return true;
    }
    const ok = new RegExp(field.pattern).test(widget.raw());
    setError(ok ? null : field.pattern_message ?? null);
    return ok;
  };

  if (field.pattern) {
    widget.el.addEventListener("input", () => void valid());
  }

  return { el, key: field.key, value: widget.value, valid, setError };
}

interface Widget {
  el: HTMLElement;
  value(): SettingValue | null;
  /** The text as typed, for `pattern` — before any numeric parse. */
  raw(): string;
}

function buildWidget(
  field: SettingField,
  initial: SettingValue | undefined,
  options: FieldInputOptions
): Widget {
  const ariaLabel = field.label ?? field.key;
  const onCommit = () => options.onCommit?.();
  if (field.type === "boolean") {
    let checked = !!(initial ?? field.default);
    // No visible label here: the row's own .moss-label (createFieldRow)
    // carries it. ariaLabel gives the switch itself an accessible name.
    const toggle = createToggle({
      checked,
      ariaLabel,
      onChange: (next) => {
        checked = next;
        onCommit();
      },
    });
    return { el: toggle, value: () => checked, raw: () => String(checked) };
  }

  // While the key is absent the declared default applies: a switch or a choice
  // shows it chosen, a typed input only hints it, so leaving the box writes nothing.
  const current = String(initial ?? field.default ?? "");
  const declared = field.options ?? [];
  if (field.type === "string" && (declared.length > 0 || field.format === "currency" || field.format === "timezone")) {
    return buildChoice(field, initial, current, ariaLabel, options);
  }

  // An amount is shown in its currency's own decimals; another scaled number
  // in its units: 12000 cents as 120.00.
  const currency = field.type === "number" && field.format === "money" ? (currencyAmong(options.among ?? [], options.values ?? {}) ?? options.currency ?? null) : null;
  const decimals = currency ? (currencyDecimals(currency) ?? 0) : field.type === "number" && field.scale ? Math.round(Math.log10(field.scale)) : 0;
  const scale = 10 ** decimals;
  const inUnits = (v: SettingValue | undefined) =>
    scale > 1 && typeof v === "number" ? (v / scale).toFixed(decimals) : String(v ?? "");
  const input = createPillInput({
    type: field.type === "secret" ? "password" : field.type === "number" ? "number" : "text",
    value: inUnits(initial),
    placeholder: inUnits(field.default) || (field.placeholder ?? undefined),
    ariaLabel,
  });
  if (scale > 1) input.step = String(1 / scale);
  if (currency) input.step = "any";
  input.addEventListener("blur", onCommit);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      input.blur();
    }
  });
  const read = (raw: string): SettingValue | null => {
    if (raw === "") return null;
    if (field.type !== "number") return raw;
    const parsed = Number(raw);
    if (!Number.isFinite(parsed)) return null;
    return currency || scale > 1 ? Math.round(parsed * scale) : parsed;
  };
  const typed = beside(input, currency ? currencySymbol(currency) : null, field.unit);
  if (field.type === "number" && (field.suggest ?? []).length > 0 && scale === 1) {
    const chosen = createSuggestions({
      suggestions: field.suggest!,
      unit: field.unit,
      current,
      ariaLabel,
      input: typed,
      field: input,
      onChange: onCommit,
    });
    return { el: chosen.el, value: () => read(chosen.raw()), raw: chosen.raw };
  }
  return { el: typed, value: () => read(input.value), raw: () => input.value };
}

/** A string chosen from a list: the manifest's, or one the system holds. */
function buildChoice(field: SettingField, initial: SettingValue | undefined, current: string, ariaLabel: string, options: FieldInputOptions): Widget {
  const declared = (field.options ?? []).map(({ value, label }) => ({ value, label }));
  const onChange = () => options.onCommit?.();
  const pick = (el: HTMLElement & { value: string }): Widget => ({ el, value: () => el.value, raw: () => el.value });
  if (field.format === "currency" || field.format === "timezone") {
    const currency = field.format === "currency";
    const choices = currency ? currencyChoices(declared.map((o) => o.value)) : timeZoneChoices();
    if (choices.length > 0) {
      const same = currency ? (a: string, b: string) => a.toLowerCase() === b.toLowerCase() : undefined;
      const chooser = createChooser({ choices, current, ariaLabel, same, onChange });
      return { ...pick(chooser), value: () => (chooser.value === "" ? null : chooser.value) };
    }
    if (declared.length === 0) {
      // A webview that lists no zones or currencies: typed, as any string is.
      return buildWidget({ ...field, format: null }, initial, options);
    }
  }
  // A stored value the plugin no longer offers is kept as a choice rather
  // than dropped: without it the dropdown would read as the first option
  // while the file still says something else, and the next unrelated save
  // would quietly rewrite the user's setting.
  const known = declared.some((o) => o.value === current);
  const decides = (options.among ?? []).some((f) => f.when && field.key in f.when);
  if (decides && declared.length <= 3 && known) {
    const segmented = createSegmented({ options: declared, value: current, ariaLabel, onChange });
    return { el: segmented.el, value: segmented.value, raw: segmented.value };
  }
  const choices = current && !known ? [{ value: current, label: current }, ...declared] : declared;
  return pick(createPillSelect({ options: choices, value: current, ariaLabel, onChange }));
}

/** An input with what its number is counted in: a currency's symbol on its own side, a unit after. */
function beside(input: HTMLInputElement, money: { symbol: string; after: boolean } | null, unit: string | null | undefined): HTMLElement {
  if (!money && !unit) return input;
  const line = document.createElement("span");
  line.className = "moss-field-with-unit";
  const word = (text: string) => {
    const span = document.createElement("span");
    span.className = "moss-field-unit";
    span.textContent = text;
    return span;
  };
  if (money && !money.after) line.append(word(money.symbol));
  line.append(input);
  if (money?.after) line.append(word(money.symbol));
  if (unit) line.append(word(unit));
  return line;
}
