// Mock for @tauri-apps/api/event used in test harness
export const listen = (window as any).__mockListen || (async () => () => {});
export const emit = (window as any).__mockEmit || (async () => {});
export const once = (window as any).__mockOnce || (async () => () => {});
export const emitTo = (window as any).__mockEmitTo || (async () => {});
