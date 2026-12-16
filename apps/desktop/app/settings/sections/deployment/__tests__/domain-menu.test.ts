import { describe, expect, it, vi } from 'vitest';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { domainMenuEntries, type DomainMenuModel } from '../domain-menu';
import { ComboSearchController, type SearchResultDomain } from '../combo-search-controller';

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

describe('a subdomain typed into the Domain box', () => {
  async function menuFor(query: string, deployMethod: string | null) {
    const searchRemote = vi.fn().mockResolvedValue({ results: [], hasMore: false, availableCount: 0 });
    const ctrl = new ComboSearchController({
      fetchOwned: async () => [],
      searchRemote,
      debounceMs: 0,
      deployMethod: () => deployMethod,
      onChange: () => {},
    });
    ctrl.setQuery(query);
    await Promise.resolve(); await Promise.resolve();
    const ids = domainMenuEntries({ ...model([]), search: ctrl.state }).flatMap((e) => ('id' in e && e.id ? [e.id] : []));
    return { ids, searchRemote, state: ctrl.state };
  }

  it('gets one Connect row in a folder GitHub publishes, without a name search', async () => {
    const { ids, searchRemote } = await menuFor('blog.example.com', 'github');
    expect(ids).toEqual(['connect:blog.example.com']);
    expect(searchRemote).not.toHaveBeenCalled();
  });

  it('is refused with a hint on moss hosting, without a name search', async () => {
    for (const method of ['moss', null]) {
      const { ids, searchRemote, state } = await menuFor('blog.example.com', method);
      expect(ids).toEqual([]);
      expect(state).toMatchObject({ kind: 'hint', hint: t('deployment.domain.hint_whole_domain') });
      expect(searchRemote).not.toHaveBeenCalled();
    }
  });
});
