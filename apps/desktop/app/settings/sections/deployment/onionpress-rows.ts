/**
 * OnionPress settings rows for the deployment tab.
 *
 * When the selected deploy target is `onionpress` the site is a self-hosted
 * WordPress-over-Tor stack that moss installed into `~/.moss/stacks/onionpress`
 * and runs on the user's machine. seta's rows — subscription, email newsletter,
 * custom domain — describe a service this site does not use, so the deployment
 * tab swaps them for one:
 *
 *   Address  — the `.onion` the site answers on, with a copy button
 *
 * Only the Address row lives here. Start/Stop, credentials, and Remove each
 * look like an obvious omission, so the reason each is excluded is worth
 * stating:
 *
 * - **No Start/Stop.** OnionPress's own menu bar app owns the lifecycle —
 *   Start / Stop / Restart, a live status icon, View Logs, Settings (the
 *   Archive.org fields), Backup / Restore, Check for Updates, and its own
 *   Uninstall. Duplicating those controls here would make moss a SECOND
 *   owner of a lifecycle it does not control: this tab's badge would go
 *   stale the instant the menu bar was used, and moss's Stop would race a
 *   process the vendor app also manages.
 *
 * - **No credentials.** OnionPress's menu bar mints one-time login tokens
 *   (`menubar.py:_generate_login_url`, used by "Open Local Site" and three
 *   other paths), so menu bar → Open Local Site lands the user in wp-admin
 *   ALREADY AUTHENTICATED. The user therefore never needs the WordPress
 *   password, and rendering one on a settings tab would put a secret
 *   somewhere it doesn't have to be. moss still MINTS one — `wp core
 *   install` demands a password for an unattended install — but that record
 *   is break-glass recovery only; see the module comment in
 *   `../../crates/moss-desktop/src/system/stack_install/wp_credentials.rs`.
 *
 * - **No Remove.** The Plugins catalog already has a standard Uninstall
 *   action for every plugin, OnionPress included. That uninstall is
 *   per-project (it drops OnionPress from THIS project's
 *   `.moss/plugins/`); it does not stop the shared Docker/Colima stack at
 *   `~/.moss/stacks/onionpress`, since that stack is a single machine-wide
 *   resource another project could still be using. `onionpress_uninstall()`
 *   in `stack_install.rs` is the correct primitive for that teardown once
 *   it's scoped to check no other project still points at the stack.
 *
 * The Address row stays here rather than following the rest away because it is
 * the PUBLISH OUTCOME. It belongs in the deploy tab, in the same place a
 * seta-hosted site shows its URL, answering "where did my site go?" where the
 * user asked the question.
 *
 * The module is DEPENDENCY-INJECTED — it imports neither `bindings` nor
 * `@tauri-apps/*` — so it stays off the `interim-bindings-tauri-importers`
 * allowlist (.dependency-cruiser.cjs) and unit tests can drive it with plain
 * fakes. `deployment.ts` wires the real `commands.onionpress*` calls.
 *
 * Rendering is a single `render()` driven entirely by module state: every
 * handler mutates state and re-renders. There is no partial DOM patching, so
 * the address and claim-link states can never disagree with what is drawn.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createInfoRow } from '../../settings-ui';
import { createCodeWithCopy } from '@symbiosis-lab/moss-ui/ui/shared/ui/copy-button';
import { ONION_NAME_HOST } from '../../../workflows/deploy/onionpress-publish-modal';
import { runGuarded } from '@symbiosis-lab/moss-ui/ui/shared/ui/guarded-async';

/** Mirrors the generated bindings `Result<T, string>` union (kept local so this
 * module needs no bindings import; the generated results assign structurally). */
export type OnionResult<T> =
  | { status: 'ok'; data: T }
  | { status: 'error'; error: string };

/** Structural slice of the generated `StackStatus`. */
export interface OnionStackStatusLike {
  installed: boolean;
  running: boolean;
  version: string | null;
  /** Bare host — `abcdef.onion`, no scheme. The live probe's answer, else
   * the address persisted at publish; null only before a first publish. */
  onion_address: string | null;
  /** The name claimed for this project or `null` when
   * the user skipped naming (or never claimed one) — read straight off
   * `state.toml` via `onionpress_stack_status`, so it is only ever shown when
   * moss can actually verify it was persisted at claim time. */
  onion_name: string | null;
}

