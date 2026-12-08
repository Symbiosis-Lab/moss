// Mock for @tauri-apps/api/webview used in the editor test harness.
//
// editor-main.ts's init() calls getCurrentWebview().onDragDropEvent(...) to
// wire Finder → moss drag-and-drop. Without a Tauri runtime the real
// getCurrentWebview() throws ("Cannot read properties of undefined (reading
// 'metadata')"), which aborts init() BEFORE the editor ever mounts — breaking
// every harness-driven e2e test. This stand-in lets init() complete so the
// real CmEditor mounts under the harness, and keeps the handlers so a page
// script can play a Finder drag through `window.__mossDragDrop(payload)`.
type Handler = (event: { payload: unknown }) => void;
const handlers = new Set<Handler>();
(globalThis as { __mossDragDrop?: (payload: unknown) => void }).__mossDragDrop = (payload) => {
  for (const h of handlers) h({ payload });
};

export function getCurrentWebview(): {
  onDragDropEvent: (handler: Handler) => Promise<() => void>;
} {
  return {
    onDragDropEvent: async (handler: Handler) => {
      handlers.add(handler);
      return () => void handlers.delete(handler);
    },
  };
}
