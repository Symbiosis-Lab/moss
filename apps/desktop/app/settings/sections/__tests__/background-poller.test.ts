import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

// Mock i18n
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/index', () => ({
  t: (key: string) => key,
}));

import { BackgroundPoller, classifyPollFailure } from '../background-poller';

// ── describe: offline hint ────────────────────────────────────────────────────

describe('BackgroundPoller — offline hint', () => {
  let container: HTMLDivElement;
  let poller: BackgroundPoller;

  beforeEach(() => {
    container = document.createElement('div');
    document.body.appendChild(container);
    poller = new BackgroundPoller({
      hintContainer: () => container,
      onRetry: vi.fn(),
    });
  });

  afterEach(() => {
    poller.destroy();
    document.body.removeChild(container);
  });

  it('showOfflineHint() appends the hint element to hintContainer', () => {
    poller.showOfflineHint();

    const hint = container.querySelector('.moss-settings-poll-hint');
    expect(hint).not.toBeNull();
    // t() is mocked to return the key, so textContent = translation key
    expect(hint!.textContent).toContain('setup.offline_banner');
  });

  it('showOfflineHint() enters through the .moss-field--inline row shape, not as a bare grid child', () => {
    // Structure only — jsdom has no cascade, so this cannot see whether the
    // row actually lands in the grid's body column; that is verified visually.
    poller.showOfflineHint();

    const row = container.firstElementChild;
    expect(row).not.toBeNull();
    expect(row!.classList.contains('moss-field')).toBe(true);
    expect(row!.classList.contains('moss-field--inline')).toBe(true);
    // Empty label first, so the grid's label column stays blank for this row.
    const label = row!.querySelector('.moss-label');
    expect(label).not.toBeNull();
    expect(label!.textContent).toBe('');
    // The hint text itself lives in the row's body, not the label.
    expect(row!.querySelector('.moss-settings-poll-hint')).not.toBeNull();
  });

  it('showOfflineHint() is idempotent — calling twice appends only one hint', () => {
    poller.showOfflineHint();
    poller.showOfflineHint();

    const hints = container.querySelectorAll('.moss-settings-poll-hint');
    expect(hints.length).toBe(1);
  });

  it('clearOfflineHint() removes the hint element', () => {
    poller.showOfflineHint();
    poller.clearOfflineHint();

    const hint = container.querySelector('.moss-settings-poll-hint');
    expect(hint).toBeNull();
  });

  it('clearOfflineHint() is safe to call when no hint exists', () => {
    // Should not throw
    expect(() => poller.clearOfflineHint()).not.toThrow();
  });

  it('showOfflineHint() does nothing when hintContainer returns null', () => {
    const nullPoller = new BackgroundPoller({
      hintContainer: () => null,
      onRetry: vi.fn(),
    });
    // Should not throw
    expect(() => nullPoller.showOfflineHint()).not.toThrow();
    nullPoller.destroy();
  });
});

// ── describe: retry on reconnect ─────────────────────────────────────────────

