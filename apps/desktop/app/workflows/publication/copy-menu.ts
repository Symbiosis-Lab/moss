/**
 * The menu a posted copy's mark opens on right-click: open the copy, remove
 * it after one confirm, or keep one whose removal still waits.
 */

import { openCtxMenu } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';
import { mossConfirm } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';
import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { warn } from '@symbiosis-lab/moss-ui/ui/log';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { copyOf } from './channel-mark';

export interface CopyActs {
  /** Asked only after the author confirmed. */
  remove(): void;
  keep(): void;
  settings(): void;
}

export function openCopyMenu(at: MouseEvent, name: string, copy: NonNullable<ReturnType<typeof copyOf>>, acts: CopyActs): void {
  const { url, removing } = copy;
  const remove = async () => {
    const sure = await mossConfirm(t('pubmgr.copy.remove_confirm', { name }), { body: t('pubmgr.copy.remove_body'), confirmLabel: t('pubmgr.copy.delete'), destructive: true });
    if (sure) acts.remove();
  };
  openCtxMenu({
    entries: [
      ...(url ? [{ id: 'open-copy', label: t('pubmgr.copy.open'), action: () => void openExternal(url).catch((e) => warn(`[publication] not opened: ${e}`)) }] : []),
      removing
        ? { id: 'keep-copy', label: t('pubmgr.copy.keep'), action: acts.keep }
        : { id: 'remove-copy', label: t('pubmgr.copy.remove'), danger: true, action: () => void remove() },
      { kind: 'separator' },
      { id: 'settings', label: t('pubmgr.copy.settings'), action: acts.settings },
    ],
    position: { kind: 'point', x: at.clientX, y: at.clientY },
    ariaLabel: name,
    logSurface: 'channel-copy',
  });
}
