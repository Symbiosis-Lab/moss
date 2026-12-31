/**
 * Says to the page around the demo that a press needs the app. The docs window shows the note
 * beside the pressed control; on a page of its own the demo has nobody to tell.
 */
/** What a refused command would have done in the app, so the page can say what it needs. */
export const REFUSAL_KINDS = ['in-app', 'publish', 'send', 'sign-in', 'dialog', 'open-external'] as const;
export type RefusalKind = (typeof REFUSAL_KINDS)[number];

export function refuse(cmd: string, kind: RefusalKind): void {
  if (typeof window !== 'undefined' && window.parent !== window) window.parent.postMessage({ mossRefusal: { cmd, kind } }, location.origin);
}
