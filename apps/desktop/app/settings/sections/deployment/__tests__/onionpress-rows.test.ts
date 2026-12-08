/**
 * OnionPress settings rows — the dependency-injected component, driven with
 * plain fakes (no bindings mock; `deployment-onionpress.test.ts` covers the
 * wiring through DeploymentSection).
 *
 * ONE row: Address. The Status row (badge + Start/Stop), the WordPress row
 * (admin link + credentials), and Remove all moved elsewhere — see the module
 * comment in `onionpress-rows.ts` for why. The tests that covered them are
 * gone with them rather than weakened into assertions about nothing.
 *
 * What survives is the descriptor wait: Tor publishes the hidden service
 * AFTER the stack reports running, so an address arriving late is normal and
 * must be re-probed.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import {
  createOnionPressRows,
  type OnionPressRows,
  type OnionPressRowsDeps,
  type OnionStackStatusLike,
} from '../onionpress-rows';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

const RUNNING: OnionStackStatusLike = {
  installed: true,
  running: true,
  version: '1.2.0',
  onion_address: 'abcdef1234567890.onion',
  onion_name: null,
};
/** Running, but Tor has not published the descriptor yet — the normal state
 * for the first seconds after a bring-up, and the reason the re-probe exists. */
const RUNNING_NO_ADDR: OnionStackStatusLike = {
  installed: true,
  running: true,
  version: '1.2.0',
  onion_address: null,
  onion_name: null,
};
/** A site that claimed a name at publish time. */
const RUNNING_WITH_NAME: OnionStackStatusLike = {
  ...RUNNING,
  onion_name: 'freename',
};

const ok = <T>(data: T) => ({ status: 'ok' as const, data });

/** Flush the microtask queue (all fakes resolve immediately). */
const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

function fakeDeps(over: Partial<OnionPressRowsDeps> = {}): OnionPressRowsDeps {
  return {
    status: vi.fn(async () => ok(RUNNING)),
    ...over,
  };
}

