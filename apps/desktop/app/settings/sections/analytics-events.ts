/**
 * Raw event types and JSONL parsing for local-first analytics.
 *
 * Events live in .moss/data/events.jsonl as one JSON object per line. The
 * file is append-only (written by Rust on sync), so crashes mid-write can
 * leave a partial last line. The reader tolerates that: malformed lines
 * are skipped, valid events survive. Commit ordering is by event id, not
 * by file order — callers who need order should sort by id.
 */

export interface EventRow {
  id: number;
  ts: number;                     // unix seconds
  path: string;
  referrer: string | null;
  country: string | null;         // ISO-2, case as-received
  browser: string | null;
  os: string | null;
  screen: string | null;
  utmSource: string | null;
  utmMedium: string | null;
  event: string | null;           // click: its name; out: the host; download: the path; else null
  visitor: string | null;         // daily visitor code stamped by seta; null for rows written before it
  utmCampaign: string | null;
  kind: RowKind;
  scroll: number | null;          // engage only: deepest quarter reached, 25 to 100
  visible: string | null;         // engage only: time on screen, one of VISIBLE_RANGES
}

export const ROW_KINDS = ['pageview', 'click', 'engage', 'out', 'download'] as const;
export type RowKind = (typeof ROW_KINDS)[number];

/** Time-on-screen ranges an engage row carries, shortest first. */
export const VISIBLE_RANGES = ['<10s', '10-30s', '30s-2m', '2-10m', '>10m'] as const;

/**
 * Parse events.jsonl contents. Splits on newlines, parses each non-empty
 * line as JSON. Silently skips malformed lines (e.g., the partial final
 * line after a crash). Returns events in file order; caller sorts if
 * needed. A row id that appears again is dropped: a crash between appending
 * a page and moving the cursor makes the next sync append that page twice.
 *
 * Validation: a valid event MUST have `id` (number), `ts` (number), and
 * `path` (string). Everything else defaults to `null`. Lines that pass
 * JSON.parse but miss these core fields are dropped.
 */
export function parseEventsJsonl(raw: string): EventRow[] {
  if (raw === '') return [];

  const events: EventRow[] = [];
  const seen = new Set<number>();

  for (const line of raw.split('\n')) {
    const trimmed = line.trim();
    if (trimmed === '') continue;

    let parsed: unknown;
    try {
      parsed = JSON.parse(trimmed);
    } catch {
      // Malformed JSON (e.g. partial write at crash) — skip and continue.
      continue;
    }

    if (parsed === null || typeof parsed !== 'object' || Array.isArray(parsed)) {
      continue;
    }

    const obj = parsed as Record<string, unknown>;

    // Core fields are required and must have the correct types.
    if (typeof obj['id'] !== 'number') continue;
    if (typeof obj['ts'] !== 'number') continue;
    if (typeof obj['path'] !== 'string') continue;
    if (seen.has(obj['id'] as number)) continue;
    seen.add(obj['id'] as number);

    const nullableString = (v: unknown): string | null =>
      typeof v === 'string' ? v : null;

    const event = nullableString(obj['event']);
    // Rows synced before the server stored a kind held only these two.
    const kind = nullableString(obj['kind']) ?? (event === null ? 'pageview' : 'click');
    // A kind from a newer server has no table here yet; leave it out.
    if (!(ROW_KINDS as readonly string[]).includes(kind)) continue;
    events.push({
      id: obj['id'] as number,
      ts: obj['ts'] as number,
      path: obj['path'] as string,
      referrer: nullableString(obj['referrer']),
      country: nullableString(obj['country']),
      browser: nullableString(obj['browser']),
      os: nullableString(obj['os']),
      screen: nullableString(obj['screen']),
      utmSource: nullableString(obj['utmSource']),
      utmMedium: nullableString(obj['utmMedium']),
      event,
      visitor: nullableString(obj['visitor']),
      utmCampaign: nullableString(obj['utmCampaign']),
      kind: kind as RowKind,
      scroll: typeof obj['scroll'] === 'number' ? obj['scroll'] : null,
      visible: nullableString(obj['visible']),
    });
  }

  return events;
}
