/**
 * Harness for the publish-receipt Live row / state mark render gate.
 *
 * The mark and the Live row are drawn by the SHIPPED `PublishReceiptModal`
 * (`publish-receipt.ts`) — nothing here writes a `.mark`/`.mark-ring` node,
 * a `data-state` attribute, or a `.fading` class by hand. A renderer that
 * stops emitting a state, or a stylesheet that stops painting or
 * transitioning one, fails in the spec rather than here.
 *
 * `window.receiptHarness.openReceipt(live)` opens a fresh modal at the
 * given `PublishReceipt.live` value (closing whatever was open — the modal
 * is a real `BaseModal` singleton, same as in the app); `applyLive(state)`
 * calls the OPEN modal's own `applyLive`, the exact in-place morph the
 * verification burst drives.
 */
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import {
  PublishReceiptModal,
  type PublishReceipt,
  type PublishReceiptLive,
} from '../../../../app/workflows/deploy/publish-receipt';

function makeReceipt(live: PublishReceiptLive): PublishReceipt {
  return {
    target: 'moss',
    url: 'https://gate.mosspub.com',
    host: 'gate.mosspub.com',
    first_publish: true,
    generation_id: 'gate-1',
    uploaded: {
      files_uploaded: 1,
      files_removed: 0,
      pages_added: 0,
      pages_updated: 0,
      pages_moved: 0,
      pages_removed: 0,
    },
    pages: [],
    removed_public_addresses: [],
    hidden_rows: 0,
    live,
    newsletter: null,
    domain: null,
    addresses: [],
  };
}

let current: PublishReceiptModal | null = null;

function openReceipt(live: PublishReceiptLive): void {
  current?.close();
  current = new PublishReceiptModal(makeReceipt(live), { openUrl: () => {} });
  current.open();
}

function applyLive(state: Exclude<PublishReceiptLive, 'unverifiable'>): void {
  current?.applyLive(state);
}

/** A receipt that removed two files: the first confirmed gone, the second still served. */
function openRemovedAddresses(locale: 'zh-hans' | 'en'): void {
  current?.close();
  setLocale(locale);
  current = new PublishReceiptModal(
    {
      ...makeReceipt('live'),
      first_publish: false,
      pages: [{ kind: 'added', title: 'A new post', path: '/a-new-post/' }],
      removed_public_addresses: ['/feed.xml', '/files/old-brochure.pdf'],
    },
    { openUrl: () => {} },
  );
  current.open();
  current.applyLive('live', [
    { kind: 'removed', path: '/feed.xml', ok: true },
    { kind: 'removed', path: '/files/old-brochure.pdf', ok: false },
  ]);
}

(window as unknown as {
  receiptHarness: { openReceipt: typeof openReceipt; applyLive: typeof applyLive; openRemovedAddresses: typeof openRemovedAddresses };
}).receiptHarness = { openReceipt, applyLive, openRemovedAddresses };
