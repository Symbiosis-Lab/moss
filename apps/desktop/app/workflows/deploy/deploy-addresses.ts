/**
 * How moss shows a published site's addresses — the rows and the modal.
 *
 * A publish can produce several addresses — the CID naming those exact bytes,
 * the IPNS name that will name the next ones too, the gateway URL that makes
 * either reachable from a browser. They are standing facts about the site, so
 * they render whenever the tab is open, out of the last deploy record. Before
 * this they lived only in the toast that announced the publish and evaporated
 * with it.
 *
 * The plugin supplies its own `label` and moss shows it verbatim: moss does
 * not know what a plugin's addresses are called and inventing a name for one
 * would be worse than repeating the plugin's.
 */

import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { isHttpUrl } from '@symbiosis-lab/moss-ui/ui/shared/url-scheme';
import { BaseModal } from '@symbiosis-lab/moss-ui/ui/shared/ui/base-modal';
import type { ToastAction } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-types';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { displayUrl } from '@symbiosis-lab/moss-ui/ui/shared/display-url';
import { createCodeWithCopy } from '@symbiosis-lab/moss-ui/ui/shared/ui/copy-button';

/**
 * Structural shape of `DeployAddress` from bindings — declared locally so this
 * module stays off the bindings/tauri importer allowlist. `kind` is widened to
 * `string` deliberately: a plugin from a newer registry can name a kind this
 * moss has never heard of, and the row still renders.
 */
export interface DeployAddressLike {
  kind: string;
  label: string;
  url?: string | null;
  value?: string | null;
  note?: string | null;
}

export interface AddressRowDeps {
  /** Open an address in the user's browser. */
  openUrl(href: string): void;
}

/**
 * An inline settings field whose whole body is one openable link.
 *
 * The deploy tab's Repository row and every openable address are the same
 * widget — label on the left, a bare URL on the right that opens in the
 * browser — so they are built here rather than twice.
 */
export function createLinkField(opts: {
  label: string;
  url: string;
  field: string;
  slot: string;
  openUrl: (href: string) => void;
}): HTMLElement {
  const { field, body } = createField(opts.field, opts.label);
  body.appendChild(createUrlLink(opts.url, opts.slot, opts.openUrl));
  return field;
}

export const SETA_PAGE = 'https://symbiosis-lab.org/#hosting';

