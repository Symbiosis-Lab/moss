/**
 * Unit tests for the shared email-verification flow (ui/email-verify.ts):
 * request helper, poller lifecycle (verified / expired /
 * transient), and the inline widget's state machine incl. cancel + destroy.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import {
  requestVerification,
  pollVerification,
  createEmailVerifyInline,
  type EmailVerifyCommands,
} from '../email-verify';

function makeCommands(overrides: Partial<EmailVerifyCommands> = {}): EmailVerifyCommands {
  return {
    requestEmailVerification: vi.fn().mockResolvedValue({ status: 'ok', data: null }),
    checkEmailVerification: vi.fn().mockResolvedValue({ status: 'ok', data: { status: 'pending' } }),
    linkEmailToIdentity: vi.fn().mockResolvedValue({ status: 'ok', data: {} }),
    ...overrides,
  };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = '';
});

describe('requestVerification', () => {
  it('returns a sessionId on success', async () => {
    const cmds = makeCommands();
    const res = await requestVerification(cmds, 'a@b.co');
    expect(res.ok).toBe(true);
    if (res.ok) expect(res.sessionId).toMatch(/^[0-9a-f]{64}$/);
    expect(cmds.requestEmailVerification).toHaveBeenCalledWith('a@b.co', expect.any(String));
  });

  it('surfaces a send failure', async () => {
    const cmds = makeCommands({
      requestEmailVerification: vi.fn().mockResolvedValue({ status: 'error', error: 'smtp down' }),
    });
    const res = await requestVerification(cmds, 'a@b.co');
    expect(res).toEqual({ ok: false, error: 'smtp down' });
  });
});

describe('pollVerification', () => {
  it('links the email and fires onVerified once verified', async () => {
    const cmds = makeCommands({
      checkEmailVerification: vi
        .fn()
        .mockResolvedValueOnce({ status: 'ok', data: { status: 'pending' } })
        .mockResolvedValue({ status: 'ok', data: { status: 'verified' } }),
    });
    const onVerified = vi.fn();
    pollVerification(cmds, { email: 'a@b.co', sessionId: 's', onVerified, onExpired: vi.fn() });

    await vi.advanceTimersByTimeAsync(3000);
    expect(onVerified).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(3000);
    expect(cmds.linkEmailToIdentity).toHaveBeenCalledWith('a@b.co');
    expect(onVerified).toHaveBeenCalledWith('a@b.co');

    // stopped after verification — no further checks
    const calls = (cmds.checkEmailVerification as ReturnType<typeof vi.fn>).mock.calls.length;
    await vi.advanceTimersByTimeAsync(9000);
    expect((cmds.checkEmailVerification as ReturnType<typeof vi.fn>).mock.calls.length).toBe(calls);
  });

  it('stops and fires onExpired on an expired session (no infinite poll)', async () => {
    const cmds = makeCommands({
      checkEmailVerification: vi.fn().mockResolvedValue({ status: 'error', error: 'expired' }),
    });
    const onExpired = vi.fn();
    pollVerification(cmds, { email: 'a@b.co', sessionId: 's', onVerified: vi.fn(), onExpired });

    await vi.advanceTimersByTimeAsync(3000);
    expect(onExpired).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(9000);
    expect(cmds.checkEmailVerification).toHaveBeenCalledTimes(1);
  });

  it('stops and fires onBounced on a bounced address', async () => {
    const cmds = makeCommands({
      checkEmailVerification: vi
        .fn()
        .mockResolvedValue({ status: 'ok', data: { status: 'bounced' } }),
    });
    const onBounced = vi.fn();
    pollVerification(cmds, {
      email: 'a@b.co',
      sessionId: 's',
      onVerified: vi.fn(),
      onExpired: vi.fn(),
      onBounced,
    });

    await vi.advanceTimersByTimeAsync(3000);
    expect(onBounced).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(9000);
    expect(cmds.checkEmailVerification).toHaveBeenCalledTimes(1);
  });

  it('stops on bounced even with NO onBounced callback', async () => {
    // A status we recognise as terminal must never leave a timer running just
    // because nobody happened to be listening.
    const cmds = makeCommands({
      checkEmailVerification: vi
        .fn()
        .mockResolvedValue({ status: 'ok', data: { status: 'bounced' } }),
    });
    pollVerification(cmds, {
      email: 'a@b.co',
      sessionId: 's',
      onVerified: vi.fn(),
      onExpired: vi.fn(),
    });

    await vi.advanceTimersByTimeAsync(12000);
    expect(cmds.checkEmailVerification).toHaveBeenCalledTimes(1);
  });

  it('keeps polling through transient errors', async () => {
    const cmds = makeCommands({
      checkEmailVerification: vi.fn().mockResolvedValue({ status: 'error', error: 'network' }),
    });
    pollVerification(cmds, { email: 'a@b.co', sessionId: 's', onVerified: vi.fn(), onExpired: vi.fn() });
    await vi.advanceTimersByTimeAsync(9000);
    expect(cmds.checkEmailVerification).toHaveBeenCalledTimes(3);
  });

  it('stop() halts the interval', async () => {
    const cmds = makeCommands();
    const poller = pollVerification(cmds, {
      email: 'a@b.co',
      sessionId: 's',
      onVerified: vi.fn(),
      onExpired: vi.fn(),
    });
    poller.stop();
    await vi.advanceTimersByTimeAsync(9000);
    expect(cmds.checkEmailVerification).not.toHaveBeenCalled();
  });
});

describe('createEmailVerifyInline', () => {
  it('renders prompt, pill input and Verify button', () => {
    const widget = createEmailVerifyInline({
      commands: makeCommands(),
      prompt: 'Verify to proceed',
      onVerified: vi.fn(),
    });
    document.body.appendChild(widget.el);
    expect(widget.el.querySelector('.moss-email-verify-prompt')?.textContent).toBe('Verify to proceed');
    expect(widget.el.querySelector('input.moss-pill-input')).toBeTruthy();
    expect(widget.el.querySelector('[data-action="verify"]')).toBeTruthy();
    // no cancel unless onCancel is provided
    expect(widget.el.querySelector('[data-action="cancel-verify-flow"]')).toBeNull();
  });

  it('rejects an invalid email without calling commands', async () => {
    const cmds = makeCommands();
    const widget = createEmailVerifyInline({ commands: cmds, onVerified: vi.fn() });
    document.body.appendChild(widget.el);
    widget.el.querySelector<HTMLInputElement>('input')!.value = 'not-an-email';
    widget.el.querySelector<HTMLButtonElement>('[data-action="verify"]')!.click();
    await vi.advanceTimersByTimeAsync(10);
    expect(cmds.requestEmailVerification).not.toHaveBeenCalled();
    expect(widget.el.querySelector('[data-slot="email-feedback"]')?.textContent).not.toBe('');
  });

  it('moves to waiting after send, then fires onVerified when polling succeeds', async () => {
    const cmds = makeCommands({
      checkEmailVerification: vi.fn().mockResolvedValue({ status: 'ok', data: { status: 'verified' } }),
    });
    const onVerified = vi.fn();
    const widget = createEmailVerifyInline({ commands: cmds, onVerified });
    document.body.appendChild(widget.el);

    widget.el.querySelector<HTMLInputElement>('input')!.value = 'a@b.co';
    widget.el.querySelector<HTMLButtonElement>('[data-action="verify"]')!.click();
    await vi.advanceTimersByTimeAsync(10);
    expect(widget.el.querySelector('.moss-pill-waiting')).toBeTruthy();
    expect(widget.el.querySelector('.moss-pill-waiting strong')?.textContent).toBe('a@b.co');

    await vi.advanceTimersByTimeAsync(3000);
    expect(onVerified).toHaveBeenCalledWith('a@b.co');
  });

  it('returns to the input with an error line when the session expires', async () => {
    const cmds = makeCommands({
      checkEmailVerification: vi.fn().mockResolvedValue({ status: 'error', error: 'expired' }),
    });
    const widget = createEmailVerifyInline({ commands: cmds, onVerified: vi.fn() });
    document.body.appendChild(widget.el);

    widget.el.querySelector<HTMLInputElement>('input')!.value = 'a@b.co';
    widget.el.querySelector<HTMLButtonElement>('[data-action="verify"]')!.click();
    await vi.advanceTimersByTimeAsync(3010);

    const input = widget.el.querySelector<HTMLInputElement>('input');
    expect(input).toBeTruthy();
    expect(input!.value).toBe('a@b.co');
    expect(widget.el.querySelector('[data-slot="email-feedback"]')?.textContent).not.toBe('');
  });

  it('waiting-state Cancel returns to the input; flow Cancel fires onCancel', async () => {
    const onCancel = vi.fn();
    const widget = createEmailVerifyInline({ commands: makeCommands(), onVerified: vi.fn(), onCancel });
    document.body.appendChild(widget.el);

    widget.el.querySelector<HTMLButtonElement>('[data-action="cancel-verify-flow"]')!.click();
    expect(onCancel).toHaveBeenCalledTimes(1);

    widget.el.querySelector<HTMLInputElement>('input')!.value = 'a@b.co';
    widget.el.querySelector<HTMLButtonElement>('[data-action="verify"]')!.click();
    await vi.advanceTimersByTimeAsync(10);
    widget.el.querySelector<HTMLButtonElement>('[data-action="cancel-verify"]')!.click();
    expect(widget.el.querySelector('input.moss-pill-input')).toBeTruthy();
  });

  it('destroy() stops polling and detaches', async () => {
    const cmds = makeCommands();
    const widget = createEmailVerifyInline({ commands: cmds, onVerified: vi.fn() });
    document.body.appendChild(widget.el);

    widget.el.querySelector<HTMLInputElement>('input')!.value = 'a@b.co';
    widget.el.querySelector<HTMLButtonElement>('[data-action="verify"]')!.click();
    await vi.advanceTimersByTimeAsync(10);

    widget.destroy();
    expect(document.body.contains(widget.el)).toBe(false);
    await vi.advanceTimersByTimeAsync(9000);
    expect(cmds.checkEmailVerification).not.toHaveBeenCalled();
  });
});

describe('a sign-in sent while new accounts are limited', () => {
  afterEach(() => setLocale('en'));

  async function waitingFor(data: unknown): Promise<HTMLElement> {
    const cmds = makeCommands({ requestEmailVerification: vi.fn().mockResolvedValue({ status: 'ok', data }) });
    const widget = createEmailVerifyInline({ commands: cmds, onVerified: vi.fn() });
    document.body.appendChild(widget.el);
    widget.el.querySelector<HTMLInputElement>('input')!.value = 'new@example.com';
    widget.el.querySelector<HTMLButtonElement>('[data-action="verify"]')!.click();
    await vi.advanceTimersByTimeAsync(10);
    return widget.el.querySelector<HTMLElement>('.moss-pill-waiting')!;
  }

  it.each([
    ['en', 'New accounts are limited today.'],
    ['de', 'Neue Konten sind heute begrenzt.'],
    ['zh-hans', '今日新账户名额有限。'],
    ['zh-hant', '今日新帳戶名額有限。'],
  ] as const)('says so beside the address in %s', async (locale, line) => {
    setLocale(locale);
    const waiting = await waitingFor({ new_accounts_limited: true });
    expect(waiting.querySelector('[data-slot="new-accounts-limited"]')?.textContent?.trim()).toBe(line);
  });

  it('says nothing when the server does not say it', async () => {
    for (const data of [{ new_accounts_limited: false }, null]) {
      const waiting = await waitingFor(data);
      expect(waiting.querySelector('[data-slot="new-accounts-limited"]')).toBeNull();
      document.body.innerHTML = '';
    }
  });
});
