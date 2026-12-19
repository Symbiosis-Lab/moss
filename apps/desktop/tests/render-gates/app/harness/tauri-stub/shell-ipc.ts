/**
 * Stub for the Tauri modules only the whole shell (`app/main.ts`)
 * imports, beside `event.ts` and `window.ts`, for a gate that
 * boots the shell itself.
 * The spec drives it through `window.__shell`: `answers[command]` is what a
 * command returns (a value, or a function of its arguments), `calls` is every
 * command made, and `fire(name, payload)` delivers an event to its listeners.
 */
import { __fireTauriEvent, emit, listen } from './event';

type Answer = unknown | ((args: Record<string, unknown>) => unknown);
export interface ShellIpc {
  answers: Record<string, Answer>;
  calls: { cmd: string; args: unknown }[];
  /** Toasts waiting for the shell's next `take_pending_toasts`. */
  toasts: unknown[];
  fire(name: string, payload: unknown): void;
}

const shell: ShellIpc = { answers: {}, calls: [], toasts: [], fire: __fireTauriEvent };
(globalThis as unknown as { __shell: ShellIpc }).__shell = shell;

// @tauri-apps/api/core
export async function invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
  shell.calls.push({ cmd, args });
  const answer = shell.answers[cmd];
  return typeof answer === 'function' ? (answer as (a: Record<string, unknown>) => unknown)(args) : answer;
}
export class Channel { onmessage: unknown = null; }
export const convertFileSrc = (path: string): string => path;

// @tauri-apps/api/webview, @tauri-apps/api/webviewWindow
const webview = { label: 'preview', listen, emit, setFocus: async () => {}, onDragDropEvent: async () => () => {} };
export const getCurrentWebview = () => webview;
export const getCurrentWebviewWindow = () => webview;

// @tauri-apps/plugin-log, -opener, -dialog, -fs: none of them draws. The log
// levels answer a promise here, as the plugin does: the shell chains on it.
const nothing = async (): Promise<void> => {};
export { nothing as error, nothing as warn, nothing as info, nothing as debug, nothing as trace, nothing as openUrl, nothing as message };
export const open = async (): Promise<null> => null;
export const save = async (): Promise<null> => null;
export const ask = async (): Promise<boolean> => false;
export const confirm = async (): Promise<boolean> => false;
export const stat = async () => ({ isFile: false, isDirectory: false });
