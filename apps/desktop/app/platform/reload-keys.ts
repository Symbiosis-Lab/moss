import { emit } from './listen';

/** Cmd/Ctrl+R (Shift too) or F5: the keys a webview reloads its own page on. */
export function isReloadKey(e: KeyboardEvent): boolean {
  if (e.key === 'F5') return true;
  return (e.metaKey || e.ctrlKey) && !e.altKey && (e.key === 'r' || e.key === 'R');
}

/**
 * In a moss webview other than the shell, a reload key reloads the preview.
 * Uncaught, WebView2 reloads the webview the key landed in (its browser keys
 * are on by default and Tauri offers no switch), which in the editor drops
 * unsaved typing. Capture phase, so no handler inside the page can swallow it.
 */
export function forwardReloadKeys(): void {
  document.addEventListener('keydown', (e) => {
    if (!isReloadKey(e)) return;
    e.preventDefault();
    void emit('refresh-preview');
  }, { capture: true });
}
