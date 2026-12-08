/** Runs a Tauri command from the current webview, as moss's own buttons do. */
export async function invokeInPage(cmd: string, args: object = {}): Promise<void> {
  const error = await browser.executeAsync((c: string, a: object, done: (e: string | null) => void) => {
    const win = window as any;
    // Which global carries `invoke` depends on withGlobalTauri and the bundled API version.
    const invoke = win.__TAURI__?.core?.invoke ?? win.__TAURI__?.invoke ?? win.__TAURI_INTERNALS__?.invoke;
    if (!invoke) return done('No Tauri invoke function available');
    invoke(c, a).then(() => done(null), (e: unknown) => done(String(e)));
  }, cmd, args);
  if (error) throw new Error(`${cmd}: ${error}`);
}
