/** Stub for the Tauri plugins a shipped surface's module graph reaches in a browser page
 *  (`plugin-log`'s levels, `plugin-opener`). Nothing opens; the log levels answer a
 *  promise, as the plugin does, because a caller may chain on one. */
const nothing = async (): Promise<void> => {};
export { nothing as error, nothing as info, nothing as warn, nothing as debug, nothing as trace };
export { nothing as openUrl, nothing as openPath, nothing as revealItemInDir };
export const attachConsole = async (): Promise<() => void> => () => {};