/** A public provider page travels with the deployment record. Never put a sign-in URL there. */
export function providerPage(target: string, page?: string): string | null {
  const address = target === 'moss' ? SETA_PAGE : page;
  if (target === 'server' || !address) return null;
  try {
    const url = new URL(address);
    if (url.protocol !== 'https:' || url.username || url.password || url.search || (url.hash && !/^#[a-z0-9_-]+$/i.test(url.hash))) return null;
    return url.href;
  } catch {
    return null;
  }
}

/** Puts the Provider row under the Host row, or takes it away when the host has no public page. */
export function placeProviderRow(grid: Element | null | undefined, target: string, page?: string): void {
  grid?.querySelector('[data-field="provider"]')?.remove();
  const host = grid?.querySelector('[data-field="host"]');
  const url = providerPage(target, page);
  if (host && url) host.after(createLinkField({
    label: t('deployment.label.provider'), url, field: 'provider', slot: 'provider-link',
    openUrl: (href) => void openExternal(href).catch(() => {}),
  }));
}

/**
 * One `.moss-field` per address, in the order the plugin listed them — the
 * plugin knows which of its addresses the reader should try first.
 */
export function createAddressRows(
  addresses: readonly DeployAddressLike[],
  deps: AddressRowDeps,
): HTMLElement[] {
  return addresses
    .filter((address) => address.url || address.value)
    .map((address) => {
      const { field, body } = createField('deploy-address', address.label);
      field.setAttribute('data-address-kind', address.kind);

      // A row draws whichever of the two doors it actually has: an open link
      // for `url`, a copy button for `value`, both when both are given. An
      // unopenable url with no value alongside falls back to copying the url
      // text itself, so a row with something to show never renders empty.
      const href = openableUrl(address);
      if (href) {
        body.appendChild(createUrlLink(href, 'deploy-address-link', deps.openUrl));
      }
      const copyText = address.value ?? (href ? null : address.url);
      if (copyText) {
        body.appendChild(
          createCodeWithCopy({
            text: copyText,
            slot: 'deploy-address-value',
            copyAriaLabel: t('publish.copy'),
          }),
        );
      }

      if (address.note) {
        const note = document.createElement('p');
        note.className = 'moss-field-caption';
        note.textContent = address.note;
        body.appendChild(note);
      }

      return field;
    });
}

/**
 * The address's url, but only when moss may open it.
 *
 * `url` is plugin-authored and reaches the OS handler, so a row whose url is
 * not http(s) is not a link: it falls back to the copy affordance, which shows
 * the reader the same string and launches nothing. Filtering here — where the
 * plugin's data enters the DOM — is why no downstream caller has to remember.
 */
function openableUrl(address: DeployAddressLike): string | null {
  return address.url && isHttpUrl(address.url) ? address.url : null;
}

/**
 * A bare-looking link that opens the untouched original URL.
 *
 * A `<button>`, not an `<a href>`: the address opens through the OS, and an
 * href would also give the webview somewhere to navigate. Not a `<span>`
 * either — inside the focus-trapped addresses window a span with a click
 * listener is unreachable, so Done was the only thing a keyboard could get to.
 */
function createUrlLink(url: string, slot: string, openUrl: (href: string) => void): HTMLElement {
  const link = document.createElement('button');
  link.type = 'button';
  link.className = 'moss-link';
  link.setAttribute('data-slot', slot);
  link.textContent = displayUrl(url);
  link.addEventListener('click', () => openUrl(url));
  return link;
}

/** An empty inline field: label, then an empty body for the caller to fill. */
function createField(name: string, label: string): { field: HTMLElement; body: HTMLElement } {
  const field = document.createElement('div');
  field.className = 'moss-field moss-field--inline';
  field.setAttribute('data-field', name);

  const labelEl = document.createElement('span');
  labelEl.className = 'moss-label';
  labelEl.textContent = label;
  field.appendChild(labelEl);

  const body = document.createElement('div');
  body.className = 'moss-field-body';
  field.appendChild(body);
  return { field, body };
}

/**
 * The full list, as a window.
 *
 * Two callers, one surface. A FIRST publish to a target opens it unasked —
 * the reader has never seen these addresses and has no idea one of them is a
 * CID and the other a gateway. Every publish after that is quiet ("success
 * makes no sound"): the completion toast carries View and Copy, and its
 * third action opens this window for the rest.
 */
export function showPublishedAddresses(
  targetName: string,
  addresses: readonly DeployAddressLike[],
): void {
  new PublishedAddressesModal(targetName, addresses, {
    openUrl: (href) => {
      void openExternal(href).catch(() => {});
    },
  }).open();
}

let addressesTitleIdCounter = 0;

class PublishedAddressesModal extends BaseModal {
  private readonly titleId = `moss-addresses-title-${addressesTitleIdCounter++}`;

  constructor(
    private targetName: string,
    private addresses: readonly DeployAddressLike[],
    private deps: AddressRowDeps,
  ) {
    super();
    this.container.classList.add('moss-modal--addresses');
    this.container.setAttribute('aria-labelledby', this.titleId);
  }

  renderContent(): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'moss-published-addresses moss-stack';

    const title = document.createElement('h2');
    title.className = 'moss-modal-title';
    title.id = this.titleId;
    // The target's display name is fetched asynchronously and is empty until
    // that lands, so the sentence naming it cannot be the only one there is —
    // "Published to " with the host missing is worse than not naming a host.
    title.textContent = this.targetName
      ? t('publish.addresses.title', { target: this.targetName })
      : t('publish.addresses.title_untargeted');
    wrap.appendChild(title);

    const grid = document.createElement('div');
    grid.className = 'moss-info-grid';
    for (const row of createAddressRows(this.addresses, this.deps)) grid.appendChild(row);
    wrap.appendChild(grid);

    const actions = document.createElement('div');
    actions.className = 'moss-modal-actions';
    const done = document.createElement('button');
    done.type = 'button';
    done.className = 'moss-btn moss-btn-primary';
    done.setAttribute('data-action', 'done');
    done.textContent = t('publish.addresses.done');
    done.addEventListener('click', () => this.close());
    actions.appendChild(done);
    wrap.appendChild(actions);

    return wrap;
  }
}

/**
 * Everything the completion toast offers — one author for all of it.
 *
 * At most three, in the order a reader wants them: open the site, copy the
 * one address that has nowhere to open, and — only when there is more than
 * one — a way into the full list. A toast is a glance; the window is where
 * the reader goes to read.
 *
 * `viewUrl` is the plugin's own toast url when it sent one. It wins over the
 * addresses so a plugin that names a preferred door keeps it, and passing it
 * through here is what stops the toast rendering two buttons onto the same
 * place.
 */
export function addressToastActions(
  addresses: readonly DeployAddressLike[],
  deps: { viewUrl?: string | null; onShowAll: () => void },
): ToastAction[] {
  const actions: ToastAction[] = [];

  // The plugin's own toast url goes through the same scheme check as an
  // address: it lands in an `<a href>` in the toast (`toast-dom.ts`).
  const preferred = deps.viewUrl && isHttpUrl(deps.viewUrl) ? deps.viewUrl : null;
  const viewUrl = preferred ?? addresses.map(openableUrl).find((url) => url);
  if (viewUrl) {
    actions.push({ label: t('publish.addresses.view'), url: viewUrl });
  }

  // Only an address with nowhere to open: one that HAS an openable url is
  // already reachable through View, and a second door onto the same place is
  // not an offer. An unopenable url is copyable text like any other value.
  const copyable = addresses.find((a) => !openableUrl(a) && (a.value ?? a.url));
  const copyValue = copyable?.value ?? copyable?.url;
  if (copyValue) {
    actions.push({ label: t('publish.copy'), copyValue });
  }

  if (addresses.length > 1) {
    actions.push({
      label: t('publish.addresses.all'),
      onClick: deps.onShowAll,
      variant: 'secondary',
    });
  }

  return actions;
}
