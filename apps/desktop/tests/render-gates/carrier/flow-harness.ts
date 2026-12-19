/**
 * Shared setup for the file-operation falsifiers (`flow-*.spec.ts`): one
 * moss-server over a seeded vault, one page on its real editor shell, and the
 * SHIPPING engine client (engine.ts over the desktop host's transport) and asset dialog exposed on
 * `window.__moss`. Driving the shipping modules rather than a hand-written
 * `fetch` is the point: the claim is that the browser's own call path reaches
 * the vault, so a route, a tier list or a header the seam gets wrong fails here.
 */
import type { Page } from '@playwright/test';
import * as fs from 'node:fs';
import { join } from 'node:path';
import * as esbuild from 'esbuild';
import { WORKTREE, spawnMossServer, resolveMossServerBin, type Server } from './shared-boot-assertions';

export type { Server };

export async function startFlowServer(seed: Record<string, string>): Promise<Server> {
  const bin = resolveMossServerBin();
  if (!fs.existsSync(bin)) {
    throw new Error(`moss-server binary not found at ${bin}. cargo build -p moss-server, or set MOSS_SERVER_BIN.`);
  }
  return spawnMossServer(bin, seed);
}

export function stopFlowServer(server: Server | undefined): void {
  if (server?.proc && !server.proc.killed) server.proc.kill('SIGTERM');
  if (server?.vault) fs.rmSync(server.vault, { recursive: true, force: true });
}

async function buildFlowProbe(): Promise<string> {
  const p = (rel: string) => join(WORKTREE, rel).replace(/\\/g, '/');
  const out = await esbuild.build({
    stdin: {
      contents: `
        import '${p('app/platform/browser-host.ts')}';
        import { engine } from '@symbiosis-lab/moss-ui/ui/engine';
        import { host } from '@symbiosis-lab/moss-ui/ui/host';
        window.__moss = { engine, pickFiles: host.pickFiles };
      `,
      resolveDir: WORKTREE,
      loader: 'ts',
    },
    bundle: true,
    format: 'esm',
    platform: 'browser',
    write: false,
    define: { 'import.meta.env': JSON.stringify({ DEV: false, PROD: true, MODE: 'production' }) },
    logLevel: 'silent',
  });
  return out.outputFiles[0].text;
}

/** Open the real editor shell on the vault's first page and load `window.__moss`. */
export async function openFlowPage(page: Page, server: Server, firstPage = 'index.md'): Promise<void> {
  const probe = await buildFlowProbe();
  await page.goto(
    `http://localhost:${server.port}/__moss/editor/?source=${encodeURIComponent(join(server.vault, firstPage))}`,
    { waitUntil: 'load' },
  );
  await page.addScriptTag({ content: probe, type: 'module' });
  await page.waitForFunction(() => Boolean((window as unknown as { __moss?: unknown }).__moss));
}

export const md = (title: string, body = '') => ['---', `title: ${title}`, '---', body, ''].join('\n');
