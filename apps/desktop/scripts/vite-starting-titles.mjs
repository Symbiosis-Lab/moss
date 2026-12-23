// index.html paints "Starting moss" before any script runs, so the title's
// translations are written into the page at serve and build time, from the one
// string table. Used by vite.config.js and the waiting-screen gate's server.
import { importBundled } from "./node-bundle.mjs";

const { UI_STRINGS } = await importBundled(
  'export { UI_STRINGS } from "@symbiosis-lab/moss-ui/ui/i18n/ui-strings";',
);

export function startingTitles() {
  return {
    name: "moss-starting-titles",
    transformIndexHtml(html) {
      const titles = Object.fromEntries(
        Object.entries(UI_STRINGS).map(([locale, strings]) => [locale, strings["preview.starting_title"]]),
      );
      return html.replace("/*moss:starting-titles*/ {}", JSON.stringify(titles));
    },
  };
}
