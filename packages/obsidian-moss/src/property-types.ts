// Gives moss's frontmatter fields their types in Obsidian's Properties view, never changing
// a type the person set. See registerMossPropertyTypes.
import type { App, Plugin } from "obsidian";
import type { FieldSpec, MossSchema } from "./schema";

export type PropertyType = "text" | "multitext" | "number" | "checkbox" | "date" | "tags";
export type TypeTable = Record<string, string>;

export type PropertyTypeRegistrar = Pick<Plugin, "app"> & {
  registerPropertyType?: (name: string, type: string) => void;
};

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

/** The non-text types moss implies, as [name, type], leaving out any name the person already typed. */
export function mergeTypes(existing: TypeTable, schema: MossSchema): [string, PropertyType][] {
  const taken = new Set(Object.keys(existing).map((key) => key.toLowerCase()));
  const added: [string, PropertyType][] = [];
  for (const field of schema.fields.values()) {
    const type = propertyType(field);
    if (type === "text" || taken.has(field.name.toLowerCase())) continue;
    taken.add(field.name.toLowerCase());
    added.push([field.name, type]);
  }
  return added;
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
 * Registers moss's non-text property types through `Plugin.registerPropertyType`, once per name per
 * session. Never writes `.obsidian/types.json` or registers a name already typed there; does nothing
 * where Obsidian lacks the method, or when that file cannot be read, since its types are then unknown.
 */
export async function registerMossPropertyTypes(
  plugin: PropertyTypeRegistrar,
  schema: MossSchema,
  registered: Set<string>,
): Promise<void> {
  if (typeof plugin.registerPropertyType !== "function") return;
  const existing = await readUserTypes(plugin.app);
  if (existing === null) {
    console.warn(`[moss] Cannot read ${plugin.app.vault.configDir ?? ".obsidian"}/types.json; registered no property types.`);
    return;
  }
  for (const [name, type] of mergeTypes(existing, schema)) {
    if (registered.has(name)) continue;
    plugin.registerPropertyType(name, type);
    registered.add(name);
  }
}
