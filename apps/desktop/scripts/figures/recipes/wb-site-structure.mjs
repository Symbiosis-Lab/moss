// The site half of the "your folders are your site" figure: navigating the
// published William Blake site down through its structure.
//
// Served by the running app's preview server. Start the app first:
//   ./scripts/moss-claude.sh /path/to/william-blake
// then read preview_port out of the state file it prints.

const PORT = process.env.MOSS_PREVIEW_PORT ?? '8090';

export default {
  name: 'wb-site-structure',
  url: `http://localhost:${PORT}/`,
  ready: 'body',

  // Portrait-ish: a site page is tall, and the figure sits beside the editor
  // pane in the composed figure.
  viewport: { width: 900, height: 620 },

  beats: [
    { label: 'site home', hold: 1300, run: () => {} },
    {
      label: 'into Illuminated Books',
      hold: 1500,
      run: (page) => page.goto(`http://localhost:${PORT}/illuminated-books/`),
    },
    {
      label: 'into Songs of Experience',
      hold: 1500,
      run: (page) => page.goto(`http://localhost:${PORT}/illuminated-books/songs-of-experience/`),
    },
    {
      label: 'The Tyger',
      hold: 1800,
      run: (page) =>
        page.goto(`http://localhost:${PORT}/illuminated-books/songs-of-experience/the-tyger/`),
    },
  ],

  // Images stay as URLs, not base64: the plates are the bulk of this site.
  inlineImages: false,
  // The capture origin is a throwaway port. Point assets at the docs site copy.
  rewriteOrigin: { from: `http://localhost:${PORT}/`, to: './' },

  maxGapMs: 700,
};
