/**
 * Loads the editor and unloads it again, before any test starts. The first load
 * is slow on a busy machine; later ones reuse its work. Await it at the top
 * level of a test file that boots `editor-main`, so no test's limit includes it.
 */
export async function loadEditorOnce(): Promise<void> {
  await import('../../editor/editor-main');
  // Its document listeners would answer the tests' keys a second time.
  window.dispatchEvent(new Event('beforeunload'));
}
