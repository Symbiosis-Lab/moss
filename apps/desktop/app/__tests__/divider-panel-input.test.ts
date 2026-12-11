/** Runs the actual injected script against the shell controller. Native hit
 * testing/capture across WKWebViews still belongs to the host's app gate. */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { beforeEach, afterEach, describe, expect, test, vi } from 'vitest';

const { invoke, listen, listeners } = vi.hoisted(() => ({
  invoke: vi.fn(), listen: vi.fn(), listeners: new Map<string, (event: any) => void>(),
}));
vi.mock('../platform/invoke', () => ({ invoke }));
vi.mock('../platform/listen', () => ({ listen }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({ warn: vi.fn(), error: vi.fn(), uiEvent: vi.fn() }));
const source = readFileSync(resolve(__dirname, '../../../../crates/moss-desktop/src/plugins/commands.rs'), 'utf8');
const script = source.match(/pub const DIVIDER_EDGE_SCRIPT: &str = r#"([\s\S]*?)"#;/)![1];
const flush = () => new Promise((r) => setTimeout(r, 0));
let divider: typeof import('../divider');
let panel: Window & typeof globalThis;
let strip: HTMLElement;
let initialDisplay: string;
let relay: ReturnType<typeof vi.fn>;
let capture: ReturnType<typeof vi.fn>;
let removeListeners: (() => void)[];

function pointer(target: EventTarget, type: string, x = 500, options: MouseEventInit = {}) {
  const event = new panel.MouseEvent(type, { bubbles: true, cancelable: true, screenX: x, clientY: 100, button: 0, buttons: 1, ...options });
  Object.defineProperty(event, 'pointerId', { value: 1 });
  target.dispatchEvent(event);
  return event;
}
function shellDown(x = 500) {
  document.getElementById('moss-webview-divider')!.dispatchEvent(new MouseEvent('mousedown', { screenX: x, bubbles: true }));
}
function commits() {
  return invoke.mock.calls.filter(([cmd, args]) => cmd === 'set_divider_position' && args.commit).map(([, args]) => args.position);
}
function positions() {
  return invoke.mock.calls.filter(([cmd]) => cmd === 'set_divider_position').map(([, args]) => args.position);
}
function deferInfo() {
  let resolveInfo!: (info: [number, number]) => void;
  invoke.mockImplementation((cmd: string) => cmd === 'get_divider_info'
    ? new Promise<[number, number]>((resolve) => { resolveInfo = resolve; }) : Promise.resolve());
  return (position = 500) => resolveInfo([position, 1400]);
}

beforeEach(async () => {
  vi.resetModules();
  vi.clearAllMocks();
  listeners.clear();
  listen.mockImplementation((name, cb) => { listeners.set(name, cb); return Promise.resolve(() => listeners.delete(name)); });
  invoke.mockImplementation((cmd: string) => Promise.resolve(cmd === 'get_divider_info' ? [500, 1400] : undefined));
  document.body.innerHTML = '<div id="moss-webview-divider"></div><iframe id="moss-preview-iframe"></iframe><div id="moss-preview-overlay"></div><iframe id="test-panel"></iframe>';
  localStorage.clear();
  removeListeners = [];
  // initializeDivider is an app-lifetime API; remove its native listeners
  // between isolated module instances so tests cannot feed stale controllers.
  for (const target of [document, window]) {
    const original = target.addEventListener.bind(target);
    vi.spyOn(target, 'addEventListener').mockImplementation(((name: string, fn: EventListener, options?: boolean | AddEventListenerOptions) => {
      original(name, fn, options);
      removeListeners.push(() => target.removeEventListener(name, fn, options));
    }) as typeof target.addEventListener);
  }
  divider = await import('../divider');
  divider.initializeDivider();
  divider.showDivider();
  panel = (document.getElementById('test-panel') as HTMLIFrameElement).contentWindow as Window & typeof globalThis;
  relay = vi.fn((_cmd, { input }) => {
    listeners.get('divider-pointer')!({ payload: input });
    return Promise.resolve();
  });
  Object.assign(panel, { __TAURI_INTERNALS__: { invoke: relay } });
  new Function('window', 'document', script)(panel, panel.document);
  strip = panel.document.getElementById('__moss_divider_input')!;
  initialDisplay = strip.style.display;
  capture = vi.fn();
  strip.setPointerCapture = capture;
  (panel as any).__moss_divider_enabled(true);
  await flush();
  invoke.mockClear();
});
afterEach(() => {
  divider?.hideDivider();
  removeListeners?.forEach((remove) => remove());
  vi.restoreAllMocks();
  document.body.innerHTML = '';
  document.body.className = '';
});

describe('panel strip -> Rust event -> shared divider controller', () => {
  test('injects a transparent full-height 8px right-edge strip, disabled until enabled', () => {
    expect(initialDisplay).toBe('none');
    expect(strip.style.width).toBe('8px');
    expect(strip.style.right).toBe('0px');
    expect(strip.style.top).toBe('0px');
    expect(strip.style.height).toBe('100%');
    expect(strip.style.cursor).toBe('col-resize');
    expect(strip.style.background).toBe('transparent');
    (panel as any).__moss_divider_enabled(false);
    expect(strip.style.display).toBe('none');
    (panel as any).__moss_divider_enabled(true);
    expect(strip.style.display).toBe('block');
    expect(panel.document.getElementById('__moss_edge')!.style.pointerEvents).toBe('none');
  });

  test('both directions use screen deltas, and release commits the final point', async () => {
    const down = pointer(strip, 'pointerdown', 497);
    expect(down.defaultPrevented).toBe(true);
    expect(capture).toHaveBeenCalledWith(1);
    await flush();
    pointer(strip, 'pointermove', 557);
    await flush();
    pointer(strip, 'pointermove', 457);
    await flush();
    pointer(strip, 'pointerup', 467, { buttons: 0 });
    pointer(strip, 'lostpointercapture', 467, { buttons: 0 });
    await flush();
    expect(positions()).toEqual([560, 460, 470, 470]);
    expect(commits()).toEqual([470]);
    expect(document.body.classList.contains('divider-dragging')).toBe(false);
  });

  test('move and up before the authority responds are replayed once, with final geometry', async () => {
    const resolveInfo = deferInfo();
    pointer(strip, 'pointerdown', 497);
    pointer(strip, 'pointermove', 520);
    pointer(strip, 'pointerup', 557, { buttons: 0 });
    pointer(strip, 'lostpointercapture', 557, { buttons: 0 });
    expect(positions()).toEqual([]);
    expect(document.getElementById('moss-preview-iframe')!.style.pointerEvents).toBe('');
    resolveInfo();
    await flush();
    expect(positions()).toEqual([560, 560]);
    expect(commits()).toEqual([560]);
    expect(document.body.classList.contains('divider-dragging')).toBe(false);
  });

  test.each(['hide', 'full-width', 'cancel', 'blur'])('%s cancels pending initialization without resurrecting a drag', async (kind) => {
    const resolveInfo = deferInfo();
    pointer(strip, 'pointerdown');
    pointer(strip, 'pointermove', 560);
    if (kind === 'hide') divider.hideDivider();
    if (kind === 'full-width') document.getElementById('moss-webview-divider')!.style.display = 'none';
    if (kind === 'cancel') pointer(strip, 'pointercancel');
    if (kind === 'blur') panel.dispatchEvent(new panel.Event('blur'));
    resolveInfo();
    await flush();
    expect(positions()).toEqual([]);
    expect(document.body.classList.contains('divider-dragging')).toBe(false);
    expect(document.getElementById('moss-preview-iframe')!.style.pointerEvents).toBe('');
  });

  test.each(['pending', 'engaged'])("the panel's blur leaves a %s drag from the preview's grab zone alone", async (phase) => {
    const resolveInfo = deferInfo();
    shellDown();
    if (phase === 'engaged') {
      resolveInfo();
      await flush();
      document.dispatchEvent(new MouseEvent('mousemove', { screenX: 520 }));
    }
    panel.dispatchEvent(new panel.Event('blur'));
    resolveInfo();
    await flush();
    document.dispatchEvent(new MouseEvent('mousemove', { screenX: 560 }));
    document.dispatchEvent(new MouseEvent('mouseup', { screenX: 560 }));
    await flush();
    expect(commits()).toEqual([560]);
  });

  test("the shell's blur leaves a drag from the panel's strip alone", async () => {
    pointer(strip, 'pointerdown');
    window.dispatchEvent(new Event('blur'));
    await flush();
    pointer(strip, 'pointermove', 560);
    pointer(strip, 'pointerup', 560, { buttons: 0 });
    await flush();
    expect(commits()).toEqual([560]);
  });

  test('a later press supersedes a released pending gesture, even if replies arrive reversed', async () => {
    const first = deferInfo();
    pointer(strip, 'pointerdown', 500);
    pointer(strip, 'pointerup', 550, { buttons: 0 });
    const second = deferInfo();
    pointer(strip, 'pointerdown', 550);
    pointer(strip, 'pointerup', 570, { buttons: 0 });
    second(600);
    await flush();
    first(500);
    await flush();
    expect(commits()).toEqual([620]);
  });

  test('shell-started drag keeps tracking when it crosses into the panel', async () => {
    shellDown(510);
    await flush();
    pointer(panel.document.body, 'pointermove', 470);
    pointer(panel.document.body, 'pointerup', 450, { buttons: 0 });
    await flush();
    expect(commits()).toEqual([440]);
  });

  test('outside-strip selection and secondary presses are not consumed or resized', async () => {
    const outside = panel.document.createElement('div');
    outside.textContent = 'selectable editor text';
    panel.document.body.appendChild(outside);
    const down = pointer(outside, 'pointerdown');
    const move = pointer(outside, 'pointermove', 560);
    const up = pointer(outside, 'pointerup', 560, { buttons: 0 });
    pointer(strip, 'pointerdown', 500, { button: 2, buttons: 2 });
    await flush();
    expect([down, move, up].every((e) => !e.defaultPrevented)).toBe(true);
    expect(capture).not.toHaveBeenCalled();
    expect(invoke.mock.calls.some(([cmd]) => cmd === 'get_divider_info')).toBe(false);
    expect(positions()).toEqual([]);
  });


  test('a queued panel press cannot start a drag after the shell hides the seam', async () => {
    divider.hideDivider();
    pointer(strip, 'pointerdown');
    await flush();
    expect(invoke.mock.calls.some(([cmd]) => cmd === 'get_divider_info')).toBe(false);
  });

  test('shell presses also retain early moves and release during delayed initialization', async () => {
    const resolveInfo = deferInfo();
    shellDown(500);
    document.dispatchEvent(new MouseEvent('mousemove', { screenX: 540, clientY: 100 }));
    document.dispatchEvent(new MouseEvent('mouseup'));
    resolveInfo();
    await flush();
    expect(commits()).toEqual([540]);
    expect(document.body.classList.contains('divider-dragging')).toBe(false);
  });

  test('hover enters and leaves through the shared edge painter', async () => {
    pointer(strip, 'pointerenter');
    await flush();
    expect(invoke.mock.calls.filter(([cmd]) => cmd === 'set_action_panel_edge').at(-1)?.[1].color).toBe('rgba(99,102,241,0.40)');
    pointer(strip, 'pointerleave');
    await flush();
    expect(invoke.mock.calls.filter(([cmd]) => cmd === 'set_action_panel_edge').at(-1)?.[1].color).toBe('rgba(128,128,128,0.3)');
  });

  test("crossing from the strip into the preview's grab zone keeps the edge lit", async () => {
    pointer(strip, 'pointerenter');
    await flush();
    const shell = document.getElementById('moss-webview-divider')!;
    vi.spyOn(shell, 'matches').mockImplementation((s: string) => s === ':hover');
    shell.dispatchEvent(new MouseEvent('mouseenter'));
    // The strip's leave reaches the shell through IPC, after the shell's own enter.
    pointer(strip, 'pointerleave');
    await flush();
    expect(invoke.mock.calls.filter(([cmd]) => cmd === 'set_action_panel_edge').at(-1)?.[1].color).toBe('rgba(99,102,241,0.40)');
  });

  test('a remote page with the strip off never calls IPC, even while dragging over it', async () => {
    (panel as any).__moss_divider_enabled(false);
    relay.mockImplementation(() => Promise.reject(new Error('remote origin has no IPC')));
    pointer(panel.document.body, 'pointermove', 470);
    pointer(panel.document.body, 'pointerup', 450, { buttons: 0 });
    pointer(strip, 'pointerenter');
    await flush();
    expect(relay).not.toHaveBeenCalled();
  });

  test('a click with sub-threshold jitter preserves the split without a resize', async () => {
    pointer(strip, 'pointerdown');
    pointer(strip, 'pointerup', 502, { buttons: 0 });
    await flush();
    expect(positions()).toEqual([]);
    expect(divider.getDividerPosition()).toBe(500);
  });

  test('capture cancellation settles an engaged drag without a snap and restores preview input', async () => {
    pointer(strip, 'pointerdown');
    await flush();
    pointer(strip, 'pointermove', 550);
    pointer(strip, 'lostpointercapture', 550);
    await flush();
    expect(commits()).toEqual([550]);
    expect(document.body.classList.contains('divider-dragging')).toBe(false);
    expect(document.getElementById('moss-preview-iframe')!.style.pointerEvents).toBe('');
  });

  test('a rejected authority read falls back without dropping the pending release', async () => {
    divider.updateDividerPosition(500);
    invoke.mockImplementation((cmd: string) => cmd === 'get_divider_info' ? Promise.reject(new Error('offline')) : Promise.resolve());
    pointer(strip, 'pointerdown');
    pointer(strip, 'pointerup', 520, { buttons: 0 });
    await flush();
    expect(commits()).toEqual([520]);
  });
});
