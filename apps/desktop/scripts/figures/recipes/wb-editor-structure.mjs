// The editor half of the "your folders are your site" figure: the same
// William Blake pages opened in the editor, in the same order the site figure
// navigates them. Composed beside wb-site-structure — see README.
//
// Driven with the `open_editor` Tauri command rather than DOM clicks:
// invoke_tauri goes through Rust and returns values on every platform, whereas
// execute_js is write-only on Linux.


const SITE = process.env.WB_SITE;
if (!SITE) throw new Error('set WB_SITE to the William Blake site folder');
const open = (rel) => ({ js, invoke }) =>
  invoke('open_editor', { sourcePath: `${SITE}/${rel}`, isRoot: false, dirPath: null, dirName: null });

export default {
  name: 'wb-editor-structure',
  window: 'action-panel',

  // The bottom insert bar is a different lesson and adds width this figure does
  // not need — the subject here is structure. The breadcrumb STAYS: it is the
  // structure.
  hide: [['.insert-bar', 'block toolbar is a separate lesson; this figure is about structure']],

  beats: [
    { label: 'Illuminated Books', hold: 1600, run: open('Illuminated Books/Illuminated Books.md') },
    { label: 'Songs of Experience', hold: 1600, run: open('Illuminated Books/Songs of Experience/Songs of Experience.md') },
    { label: 'The Tyger', hold: 2000, run: open('Illuminated Books/Songs of Experience/The Tyger.md') },
  ],

  inlineImages: false,

  // The editor serves media over a custom Tauri protocol that exists only inside
  // the running webview. The scheme name is platform-dependent — macOS gets
  // `asset://localhost/...`, Linux/Windows a per-app prefixed variant like
  // `moss-source://localhost/...` — so match the family, not one spelling.
  //
  // The BUILT site has the same files under the slugified
  // `assets/<source-folder>/<file>`, and the composed figure already ships that
  // tree beside it (README, "Assets"). So point one at the other rather than
  // base64-inlining 90 MB of plates.
  rewrite: (s) =>
    s.replace(
      /[a-z-]*source:\\?\/\\?\/localhost\/assets\/([^"\\]+?)\/([^"\\/]+?)(?=["\\])/g,
      (_m, dir, file) => `./assets/${decodeURIComponent(dir).toLowerCase().replace(/\s+/g, '-')}/${file}`
    ),

  maxGapMs: 700,
};
