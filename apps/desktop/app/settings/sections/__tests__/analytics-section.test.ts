/**
 * Tests for AnalyticsSection: how it loads local data, and how it renders the
 * constructor-time pull outcome.
 *
 * AnalyticsSection must render one of three states based on the pull_site_data
 * HookOutcome passed into its constructor:
 *   - ok     → dashboard (runs full sync pipeline)
 *   - failed with /not authori[sz]ed/ → "Re-verify email" CTA
 *   - failed with any other error     → retry error state
 *
 * The data-loading cases moved here from `settings/__tests__/` so that one
 * class has one test file next to it.
 *
 * These tests mock the IPC boundary, which is the seam that once broke
 * and stayed green here the whole time. What proves the read actually works is
 * the filesystem test in `crates/moss-build/src/vault/analytics.rs`
 * (`reads_back_the_rows_the_writer_appended`). What these tests are good for is
 * the part above the boundary: that each *answer* from that command reaches the
 * right rendering state — in particular that a failure is not drawn as "no data
 * yet".
 */

import { describe, it, test, expect, vi, beforeEach } from 'vitest';

// Mock bindings so module load doesn't touch Tauri IPC.
vi.mock('../../../bindings', () => ({
  commands: {
    readAnalyticsEvents: vi.fn().mockResolvedValue({ status: 'ok', data: null }),
    syncAnalyticsEvents: vi.fn().mockResolvedValue({ status: 'ok', data: 0 }),
    readAnalyticsVisits: vi.fn().mockResolvedValue({ status: 'ok', data: [] }),
  },
}));

// Mock event bus so we can observe the OPEN_SETTINGS_MODAL emission without
// wiring up the real singleton side-effects. vi.hoisted is required because
// vi.mock factories run before top-level statements.
const { emitSpy } = vi.hoisted(() => ({ emitSpy: vi.fn() }));
vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: {
    emit: emitSpy,
    on: vi.fn(),
    off: vi.fn(),
  },
  Events: {
    OPEN_SETTINGS_MODAL: 'settings-modal:open',
  },
}));

import { AnalyticsSection } from '../analytics';
import { localDayKey } from '../analytics-aggregate';
import type { HookOutcome } from '../../../bindings';

// ── Helper: drain microtasks/promises after mount ─────────────────────────────

function flushPromises(): Promise<void> {
  return new Promise<void>(resolve => setTimeout(resolve, 0));
}

// Helper: mount a section with the given pull outcome and return the
// container it rendered into.
async function mountWith(outcome: HookOutcome | undefined): Promise<HTMLElement> {
  const section = new AnalyticsSection(
    outcome === undefined ? {} : { initialPullOutcome: outcome },
  );
  const container = document.createElement('div');
  await section.mount(container);
  return container;
}

