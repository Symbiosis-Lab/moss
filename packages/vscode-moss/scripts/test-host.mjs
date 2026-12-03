import { execFile } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

const exec = promisify(execFile);
const packageDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const cli = process.env.VSCODE_CLI ?? '/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code';
const profile = await mkdtemp(path.join(os.tmpdir(), 'moss-vscode-profile-'));
try {
  await exec(cli, [
    '--no-sandbox', '--new-window', '--disable-gpu',
    '--user-data-dir', path.join(profile, 'user-data'), '--extensions-dir', path.join(profile, 'extensions'),
    '--extensionDevelopmentPath', packageDir, '--extensionTestsPath', path.join(packageDir, 'dist', 'host-tests.js'),
  ], { timeout: 180_000, maxBuffer: 4 * 1024 * 1024 });
} finally {
  await rm(profile, { recursive: true, force: true });
}
