// paste-addresses.ts — the addresses in pasted text, one per row of a list. A mail gives
// them on one line with commas or semicolons, often as `Name <address>`.

const inBrackets = (part: string): string => /<([^<>]*@[^<>]*)>/.exec(part)?.[1].trim() ?? part;

/** One value per row, or null when the text holds no address or is cells copied from a spreadsheet. */
export function pastedAddresses(text: string): string[] | null {
  if (text.includes('\t') || !text.includes('@')) return null;
  // A quoted name may hold a comma: `"Vale, Mira" <mira@example.org>`.
  const bare = text.replace(/"[^"\n]*"\s*(?=<)/g, '').trim();
  const split = (by: RegExp) => bare.split(by).map((p) => p.trim()).filter((p) => p !== '');
  const spaced = split(/[\s,;，；、]+/);
  const each = split(/[\r\n,;，；、]+/);
  const address = (p: string) => p.includes('@');
  // `Vale, Mira <mira@example.org>; …`: the comma is inside a name.
  const named = split(/[\r\n;；]+/);
  if (spaced.every(address)) return spaced.map(inBrackets);
  if (each.every(address)) return each.map(inBrackets);
  if (named.every((p) => /^[^@<]*<[^@<>]+@[^@<>]+>$/.test(p))) return named.map(inBrackets);
  // A part with no @ keeps its own row, where its mark shows.
  return /[\r\n]/.test(bare) ? null : each.map(inBrackets);
}