describe('AnalyticsSection pull-outcome rendering', () => {
  beforeEach(() => {
    emitSpy.mockReset();
  });

  describe('ok outcome', () => {
    it('does not render the unauthorized CTA', async () => {
      const section = new AnalyticsSection({ initialPullOutcome: { kind: 'ok', summary: 'pulled' } });
      const container = document.createElement('div');
      await section.mount(container);
      await flushPromises(); // drain runBackgroundSync microtasks

      // No "Re-verify email" button present.
      const buttons = Array.from(container.querySelectorAll('button'));
      expect(buttons.some((b) => /re-?verify/i.test(b.textContent ?? ''))).toBe(
        false,
      );
    });
  });

  describe('failed outcome — not authorized', () => {
    it('renders the "Re-verify email" CTA for "Not authorized for this site"', async () => {
      const container = await mountWith({
        kind: 'failed',
        error: 'Not authorized for this site',
      });

      const buttons = Array.from(container.querySelectorAll('button'));
      const reverifyBtn = buttons.find((b) =>
        /^sign in$/i.test(b.textContent ?? ''),
      );
      expect(reverifyBtn).toBeDefined();
    });

    it('matches en-GB spelling "not authorised"', async () => {
      const container = await mountWith({
        kind: 'failed',
        error: 'not authorised',
      });
      const buttons = Array.from(container.querySelectorAll('button'));
      expect(
        buttons.some((b) => /^sign in$/i.test(b.textContent ?? '')),
      ).toBe(true);
    });

    it('emits OPEN_SETTINGS_MODAL with section="deployment" when clicked', async () => {
      const container = await mountWith({
        kind: 'failed',
        error: 'Not authorized',
      });

      const reverifyBtn = Array.from(container.querySelectorAll('button')).find(
        (b) => /^sign in$/i.test(b.textContent ?? ''),
      )!;
      reverifyBtn.click();

      expect(emitSpy).toHaveBeenCalledWith(
        'settings-modal:open',
        { section: 'deployment' },
      );
    });
  });

  describe('failed outcome — generic error', () => {
    it('renders a Retry button (not the re-verify CTA)', async () => {
      const container = await mountWith({
        kind: 'failed',
        error: 'Network timeout',
      });

      const buttons = Array.from(container.querySelectorAll('button'));
      // Generic error path surfaces a Retry control — not "Re-verify email".
      expect(buttons.some((b) => /retry/i.test(b.textContent ?? ''))).toBe(
        true,
      );
      expect(
        buttons.some((b) => /^sign in$/i.test(b.textContent ?? '')),
      ).toBe(false);
    });
  });

  describe('local-first — paint without waiting for syncAnalyticsEvents', () => {
    it('mount() paints local data without waiting for syncAnalyticsEvents', async () => {
      // Make the local read return "no log yet" — fast
      const { commands } = await import('../../../bindings');
      vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: null });

      // Make syncAnalyticsEvents hang forever (slow network)
      vi.mocked(commands.syncAnalyticsEvents).mockReturnValue(
        new Promise(() => {/* never resolves */}) as any,
      );

      const section = new AnalyticsSection({});
      const container = document.createElement('div');

      // mount() should resolve immediately (local paint done, sync pending in bg)
      await section.mount(container);

      // Container should already have content (empty state) — not blank
      expect(container.innerHTML).not.toBe('');

      section.unmount();
      // Don't resolve sync — test ends cleanly
    });
  });
});

// ── Local data loading ──────────────────────────────────────────────────────

/** Build a minimal JSONL line representing one pageview event. */
function makeEventLine(id: number, ts: number, country: string, path = '/'): string {
  return JSON.stringify({ id, ts, path, referrer: null, country, browser: null, os: null, screen: null, utmSource: null, utmMedium: null, event: null });
}

// A fixed "now" — the day analytics.ts was written.
const NOW_S = Math.floor(Date.parse('2026-04-19T00:00:00Z') / 1000);
// Events from 5 days ago (within 7-day and 30-day windows).
const RECENT_TS = NOW_S - 5 * 86400;

