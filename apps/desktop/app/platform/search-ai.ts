/**
 * Platform seam for the Search & AI settings tab's two commands: what the
 * build will publish for the site's search and AI switches, and saving them.
 */

import { commands } from '../bindings';

export type { AiSettingsView } from '../bindings';

export const searchAiCommands = {
  getAiSettings: commands.getAiSettings,
  saveAiSettings: commands.saveAiSettings,
};
