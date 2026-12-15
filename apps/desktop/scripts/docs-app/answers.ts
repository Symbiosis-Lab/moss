// What the docs app answers in place of the app, and what it refuses. A surface that reads data
// answers here with canned data; anything that would send, publish, sign in or open a dialog is
// refused here with its kind, so the note can say what the press needs. A command in neither
// list still refuses, as `in-app`.
// The released Booking's own settings page (its manifest's site_settings and translations).
import fixture from './booking-0.6.0.json';
import type { PluginConfigInfo } from '../../app/bindings';
import { answer, refuse, refuseNow, type RefusalKind } from '../../tests/render-gates/app/harness/tauri-stub/core';

export const REFUSED: Record<string, RefusalKind> = {
  deploy_site: 'publish',
  close_editor_panel: 'in-app',
  get_available_channels: 'in-app',
  install_builtin_channel: 'in-app',
  set_folder_trust: 'in-app',
  set_app_locale: 'in-app',
  // A control the app handles in its own page, which no IPC command answers.
  in_app_page: 'in-app',
  email_send_test: 'send',
  email_send_draft: 'send',
};

for (const [cmd, kind] of Object.entries(REFUSED)) refuse(cmd, kind);

// The email composer: a made-up site's newsletter list and a post's draft, in the page's language.
const lang = new URLSearchParams(location.search).get('lang') ?? 'en';
const DRAFT: Record<string, { subject: string; preview: string; body: string }> = {
  en: {
    subject: 'First frost',
    preview: 'The garden closed for the year this morning.',
    body: 'The garden closed for the year this morning. The last beans came in on Sunday, and the frost took the basil overnight.\n\nNext week I will write about the seeds I am keeping for spring.\n',
  },
  'zh-hans': {
    subject: '初霜',
    preview: '今早，园子今年的活儿结束了。',
    body: '今早，园子今年的活儿结束了。最后一批豆子周日收完，罗勒一夜之间被霜打了。\n\n下周我会写写留给春天的种子。\n',
  },
  'zh-hant': {
    subject: '初霜',
    preview: '今早，園子今年的活兒結束了。',
    body: '今早，園子今年的活兒結束了。最後一批豆子週日收完，羅勒一夜之間被霜打了。\n\n下週我會寫寫留給春天的種子。\n',
  },
};
const draft = DRAFT[lang] ?? DRAFT.en;
// 248 readers who confirmed, and a few the send leaves out on its own.
const SUBSCRIBERS = [
  ...Array.from({ length: 248 }, (_, i) => ({ email: `reader${i + 1}@example.com`, scope: '', status: 'confirmed', subscribedAt: '2026-03-01T00:00:00Z' })),
  { email: 'waiting@example.com', scope: '', status: 'pending', subscribedAt: '2026-11-30T00:00:00Z' },
  { email: 'left@example.com', scope: '', status: 'unsubscribed', subscribedAt: '2026-01-10T00:00:00Z' },
];
answer('get_article_email_defaults', () => ({ title: draft.subject, preview: draft.preview, site_email_local_part: 'fieldnotes', draft: false }));
answer('email_draft_get_or_seed', () => ({ ...draft, left_out: [] }));
answer('email_draft_save', () => null);
answer('email_list_subscribers', () => SUBSCRIBERS);
answer('email_site_langs', () => []);
answer('get_identity', () => ({ email: 'ada@example.com' }));
answer('get_publish_verdict', () => null);

/** Booking as the app lists it once installed: the manifest's own settings page, in the registry's
 *  words and its Chinese translations, as the release people install has them. */
function bookingConfig(): PluginConfigInfo {
  return {
    plugin_id: 'booking', plugin_name: fixture.plugin_name, settings: [], config_values: {}, declared_credentials: [],
    login_capable: false, runs_binaries: [], runs_any_binary: false, provider: [],
    contributions: ['blocks', 'public_data', 'site_settings'], site_settings: fixture.site_settings, translations: fixture.translations,
  } as unknown as PluginConfigInfo;
}

/** The Plugins page's settings: a folder that came with a plugin and was opened without it, and
 *  the catalog moss lists, which grows when Preview features is turned on in App Settings. Booking is listed either way. */
