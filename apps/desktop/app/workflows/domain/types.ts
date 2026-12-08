/**
 * The Domain row's view model.
 *
 * One file, so the renderers underneath it (`state-pill`, `ledger`,
 * `records-table`, `stamp`) agree without importing each other. Everything
 * here is a plain structural type: nothing in `workflows/domain/` may import
 * `bindings.ts` or `@tauri-apps/*` — the dependency-cruiser baseline is
 * shrink-only on that edge, and the established pattern in
 * `settings/sections/deployment/host-row.ts` is a local structural type plus
 * injected commands. The state machine converts the wire types into these.
 */

/** Dot colour, and the only three moods this surface has. */
export type Tone = 'pending' | 'ok' | 'warn';

/** A row of the instruction table. */
export interface DnsRow {
  type: 'A' | 'AAAA' | 'CNAME' | 'TXT';
  /** Zone-relative label: `@`, `www`, `_acme-challenge.www`. */
  name: string;
  value: string;
}

/**
 * One line of the ledger.
 *
 * `detail` is what the probe actually observed and belongs only to the active
 * step — it is the difference between "waiting for DNS" and "resolves to
 * 203.0.113.9, expected 45.76.13.224".
 */
export interface Step {
  label: string;
  state: 'done' | 'active' | 'waiting';
  /** Wall-clock stamp, finished steps only. */
  at?: string;
  detail?: string;
}

/**
 * The state, as it rides the domain's own line.
 *
 * `detail` is rendered ONLY when no ledger is open. One elaboration of the
 * state at a time: the ledger if there is one, the phrase if there isn't.
 * Rendering both said the same thing twice and crowded the row until it
 * truncated.
 */
export interface StateModel {
  tone: Tone;
  label: string;
  detail?: string;
}

/** The instruction block. Renders whatever `DnsTarget` a deployer supplies. */
export interface RecordsModel {
  /**
   * The DNS host, discovered — never assumed to be the registrar. `undefined`
   * means nobody was identified, and `nameservers` carries the honest answer.
   */
  provider?: string;
  /** Deep link to the provider's own manual DNS screen, if they supplied one. */
  providerUrl?: string;
  /** The unbranded fallback: always true, where "your registrar" is a guess. */
  nameservers?: string[];
  /**
   * One-click setup: where the provider's own apply screen lives. Its presence
   * IS the availability — moss only learns this URL after confirming the
   * provider has deployed moss's template, so there is no second flag to hold
   * and no way to draw the button without somewhere for it to go.
   */
  autoSetupUrl?: string;
  rows: DnsRow[];
  /** Only where the deployer's own flow needs a sentence the rows cannot say. */
  note?: string;
}

/** The `moss-field-caption` line under the pill. */
export interface CaptionModel {
  text: string;
  /** A substring of `text` to render as a link to `https://{link}`. */
  link?: string;
  warn?: string;
}

/**
 * Everything the Domain row draws, at one moment.
 *
 * A `resting` panel keeps the same pill row and drops everything beneath it —
 * no ledger, no stamp, no detail — which is why the eye finds the state in the
 * same place whether or not anything is happening.
 */
export interface DomainPanel {
  /** Value in the pill. Empty renders the placeholder. */
  host: string;
  /** Settled and no longer news: dot only, facts moved to `hover`. */
  resting: boolean;
  state?: StateModel;
  /** What the resting dot says on hover — where setup facts go once they stop being news. */
  hover?: string;
  /** The current leg ONLY. Never repeats a state word. */
  ledger?: { steps: Step[] };
  /** The freshness stamp's label. It is the recheck control, and it foots the ledger. */
  stamp?: string;
  caption?: CaptionModel;
  records?: RecordsModel;
  /** Subtle: the domain works without it. */
  quietLink?: string;
  /** The link was pressed and its answer is on the way. */
  quietBusy?: boolean;
  /** Why the last press came to nothing. */
  quietError?: string;
}
