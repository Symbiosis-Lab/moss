// Reports the main webview's
// visibility to the backend's process-global cadence state, so the sweep and
// the watcher's reconcile timer slow down, and rebuilds wait, while nobody is
// looking at the preview (a browser watching it counts as looking too).
//
// Shape follows the two existing `document.hidden`/`visibilitychange`
// precedents in this codebase — `settings/sections/deployment.ts`'s
// `bindVisibilityListener` and `settings/sections/background-poller.ts`'s
// `BackgroundPoller` — bind once, translate `document.hidden` into a call.
// Registered once for the app's whole life from `app.ts`'s bootstrap, with
// no teardown: unlike those section-scoped listeners, this one has no
// narrower lifetime to unbind at.
//
// Takes the command as a parameter rather than importing `commands` itself:
// `app.ts` already imports `bindings.ts` (interim-bindings-tauri-importers'
// baseline), so passing `commands.setWatchCadence` in from there adds no new
// direct import of it here, and this module calls no Tauri primitive of its
// own either — it stays testable with a plain mock function, no module
// mocking needed.

export function bindCadenceListener(report: (cadence: 'live' | 'background') => unknown): void {
  // Report once at bind time too — an app that loads already hidden (tray
  // start, or a show-after-paint ordering) would otherwise stay stuck at
  // the backend's Live default until the first later transition.
  report(document.hidden ? 'background' : 'live');
  document.addEventListener('visibilitychange', () => {
    report(document.hidden ? 'background' : 'live');
  });
}
