// What the docs app answers in place of the app, and what it refuses. A surface that reads data
// answers here with canned data; anything that would send, publish, sign in or open a dialog is
// refused here with its kind, so the note can say what the press needs. A command in neither
// list still refuses, as `in-app`.
import { refuse, type RefusalKind } from '../../tests/render-gates/app/harness/tauri-stub/core';

export const REFUSED: Record<string, RefusalKind> = {
  deploy_site: 'publish',
  close_editor_panel: 'in-app',
  get_available_channels: 'in-app',
  // A control the app handles in its own page, which no IPC command answers.
  in_app_page: 'in-app',
};

for (const [cmd, kind] of Object.entries(REFUSED)) refuse(cmd, kind);
