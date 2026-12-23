/**
 * Unit tests for the deployment tab's address rows.
 *
 * These are standing facts about the site, so what matters is that every
 * address a plugin reported reaches the reader with whatever it has data for
 * — open it, copy it, or both — whatever kind moss thinks it is.
 */

import { describe, it, expect, vi, afterEach } from 'vitest';
import {
  createAddressRows,
  addressToastActions,
  showPublishedAddresses,
} from '../deploy-addresses';
import type { DeployAddressLike } from '../deploy-addresses';

const CID: DeployAddressLike = {
  kind: 'cid',
  label: 'IPFS CID',
  value: 'bafyxyz',
};
const GATEWAY: DeployAddressLike = {
  kind: 'gateway',
  label: 'Gateway',
  url: 'https://ipfs.io/ipfs/bafyxyz/',
  note: 'Public gateway, may be slow',
};

function render(addresses: DeployAddressLike[], openUrl = vi.fn()) {
  const host = document.createElement('div');
  for (const row of createAddressRows(addresses, { openUrl })) host.appendChild(row);
  return { host, openUrl };
}

describe('createAddressRows', () => {
  it('keeps the order the plugin listed', () => {
    const { host } = render([GATEWAY, CID]);
    const labels = [...host.querySelectorAll('.moss-label')].map((el) => el.textContent);
    expect(labels).toEqual(['Gateway', 'IPFS CID']);
  });

  it('opens an address that has a url, with the untouched original href', () => {
    const { host, openUrl } = render([GATEWAY]);
    const link = host.querySelector<HTMLElement>('[data-slot="deploy-address-link"]');
    // Displayed bare, opened whole.
    expect(link?.textContent).toBe('ipfs.io/ipfs/bafyxyz');
    link?.click();
    expect(openUrl).toHaveBeenCalledWith('https://ipfs.io/ipfs/bafyxyz/');
  });

  it('gives a value-only row copy and a url-only row a link, nothing more', () => {
    const cid = render([CID]).host;
    expect(cid.querySelector('[data-slot="deploy-address-value"]')?.textContent).toBe('bafyxyz');
    expect(cid.querySelector('.moss-copy-btn')).not.toBeNull();
    expect(cid.querySelector('[data-slot="deploy-address-link"]')).toBeNull();

    const gateway = render([GATEWAY]).host;
    expect(gateway.querySelector('.moss-copy-btn')).toBeNull();
    expect(gateway.querySelector('[data-slot="deploy-address-link"]')).not.toBeNull();
  });

  it('draws both affordances when a row carries a value beside an openable url', () => {
    // An IPNS name is both copyable (the bare name) and openable (through a
    // public gateway) — the reader needs one thing to do with it, not a
    // forced choice between the two doors this row actually has.
    const both: DeployAddressLike = {
      kind: 'ipns',
      label: 'IPNS name',
      value: 'k51abc',
      url: 'https://dweb.link/ipns/k51abc',
    };
    const { host, openUrl } = render([both]);
    const link = host.querySelector<HTMLElement>('[data-slot="deploy-address-link"]');
    const copyText = host.querySelector('[data-slot="deploy-address-value"]');
    expect(copyText?.textContent).toBe('k51abc');
    expect(host.querySelector('.moss-copy-btn')).not.toBeNull();
    link?.click();
    expect(openUrl).toHaveBeenCalledWith('https://dweb.link/ipns/k51abc');
  });

  it('makes the address a button, so a keyboard can reach it', () => {
    // The window is focus-trapped: a <span> with a click listener left Done as
    // the only thing in it a keyboard could get to.
    const { host } = render([GATEWAY]);
    expect(host.querySelector('[data-slot="deploy-address-link"]')?.tagName).toBe('BUTTON');
  });

  it('shows the plugin note under the address', () => {
    const { host } = render([GATEWAY]);
    expect(host.querySelector('.moss-field-caption')?.textContent).toBe(
      'Public gateway, may be slow',
    );
  });

  it('renders a kind this moss has never heard of', () => {
    const { host } = render([{ kind: 'swarm', label: 'Swarm hash', value: 'abc' }]);
    const row = host.querySelector('[data-address-kind="swarm"]');
    expect(row).not.toBeNull();
    expect(row?.querySelector('[data-slot="deploy-address-value"]')?.textContent).toBe('abc');
  });

  it('does not link a url moss may not open', () => {
    // `url` is plugin-authored and a link hands it to the OS handler, so a
    // `file://` address is copyable text, not a door into Finder.
    const { host, openUrl } = render([
      { kind: 'local', label: 'Local path', url: 'file:///etc/passwd' },
    ]);
    expect(host.querySelector('[data-slot="deploy-address-link"]')).toBeNull();
    expect(host.querySelector('[data-slot="deploy-address-value"]')?.textContent).toBe(
      'file:///etc/passwd',
    );
    expect(openUrl).not.toHaveBeenCalled();

    // A value beside the unopenable url still copies — the url text itself
    // is what remains only when there is no value to prefer.
    const withValue = render([
      { kind: 'local', label: 'Local path', url: 'file:///etc/passwd', value: 'passwd' },
    ]).host;
    expect(withValue.querySelector('[data-slot="deploy-address-link"]')).toBeNull();
    expect(withValue.querySelector('[data-slot="deploy-address-value"]')?.textContent).toBe(
      'passwd',
    );
  });

  it('drops an address with neither a url nor a value', () => {
    // A label alone tells the reader nothing they can act on.
    const { host } = render([{ kind: 'cid', label: 'IPFS CID' }, CID]);
    expect(host.querySelectorAll('[data-field="deploy-address"]').length).toBe(1);
  });
});

