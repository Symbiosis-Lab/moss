/**
 * The desktop's half of `host.openExternal`: the Tauri plugin hands the URL to
 * the OS, and the browser carrier that loads the same host opens a tab. The
 * http(s) gate is the caller's, in `utils/open-external.ts`.
 */
import { openUrl as tauriOpenUrl } from '@tauri-apps/plugin-opener';
import { inTauri } from './in-tauri';

/** Rejects when the open did not happen: a blocked popup is a real failure. */
export async function openUrl(url: string): Promise<void> {
  if (inTauri()) return tauriOpenUrl(url);
  const opened = window.open(url, '_blank', 'noopener,noreferrer');
  if (!opened) throw new Error(`moss: the browser blocked opening ${url}`);
}
