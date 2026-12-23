/**
 * setting-summary.ts — what a closed entry says: its name, the members its
 * manifest chose to print, and the first thing in it that is wrong.
 */

import { currencyAmong, type SiteSettingField, type SettingValue } from "../ui/setting-field-input";
import { formatMoney } from "./money";
import { withUnit } from "./setting-choosers";

type Table = { [key: string]: SettingValue };
type Shows = (field: SiteSettingField, fields: SiteSettingField[], table: Table) => boolean;

const asTable = (v: SettingValue | undefined): Table | null => (v && typeof v === "object" && !Array.isArray(v) ? v : null);

/** One stored value as its control would say it, or "" for nothing. */
function printed(field: SiteSettingField, value: SettingValue | undefined, currency: string | null): string {
  if (value === undefined || value === null || value === "") return "";
  if (typeof value === "boolean") return value ? (field.label ?? "") : "";
  if (typeof value === "number") {
    const said = field.suggest?.find((s) => s.value === value)?.label;
    if (said) return said;
    const amount = field.format === "money" && currency ? formatMoney(value, currency) : field.scale ? value / field.scale : value;
    return withUnit(amount, field.unit);
  }
  return field.options?.find((o) => o.value === value)?.label ?? String(value);
}

/** An object's members together: a range where they count the same thing. */
function printedObject(field: SiteSettingField, table: Table, currency: string | null): string {
  const members = (field.fields ?? []).filter((f) => printed(f, table[f.key], currency) !== "");
  const unit = members[0]?.unit;
  if (members.length === 2 && unit && members.every((f) => f.type === "number" && f.unit === unit && !f.format)) {
    const ends = [...new Set(members.map((f) => printed({ ...f, unit: null, suggest: [] }, table[f.key], null)))];
    return withUnit(ends.join("–"), unit);
  }
  return members.map((f) => printed(f, table[f.key], currency)).join(", ");
}

/** The members `paths` name, each in its own unit, blank and hidden ones left out. */
export function summaryLine(paths: string[], fields: SiteSettingField[], table: Table, currency: string | null, shows: Shows): string {
  const at = (path: string, among: SiteSettingField[], values: Table): string => {
    const [first, ...rest] = path.split(".");
    const field = among.find((f) => f.key === first);
    if (!field || !shows(field, among, values)) return "";
    const inner = asTable(values[field.key]);
    if (rest.length > 0) {
      const text = inner ? at(rest.join("."), field.fields ?? [], inner) : "";
      return text && field.label ? `${field.label} ${text}` : text;
    }
    if (field.type === "object") return inner ? printedObject(field, inner, currency) : "";
    return printed(field, values[field.key], currencyAmong(among, values) ?? currency);
  };
  return paths.map((path) => at(path, fields, table)).filter((text) => text !== "").join(" · ");
}

/** The first stored value its manifest refuses, in the manifest's words. */
export function storedProblem(fields: SiteSettingField[], table: Table, shows: Shows): string | null {
  for (const field of fields) {
    const value = table[field.key];
    if (value === undefined || value === null || !shows(field, fields, table)) continue;
    const items = field.items;
    const inner = asTable(value);
    if (field.type === "object" && inner) {
      const problem = storedProblem(field.fields ?? [], inner, shows);
      if (problem) return problem;
    } else if (items?.type === "object" && inner) {
      for (const entry of Object.values(inner)) {
        const problem = storedProblem(items.fields ?? [], asTable(entry) ?? {}, shows);
        if (problem) return problem;
      }
    } else {
      const rule = items ?? field;
      const held = Array.isArray(value) ? value : inner ? Object.values(inner) : [value];
      if (rule.pattern && held.some((v) => typeof v === "string" && v !== "" && !new RegExp(rule.pattern!).test(v))) {
        return rule.pattern_message ?? field.label ?? field.key;
      }
    }
  }
  return null;
}
