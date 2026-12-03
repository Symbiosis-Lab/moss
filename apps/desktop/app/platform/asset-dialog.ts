/**
 * The desktop's file and folder pickers and the reference-form resolver: the
 * host's `pickFiles`, `pickFolder` and `assetRefForPath`
 * (`platform/desktop-host.ts`). The Tauri dialog in the app; in the browser
 * carrier that loads the same host, a file input that uploads the picks.
 */

import { open as openDialog } from '@tauri-apps/plugin-dialog';
import type { PickedRef } from '@symbiosis-lab/moss-ui';
import { engine } from '@symbiosis-lab/moss-ui/ui/engine';
import type { FileFilter } from '@symbiosis-lab/moss-ui/ui/host';
import { inTauri } from './in-tauri';
import { pickAndUpload } from './upload';

/**
 * Open the system file dialog and return the absolute paths picked, or `[]`
 * for a cancel. Never throws: a cancelled pick and an unavailable dialog are
 * the same thing to every caller — nothing was chosen.
 *
 * Outside Tauri there is no OS path to hand back — a browser file input yields
 * bytes, not paths — so the pick and the import are one gesture there: the
 * chosen files are uploaded to `/__moss/upload` and the absolute paths of the
 * copies that LANDED in the vault come back. They are already inside the
 * vault, which is exactly what the callers' "is it inside the project" test
 * keys on to skip a second copy. `dirFor` names the project-relative folder
 * each file lands in (the callers' one import policy); omitted, the vault root.
 */
export async function openAssetDialog(
  filters: FileFilter[],
  multiple = false,
  dirFor?: (fileName: string) => Promise<string>,
): Promise<string[]> {
  try {
    if (!inTauri()) return await pickAndUpload(filters, multiple, dirFor);
    const picked = await openDialog({ multiple, filters });
    return Array.isArray(picked) ? picked : picked ? [picked] : [];
  } catch (e) {
    console.warn('[platform] asset dialog unavailable', e);
    return [];
  }
}

/**
 * Open the system folder picker and return the absolute path chosen, or `null`
 * for a cancel or a refused dialog. The app only: a browser has no directory
 * picker that answers a path on disk, so the host leaves `pickFolder` out there.
 */
export async function pickFolder(defaultPath?: string): Promise<string | null> {
  try {
    const picked = await openDialog({ directory: true, multiple: false, defaultPath, canCreateDirectories: true });
    return typeof picked === 'string' ? picked : null;
  } catch (e) {
    console.warn('[platform] folder dialog unavailable', e);
    return null;
  }
}

/**
 * The reference form for a file at `absPath`, written from the page at
 * `fromPage`: the search dropdown's row, so a picked file travels the accept
 * path the search already uses, and its `[[` embed name.
 * `null` when the backend refuses it (outside the vault, or an extension moss
 * cannot classify).
 */
export async function assetRefForPath(
  absPath: string,
  fromPage: string,
): Promise<PickedRef | null> {
  const r = await engine.assetRefForPath(absPath, fromPage);
  return r.status === 'ok' ? r.data : null;
}
