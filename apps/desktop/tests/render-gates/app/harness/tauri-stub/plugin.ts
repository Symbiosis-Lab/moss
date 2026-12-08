/** Stub for the Tauri plugins the settings form's module graph reaches
 *  (`plugin-log`'s five levels, `plugin-opener`'s `openUrl`). Neither draws. */
export const error = (): void => {};
export const info = (): void => {};
export const warn = (): void => {};
export const debug = (): void => {};
export const trace = (): void => {};
export const openUrl = async (): Promise<void> => {};
