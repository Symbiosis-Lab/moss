/**
 * What the catalog page can show, and which rows belong to each view.
 *
 * A row belongs by what its manifest declares it contributes (Rust fills
 * `contributions`, folding an old `capabilities` list in), never by id and
 * never by `capabilities`, which say only which hooks moss may call.
 * `channels` is the test the toolbar lists a site's channels by, so the page
 * offers exactly what the toolbar can hold. A row no narrower view claims is
 * still under `all`, so every plugin stays reachable.
 */
export const VIEWS = ['all', 'channels', 'hosts', 'services', 'tools'] as const;
export type CatalogView = (typeof VIEWS)[number];

type Row = { contributions?: string[]; refusal?: unknown; update_available?: string | null };

/**
 * The segment each contribution files a plugin under. A contribution that
 * serves another one files it nowhere: stack, jobs, frontmatter, public_data,
 * identity and account always do, and so does a processor beside the plugin's own
 * channel or host, whose process hook is that one's work. A name not listed
 * files it nowhere too, so it is under All only.
 */
export const SEGMENT_OF: Record<string, CatalogView> = {
  channel: 'channels',
  deploy_target: 'hosts',
  provider: 'services',
  derivations: 'tools',
  blocks: 'tools',
  listing_styles: 'tools',
  site_settings: 'tools',
  processor: 'tools',
};

/**
 * The contributions that file a plugin under no segment. With SEGMENT_OF's
 * keys they are every contribution moss reads, so a new one cannot go
 * unfiled (../../crates/moss-desktop/tests/plugin_catalog_segments_test.rs).
 */
export const NO_SEGMENT = ['stack', 'jobs', 'frontmatter', 'public_data', 'identity', 'account'] as const;

function segmentsOf(row: Row): Set<CatalogView> {
  const contributions = row.contributions ?? [];
  const has = (c: string) => contributions.includes(c);
  const servesItsOwn = has('channel') || has('deploy_target');
  return new Set(
    contributions
      .filter((c) => !(c === 'processor' && servesItsOwn))
      .flatMap((c) => SEGMENT_OF[c] ?? []),
  );
}

export const IN_VIEW: Record<CatalogView, (row: Row) => boolean> = {
  all: () => true,
  channels: (row) => segmentsOf(row).has('channels'),
  hosts: (row) => segmentsOf(row).has('hosts'),
  services: (row) => segmentsOf(row).has('services'),
  tools: (row) => segmentsOf(row).has('tools'),
};

/**
 * The mark a row's tile wears. A refusal outranks an offer: a plugin that
 * will not run has nothing to gain from being told a newer version exists.
 */
export type RowMark = 'attention' | 'offer' | 'none';
export const markOf = (row: Row): RowMark =>
  row.refusal ? 'attention' : row.update_available ? 'offer' : 'none';

/** The strongest mark among `rows`: what a link to them wears. */
export function strongestMark(rows: Row[]): RowMark {
  const marks = rows.map(markOf);
  return marks.includes('attention') ? 'attention' : marks.includes('offer') ? 'offer' : 'none';
}

/*
 * Which settings page draws a plugin. The rail names parts of the site, never
 * a plugin: a
 * channel is drawn on Channels, a host beneath Deployment's Host row, a
 * provider in its part, and a plugin that adds a part of its own
 * (`site_settings`, as Booking does) is the only kind with a row. Anything
 * else is drawn on its line in the catalog.
 */

/** The Channels page's id. The catalog keeps the id `channels`. */
export const CHANNELS_PART = "channel-accounts";
/** The catalog, where a plugin with no part is drawn. */
export const CATALOG = "channels";

/** A provider's part → the page that draws that part. */
const PROVIDER_PART: Record<string, string> = { newsletter: "email" };

/**
 * Where each contribution sends its plugin, strongest first. Every name the
 * catalog files (`plugin-catalog/views.ts`) has one entry; a plugin goes by
 * the first of its contributions in this order.
 */
export const HOME_OF: ReadonlyArray<readonly [string, "channels" | "deployment" | "own" | "catalog"]> = [
  ["channel", "channels"],
  ["deploy_target", "deployment"],
  ["site_settings", "own"],
  ["provider", "catalog"],
  ["derivations", "catalog"],
  ["blocks", "catalog"],
  ["listing_styles", "catalog"],
  ["processor", "catalog"],
  ["stack", "catalog"],
  ["jobs", "catalog"],
  ["frontmatter", "catalog"],
  ["public_data", "catalog"],
  ["identity", "catalog"],
  ["account", "catalog"],
];

type Filed = { plugin_id: string; contributions: string[]; provider: { part: string }[] };

/** The id of the settings page that draws this plugin. */
export function homeOf(config: Filed): string {
  const declared = config.provider[0];
  if (declared) return PROVIDER_PART[declared.part] ?? CATALOG;
  const kind = HOME_OF.find(([name]) => config.contributions.includes(name))?.[1] ?? "catalog";
  switch (kind) {
    case "channels": return CHANNELS_PART;
    case "deployment": return "deployment";
    case "own": return config.plugin_id;
    case "catalog": return CATALOG;
  }
}
