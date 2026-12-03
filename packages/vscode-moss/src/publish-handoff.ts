// The moss app publishes; the extension names where a site goes and opens it there.

import type { SiteAddress } from './moss-root.js';

/** The publish button, for the address `moss root --json` reports. */
export function publishButton(folder: string, address: SiteAddress): string {
  if (address) return `Publish to ${address}`;
  return address === null ? `Publish ${folder} to mosspub.com` : `Publish ${folder}`;
}

/** What a publish makes public, shown above the button. */
export function publishScope(folder: string): string {
  return `${folder}: every page except draft: true.`;
}

/**
 * The moss app's deep link that opens a folder for building, previewing and
 * publishing. The app percent-decodes the whole path, separators included.
 */
export function publishInAppUrl(folder: string): string {
  return `moss://deploy?path=${encodeURIComponent(folder)}`;
}

/**
 * The OS command that opens a URL exactly as given. vscode.env.openExternal
 * is not used: vscode.Uri re-encodes the query (`path=` becomes `path%3D`),
 * which the app's link parser does not recognise.
 */
export function urlOpener(platform: string, url: string): [string, string[]] {
  if (platform === 'darwin') return ['open', [url]];
  if (platform === 'win32') return ['explorer.exe', [url]];
  return ['xdg-open', [url]];
}
