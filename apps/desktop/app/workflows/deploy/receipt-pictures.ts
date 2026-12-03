/** The run sheet's section for pictures from other sites that no longer load, found after the publish landed. */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { eventBus, Events, type OpenFileInEditorEvent } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import type { ReferenceOccurrence } from '../../platform/fs';
import { buildReceiptRow } from './receipt-row';
import { buildOccurrenceRow, occurrenceOpenRequest } from './publish-preflight-modal';

/** The engine's `RemotePictureReport`, narrowed to what the sheet reads: the
 *  pictures whose host answered that they are gone. */
export interface ReceiptPictures {
  gone: (ReferenceOccurrence & { status: number })[];
  /** The build the occurrences came from, which Open hands the editor with their revision. */
  buildGeneration: number;
}

export function picturesGone(p: ReceiptPictures | null | undefined): p is ReceiptPictures {
  return (p?.gone.length ?? 0) > 0;
}

/** The section's heading row and one row per picture; nothing while none is gone. */
export function buildPicturesRows(p: ReceiptPictures | null | undefined, stepAside: () => void): HTMLElement[] {
  if (!picturesGone(p)) return [];
  const n = p.gone.length;
  const head = buildReceiptRow('attention', t('publish_receipt.row_pictures_gone'), t(n === 1 ? 'publish_receipt.pictures_gone_one' : 'publish_receipt.pictures_gone_many', { n }), 'pictures');
  const list = document.createElement('ul');
  list.className = 'moss-publish-preflight-rows receipt-pictures';
  for (const g of p.gone) {
    const row = buildOccurrenceRow(g.reference, g.source_path, g.source_span.line, () => {
      stepAside();
      eventBus.emit<OpenFileInEditorEvent>(Events.OPEN_FILE_IN_EDITOR, occurrenceOpenRequest(g, p.buildGeneration));
    });
    // Rows are patched in place and a kept button keeps its listener, so each row is keyed by all it opens.
    row.dataset.row = `picture:${g.source_path}:${g.source_span.start_byte}:${g.source_revision}:${p.buildGeneration}`;
    list.appendChild(row);
  }
  const group = document.createElement('li');
  group.className = 'receipt-pictures-group';
  group.dataset.row = 'pictures-group';
  group.append(head, list);
  return [group];
}

/** Pictures found after the run ended, with its sheet closed: a toast that can open it. */
export function announcePictures(openSheet: () => boolean): void {
  showToast({ what: t('publish_receipt.row_pictures_gone'), severity: 'NeedsAction' }, { actions: [{ label: t('publish_run.see_all'), onClick: () => { openSheet(); } }] });
}
