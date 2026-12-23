import { describe, it, expect, afterEach } from 'vitest';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { verificationLine } from '../verification';

const signedIn = { kind: 'verified' as const, email: 'ana@example.com' };
const confirm = { state: 'confirm' as const, ends_on: '2027-01-04' };
const paused = { state: 'paused' as const, ends_on: null };

afterEach(() => setLocale('en'));

describe('verificationLine', () => {
  it('words confirm and paused as the design has them, with Send again', () => {
    expect(verificationLine(confirm, signedIn, false)).toEqual({
      text: 'Confirm your email by Jan 4, 2027 to keep this domain: press the link our registrar sent to ana@example.com.',
      resend: 'Send again',
    });
    expect(verificationLine(paused, signedIn, false)).toEqual({
      text: 'This domain is paused until you confirm your email: press the link our registrar sent to ana@example.com.',
      resend: 'Send again',
    });
  });

  it('drops "by {date}" when the registrar gave no day', () => {
    expect(verificationLine({ state: 'confirm', ends_on: null }, signedIn, false)?.text).toBe(
      'Confirm your email to keep this domain: press the link our registrar sent to ana@example.com.',
    );
    expect(verificationLine({ state: 'confirm', ends_on: 'soon' }, signedIn, false)?.text).toBe(
      'Confirm your email to keep this domain: press the link our registrar sent to ana@example.com.',
    );
  });

  it('still asks while the account check failed, using the email it last knew', () => {
    const failed = { kind: 'reconcile_failed' as const, reason: 'offline', email: 'ana@example.com' };
    expect(verificationLine(paused, failed, false)?.text).toBe(
      'This domain is paused until you confirm your email: press the link our registrar sent to ana@example.com.',
    );
  });

  it('after the press says it was sent, with no link', () => {
    expect(verificationLine(confirm, signedIn, true)).toEqual({ text: 'Sent again to ana@example.com.', resend: null });
    expect(verificationLine(paused, signedIn, true)).toEqual({ text: 'Sent again to ana@example.com.', resend: null });
  });

  it('writes 简体 and 繁體', () => {
    setLocale('zh-hans');
    expect(verificationLine(confirm, signedIn, false)).toEqual({
      text: '请在 2027年1月4日 前点击注册商发到 ana@example.com 的链接确认邮箱，否则域名将暂停。',
      resend: '重新发送',
    });
    expect(verificationLine(paused, signedIn, false)?.text).toBe('域名已暂停：点击注册商发到 ana@example.com 的链接确认邮箱即可恢复。');
    expect(verificationLine(confirm, signedIn, true)?.text).toBe('已重新发送到 ana@example.com。');
    setLocale('zh-hant');
    expect(verificationLine(confirm, signedIn, false)).toEqual({
      text: '請在 2027年1月4日 前點擊註冊商寄到 ana@example.com 的連結確認電子郵件，否則網域將暫停。',
      resend: '重新寄送',
    });
  });

  it('says nothing for a state the buyer cannot act on, a missing view, or no known email', () => {
    for (const state of ['verified', 'checking', 'none'] as const) {
      expect(verificationLine({ state, ends_on: null }, signedIn, false)).toBeNull();
    }
    expect(verificationLine(null, signedIn, false)).toBeNull();
    expect(verificationLine(confirm, { kind: 'unverified', prefilledEmail: 'ana@example.com' }, false)).toBeNull();
    expect(verificationLine(confirm, { kind: 'reconcile_failed', reason: 'offline', email: null }, false)).toBeNull();
  });
});