describe('createOnionPressRows', () => {
  let grid: HTMLElement;
  let rows: OnionPressRows | null = null;

  beforeEach(() => {
    document.body.innerHTML = '';
    grid = document.createElement('div');
    grid.className = 'moss-info-grid';
    document.body.appendChild(grid);
    vi.spyOn(console, 'error').mockImplementation(() => {});
  });

  afterEach(() => {
    rows?.destroy();
    rows = null;
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  const q = (sel: string) => grid.querySelector<HTMLElement>(sel);
  const btn = (action: string) => q(`[data-action="${action}"]`) as HTMLButtonElement | null;

  async function mount(deps: OnionPressRowsDeps): Promise<void> {
    rows = createOnionPressRows(deps);
    rows.mount(grid);
    await flush();
  }

  // ── Address ───────────────────────────────────────────────────────────────

  it('renders the onion address with a copy button once the probe answers', async () => {
    await mount(fakeDeps());
    expect(q('[data-slot="onion-address"]')?.textContent).toBe(RUNNING.onion_address);
  });

  it('says the address is pending rather than blank while Tor publishes it', async () => {
    await mount(fakeDeps({ status: vi.fn(async () => ok(RUNNING_NO_ADDR)) }));
    expect(q('[data-slot="onion-address-pending"]')).not.toBeNull();
    expect(q('[data-slot="onion-address"]')).toBeNull();
  });

  // ── Claimed name ────────────────────────────────────

  it('shows the claimed name above the address, and no "Claim a name" link', async () => {
    await mount(fakeDeps({
      status: vi.fn(async () => ok(RUNNING_WITH_NAME)),
      onClaimName: vi.fn(),
    }));
    // Shown bare, matching the publish-success screen. Host-slash-slug would
    // be URL-shaped, and a messaging app linkifies a pasted copy into a link
    // that dead-ends for every recipient without Tor.
    expect(q('[data-slot="onion-name-claimed"]')?.textContent).toBe(
      RUNNING_WITH_NAME.onion_name,
    );
    expect(q('[data-slot="onion-address"]')?.textContent).toBe(RUNNING_WITH_NAME.onion_address);
    expect(q('[data-action="onionpress-claim-name"]')).toBeNull();
  });

  it('offers "Claim a name" once an address exists but no name was claimed', async () => {
    const onClaimName = vi.fn();
    await mount(fakeDeps({ status: vi.fn(async () => ok(RUNNING)), onClaimName }));

    const claim = btn('onionpress-claim-name');
    expect(claim).not.toBeNull();
    expect(claim!.textContent).toBe(t('onionpress.settings.address.claim_name'));
    expect(q('[data-slot="onion-name-claimed"]')).toBeNull();

    claim!.click();
    expect(onClaimName).toHaveBeenCalledTimes(1);
  });

  it('does not offer "Claim a name" when the host gives no onClaimName callback', async () => {
    await mount(fakeDeps({ status: vi.fn(async () => ok(RUNNING)) }));
    expect(btn('onionpress-claim-name')).toBeNull();
  });

  it('does not offer "Claim a name" while the address is still pending', async () => {
    await mount(fakeDeps({
      status: vi.fn(async () => ok(RUNNING_NO_ADDR)),
      onClaimName: vi.fn(),
    }));
    expect(btn('onionpress-claim-name')).toBeNull();
  });

  // ── Descriptor-wait re-probe ──────────────────────────────────────────────
  //
  // The address is the whole point of this tab, and it arrives AFTER the stack
  // reports running. Nothing pushes it here, so the rows have to ask again.

  describe('descriptor-wait re-probe', () => {
    async function mountFake(deps: OnionPressRowsDeps): Promise<void> {
      rows = createOnionPressRows(deps);
      rows.mount(grid);
      await vi.advanceTimersByTimeAsync(0);
    }

    it('re-probes every 4s until the address lands, then renders it and stops', async () => {
      vi.useFakeTimers();
      const status = vi
        .fn<OnionPressRowsDeps['status']>()
        .mockResolvedValueOnce(ok(RUNNING_NO_ADDR))
        .mockResolvedValueOnce(ok(RUNNING_NO_ADDR))
        .mockResolvedValue(ok(RUNNING));
      await mountFake(fakeDeps({ status }));

      expect(status).toHaveBeenCalledTimes(1);
      expect(q('[data-slot="onion-address-pending"]')).not.toBeNull();

      await vi.advanceTimersByTimeAsync(4_000);
      expect(status).toHaveBeenCalledTimes(2);

      await vi.advanceTimersByTimeAsync(4_000); // this probe returns the address
      expect(q('[data-slot="onion-address"]')?.textContent).toBe(RUNNING.onion_address);

      // Address landed → the wait is over; no open-ended polling.
      const settled = status.mock.calls.length;
      await vi.advanceTimersByTimeAsync(60_000);
      expect(status.mock.calls.length).toBe(settled);
    });

    it('gives up after the bounded window when no address ever arrives', async () => {
      vi.useFakeTimers();
      const status = vi.fn<OnionPressRowsDeps['status']>().mockResolvedValue(ok(RUNNING_NO_ADDR));
      await mountFake(fakeDeps({ status }));

      await vi.advanceTimersByTimeAsync(130_000); // past the ~2min window
      const atWindowEnd = status.mock.calls.length;
      expect(atWindowEnd).toBeGreaterThan(1); // it DID re-probe
      expect(atWindowEnd).toBeLessThanOrEqual(32); // ~120s / 4s + the mount probe

      await vi.advanceTimersByTimeAsync(60_000); // and then stopped for good
      expect(status.mock.calls.length).toBe(atWindowEnd);
    });

    it('destroy() cancels the pending re-probe', async () => {
      vi.useFakeTimers();
      const status = vi.fn<OnionPressRowsDeps['status']>().mockResolvedValue(ok(RUNNING_NO_ADDR));
      await mountFake(fakeDeps({ status }));
      expect(status).toHaveBeenCalledTimes(1);

      rows!.destroy();
      await vi.advanceTimersByTimeAsync(60_000);
      expect(status).toHaveBeenCalledTimes(1);
    });
  });
});