export interface OnionPressRowsDeps {
  /** `onionpress_stack_status` — cheap local probe, and the Address row's only
   * source of an address. */
  status(): Promise<OnionResult<OnionStackStatusLike>>;
  /** Open the name-claim modal for a site that published
   * without one. Only offered once an address exists — nothing to name yet
   * before that. The host owns re-running `refresh()` after a successful
   * claim (via the modal's own `onClaimed` callback). */
  onClaimName?(): void;
}

export interface OnionPressRows {
  /** Append the rows as direct children of `grid` (a `.moss-info-grid`) and
   * start loading the stack status. */
  mount(grid: HTMLElement): void;
  /** Re-read the stack status and redraw. */
  refresh(): Promise<void>;
  destroy(): void;
}

/** Re-probe cadence while the address the tab should be showing is missing. */
const ADDRESS_PROBE_INTERVAL_MS = 4_000;
/** How long Tor gets to publish the descriptor before we stop asking. */
const ADDRESS_PROBE_WINDOW_MS = 120_000;

export function createOnionPressRows(deps: OnionPressRowsDeps): OnionPressRows {
  let grid: HTMLElement | null = null;
  let owned: HTMLElement[] = [];
  let destroyed = false;

  // ── State (render() is a pure function of these) ──────────────────────────
  /** Null until the first status probe resolves. */
  let status: OnionStackStatusLike | null = null;
  /** Pending descriptor-wait re-probe (see reconcileAddressProbe). */
  let addressTimer: ReturnType<typeof setTimeout> | null = null;
  /** End of the bounded descriptor-wait window; 0 = no window open. */
  let addressDeadline = 0;

  function clearRows(): void {
    for (const el of owned) el.remove();
    owned = [];
  }

  function add(el: HTMLElement): HTMLElement {
    owned.push(el);
    grid?.appendChild(el);
    return el;
  }

  // ── Descriptor-wait re-probe ──────────────────────────────────────────────

  function clearAddressProbe(): void {
    if (addressTimer !== null) {
      clearTimeout(addressTimer);
      addressTimer = null;
    }
  }

  /**
   * Is there still an answer worth asking for? Two cases, deliberately folded
   * into one predicate because they are the same question to the user — the
   * address is not on screen and nothing else is going to put it there.
   *
   * A running stack with `onion_address: null` means a FIRST publish is in
   * flight: the backend falls back to the address persisted at publish
   * (`site_url`), so only a site that never recorded one waits here while Tor
   * publishes the descriptor (stack_install.rs). Nothing pushes the address
   * to this tab when it lands.
   *
   * A null status means the first probe failed, so we do not even know whether
   * the stack is up. Re-probing covers it: same bounded schedule, no Retry button, no eternal "Checking…".
   */
  function addressStillPending(): boolean {
    if (!status) return true;
    return status.running && !status.onion_address;
  }

  /**
   * KEPT, deliberately, after the Status row went away. The publish flow does
   * not hand this tab an address — the modal claims a name and persists
   * `site_url` server-side, while the row reads `onion_address` back off
   * `onionpress_stack_status` — so the address genuinely CAN arrive late, and
   * without this the Address row said "Available once OnionPress is running"
   * forever on a stack that was already running. Bounded, not open-ended
   * polling: a stack that never yields an address stops being asked after the
   * window. Called after every status change; the timer defers to destroy().
   */
  function reconcileAddressProbe(): void {
    clearAddressProbe();
    if (destroyed || !addressStillPending()) {
      addressDeadline = 0;
      return;
    }
    if (addressDeadline === 0) addressDeadline = Date.now() + ADDRESS_PROBE_WINDOW_MS;
    if (Date.now() >= addressDeadline) return;
    addressTimer = setTimeout(() => {
      addressTimer = null;
      if (destroyed) return;
      void refresh();
    }, ADDRESS_PROBE_INTERVAL_MS);
  }

  /**
   * Re-read the stack status and redraw. A failed probe leaves the last-known
   * status on screen rather than blanking the rows — the stack is local, so a
   * transient failure says nothing new about whether it is running — and the
   * re-probe above is what recovers from it. Must not REJECT either: `mount()`
   * calls this as `void refresh()`.
   */
  async function refresh(): Promise<void> {
    const probeDown = (raw: string): void => {
      console.error('[onionpress] status probe failed:', raw);
    };
    await runGuarded({
      action: () => deps.status(),
      onOk: (res) => {
        if (res.status === 'ok') {
          status = res.data;
          render();
        } else {
          probeDown(res.error);
        }
      },
      onError: probeDown,
      stale: () => destroyed,
    });
    reconcileAddressProbe();
  }

  // ── 1. Address ────────────────────────────────────────────────────────────

  function addressRow(): HTMLElement {
    const body = document.createElement('div');
    body.className = 'moss-field-body';
    body.setAttribute('data-slot', 'onionpress-address');

    const address = status?.onion_address ?? null;
    if (address) {
      const name = status?.onion_name ?? null;
      // The name leads when there is one — it is the identity the user chose
      // — with the address always shown below it. They are independent
      // identifiers, not long and short forms of each other: the name is a
      // referral (`onionpress.org/<name>` is clearnet and answers in any
      // browser, but only with a bare 302 to the .onion — nothing is proxied,
      // so an ordinary browser follows it and fails), the address is the onion
      // service itself. The two captions therefore read as a pair.
      //
      // The name is DISPLAYED BARE and COPIED as the full URL. Rendered
      // host-slash-slug it is URL-shaped, and a messaging app's linkifier
      // turns a pasted copy into a live link that dead-ends for every
      // recipient without Tor. moss emits no <a href> here — the paste is
      // the leak, so the fix has to be in the displayed text.
      if (name) {
        body.appendChild(
          createCodeWithCopy({
            text: name,
            slot: 'onion-name-claimed',
            copyAriaLabel: t('onionpress.success.name_copy'),
            copyValue: `https://${ONION_NAME_HOST}/${name}`,
          }),
        );

        const nameCaption = document.createElement('p');
        nameCaption.className = 'moss-field-caption';
        nameCaption.textContent = t('onionpress.success.name_caption');
        body.appendChild(nameCaption);
      }

      // Same symbol as the publish-success modal: mono `<code>` in the accent
      // colour with an icon-only copy button beside it.
      body.appendChild(
        createCodeWithCopy({
          text: address,
          slot: 'onion-address',
          copyAriaLabel: t('onionpress.settings.address.copy'),
        }),
      );

      const caption = document.createElement('p');
      caption.className = 'moss-field-caption';
      caption.textContent = t('onionpress.success.address_caption');
      body.appendChild(caption);

      // No name yet: offer to claim one. Skipped at publish time or never
      // claimed — either way, moss can verify from state.toml that there
      // genuinely is none, so the link is only ever shown when it is true.
      if (!name && deps.onClaimName) {
        const claimLink = document.createElement('button');
        claimLink.type = 'button';
        claimLink.className = 'moss-link--subtle';
        claimLink.setAttribute('data-action', 'onionpress-claim-name');
        claimLink.textContent = t('onionpress.settings.address.claim_name');
        claimLink.addEventListener('click', () => deps.onClaimName?.());
        body.appendChild(claimLink);
      }
    } else {
      const pending = document.createElement('span');
      pending.className = 'moss-field-caption';
      pending.setAttribute('data-slot', 'onion-address-pending');
      pending.textContent = t('onionpress.settings.address.pending');
      body.appendChild(pending);
    }

    const row = createInfoRow(t('onionpress.settings.address'), body);
    row.setAttribute('data-field', 'onion-address');
    return row;
  }

  // ── Render ────────────────────────────────────────────────────────────────

  function render(): void {
    if (!grid || destroyed) return;
    clearRows();
    add(addressRow());
  }

  return {
    mount(target: HTMLElement): void {
      grid = target;
      destroyed = false;
      render();
      void refresh();
    },
    refresh,
    destroy(): void {
      destroyed = true;
      clearAddressProbe();
      clearRows();
      grid = null;
    },
  };
}