describe('addressToastActions', () => {
  const onShowAll = () => {};

  it('offers nothing when the publish reported no addresses and no url', () => {
    expect(addressToastActions([], { onShowAll })).toEqual([]);
  });

  it("prefers the plugin's own toast url over an address", () => {
    // A plugin that names a preferred door keeps it.
    const actions = addressToastActions([GATEWAY], { viewUrl: 'https://chosen.example', onShowAll });
    expect(actions[0].url).toBe('https://chosen.example');
    expect(actions.filter((a) => a.url)).toHaveLength(1);
  });

  it('never offers two buttons onto the same place', () => {
    // The gateway is openable, so it must not also appear as a copy.
    const actions = addressToastActions([GATEWAY], { onShowAll });
    expect(actions).toHaveLength(1);
    expect(actions[0].url).toBe(GATEWAY.url);
  });

  it('copies the address that has nowhere to open', () => {
    const actions = addressToastActions([GATEWAY, CID], { onShowAll });
    expect(actions.map((a) => a.copyValue)).toContain('bafyxyz');
  });

  it('offers no View for a url moss may not open', () => {
    const bad: DeployAddressLike = { kind: 'local', label: 'Local', url: 'file:///tmp/site' };
    const actions = addressToastActions([bad], { onShowAll });
    expect(actions.some((a) => a.url)).toBe(false);
    // It still reaches the reader — as something to copy.
    expect(actions.map((a) => a.copyValue)).toContain('file:///tmp/site');
  });

  it("ignores a plugin's own toast url when it is not http(s)", () => {
    const actions = addressToastActions([GATEWAY], {
      viewUrl: 'javascript:alert(1)',
      onShowAll,
    });
    expect(actions[0].url).toBe(GATEWAY.url);
  });

  it('offers the full list only when there is more than one address', () => {
    const one = addressToastActions([CID], { onShowAll });
    const two = addressToastActions([CID, GATEWAY], { onShowAll });
    expect(one.some((a) => a.onClick)).toBe(false);
    expect(two.some((a) => a.onClick)).toBe(true);
  });
});

describe('showPublishedAddresses', () => {
  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"]')?.click();
  });

  const modal = () => document.querySelector<HTMLElement>('.moss-modal--addresses');

  it('names the target in the title, and says the plain thing when it has no name', () => {
    // The display name is fetched asynchronously and is empty until that
    // lands, so "Published to " with the host missing has to be unreachable.
    showPublishedAddresses('IPFS', [CID]);
    expect(modal()?.querySelector('.moss-modal-title')?.textContent).toBe('Published to IPFS');
    document.querySelector<HTMLElement>('[data-action="done"]')?.click();

    showPublishedAddresses('', [CID]);
    expect(modal()?.querySelector('.moss-modal-title')?.textContent).toBe('Published');
  });

  it('is announced by its own title', () => {
    showPublishedAddresses('IPFS', [CID]);
    const title = modal()?.querySelector('.moss-modal-title');
    expect(modal()?.getAttribute('aria-labelledby')).toBe(title?.id);
    expect(title?.id).toBeTruthy();
  });
});