describe('AnalyticsSection local data loading', () => {
  let container: HTMLElement;

  beforeEach(async () => {
    container = document.createElement('div');
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockReset();
    vi.mocked(commands.syncAnalyticsEvents).mockReset();
    // Default: sync succeeds.
    vi.mocked(commands.syncAnalyticsEvents).mockResolvedValue({ status: 'ok', data: 0 });
  });

  test('renders the dashboard when the events log has events', async () => {
    const jsonl = [
      makeEventLine(1, RECENT_TS, 'US'),
      makeEventLine(2, RECENT_TS - 100, 'TW', '/about'),
      makeEventLine(3, RECENT_TS - 200, 'US'),
    ].join('\n');

    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: jsonl });

    const section = new AnalyticsSection();
    await section.mount(container);

    // The panel asks the command that owns the file, and never names a path.
    expect(commands.readAnalyticsEvents).toHaveBeenCalledWith();
    expect(container.textContent).not.toContain('No analytics data yet');
    expect(container.querySelector('.moss-analytics-dashboard')).not.toBeNull();
  });

  test('renders the empty state when the events log does not exist yet', async () => {
    const { commands } = await import('../../../bindings');
    // `data: null` is "no log on disk" — the one state that means "no data".
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: null });

    const section = new AnalyticsSection();
    await section.mount(container);

    expect(container.textContent).toContain('No analytics data yet');
  });

  test('draws the daily counts an analytics plugin read when there is no events log', async () => {
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: null });
    const today = localDayKey(Math.floor(Date.now() / 1000));
    vi.mocked(commands.readAnalyticsVisits).mockResolvedValueOnce({ status: 'ok', data: [{ date: today, path: '/counted-by-plugin', visits: 7 }] });

    const section = new AnalyticsSection();
    await section.mount(container);

    expect(container.querySelector('.moss-analytics-dashboard')).not.toBeNull();
    expect(container.textContent).toContain('/counted-by-plugin');
  });

  test('renders the error state when the plugin counts cannot be read', async () => {
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: null });
    vi.mocked(commands.readAnalyticsVisits).mockResolvedValueOnce({ status: 'error', error: 'no project open' });

    const section = new AnalyticsSection();
    await section.mount(container);

    expect(container.textContent).not.toContain('No analytics data yet');
    expect(container.textContent).toContain('no project open');
  });

  test('renders the empty state when the events log is empty', async () => {
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: '' });

    const section = new AnalyticsSection();
    await section.mount(container);

    expect(container.textContent).toContain('No analytics data yet');
  });

  // Drawn as "No analytics data yet", a failed read looks exactly like a site
  // with no visitors. A read failure is an error state.
  test('renders the error state — not the empty state — when the read fails', async () => {
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({
      status: 'error',
      error: 'Failed to read analytics events: permission denied',
    });

    const section = new AnalyticsSection();
    await section.mount(container);

    expect(container.textContent).not.toContain('No analytics data yet');
    expect(container.textContent).toContain('permission denied');
  });

  test('a plugin that refuses the read says why, not that moss is offline', async () => {
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: null });
    const words = 'Cloudflare has no key it accepts: make a new one';
    vi.mocked(commands.syncAnalyticsEvents).mockResolvedValue({ status: 'error', error: { kind: 'refused', words } });

    const section = new AnalyticsSection();
    await section.mount(container);
    await flushPromises();

    expect(container.querySelector('.moss-settings-poll-hint')?.textContent).toBe(words);
  });

  test('a sync that cannot reach moss hosting shows the offline hint', async () => {
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({ status: 'ok', data: null });
    vi.mocked(commands.syncAnalyticsEvents).mockResolvedValue({ status: 'error', error: { kind: 'unreachable', message: 'timed out' } });

    const section = new AnalyticsSection();
    await section.mount(container);
    await flushPromises();

    const hint = container.querySelector('.moss-settings-poll-hint')?.textContent ?? '';
    expect(hint).not.toBe('');
    expect(hint).not.toContain('timed out');
  });

  test('a failed read still reports an error when the sync also fails', async () => {
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.syncAnalyticsEvents).mockRejectedValue(new Error('network offline'));
    vi.mocked(commands.readAnalyticsEvents).mockResolvedValue({
      status: 'error',
      error: 'Failed to read analytics events: I/O error',
    });

    const section = new AnalyticsSection();
    await section.mount(container);

    expect(container.textContent).not.toContain('No analytics data yet');
  });

  test('reads local data before syncing (local paint, then background sync)', async () => {
    const callOrder: string[] = [];
    const { commands } = await import('../../../bindings');
    vi.mocked(commands.syncAnalyticsEvents).mockImplementation(async () => {
      callOrder.push('sync');
      return { status: 'ok', data: 0 };
    });
    vi.mocked(commands.readAnalyticsEvents).mockImplementation(async () => {
      callOrder.push('read');
      return { status: 'ok', data: null };
    });

    const section = new AnalyticsSection();
    await section.mount(container);

    // mount() awaits loadLocalAnalytics() for the immediate local paint, then
    // fires runBackgroundSync() as a non-blocking Promise.
    expect(callOrder[0]).toBe('read');
    await new Promise<void>(resolve => setTimeout(resolve, 0));
    expect(callOrder).toContain('sync');
  });
});
