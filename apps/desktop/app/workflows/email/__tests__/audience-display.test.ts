import { describe, it, expect } from 'vitest';
import { scopeToHumanName, isDeliverable, countDeliverable, formatSendSummary, netAudience, pruneLeftOut } from '../audience-display';

const EA = [{ scope: 'en', lang: 'English' }, { scope: 'zh-hans', lang: '简体中文' }];

it('maps scope to human name with fallbacks', () => {
  expect(scopeToHumanName('en', EA)).toBe('English');
  expect(scopeToHumanName('zh-hans', EA)).toBe('简体中文');
  expect(scopeToHumanName('', EA)).toBe('');
  expect(scopeToHumanName('xx', EA)).toBe('xx');
  expect(scopeToHumanName('en', [])).toBe('en');
});

it('deliverable = confirmed + unverified, not pending/bounced', () => {
  expect(isDeliverable({ status: 'confirmed' })).toBe(true);
  expect(isDeliverable({ status: 'unverified' })).toBe(true);
  expect(isDeliverable({ status: 'pending' })).toBe(false);
  expect(isDeliverable({ status: 'bounced' })).toBe(false);
});

it('counts deliverable in scope, incl legacy fall-through, splitting confirmed vs added-by-you', () => {
  const subs = [
    { status: 'confirmed', scope: 'en', legacyPreScope: false },
    { status: 'unverified', scope: 'en', legacyPreScope: false },
    { status: 'confirmed', scope: 'zh', legacyPreScope: false },
    { status: 'confirmed', scope: '', legacyPreScope: true },
    { status: 'pending', scope: 'en', legacyPreScope: false },
  ];
  expect(countDeliverable(subs, 'en')).toEqual({ total: 3, confirmed: 2, addedByYou: 1, legacy: 1 });
  expect(countDeliverable(subs, '')).toEqual({ total: 4, confirmed: 3, addedByYou: 1, legacy: 1 });
});

// ── formatSendSummary ────────────────────────────────────────────────────────

describe('formatSendSummary', () => {
  const fixedNow = new Date('2024-01-15T10:42:00');
  const expectedTime = fixedNow.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });

  const enZhSubs = [
    { status: 'confirmed', scope: 'en', legacyPreScope: false },
    { status: 'confirmed', scope: 'en', legacyPreScope: false },
    { status: 'unverified', scope: 'en', legacyPreScope: false },
    { status: 'confirmed', scope: 'zh', legacyPreScope: false },
    { status: 'unverified', scope: 'zh', legacyPreScope: false },
  ];
  const enZhAudiences = [
    { scope: 'en', lang: 'English' },
    { scope: 'zh', lang: '简体中文' },
  ];

  it('type:all — includes "Sent to N subscribers", per-scope breakdown, and time', () => {
    const msg = formatSendSummary(5, { type: 'all' }, enZhSubs, enZhAudiences, fixedNow);
    expect(msg).toContain('Sent to 5 subscribers');
    expect(msg).toContain('English · 3');
    expect(msg).toContain('简体中文 · 2');
    expect(msg).toContain(expectedTime);
  });

  it('type:all — omits scopes with zero deliverable count', () => {
    const subsEnOnly = [
      { status: 'confirmed', scope: 'en', legacyPreScope: false },
      { status: 'confirmed', scope: 'en', legacyPreScope: false },
    ];
    const msg = formatSendSummary(2, { type: 'all' }, subsEnOnly, enZhAudiences, fixedNow);
    expect(msg).toContain('English · 2');
    expect(msg).not.toContain('简体中文');
  });

  it('type:scope — shows only the single scoped language', () => {
    const msg = formatSendSummary(3, { type: 'scope', value: 'en' }, enZhSubs, enZhAudiences, fixedNow);
    expect(msg).toContain('Sent to 3 subscribers');
    expect(msg).toContain('English · 3');
    expect(msg).not.toContain('简体中文');
    expect(msg).toContain(expectedTime);
  });

  it('type:all with no emailAudiences — shows plain "Sent to N subscribers" + time (no breakdown)', () => {
    const msg = formatSendSummary(7, { type: 'all' }, enZhSubs, [], fixedNow);
    expect(msg).toContain('Sent to 7 subscribers');
    expect(msg).toContain(expectedTime);
  });
});

describe('netAudience', () => {
  const subs = [
    { email: 'a@example.com', status: 'confirmed', scope: 'en' },
    { email: 'b@example.com', status: 'confirmed', scope: 'en' },
    { email: 'c@example.com', status: 'unverified', scope: 'zh-hans' },
    { email: 'd@example.com', status: 'unsubscribed', scope: 'en' },
    { email: 'e@example.com', status: 'confirmed', scope: '', legacyPreScope: true },
  ];
  it('subtracts left-out addresses that are in scope', () => {
    expect(netAudience(subs, 'en', new Set(['a@example.com']))).toEqual({ gross: 3, total: 2, leftOut: ['a@example.com'] });
  });
  it('ignores excluded addresses outside the scope and addresses that already unsubscribed', () => {
    const n = netAudience(subs, 'en', new Set(['c@example.com', 'd@example.com']));
    expect(n.total).toBe(3);
    expect(n.leftOut).toEqual([]);
  });
  it('counts legacy rows in every scope and reaches zero when everyone is left out', () => {
    const all = new Set(subs.map((s) => s.email));
    expect(netAudience(subs, 'zh-hans', all)).toEqual({ gross: 2, total: 0, leftOut: ['c@example.com', 'e@example.com'] });
  });
});

describe('pruneLeftOut', () => {
  const subs = [
    { email: 'a@example.com', status: 'confirmed', scope: 'en' },
    { email: 'b@example.com', status: 'unsubscribed', scope: 'en' },
  ];
  it('keeps only addresses that are still deliverable subscribers, lower-cased and unique', () => {
    expect(pruneLeftOut(subs, ['A@Example.com', 'a@example.com', 'b@example.com', 'gone@example.com'])).toEqual(['a@example.com']);
  });
});
