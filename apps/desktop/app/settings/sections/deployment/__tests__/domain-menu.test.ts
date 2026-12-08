import { describe, expect, it } from 'vitest';
import { domainMenuEntries, type DomainMenuModel } from '../domain-menu';
import type { SearchResultDomain } from '../combo-search-controller';

function model(results: SearchResultDomain[]): DomainMenuModel {
  const noop = () => {};
  return {
    owned: [],
    ownedTotal: 0,
    ctx: { currentHost: null, currentSiteId: null },
    search: { kind: 'done', query: 'williamblake', results },
    emailVerified: true,
    onUseOwned: noop,
    onPurchase: noop,
    onConnect: noop,
    onRetry: noop,
    onVerifyEmail: noop,
  };
}

const details = (m: DomainMenuModel) =>
  domainMenuEntries(m).flatMap((e) => ('detail' in e && e.detail ? [e.detail] : []));

describe('domain menu prices', () => {
  it('shows a price in its own currency, not "$12.99/USD"', () => {
    const m = model([
      { domain: 'williamblake.net', available: true, price: 12.99, currency: 'USD', isLookup: true },
      { domain: 'williamblake.de', available: true, price: 9, currency: 'EUR', isLookup: true },
    ]);
    expect(details(m)).toEqual(['$12.99', '€9.00']);
  });

  it('keeps the menu when the server sends a currency code Intl does not know', () => {
    const m = model([{ domain: 'williamblake.net', available: true, price: 12.99, currency: 'yr', isLookup: true }]);
    expect(details(m)).toEqual(['12.99 yr']);
  });
});
