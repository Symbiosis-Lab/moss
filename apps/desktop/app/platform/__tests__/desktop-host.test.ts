import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const { engineInvoke } = vi.hoisted(() => ({ engineInvoke: vi.fn().mockResolvedValue({ saved: true }) }));
vi.mock('../invoke', () => ({ invoke: engineInvoke, Channel: class {} }));

vi.mock('../../bindings', () => ({ commands: { takePendingToasts: vi.fn().mockResolvedValue([]), toastAction: vi.fn(), startNativeImportTask: vi.fn(), recogniseImportSource: vi.fn().mockResolvedValue({ status: 'ok', data: { kind: 'site', host: 'example.com', title: null } }) } }));
const pluginWarn = vi.fn().mockResolvedValue(undefined);
vi.mock('@tauri-apps/plugin-log', () => ({ warn: (m: string) => pluginWarn(m) }));

type RawDrag = { payload: { type: string; paths?: string[]; position?: { x: number; y: number } } };
let rawDrag: ((e: RawDrag) => Promise<void>) | null = null;
vi.mock('../webview', () => ({
  onWebviewDragDrop: async (cb: (e: RawDrag) => Promise<void>) => { rawDrag = cb; return () => {}; },
}));

const startDrag = vi.fn().mockResolvedValue(undefined);
vi.mock('@crabnebula/tauri-plugin-drag', () => ({ startDrag: (arg: unknown) => startDrag(arg) }));

const withPlatform = (value: string) => Object.defineProperty(navigator, 'platform', { value, configurable: true });

const fill = async () => {
  vi.resetModules();
  await import('../desktop-host');
  return (await import('@symbiosis-lab/moss-ui/ui/host')).host;
};

describe('the desktop host record', () => {
  beforeEach(() => { delete (globalThis as { __TAURI__?: unknown }).__TAURI__; });
  afterEach(() => { delete (globalThis as { __TAURI__?: unknown }).__TAURI__; });

  it('offers no toast queue to the browser carrier, which has none to drain', async () => {
    expect((await fill()).toasts).toBeUndefined();
  });

  it('drains the webview toast queue in the app', async () => {
    (globalThis as { __TAURI__?: unknown }).__TAURI__ = { core: {} };
    const host = await fill();
    await host.toasts?.take(true);
    const { commands } = await import('../../bindings');
    expect(commands.takePendingToasts).toHaveBeenCalledWith(true);
  });

  it("writes the UI's log lines to moss's log file in the app", async () => {
    (globalThis as { __TAURI__?: unknown }).__TAURI__ = { core: {} };
    await (await fill()).log?.('warn', 'kept');
    expect(pluginWarn).toHaveBeenCalledWith('kept');
  });

  it('leaves the browser carrier logging to the console', async () => {
    expect((await fill()).log).toBeUndefined();
  });

  it('gives the browser carrier no native window and no file manager', async () => {
    const host = await fill();
    expect(host.window).toBeUndefined();
    expect(host.reveal).toBeUndefined();
  });

  it("serves the folder's sources through the app's scheme, and the carrier's mount in a browser", async () => {
    expect((await fill()).sourceAssetBase).toBe('/__moss/source');
    (globalThis as { __TAURI__?: unknown }).__TAURI__ = { core: {} };
    expect((await fill()).sourceAssetBase).toBe('moss-source://localhost');
  });

  it('keeps opening and saving source on the local dispatcher independently of preview ownership', async () => {
    (globalThis as { __TAURI__?: unknown }).__TAURI__ = { core: {} };
    const host = await fill();
    const read = { filePath: 'index.md' };
    await host.engine.call('parse_frontmatter', read);
    expect(engineInvoke).toHaveBeenCalledWith('engine_invoke', { cmd: 'parse_frontmatter', args: read });
    const save = { filePath: 'index.md', frontmatter: {}, body: 'Saved', expectedHash: 'read-hash' };
    await host.engine.call('save_editor_content', save);
    expect(engineInvoke).toHaveBeenCalledWith('engine_invoke', { cmd: 'save_editor_content', args: save });
  });

  it('drags paths out to the OS with its own file glyph, except on Linux, which the drag plugin lacks', async () => {
    try {
      for (const platform of ['MacIntel', 'Win32']) {
        withPlatform(platform);
        startDrag.mockClear();
        await (await fill()).dragOut?.(['/site/a.md', '/site/b.md']);
        expect(startDrag).toHaveBeenCalledWith({ item: ['/site/a.md', '/site/b.md'], icon: '' });
      }
      withPlatform('Linux x86_64');
      expect((await fill()).dragOut).toBeUndefined();
    } finally {
      withPlatform('');
    }
  });

  it("asks the OS for one folder, starting where the caller says", async () => {
    (globalThis as { __TAURI__?: unknown }).__TAURI__ = { core: {} };
    const { open } = await import('@tauri-apps/plugin-dialog');
    vi.mocked(open).mockResolvedValueOnce('/site/archive');
    expect(await (await fill()).pickFolder?.('/site')).toBe('/site/archive');
    expect(open).toHaveBeenCalledWith({ directory: true, multiple: false, defaultPath: '/site', canCreateDirectories: true });
  });

  it('imports the one page at the URL, not the whole site under it', async () => {
    await (await fill()).importSite?.('https://example.com/post', '/site');
    const { commands } = await import('../../bindings');
    expect(commands.startNativeImportTask).toHaveBeenCalledWith('https://example.com/post', { kind: 'folder', path: '/site' }, false, true);
  });

  it("answers the preview's Trust press with the folder-trust flow", async () => {
    const host = await fill();
    const { askTrustFromPreview } = await import('../../workflows/folder-trust/folder-trust');
    expect(host.trustRequest).toBe(askTrustFromPreview);
  });

  it('has both in the app', async () => {
    (globalThis as { __TAURI__?: unknown }).__TAURI__ = { core: {} };
    const host = await fill();
    expect(host.window).toBeDefined();
    expect(host.reveal).toBeDefined();
  });
});

describe("the desktop host's OS drag", () => {
  afterEach(() => withPlatform(''));

  const overAt = async (platform: string) => {
    withPlatform(platform);
    Object.defineProperty(window, 'devicePixelRatio', { value: 2, configurable: true });
    const seen: unknown[] = [];
    await (await fill()).onFileDrop!((e) => { seen.push(e); });
    await rawDrag!({ payload: { type: 'over', position: { x: 200, y: 100 } } });
    return seen[0];
  };

  it('turns Windows physical pixels into CSS pixels', async () => {
    expect(await overAt('Win32')).toEqual({ type: 'over', x: 100, y: 50 });
  });

  it('keeps the logical points macOS and Linux deliver', async () => {
    expect(await overAt('MacIntel')).toEqual({ type: 'over', x: 200, y: 100 });
    expect(await overAt('Linux x86_64')).toEqual({ type: 'over', x: 200, y: 100 });
  });

  it('delivers a drop Tauri fires twice in one tick once', async () => {
    withPlatform('MacIntel');
    const drops: unknown[] = [];
    await (await fill()).onFileDrop!((e) => { if (e.type === 'drop') drops.push(e); });
    const drop = { payload: { type: 'drop', paths: ['/a.png'], position: { x: 10, y: 20 } } };
    await Promise.all([rawDrag!(drop), rawDrag!(drop)]);
    expect(drops).toEqual([{ type: 'drop', paths: ['/a.png'], x: 10, y: 20 }]);
  });
});
