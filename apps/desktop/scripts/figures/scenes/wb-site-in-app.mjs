// The William Blake site inside the real moss window: glass titlebar, URL
// readout, control panel — moss's own chrome, recorded from moss's own shell —
// while the site descends Illuminated Books → Songs of Experience → The Tyger.
//
// This is the composition that EXISTS on Linux (editor closed). The
// editor-beside-preview scene must be authored on macOS — see capture-scene.mjs
// header — and will be a sibling file to this one.
//
// Two layers move in step here:
//   stage  — the shell webview ("preview" label), recorded over the bridge.
//            Its #moss-preview-iframe is cross-origin, so the site inside it
//            records as an empty box…
//   site   — …which is why the site is recorded out of process: a Playwright
//            page on the same preview server, viewport-matched to the iframe's
//            rect, navigated in the same beat that navigates the real iframe.
//
// Driving the REAL iframe too (not just the Playwright copy) is what makes the
// chrome live: moss's NavigationManager sees the navigation and updates the
// titlebar URL readout, exactly as it would for a user.

const PORT = process.env.MOSS_PREVIEW_PORT ?? '8090';
const site = (path) => `http://localhost:${PORT}${path}`;

const goto = (path) => async ({ js, pages }) => {
  await Promise.all([
    js(`(function(){var f=document.querySelector('#moss-preview-iframe'); if(f) f.src=${JSON.stringify(site(path))};})()`, 'preview'),
    pages.site.goto(site(path)),
  ]);
};

export default {
  name: 'wb-site-in-app',

  stage: {
    window: 'preview', // moss's label for the SHELL webview (yes, really)
    hide: [],          // the chrome is the subject — nothing to earn hiding here
  },

  overlays: [
    {
      pane: 'site',
      url: site('/'),
      ready: 'body',
      placeAt: 'iframe', // stand in for the shell's #moss-preview-iframe rect
      label: 'published site',
    },
  ],

  // Shell elements that paint OVER the site in the real window, replayed as the
  // top layer by emitScene.
  chromeAbove: ['#moss-titlebar', '#moss-panel', '#moss-panel-shadow'],

  beats: [
    { label: 'home', hold: 1600, run: async () => {} },
    { label: 'Illuminated Books', hold: 1800, run: goto('/illuminated-books/') },
    { label: 'Songs of Experience', hold: 1800, run: goto('/illuminated-books/songs-of-experience/') },
    { label: 'The Tyger', hold: 2400, run: goto('/illuminated-books/songs-of-experience/the-tyger/') },
  ],

  inlineImages: false,

  // Externalise the site's asset URLs to paths served beside the figure, and
  // point the (covered, but still loading) shell iframe at nothing rather than
  // at a port that died with the capture session.
  rewrite: (s) =>
    s
      .split(`http://localhost:${PORT}/?__moss_shell=1`).join('about:blank')
      .split(`http://localhost:${PORT}/`).join('./'),

  maxGapMs: 700,
};
