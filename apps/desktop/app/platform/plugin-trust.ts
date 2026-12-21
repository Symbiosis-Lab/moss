/**
 * Platform seam for the folder-trust surface's Tauri commands
 * (`workflows/folder-trust/`). New code, so it reaches the host through this
 * door rather than growing the `interim-bindings-tauri-importers` baseline.
 * Pure passthroughs, as in `versions.ts`.
 */

import { commands } from '../bindings';

export type { CarriedPlugin, FolderTrust } from '../bindings';

export const getFolderTrust = commands.getFolderTrust;
export const setFolderTrust = commands.setFolderTrust;
