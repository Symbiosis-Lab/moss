// list-path.ts — which files are lists, and the key a list is matched by.

const LIST_FILE = /^\.moss\/lists\/([^/]+)\.csv$/i;

/** The list's name as its file spells it, or null when `path` (relative to the site) is not a list. */
export function listNameOfPath(path: string): string | null {
  return LIST_FILE.exec(path)?.[1] ?? null;
}

/** What matching, uniqueness and the host use: the name in NFC, then lower case. */
export function listKey(name: string): string {
  return name.normalize('NFC').toLowerCase();
}

export function listKeyOfPath(path: string): string | null {
  const name = listNameOfPath(path);
  return name === null ? null : listKey(name);
}

export function listPath(name: string): string {
  return `.moss/lists/${name}.csv`;
}
