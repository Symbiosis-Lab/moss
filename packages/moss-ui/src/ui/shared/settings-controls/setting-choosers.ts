/**
 * setting-choosers.ts — the choices moss fills in for a setting: the system's
 * time zones and currencies, a number's suggested values, the half hours of a
 * day. Each is a native select, and each keeps a stored value it does not
 * offer as a choice of its own.
 */

import { createPillInput, createPillSelect, type PillSelectOption } from "../ui/pill-select";
import { currencySymbol } from "./money";
import { localeTag, t } from "../../i18n/index";

/** `Intl.supportedValuesOf`, or nothing where the webview predates it. */
function supported(kind: "timeZone" | "currency"): string[] {
  const list = (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf;
  return list ? list(kind) : [];
}

/** Minutes east of UTC now, and how a reader writes it. */
function offset(zone: string, now: Date): { minutes: number; text: string } {
  const text = new Intl.DateTimeFormat("en", { timeZone: zone, timeZoneName: "shortOffset" }).formatToParts(now).find((p) => p.type === "timeZoneName")?.value ?? "GMT";
  const [, sign, hours, minutes] = /GMT([+-])(\d+)(?::(\d+))?/.exec(text) ?? [];
  const east = hours ? Number(hours) * 60 + Number(minutes ?? 0) : 0;
  return { minutes: sign === "-" ? -east : east, text };
}

let zoneChoices: PillSelectOption[] | null = null;

/** Every zone with a place in its name, this computer's first, then west to east. */
export function timeZoneChoices(): PillSelectOption[] {
  if (zoneChoices) return zoneChoices;
  const now = new Date();
  const own = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const zones = supported("timeZone").filter((z) => z.includes("/") && !z.startsWith("Etc/"));
  if (zones.length > 0 && own && !zones.includes(own)) zones.push(own);
  const drawn = zones.map((value) => {
    const { minutes, text } = offset(value, now);
    const place = value.split("/").pop()!.replaceAll("_", " ");
    return { value, label: `${place} (${text})`, minutes };
  });
  drawn.sort((a, b) => Number(b.value === own) - Number(a.value === own) || a.minutes - b.minutes || a.label.localeCompare(b.label));
  return (zoneChoices = drawn.map(({ value, label }) => ({ value, label })));
}

/** The codes a manifest offers, or the system's, by name in the reader's language. */
export function currencyChoices(codes: string[]): PillSelectOption[] {
  const names = new Intl.DisplayNames(localeTag(), { type: "currency" });
  const name = (code: string) => {
    try {
      return names.of(code) ?? code;
    } catch {
      return code;
    }
  };
  const list = (codes.length > 0 ? codes : supported("currency").map((code) => code.toLowerCase())).map((value) => {
    const code = value.toUpperCase();
    return { value, label: `${name(code)} (${currencySymbol(code).symbol})` };
  });
  return list.sort((a, b) => a.label.localeCompare(b.label, localeTag()));
}

/**
 * A select over `choices` that says nothing is chosen until something is.
 * `current` is matched by `same`, so a stored `USD` finds `usd`, and one that
 * is not offered is kept and shown as written.
 */
export function createChooser(opts: {
  choices: PillSelectOption[];
  current: string;
  ariaLabel: string;
  same?: (a: string, b: string) => boolean;
  onChange?: () => void;
}): HTMLSelectElement {
  const same = opts.same ?? ((a, b) => a === b);
  const found = opts.choices.find((o) => same(o.value, opts.current));
  const options = opts.choices.map((o) => (o === found ? { ...o, value: opts.current } : o));
  if (opts.current === "") options.unshift({ value: "", label: t("site_settings.choose") });
  else if (!found) options.unshift({ value: opts.current, label: opts.current });
  return createPillSelect({ options, value: opts.current, ariaLabel: opts.ariaLabel, onChange: () => opts.onChange?.() });
}

export interface Suggestion {
  value: number | null;
  label?: string | null;
}

/** A number in its unit, as a sentence would carry it: `24 hours`, `50%`. */
export function withUnit(value: number | string, unit: string | null | undefined): string {
  if (!unit) return String(value);
  return unit === "%" ? `${value}%` : `${value} ${unit}`;
}

const OTHER = "other";

/**
 * A number chosen from suggestions, its last choice turning the select into
 * `input`. `raw` is what an input would hold.
 */
export function createSuggestions(opts: {
  suggestions: Suggestion[];
  unit?: string | null;
  current: string;
  ariaLabel: string;
  input: HTMLElement;
  field: HTMLInputElement;
  onChange?: () => void;
}): { el: HTMLElement; raw(): string } {
  const el = document.createElement("span");
  el.className = "moss-setting-line";
  const choices = opts.suggestions
    .filter((s): s is { value: number; label?: string | null } => s.value !== null)
    .map((s) => ({ value: s.value, label: s.label || withUnit(s.value, opts.unit) }));
  if (opts.current !== "" && !choices.some((c) => c.value === Number(opts.current))) {
    choices.push({ value: Number(opts.current), label: withUnit(opts.current, opts.unit) });
    choices.sort((a, b) => a.value - b.value);
  }
  let typing = false;
  const select = createChooser({
    choices: [...choices.map((c) => ({ value: String(c.value), label: c.label })), { value: OTHER, label: t("site_settings.other") }],
    current: opts.current === "" ? "" : String(Number(opts.current)),
    ariaLabel: opts.ariaLabel,
    onChange: () => {
      if (select.value !== OTHER) return opts.onChange?.();
      typing = true;
      el.replaceChildren(opts.input);
      opts.field.focus();
      opts.field.select();
    },
  });
  el.append(select);
  return { el, raw: () => (typing ? opts.field.value : select.value) };
}

const HALF_HOURS = Array.from({ length: 48 }, (_, i) => `${String(Math.floor(i / 2)).padStart(2, "0")}:${i % 2 ? "30" : "00"}`);

/** One end of a time range: the half hours, with `24:00` only as an end, and any other time typed. */
export function createTimeChooser(opts: { current: string; end: boolean; ariaLabel: string; onChange: (time: string) => void }): HTMLElement {
  const el = document.createElement("span");
  el.className = "moss-setting-line";
  const times = opts.end ? [...HALF_HOURS.slice(1), "24:00"] : HALF_HOURS;
  const select = createChooser({
    choices: [...times.map((value) => ({ value, label: value })), { value: OTHER, label: t("site_settings.other") }],
    current: opts.current,
    ariaLabel: opts.ariaLabel,
    onChange: () => {
      if (select.value !== OTHER) return opts.onChange(select.value);
      const input = createPillInput({ value: opts.current, ariaLabel: opts.ariaLabel });
      input.type = "time";
      input.addEventListener("blur", () => opts.onChange(input.value || opts.current));
      el.replaceChildren(input);
      input.focus();
    },
  });
  el.append(select);
  return el;
}
