// What "moss: Preview Folder" does for a target, and the words the status bar
// shows. No vscode import, so node tests cover it.

import type { SpawnOptions } from 'node:child_process';

export const NO_ENGINE_MESSAGE = 'moss is not available on this computer. Set where it is in moss.enginePath.';

export type PreviewPlan =
  | { kind: 'no-engine' }
  /** moss could not say whether the target is in a site; never guess "not a site" from a failure. */
  | { kind: 'error'; message: string }
  | { kind: 'site'; root: string }
  /** The folder is not a moss site yet; previewing it makes it one. `page` offers the file's own render too. */
  | { kind: 'offer-site'; folder: string; page: boolean }
  /** A Markdown file outside every workspace folder: only its own render. */
  | { kind: 'document' };

/**
 * `site` is moss's answer for the target: its site root, `null` for none, or the failure.
 * `folder` is the target itself when it is a folder (an Explorer menu or the open dialog);
 * `parent` is the folder holding the target.
 */
export function planPreview(o: { engine: boolean; site: string | null | { error: string }; workspaceFolder: string | undefined; folder?: string; parent: string; markdown: boolean }): PreviewPlan {
  if (!o.engine) return { kind: 'no-engine' };
  if (o.site !== null && typeof o.site === 'object') return { kind: 'error', message: o.site.error };
  if (o.site) return { kind: 'site', root: o.site };
  if (o.folder) return { kind: 'offer-site', folder: o.folder, page: false };
  if (o.workspaceFolder) return { kind: 'offer-site', folder: o.workspaceFolder, page: o.markdown };
  if (o.markdown) return { kind: 'document' };
  return { kind: 'offer-site', folder: o.parent, page: false };
}

/** The status bar item, or null when the workspace holds no site. */
export function statusItem(folder: string | undefined, previewing: boolean): { text: string; tooltip: string } | null {
  if (!folder) return null;
  return previewing
    ? { text: `$(radio-tower) Previewing ${folder}`, tooltip: `Show, stop or publish ${folder}` }
    : { text: `$(globe) ${folder}`, tooltip: `Preview or publish ${folder}` };
}

/**
 * How the site preview's server is started. The server stops when its standard
 * input closes, so it ends with this extension host however the host ends; an
 * older moss ignores the variable. Not on Windows, where moss reading that pipe
 * is unproven.
 */
export function siteServerSpawn(root: string, env: NodeJS.ProcessEnv, platform: NodeJS.Platform) {
  return {
    args: ['build', root, '--serve', '--watch', '--no-plugins'],
    options: { cwd: root, stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true, env: platform === 'win32' ? env : { ...env, MOSS_STOP_ON_STDIN_CLOSE: '1' } } satisfies SpawnOptions,
  };
}