describe('BackgroundPoller — retry on reconnect', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('onRetry fires when window "online" event fires while hint is showing', () => {
    vi.useFakeTimers();
    const onRetry = vi.fn();
    const hintContainer = document.createElement('div');
    document.body.appendChild(hintContainer);
    const poller = new BackgroundPoller({
      hintContainer: () => hintContainer,
      onRetry,
    });

    poller.start();
    // Show the hint first — guard requires _hintEl !== null
    poller.showOfflineHint();
    window.dispatchEvent(new Event('online'));

    expect(onRetry).toHaveBeenCalledTimes(1);
    poller.destroy();
    document.body.removeChild(hintContainer);
  });

  it('onRetry does NOT fire on window "online" when hint is not showing (healthy section)', () => {
    vi.useFakeTimers();
    const onRetry = vi.fn();
    const hintContainer = document.createElement('div');
    document.body.appendChild(hintContainer);
    const poller = new BackgroundPoller({
      hintContainer: () => hintContainer,
      onRetry,
    });

    poller.start();
    // Do NOT call showOfflineHint() — the section is healthy, nothing to retry.
    window.dispatchEvent(new Event('online'));

    expect(onRetry).not.toHaveBeenCalled();
    poller.destroy();
    document.body.removeChild(hintContainer);
  });

  it('onRetry fires when visibilitychange fires with document.hidden=false and hint is showing', () => {
    vi.useFakeTimers();
    // jsdom sets document.hidden = false by default
    Object.defineProperty(document, 'hidden', {
      value: false,
      writable: true,
      configurable: true,
    });

    const onRetry = vi.fn();
    const hintContainer = document.createElement('div');
    document.body.appendChild(hintContainer);
    const poller = new BackgroundPoller({
      hintContainer: () => hintContainer,
      onRetry,
    });

    poller.start();
    // Show the hint first — guard requires _hintEl !== null
    poller.showOfflineHint();
    document.dispatchEvent(new Event('visibilitychange'));

    expect(onRetry).toHaveBeenCalled();
    poller.destroy();
    document.body.removeChild(hintContainer);
  });

  it('onRetry does NOT fire on visibilitychange when hint is not showing', () => {
    vi.useFakeTimers();
    Object.defineProperty(document, 'hidden', {
      value: false,
      writable: true,
      configurable: true,
    });

    const onRetry = vi.fn();
    const poller = new BackgroundPoller({
      hintContainer: () => null,
      onRetry,
    });

    poller.start();
    // Do NOT call showOfflineHint() — no hint is showing
    document.dispatchEvent(new Event('visibilitychange'));

    expect(onRetry).not.toHaveBeenCalled();
    poller.destroy();
  });

  it('onRetry does NOT fire on visibilitychange when document.hidden=true', () => {
    vi.useFakeTimers();
    Object.defineProperty(document, 'hidden', {
      value: true,
      writable: true,
      configurable: true,
    });

    const onRetry = vi.fn();
    const poller = new BackgroundPoller({
      hintContainer: () => null,
      onRetry,
    });

    poller.start();
    document.dispatchEvent(new Event('visibilitychange'));

    expect(onRetry).not.toHaveBeenCalled();

    // Restore document.hidden to false for subsequent tests
    Object.defineProperty(document, 'hidden', {
      value: false,
      writable: true,
      configurable: true,
    });
    poller.destroy();
  });

  it('destroy() removes event listeners', () => {
    vi.useFakeTimers();
    const onRetry = vi.fn();
    const poller = new BackgroundPoller({
      hintContainer: () => null,
      onRetry,
    });

    poller.start();
    poller.destroy();

    // After destroy, online event should NOT trigger onRetry
    window.dispatchEvent(new Event('online'));
    expect(onRetry).not.toHaveBeenCalled();
  });

  it('destroy() removes hint element if present', () => {
    vi.useFakeTimers();
    const container = document.createElement('div');
    document.body.appendChild(container);

    const poller = new BackgroundPoller({
      hintContainer: () => container,
      onRetry: vi.fn(),
    });

    poller.showOfflineHint();
    expect(container.querySelector('.moss-settings-poll-hint')).not.toBeNull();

    poller.destroy();
    expect(container.querySelector('.moss-settings-poll-hint')).toBeNull();

    document.body.removeChild(container);
  });
});

describe('classifyPollFailure — only a transport failure may say offline', () => {
  it('reads a 403 from the server as a refusal, not an outage', () => {
    const refused = {
      status: 'error',
      error: 'API error: 403 - {"error":"domain not owned by authenticated account"}',
    };
    expect(classifyPollFailure([null, refused])).toBe('refused');
  });

  it('reads a failed request or a thrown call as offline', () => {
    const net = { status: 'error', error: 'HTTP request failed: error sending request' };
    expect(classifyPollFailure([net, null])).toBe('offline');
    expect(classifyPollFailure([null, null])).toBe('offline');
  });

  it('shows the refusal copy, not the offline copy, for a refusal', () => {
    const container = document.createElement('div');
    const poller = new BackgroundPoller({ hintContainer: () => container, onRetry: vi.fn() });
    poller.showOfflineHint('refused');
    expect(container.textContent).toContain('deployment.poll.refused');
    expect(container.textContent).not.toContain('setup.offline_banner');
    poller.destroy();
  });
});
