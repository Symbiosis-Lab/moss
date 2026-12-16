/**
 * Harness for the main shell's own Windows caption.
 *
 * Mounts the SHIPPED `.moss-titlebar` block lifted out of index.html and
 * wires it with the SHIPPED `wireMainShellCaptionButtons`
 * (node_modules/@symbiosis-lab/moss-ui/src/ui/utils/fullscreen-class.ts) — the same module app.ts calls at boot.
 * Nothing here hand-builds a caption row or its click/hover behaviour; a
 * button that stops rendering, or a wiring change that stops answering
 * SnapOverlayClick, fails in the spec.
 *
 * The Tauri IPC boundary is stubbed by the spec's esbuild plugin
 * (`@tauri-apps/api/event` → tauri-stub/event.ts, `@tauri-apps/api/window` →
 * tauri-stub/window.ts). `__TAURI__.core` is set below so `inTauri()`
 * (platform/in-tauri.ts) reports true — this caption never appears outside
 * the desktop shell's Windows/Windows-browser-carrier case, and the
 * click/toggle seam functions (platform/window.ts) no-op silently otherwise.
 */
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import * as currentWindow from '../../../../app/platform/window';
import { listen } from '../../../../app/platform/listen';
import { wireMainShellCaptionButtons, MAXIMIZE_HOVER_CLASS } from '@symbiosis-lab/moss-ui/ui/utils/fullscreen-class';
import { reserveTitleChips } from '@symbiosis-lab/moss-ui/ui/components/title-chips';
import { __fireTauriEvent } from './tauri-stub/event';
import type { MossWindowStub } from './tauri-stub/window';

declare const __TITLEBAR_HTML__: string;
declare const __RAIL_HTML__: string;

(globalThis as unknown as { __TAURI__: { core: unknown } }).__TAURI__ = { core: {} };

// The two members of the desktop host this caption reads, over the stubbed
// Tauri modules: the native window, and the engine events the snap overlay sends.
host.window = currentWindow;
host.engine = {
  call: () => Promise.reject(new Error('no engine in this harness')),
  on: (name, handler) => listen(name, (e) => handler(e.payload as never)),
};

const app = document.createElement('div');
app.className = 'moss-app';
app.insertAdjacentHTML('afterbegin', __TITLEBAR_HTML__);
app.insertAdjacentHTML('beforeend', __RAIL_HTML__);
document.body.appendChild(app);
reserveTitleChips();

/** `moss-event`: MOSS_EVENT_CHANNEL in ../../crates/moss-desktop/src/events.rs — the one
 *  channel every `onMossEvent` subscription listens on. */
const MOSS_EVENT_CHANNEL = 'moss-event';

interface HarnessApi {
  /** Replay the overlay's forwarded hover event, the way
   *  platform/windows.rs's `set_hovering` actually emits it. */
  fireSnapOverlayHover(hovering: boolean): void;
  /** Replay the overlay's forwarded click event (`WM_NCLBUTTONUP`). */
  fireSnapOverlayClick(): void;
  /** Replay the native Resized handler's own FullscreenChanged emit (lib.rs) —
   *  the backstop that refreshes the maximize glyph after an OS-driven
   *  maximize/restore (double-click, Win+Up, drag-to-top, Snap Layouts) that
   *  never goes through toggleMaximize(). */
  fireFullscreenChanged(): void;
  /** The class name fullscreen-class.ts toggles on hover — read rather than
   *  restated, so a rename can't silently desync the spec from the module. */
  hoverClass: string;
  /** Direct access to the window-control call counts, for the click-wiring
   *  assertions that don't go through a synthetic MossEvent. */
  windowStub: MossWindowStub;
}
(window as unknown as { __mainShellCaption: HarnessApi }).__mainShellCaption = {
  fireSnapOverlayHover: (hovering: boolean) =>
    __fireTauriEvent(MOSS_EVENT_CHANNEL, { kind: 'SnapOverlayHover', payload: { hovering } }),
  fireSnapOverlayClick: () => __fireTauriEvent(MOSS_EVENT_CHANNEL, { kind: 'SnapOverlayClick' }),
  fireFullscreenChanged: () =>
    __fireTauriEvent(MOSS_EVENT_CHANNEL, { kind: 'FullscreenChanged', payload: { is_fullscreen: false } }),
  hoverClass: MAXIMIZE_HOVER_CLASS,
  windowStub: (globalThis as unknown as { __mossWindowStub: MossWindowStub }).__mossWindowStub,
};

void wireMainShellCaptionButtons().then(() => {
  document.body.setAttribute('data-mounted', 'yes');
});
