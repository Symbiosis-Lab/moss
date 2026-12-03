/**
 * The browser's host record fills what the HTTP carrier and the page provide,
 * and nothing a browser lacks.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';

const invoke = vi.fn(async () => 'answer');
vi.mock('../invoke', () => ({ invoke: (...args: unknown[]) => invoke(...(args as [])) }));
const listen = vi.fn(async (_name: string, _cb: (e: { payload: unknown }) => void) => () => {});
vi.mock('../listen', () => ({ listen: (name: string, cb: (e: { payload: unknown }) => void) => listen(name, cb) }));

const fill = async () => {
  vi.resetModules();
  await import('../browser-host');
  return (await import('@symbiosis-lab/moss-ui/ui/host')).host;
};

describe('the browser host record', () => {
  beforeEach(() => {
    invoke.mockClear();
    listen.mockClear();
    delete (globalThis as { __TAURI__?: unknown }).__TAURI__;
  });

  it('has the engine, the bus, links and file picks, and nothing desktop-only', async () => {
    expect(Object.keys(await fill()).sort()).toEqual(['bus', 'engine', 'openExternal', 'pickFiles', 'sourceAssetBase']);
  });

  it("finds the folder's sources at the preview server's mount", async () => {
    expect((await fill()).sourceAssetBase).toBe('/__moss/source');
  });

  it('sends engine commands over the carrier', async () => {
    const host = await fill();
    expect(await host.engine.call('list_vault_terms', {})).toBe('answer');
    expect(invoke).toHaveBeenCalledWith('list_vault_terms', {});
  });

  it("hears the engine's events on the carrier's stream, as payloads", async () => {
    const host = await fill();
    const seen: unknown[] = [];
    await host.engine.on('moss-event', (p) => seen.push(p));
    listen.mock.calls[0][1]({ payload: { kind: 'BuildComplete' } });
    expect(seen).toEqual([{ kind: 'BuildComplete' }]);
  });

  it('carries messages between parts of the one page', async () => {
    const host = await fill();
    const got: unknown[] = [];
    host.bus.on('editor:goto-line', (p) => got.push(p));
    host.bus.emit('editor:goto-line', { line: 3 });
    expect(got).toEqual([{ line: 3 }]);
  });
});
