/**
 * The editor webview's desktop entry turns reload keys into a preview refresh,
 * so WebView2 never reloads the editor page under the author's typing.
 */
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@symbiosis-lab/moss-ui/ui/editor/editor-main', () => ({}));
vi.mock('../../platform/listen', () => ({ emit: vi.fn().mockResolvedValue(undefined), listen: vi.fn().mockResolvedValue(() => {}) }));

describe('editor entry — reload keys', () => {
  beforeEach(() => vi.clearAllMocks());

  it.each([
    ['Ctrl+R', { key: 'r', ctrlKey: true }],
    ['F5', { key: 'F5' }],
  ])('%s refreshes the preview instead of reloading the editor', async (_, init) => {
    await import('../editor-main');
    const { emit } = await import('../../platform/listen');
    const event = new KeyboardEvent('keydown', { ...init, bubbles: true, cancelable: true });
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(emit).toHaveBeenCalledWith('refresh-preview');
  });
});
