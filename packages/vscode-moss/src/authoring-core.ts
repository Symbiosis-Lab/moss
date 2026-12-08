// Pure parts of in-text authoring (frontmatter, blocks). No vscode import, so node tests cover them.

export interface Field { name: string; type: string; widget: string; description: string; group?: string | null; enum_values?: string[] }

/** One `:::name` block moss renders; `template` is the text after `:::`, in snippet syntax. */
export interface Block { name: string; summary: string; template: string }

export interface Describe { fields: Field[]; blocks: Block[] }

const isBlock = (b: unknown): b is Block => !!b && typeof b === 'object'
  && typeof (b as Block).name === 'string' && typeof (b as Block).summary === 'string' && typeof (b as Block).template === 'string';

/** Page settings (minus internal ones) and `:::` blocks from `describe --json`; empty when the engine says nothing usable. */
export function parseDescribe(stdout: string | undefined): Describe {
  let o: { frontmatter?: unknown; shortcodes?: unknown } = {};
  try { o = JSON.parse(stdout ?? '') ?? {}; } catch { /* nothing usable */ }
  const fields = Array.isArray(o.frontmatter) ? o.frontmatter.filter((f): f is Field => !!f && typeof f.name === 'string' && !f.name.startsWith('_') && !/^Internal:/.test(f.description ?? '')) : [];
  const blocks = Array.isArray(o.shortcodes) ? o.shortcodes.filter(isBlock) : [];
  return { fields, blocks };
}

/** Line numbers of the opening and closing `---`, or undefined when the text has no frontmatter. */
export function frontmatterRange(lines: string[]): { open: number; close: number } | undefined {
  if (lines[0]?.trim() !== '---') return undefined;
  const close = lines.findIndex((l, i) => i > 0 && l.trim() === '---');
  return close > 0 ? { open: 0, close } : undefined;
}

export interface Frontmatter { keys: Map<string, string>; children: Map<string, string[]> }

/** Top-level keys of a frontmatter block with their inline value and indented / `- ` lines. Flat YAML only. Kept because moss reports neither the open page's own keys nor the tags of the folder's pages (`moss list --json` has no tags). */
export function parseFrontmatter(lines: string[]): Frontmatter {
  const keys = new Map<string, string>();
  const children = new Map<string, string[]>();
  let current: string | undefined;
  for (const line of lines) {
    const m = /^([A-Za-z_][\w-]*):\s*(.*?)\s*$/.exec(line);
    if (m) { current = m[1]; keys.set(current, unquote(m[2])); children.set(current, []); continue; }
    if (current && /^(\s+|-\s)/.test(line) && line.trim()) children.get(current)!.push(line.trim());
  }
  return { keys, children };
}

function unquote(s: string): string { return /^(["']).*\1$/.test(s) ? s.slice(1, -1) : s; }

/** Values of a list field, written inline (`[a, b]`) or as `- a` lines. */
export function listValues(fm: Frontmatter, name: string): string[] {
  const inline = fm.keys.get(name) ?? '';
  const raw = inline.startsWith('[') ? inline.slice(1, -1).split(',') : inline ? [inline] : (fm.children.get(name) ?? []).map((l) => l.replace(/^-\s*/, ''));
  return raw.map((s) => unquote(s.trim())).filter(Boolean);
}

export interface Item { label: string; detail?: string; documentation?: string; insert?: string; sort?: string; kind: 'field' | 'value' | 'block' }
export interface Context { channels: string[]; tags: string[] }

/** What to offer on a frontmatter line, given the text before the cursor. */
export function frontmatterItems(before: string, schema: Field[], ctx: Context): Item[] {
  const colon = before.indexOf(':');
  if (colon < 0) {
    return schema.map((f, i) => ({ label: f.name, sort: String(i).padStart(3, '0'), detail: f.group ?? undefined, documentation: f.description, insert: `${f.name}: `, kind: 'field' as const }));
  }
  const name = before.slice(0, colon).trim();
  const field = schema.find((f) => f.name === name);
  const value = (label: string): Item => ({ label, kind: 'value' });
  if (name === 'syndicate') return ctx.channels.map(value);
  if (name === 'tags') return ctx.tags.map(value);
  if (!field) return [];
  if (field.enum_values?.length) return field.enum_values.map(value);
  if (field.widget === 'checkbox') return ['true', 'false'].map(value);
  return [];
}

/** Text shown on hover over a field name. */
export function hoverFor(word: string, schema: Field[]): string | undefined {
  const f = schema.find((x) => x.name === word);
  if (!f) return undefined;
  const values = f.enum_values?.length ? `\n\n${f.enum_values.map((v) => `\`${v}\``).join(' · ')}` : '';
  return `**${f.name}**${f.group ? ` · ${f.group}` : ''}\n\n${f.description}${values}`;
}

export const blockItems = (blocks: readonly Block[]): Item[] => blocks.map((b) => ({ label: b.name, detail: b.summary, insert: `:::${b.template}`, kind: 'block' }));

/** A `:::` fence line: group 1 is the block name, group 2 what follows it. Mirrored by `syntaxes/moss-fence.json`. */
export const FENCE = /^:::\s*([A-Za-z][\w-]*)?(.*)$/;

/** Line ranges of `:::name` … `:::` blocks; an unclosed block runs to the end of the text. */
export function blockFolds(lines: string[]): Array<{ start: number; end: number }> {
  const open: number[] = [];
  const out: Array<{ start: number; end: number }> = [];
  lines.forEach((line, i) => {
    const fence = FENCE.exec(line);
    if (fence?.[1]) open.push(i);
    else if (fence && !fence[2].trim() && open.length) { const start = open.pop()!; if (i > start) out.push({ start, end: i }); }
  });
  for (const start of open) if (lines.length - 1 > start) out.push({ start, end: lines.length - 1 });
  return out;
}

/** `[channels.<id>]` tables of a site's `.moss/config.toml`. */
export const channelIds = (toml: string): string[] => [...toml.matchAll(/^\s*\[channels\.([\w-]+)\]/gm)].map((m) => m[1]);

/** The value as a YAML scalar: double-quoted (JSON is valid YAML there) when plain text would change its meaning. */
const yamlScalar = (value: string): string => (/^[\s\-?:,[\]{}#&*!|>'"%@`]|\s$|: |:$| #/.test(value) || value === '' ? JSON.stringify(value) : value);

export interface Edit { startLine: number; endLine: number; text: string }

/** The edit that sets `name: value` inside the frontmatter, replacing the key and its continuation lines, or adding it above the closing `---`. */
export function setField(lines: string[], name: string, value: string): Edit | undefined {
  const range = frontmatterRange(lines);
  if (!range) return undefined;
  const text = `${name}: ${yamlScalar(value)}\n`;
  const key = new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}:`);
  const at = lines.findIndex((l, i) => i > range.open && i < range.close && key.test(l));
  if (at < 0) return { startLine: range.close, endLine: range.close, text };
  let end = at + 1;
  while (end < range.close && /^(\s+|-\s)/.test(lines[end])) end++;
  return { startLine: at, endLine: end, text };
}
