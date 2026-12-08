import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import test from 'node:test';
import type { spawn } from 'node:child_process';
import type * as vscode from 'vscode';
import { SitePreviewController } from '../src/site-preview.js';
import { Uri } from './vscode-stub.js';

test('a site preview starts its server with a standard input the server can watch', async () => {
  const calls: Parameters<typeof spawn>[] = [];
  const child = Object.assign(new EventEmitter(), { stdout: new EventEmitter(), stderr: new EventEmitter(), exitCode: null, killed: false, kill: () => true });
  const spawnFn = ((...call: Parameters<typeof spawn>) => { calls.push(call); return child; }) as unknown as typeof spawn;
  const controller = new SitePreviewController({ extensionUri: Uri.file('/ext') } as unknown as vscode.ExtensionContext, () => '/bin/moss', () => {}, spawnFn);

  const opened = controller.open(Uri.file('/w/notes') as unknown as vscode.Uri);
  controller.dispose();
  await opened;

  assert.equal(calls.length, 1);
  const [engine, , options] = calls[0];
  assert.equal(engine, '/bin/moss');
  assert.deepEqual(options.stdio, ['pipe', 'pipe', 'pipe']);
  assert.equal(options.env?.MOSS_STOP_ON_STDIN_CLOSE, process.platform === 'win32' ? undefined : '1');
});
