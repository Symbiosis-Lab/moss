// The Tauri plugins the shell's modules import: logging goes to the console, nothing opens.
export const trace = async (m: string): Promise<void> => console.debug(m);
export const debug = trace;
export const info = trace;
export const warn = async (m: string): Promise<void> => console.warn(m);
export const error = async (m: string): Promise<void> => console.error(m);
export const attachConsole = async (): Promise<() => void> => () => {};
export const openUrl = async (): Promise<void> => {};
export const openPath = openUrl;
export const revealItemInDir = openUrl;
