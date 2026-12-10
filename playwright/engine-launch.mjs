// How every render gate launches its browser, shared with
// scripts/browser-launch-probe.mjs so the probe tries the launch the gates make.
import { mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// A healthy launch takes about a second. Playwright relaunches the browser for
// every test after a failed launch, so its 3-minute default turns one browser
// that cannot start into hours of a run doing nothing.
export const LAUNCH_TIMEOUT_MS = 30_000;

// macOS Firefox looks up ~/Downloads at startup. Where the process running the
// tests has no Files and Folders grant, that lookup waits on a consent prompt
// nobody answers and the launch never finishes. A scratch home keeps Firefox
// off the user's own folders; CoreFoundation reads CFFIXED_USER_HOME, not HOME.
const firefoxHome = resolve(dirname(fileURLToPath(import.meta.url)), '../target/test-tmp/firefox-home');

/** @param {'chromium' | 'webkit' | 'firefox'} engine */
export function launchOptions(engine) {
  if (engine !== 'firefox') return { timeout: LAUNCH_TIMEOUT_MS };
  mkdirSync(firefoxHome, { recursive: true });
  return { timeout: LAUNCH_TIMEOUT_MS, env: { ...process.env, CFFIXED_USER_HOME: firefoxHome } };
}
