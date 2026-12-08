// Registers moss's frontmatter fields with Obsidian's Properties view via the public
// `Plugin.registerPropertyType` API (Obsidian 1.16+), without writing `.obsidian/types.json`.
//
// Types already present in `.obsidian/types.json` are skipped so user-chosen types are never
// changed. On Obsidian versions before 1.16, where `registerPropertyType` is absent, this is a
// no-op: moss never writes `.obsidian/types.json` and never calls the private
// `metadataTypeManager.setType` method, leaving vault settings untouched.
import type { App, Plugin } from "obsidian";
import type { FieldSpec, MossSchema } from "./schema";

export type PropertyType = "text" | "multitext" | "number" | "checkbox" | "date" | "tags";
export type TypeTable = Record<string, string>;

export type PropertyTypeRegistrar = Pick<Plugin, "app"> & {
  registerPropertyType?: (name: string, type: string) => void;
};

export type RegisterResult =
  | { status: "registered"; added: string[] }
  | { status: "unsupported" }
  | { status: "unreadable"; path: string };

/** Obsidian reserves the type `tags` for the property named `tags`. */
export function propertyType(field: Pick<FieldSpec, "name" | "widget">): PropertyType {
  switch (field.widget) {
    case "checkbox": return "checkbox";
    case "date-picker": return "date";
    case "number-input": return "number";
    case "tag-input": return field.name === "tags" ? "tags" : "multitext";
    default: return "text";
  }
}

/** The non-text types moss implies; a type the person already set is kept. */
export function mergeTypes(existing: TypeTable, schema: MossSchema): { types: TypeTable; added: string[] } {
  const types = { ...existing };
  const existingKeys = new Set(Object.keys(existing).map((key) => key.toLowerCase()));
  const added: string[] = [];
  for (const field of schema.fields.values()) {
    const type = propertyType(field);
    if (type === "text" || existingKeys.has(field.name.toLowerCase())) continue;
    types[field.name] = type;
    existingKeys.add(field.name.toLowerCase());
    added.push(field.name);
  }
  return { types, added };
}

/** Reads `.obsidian/types.json` without modifying it; returns null when the file cannot be parsed. */
async function readUserTypes(app: App): Promise<TypeTable | null> {
  const path = `${app.vault.configDir ?? ".obsidian"}/types.json`;
  const adapter = app.vault.adapter;
  if (!(await adapter.exists(path))) return {};
  let parsed: unknown;
  try {
    parsed = JSON.parse(await adapter.read(path));
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return null;
  const types = (parsed as { types?: unknown }).types;
  if (types === undefined) return {};
  if (typeof types !== "object" || types === null || Array.isArray(types)) return null;
  return types as TypeTable;
}

/**
 * Registers moss's non-text property types via `Plugin.registerPropertyType` when available.
 * Never writes `.obsidian/types.json` and never overrides a type already set in that file.
 * On Obsidian versions without `registerPropertyType`, returns `{ status: "unsupported" }`.
 */
export async function registerMossPropertyTypes(
  plugin: PropertyTypeRegistrar,
  schema: MossSchema,
  registered?: Set<string>,
): Promise<RegisterResult> {
  if (typeof plugin.registerPropertyType !== "function") {
    return { status: "unsupported" };
  }
  const existing = await readUserTypes(plugin.app);
  if (existing === null) {
    return { status: "unreadable", path: `${plugin.app.vault.configDir ?? ".obsidian"}/types.json` };
  }
  const { types, added } = mergeTypes(existing, schema);
  const newlyRegistered: string[] = [];
  for (const name of added) {
    if (registered?.has(name)) continue;
    plugin.registerPropertyType(name, types[name]);
    registered?.add(name);
    newlyRegistered.push(name);
  }
  return { status: "registered", added: newlyRegistered };
}
