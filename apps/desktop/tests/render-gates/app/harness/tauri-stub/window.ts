/**
 * Stub for `@tauri-apps/api/window` — `platform/window.ts`'s only
 * `@tauri-apps/api/window` import (`getCurrentWindow`). Call counts and the
 * driveable `isMaximized`/`isFocused`/`isFullscreen` state live on
 * `window.__mossWindowStub` so a render-gate spec can assert on the wiring
 * without a real Tauri window — the desktop caption's own `toggleMaximize()`
 * etc. never runs in a browser page.
 */
export interface MossWindowStub {
  calls: { minimize: number; close: number; toggleMaximize: number };
  maximized: boolean;
  focused: boolean;
  fullscreen: boolean;
}

const stub: MossWindowStub = {
  calls: { minimize: 0, close: 0, toggleMaximize: 0 },
  maximized: false,
  focused: true,
  fullscreen: false,
};
(globalThis as unknown as { __mossWindowStub: MossWindowStub }).__mossWindowStub = stub;

export function getCurrentWindow() {
  return {
    minimize: async (): Promise<void> => {
      stub.calls.minimize++;
    },
    close: async (): Promise<void> => {
      stub.calls.close++;
    },
    toggleMaximize: async (): Promise<void> => {
      stub.calls.toggleMaximize++;
      stub.maximized = !stub.maximized;
    },
    isMaximized: async (): Promise<boolean> => stub.maximized,
    isFocused: async (): Promise<boolean> => stub.focused,
    isFullscreen: async (): Promise<boolean> => stub.fullscreen,
  };
}
