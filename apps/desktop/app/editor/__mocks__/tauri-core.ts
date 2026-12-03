// Mock for @tauri-apps/api/core used in test harness. Visual regression
// captures the escape-button click via a global window-level hook so the
// Playwright spec can assert dispatch without needing a real Tauri runtime.
//
// We export Channel + convertFileSrc as no-op stand-ins so other modules
// in the frontend tree (file-viewer.ts, platform/build.ts)
// that import @tauri-apps/api/core can still resolve at vite-dev-server
// startup, even though the harness HTML doesn't actively load them.
export const invoke = async (cmd: string, args?: unknown): Promise<void> => {
  const hook = (window as unknown as { __t6InvokeSpy?: (c: string, a: unknown) => void })
    .__t6InvokeSpy;
  if (hook) hook(cmd, args);
};

export class Channel<T = unknown> {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  onmessage?: (_msg: T) => void;
}

export const convertFileSrc = (path: string, _protocol?: string): string => path;

/**
 * Stand-in for `@tauri-apps/api/core` `Resource`. Some tauri plugins
 * (`plugin-fs`) import it transitively when the harness imports editor
 * modules that touch the file viewer.
 * The harness never instantiates them; the symbol just needs to exist
 * so esbuild's bundler resolves the named import at startup.
 */
export class Resource {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  constructor(_rid?: number) {}
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  async close(): Promise<void> {}
}