export function answerPluginSettings(onPreview: (on: boolean) => void): void {
  let preview = false;
  let bookingOn = false;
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
  // Booking is out of preview: the catalog lists it whether or not Preview features is on.
  const booking = row('booking', 'Booking', ['blocks', 'public_data', 'site_settings']);
  const config = () => ({ auto_update: 'notify', language: 'en', language_source: 'auto', experimental: { preview_features: preview }, send_reports: false });
  const listed = () => [...shipped, ...(preview ? previews : []), { ...booking, installed: bookingOn }];
  answer('get_available_channels', listed);
  // Booking is the one plugin this window installs: its page is the plugin's own manifest and a
  // folder with nothing offered yet, and every other install is refused.
  answer('install_plugin', (args) => {
    if (args.pluginId !== 'booking') refuseNow('install_plugin', 'in-app');
    bookingOn = true;
  });
  answer('get_installed_plugin_configs', () => (bookingOn ? [bookingConfig()] : []));
  answer('get_syndicator_plugins', () => []);
  answer('read_plugin_site_settings', () => ({}));
  answer('save_plugin_site_settings', () => null);
  answer('plugin_site_secret_status', () => ({ connected: false, host: null, read_at: null, error: null }));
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
  // A folder never asked whose only plugin is the one being added: the install is the answer.
  answer('get_folder_trust', () => ({ answer: null, plugins: [] }));
}

// The Analytics tab's visits: three months of invented page views, dated back from today so a
// period never comes up empty, the same on every load. Syncing finds nothing new.
const pick = <T>(rows: [T, number][], r: number): T => {
  let left = r * rows.reduce((sum, [, w]) => sum + w, 0);
  return (rows.find(([, w]) => (left -= w) < 0) ?? rows[0])[0];
};
const PATHS: [string, number][] = [['/', 9], ['/songs-of-experience/the-tyger/', 7], ['/songs-of-experience/', 4], ['/songs-of-experience/london/', 3], ['/songs-of-experience/the-sick-rose/', 2], ['/songs-of-experience/a-poison-tree/', 2]];
const COUNTRIES: [string, number][] = [['US', 30], ['GB', 18], ['DE', 9], ['CA', 8], ['FR', 6], ['AU', 6], ['JP', 5], ['TW', 4], ['BR', 4], ['IN', 4], ['NL', 3], ['SE', 2], ['MX', 2], ['ZA', 1], ['KR', 2]];
const REFERRERS: [string | null, number][] = [[null, 10], ['https://www.google.com/', 8], ['https://duckduckgo.com/', 3], ['https://mastodon.example.org/', 3], ['https://newsletter.example.com/', 2], ['https://en.wikipedia.org/', 2]];
const BROWSERS: [string, number][] = [['Safari', 9], ['Chrome', 11], ['Firefox', 4], ['Edge', 2]];
const SYSTEMS: [string, number][] = [['iOS', 8], ['macOS', 7], ['Windows', 7], ['Android', 5], ['Linux', 2]];
const SCREENS: [string, number][] = [['mobile', 13], ['desktop', 11], ['tablet', 3]];

answer('read_analytics_events', () => {
  let seed = 7;
  const random = () => ((seed = (seed * 16807) % 2147483647) - 1) / 2147483646;
  const day = 86400;
  const today = Math.floor(Date.now() / 1000 / day) * day;
  const rows: string[] = [];
  for (let d = 90; d >= 0; d--) {
    const visits = Math.round(14 + 8 * Math.sin(d / 5) + 10 * random() + (90 - d) / 8);
    for (let v = 0; v < visits; v++) {
      rows.push(JSON.stringify({
        id: rows.length + 1, ts: today - d * day + Math.floor(random() * day), path: pick(PATHS, random()),
        referrer: pick(REFERRERS, random()), country: pick(COUNTRIES, random()), browser: pick(BROWSERS, random()),
        os: pick(SYSTEMS, random()), screen: pick(SCREENS, random()), visitor: `v${d}-${Math.floor(v * 0.7)}`,
      }));
    }
  }
  return rows.join('\n');
});
answer('sync_analytics_events', () => 0);
