// What `moss root --json` says about a path. No vscode import, so node tests cover it.

/** A string once the site is live, null before its first publish, undefined when the engine cannot say. */
export type SiteAddress = string | null | undefined;

/** A setting the page gets from a folder's `cascade`; `from` is that folder's address, such as `/posts/`. */
export interface Inherited { name: string; value: string; from: string }

export const hintLabel = (i: Inherited): string => `${i.name}: ${i.value}  ← ${i.from}`;

/** What `moss root` says about a page the last build made. */
export interface PageFacts {
  /** The page's path on the site, such as `/notes/walk/`. */
  path: string;
  draft: boolean;
  /** Absent when moss cannot read the deploy record. */
  published?: boolean;
  changed?: boolean;
  channels: string[];
  /** A posted copy's address, by channel. */
  copies: Record<string, string>;
  /** Settings from folders above the page, as text: scalars and lists of scalars are shown, other values are dropped; empty when moss does not say. */
  inherited: Inherited[];
}

function pageFacts(value: unknown): PageFacts | undefined {
  if (!value || typeof value !== 'object') return undefined;
  const p = value as Record<string, unknown>;
  if (typeof p.path !== 'string') return undefined;
  const channels = Array.isArray(p.channels) ? p.channels.filter((c): c is string => typeof c === 'string') : [];
  const copies: Record<string, string> = {};
  for (const [channel, url] of Object.entries(p.copies && typeof p.copies === 'object' ? p.copies : {})) {
    if (typeof url === 'string') copies[channel] = url;
  }
  const inherited = (Array.isArray(p.inherited) ? p.inherited : []).flatMap((i): Inherited[] => {
    const { name, value, from } = (i ?? {}) as Record<string, unknown>;
    const scalar = (v: unknown) => ['string', 'number', 'boolean'].includes(typeof v);
    const shown = scalar(value) ? String(value) : Array.isArray(value) && value.every(scalar) ? value.join(', ') : undefined;
    return typeof name === 'string' && typeof from === 'string' && shown !== undefined ? [{ name, value: shown, from }] : [];
  });
  const known = (v: unknown) => (typeof v === 'boolean' ? v : undefined);
  return { path: p.path, draft: p.draft === true, published: known(p.published), changed: known(p.changed), channels, copies, inherited };
}

/**
 * The owning site folder (null when none owns the path, undefined when the
 * response has no usable root), its address, and for a page the last build
 * made, its facts. Throws on output that is not JSON.
 */
export function parseRootJson(stdout: string): { root: string | null | undefined; address: SiteAddress; page?: PageFacts } {
  const o: unknown = JSON.parse(stdout);
  if (!o || typeof o !== 'object') return { root: undefined, address: undefined };
  const { root, address, page } = o as Record<string, unknown>;
  const facts = pageFacts(page);
  return {
    root: root === null || typeof root === 'string' ? root : undefined,
    address: address === null || typeof address === 'string' ? address : undefined,
    ...(facts ? { page: facts } : {}),
  };
}

export function publishLabel(page: PageFacts): string {
  if (page.draft) return 'Draft';
  if (page.published === false) return 'Not published';
  return page.published && page.changed ? 'Changed since publish' : '';
}

/** One part of the line above a page: its words, and what a click opens or copies. */
export type LensPart = { title: string; preview?: true; open?: string; copy?: string };

/** The page's channels, then any channel it no longer names that still holds a copy. */
const channelsWithCopies = (page: PageFacts): string[] => [...new Set([...page.channels, ...Object.keys(page.copies)])];

/** The line above a page: its address (or its path before the first publish), its state, its channels. */
export function pageLine(address: SiteAddress, page: PageFacts): LensPart[] {
  const live = address ? address + page.path : undefined;
  const label = publishLabel(page);
  return [
    { title: `$(globe) ${live ?? page.path}`, preview: true },
    ...(label ? [{ title: label }] : []),
    ...channelsWithCopies(page).map((channel) => ({ title: `On ${channel}`, ...(page.copies[channel] ? { open: page.copies[channel] } : {}) })),
    ...(live && page.published !== false ? [{ title: 'Copy address', copy: `https://${live}` }] : []),
  ];
}

export interface Decoration { badge: string; tooltip: string; muted: boolean }

/** Explorer mark of a page: drafts first, then pages changed since the last publish. */
export function decorationFor(page: PageFacts | undefined): Decoration | undefined {
  if (page?.draft) return { badge: 'D', tooltip: 'Draft', muted: true };
  if (page?.changed === true) return { badge: '●', tooltip: 'Changed since publish', muted: false };
  return undefined;
}
