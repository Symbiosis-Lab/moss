// What the docs app answers in place of the app, and what it refuses. A surface that reads data
// answers here with canned data; anything that would send, publish, sign in or open a dialog is
// refused here with its kind, so the note can say what the press needs. A command in neither
// list still refuses, as `in-app`.
import { answer, refuse, type RefusalKind } from '../../tests/render-gates/app/harness/tauri-stub/core';

export const REFUSED: Record<string, RefusalKind> = {
  deploy_site: 'publish',
  close_editor_panel: 'in-app',
  get_available_channels: 'in-app',
  install_plugin: 'in-app',
  install_builtin_channel: 'in-app',
  set_folder_trust: 'in-app',
  set_app_locale: 'in-app',
  // A control the app handles in its own page, which no IPC command answers.
  in_app_page: 'in-app',
};

for (const [cmd, kind] of Object.entries(REFUSED)) refuse(cmd, kind);

/** The Plugins page's settings: a folder that came with a plugin and was opened without it, and
 *  the catalog moss lists, which grows when Preview features is turned on in App Settings. */
export function answerPluginSettings(onPreview: (on: boolean) => void): void {
  let preview = false;
  const row = (id: string, display_name: string, contributions: string[]) => ({
    id, display_name, version: '1.0.0', description: '', icon_url: null, capabilities: [],
    contributions, installed: false, source: 'plugin', origin: 'registry',
  });
  const shipped = [{ ...row('email', 'Email', ['channel']), installed: true, source: 'builtin', origin: undefined }];
  const previews = [
    row('mastodon', 'Mastodon', ['channel']),
    row('bluesky', 'Bluesky', ['channel']),
    row('xcom', 'X', ['channel']),
    row('matters', 'Matters', ['channel']),
    row('github', 'GitHub Pages', ['deploy_target']),
    row('ipfs', 'IPFS', ['deploy_target']),
    row('onionpress', 'OnionPress', ['deploy_target']),
    row('pdf-ocr', 'PDF OCR', ['derivations']),
  ];
  const config = () => ({ auto_update: 'notify', language: 'en', language_source: 'auto', experimental: { preview_features: preview }, send_reports: false });
  answer('get_available_channels', () => (preview ? [...shipped, ...previews] : shipped));
  // No plugin here carries its own icon, so each tile shows its letter, as in the app.
  answer('get_channel_icon', () => { throw 'no icon'; });
  answer('get_app_config', config);
  answer('set_app_config', (args) => {
    preview = (args.config as { experimental?: { preview_features?: boolean } }).experimental?.preview_features === true;
    onPreview(preview);
  });
  answer('get_terminal_path', () => null);
  answer('update_line', () => null);
  answer('about_section', () => null);
  answer('get_folder_trust', () => ({ answer: false, plugins: [{ id: 'field-index', display_name: 'Field Index', deploys: false, waiting: true }] }));
}
