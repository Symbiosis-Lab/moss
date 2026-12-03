import { PreviewState } from '@symbiosis-lab/moss-ui/ui/preview/preview-state';
import { PreviewManager } from '@symbiosis-lab/moss-ui/ui/preview/preview-manager';
import { ActionPanelManager } from '@symbiosis-lab/moss-ui/ui/editor/action-panel-manager';
import { EditorPanelView } from '@symbiosis-lab/moss-ui/ui/editor/editor-panel-view';
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { describe, test, expect, beforeEach, vi } from 'vitest';

const { channel, buildFolder, folderEngine, showToast } = vi.hoisted(() => ({
  channel: { onmessage: null as ((u: unknown) => void) | null },
  buildFolder: vi.fn(),
  folderEngine: vi.fn(),
  showToast: vi.fn(),
}));
vi.mock('../listen', () => ({ emit: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../invoke', () => ({ Channel: vi.fn(() => channel) }));
vi.mock('../../bindings', () => ({ commands: { buildFolder, folderEngine } }));

vi.mock('@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager', () => ({ showToast, removeToastById: vi.fn() }));

import { getBuildConfig, buildWithProgress, connectEnginePreview, onOpenFailure, reconnectEngine } from '../build';

beforeEach(() => {
  delete (window as { __MOSS_BUILD_CONFIG__?: unknown }).__MOSS_BUILD_CONFIG__;
  buildFolder.mockReset();
  showToast.mockReset();
  folderEngine.mockReset().mockResolvedValue({ status: "ok", data: { mode: "local" } });
  channel.onmessage = null;
});

describe('getBuildConfig', () => {
  test('is the config Rust injected, or null without one', () => {
    expect(getBuildConfig()).toBeNull();
    const config = { folder_path: '/site', auto_serve: true, target_file: null };
    window.__MOSS_BUILD_CONFIG__ = config;
    expect(getBuildConfig()).toBe(config);
  });
});

describe('buildWithProgress', () => {
  test('builds and watches the folder, forwarding every progress update', async () => {
    buildFolder.mockResolvedValue({ status: 'ok', data: 'built' });
    const onProgress = vi.fn();
    await expect(buildWithProgress('/site', false, onProgress)).resolves.toBe('built');
    expect(buildFolder).toHaveBeenCalledWith('/site', false, true, channel);
    const update = { step: 'scanning', message: '', percentage: 25, completed: false, port: null };
    channel.onmessage!(update);
    expect(onProgress).toHaveBeenCalledWith(update);
  });

  test('attaches to an older engine without building or yielding', async () => {
    folderEngine.mockResolvedValue({ status: 'ok', data: { mode: 'attached', preview_port: 4321, engine_version: '0.15.23' } });
    const onProgress = vi.fn();
    await expect(buildWithProgress('/site', true, onProgress)).resolves.toBe('attached');
    expect(buildFolder).not.toHaveBeenCalled();
    expect(onProgress).toHaveBeenCalledWith(expect.objectContaining({ completed: true, port: 4321 }));
    expect(showToast).not.toHaveBeenCalled();
  });

  test('an unresponsive owner preserves the preview and retries discovery, never a second writer', async () => {
    folderEngine.mockResolvedValue({ status: 'ok', data: { mode: 'unresponsive', preview_port: 4321 } });
    const onProgress = vi.fn();
    await buildWithProgress('/site', true, onProgress);
    expect(buildFolder).not.toHaveBeenCalled();
    expect(onProgress).not.toHaveBeenCalled();
    const options = showToast.mock.calls[0][1];
    expect(options.actions[0].label).toBe('Try again');
    options.actions[0].onClick();
    await Promise.resolve();
    expect(folderEngine).toHaveBeenCalledTimes(2);
    expect(buildFolder).not.toHaveBeenCalled();
  });

  test('a folder switch resolves the new folder independently', async () => {
    folderEngine.mockResolvedValueOnce({ status: 'ok', data: { mode: 'attached', preview_port: 4321 } });
    buildFolder.mockResolvedValue({ status: 'ok', data: 'built' });
    await buildWithProgress('/attached', true, vi.fn());
    await buildWithProgress('/local', true, vi.fn());
    expect(buildFolder).toHaveBeenCalledTimes(1);
    expect(buildFolder).toHaveBeenCalledWith('/local', true, true, channel);
  });

  test('a late discovery reply cannot replace the new folder preview', async () => {
    let finish!: (value: unknown) => void;
    folderEngine.mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
    buildFolder.mockResolvedValue({ status: 'ok', data: 'built' });
    const oldProgress = vi.fn();
    const old = buildWithProgress('/old', true, oldProgress);
    await buildWithProgress('/new', true, vi.fn());
    finish({ status: 'ok', data: { mode: 'attached', preview_port: 4321 } });
    await expect(old).resolves.toBe('superseded');
    expect(oldProgress).not.toHaveBeenCalled();
    expect(buildFolder).toHaveBeenCalledTimes(1);
  });

  test('an old Retry action cannot reopen a folder after switching', async () => {
    folderEngine.mockResolvedValueOnce({ status: 'ok', data: { mode: 'unresponsive', preview_port: null } });
    buildFolder.mockResolvedValue({ status: 'ok', data: 'built' });
    await buildWithProgress('/old', true, vi.fn());
    const retry = showToast.mock.calls[0][1].actions[0].onClick;
    await buildWithProgress('/new', true, vi.fn());
    retry();
    expect(folderEngine).toHaveBeenCalledTimes(2);
  });

  test("rejects with the build's error", async () => {
    buildFolder.mockResolvedValue({ status: 'error', error: 'Folder not found' });
    await expect(buildWithProgress('/missing', true, vi.fn())).rejects.toThrow('Folder not found');
  });
});

describe('onOpenFailure', () => {
  test('hands over a failure Rust left on the page before it subscribed, then each later one', () => {
    const seen: string[] = [];
    window.__MOSS_OPEN_FAILED__ = { folder_path: '/a', folder_name: 'a', detail: 'unreadable' };
    try {
      onOpenFailure((f) => seen.push(f.folder_name));
      window.__MOSS_OPEN_FAILED__ = { folder_path: '/b', folder_name: 'b', detail: 'gone' };
      window.dispatchEvent(new Event('moss-open-failed'));
      expect(seen).toEqual(['a', 'b']);
    } finally {
      delete window.__MOSS_OPEN_FAILED__;
    }
  });
});

describe('engine connection', () => {
  test('an unavailable same-folder engine keeps its last preview and runtime acquisition releases the screen hold', async () => {
    document.body.innerHTML = '<iframe id="moss-preview-iframe"></iframe><div id="moss-preview-overlay"></div>';
    const preview = new PreviewManager();
    const previousBuild = host.build;
    const connection = connectEnginePreview(preview, vi.fn());
    host.build = connection.build;
    try {
      folderEngine.mockResolvedValueOnce({ status: 'ok', data: { mode: 'attached', preview_port: 4321 } });
      await preview.startBuild('/site');
      const previousUrl = preview.getCurrentUrl();
      folderEngine.mockResolvedValueOnce({ status: 'ok', data: { mode: 'unresponsive', preview_port: 4321 } });
      await preview.startBuild('/site');
      expect(preview.getCurrentUrl()).toBe(previousUrl);
      expect(preview.getState().getServerUrl()).toBe('http://localhost:4321');
      expect(preview.screenHold.active).toBe(true);
      expect(buildFolder).not.toHaveBeenCalled();
      connection.reconnect(4322);
      expect(preview.screenHold.active).toBe(false);
      expect(preview.getState().getServerUrl()).toBe('http://localhost:4322');
      expect(preview.getCurrentUrl()).toContain('http://localhost:4322/');
    } finally {
      preview.destroy();
      host.build = previousBuild;
      document.body.innerHTML = '';
      document.body.classList.remove('home-gate-active');
    }
  });

  test('a local first build over another builder\'s output paints when it completes, though its port arrived mid-build', async () => {
    document.body.innerHTML = '<iframe id="moss-preview-iframe"></iframe><div id="moss-preview-overlay"></div>';
    const preview = new PreviewManager();
    const previousBuild = host.build;
    const connection = connectEnginePreview(preview, vi.fn());
    host.build = connection.build;
    let finish!: (value: unknown) => void;
    buildFolder.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
    try {
      const open = preview.startBuild('/site');
      await vi.waitFor(() => expect(channel.onmessage).not.toBeNull());
      // Stale prior output paints nothing early; the build-start tick still names the port.
      channel.onmessage!({ step: 'build', message: 'Building site...', percentage: 10, completed: false, port: 8082, is_empty: null });
      connection.reconnect(8082);
      channel.onmessage!({ step: 'build', message: 'Build complete', percentage: 100, completed: true, port: 8082, is_empty: false });
      finish({ status: 'ok', data: 'built' });
      await open;
      document.getElementById('moss-preview-iframe')!.dispatchEvent(new Event('load'));
      expect(preview.getState().getServerUrl()).toBe('http://localhost:8082');
      expect(document.getElementById('moss-preview-overlay')!.classList.contains('visible')).toBe(false);
      expect(document.body.classList.contains('home-gate-active')).toBe(false);
    } finally {
      preview.destroy();
      host.build = previousBuild;
      document.body.innerHTML = '';
      document.body.classList.remove('home-gate-active');
    }
  });

  test.each(['initial open', 'folder switch'])('%s without a responsive engine clears the opening screen and opens the source editor', async (scenario) => {
    document.body.innerHTML = '<button id="moss-edit-button">Edit</button><iframe id="moss-preview-iframe"></iframe><div id="moss-preview-overlay"></div>';
    const preview = new PreviewManager();
    const panel = new ActionPanelManager();
    const editor = new EditorPanelView();
    const nativeOpen = vi.fn().mockResolvedValue(undefined);
    const previousBuild = host.build;
    const previousEditor = host.editorPanel;
    host.editorPanel = { open: nativeOpen, close: vi.fn().mockResolvedValue(undefined) };
    host.build = connectEnginePreview(preview, () => { void panel.switchTo(editor); }).build;
    try {
      if (scenario === 'folder switch') {
        folderEngine.mockResolvedValueOnce({ status: 'ok', data: { mode: 'attached', preview_port: 4321 } });
        await preview.startBuild('/old');
        expect(preview.getState().isServerReady()).toBe(true);
      }
      let resolveOwner!: (value: unknown) => void;
      folderEngine.mockImplementationOnce(() => new Promise(resolve => { resolveOwner = resolve; }));
      const open = preview.startBuild('/unresponsive');
      expect(document.body.classList.contains('home-gate-active')).toBe(true);
      expect(document.getElementById('moss-preview-overlay')!.classList.contains('visible')).toBe(true);
      resolveOwner({ status: 'ok', data: { mode: 'unresponsive', preview_port: null } });
      await open;
      expect(document.body.classList.contains('home-gate-active')).toBe(false);
      expect(document.getElementById('moss-preview-overlay')!.classList.contains('visible')).toBe(false);
      expect(document.getElementById('moss-edit-button')!.closest('.home-gate-active')).toBeNull();
      expect(panel.getCurrentView()).toBe(editor);
      expect(nativeOpen).toHaveBeenCalledWith(null, false, null);
      expect(preview.getState().getStatus().type).toBe('error');
      expect(preview.getState().isServerReady()).toBe(false);
      expect(preview.getState().getStage()).not.toBe('opening');
      expect(buildFolder).not.toHaveBeenCalled();
      folderEngine.mockResolvedValue({ status: 'ok', data: { mode: 'attached', preview_port: 4322 } });
      showToast.mock.calls.at(-1)![1].actions[0].onClick();
      await vi.waitFor(() => expect(preview.getState().getServerUrl()).toBe('http://localhost:4322'));
      expect(preview.screenHold.active).toBe(false);
      expect(nativeOpen).toHaveBeenCalledTimes(1);
    } finally {
      preview.destroy();
      host.build = previousBuild;
      host.editorPanel = previousEditor;
      document.body.innerHTML = '';
      document.body.classList.remove('home-gate-active');
    }
  });

  test('reconnects the same folder to an acquired engine without losing the page', () => {
    const state = new PreviewState();
    state.handleProgressUpdate({ step: 'server_ready', message: '', percentage: 100, completed: true, port: 4321, is_empty: false });
    const loadPreview = vi.fn();
    const preview = { getState: () => state, getCurrentUrl: () => 'http://localhost:4321/article/', loadPreview };
    reconnectEngine(preview, 4322);
    expect(state.getServerUrl()).toBe('http://localhost:4322');
    expect(loadPreview).toHaveBeenCalledWith('http://localhost:4322/article/');
    reconnectEngine(preview, 4322);
    expect(loadPreview).toHaveBeenCalledTimes(1);
  });
});
