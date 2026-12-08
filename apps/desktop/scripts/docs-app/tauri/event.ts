// `@tauri-apps/api/event`: no native side sends anything here.
export type UnlistenFn = () => void;
export async function listen(): Promise<UnlistenFn> {
  return () => {};
}
export const once = listen;
export async function emit(): Promise<void> {}
export async function emitTo(): Promise<void> {}
