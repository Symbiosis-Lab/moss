// What the docs app answers in place of the app, and what it refuses. A surface that reads data
// answers here with canned data; anything that would send, publish, sign in or open a dialog is
// refused here with its kind, so the note can say what the press needs. A command in neither
// list still refuses, as `in-app`.
import { type RefusalKind } from '../../../../packages/moss-ui/src/demo/refuse';
import { answer, refuse } from '../../tests/render-gates/app/harness/tauri-stub/core';

export const REFUSED: Record<string, RefusalKind> = {
  deploy_site: 'publish',
  close_editor_panel: 'in-app',
  get_available_channels: 'in-app',
  // A control the app handles in its own page, which no IPC command answers.
  in_app_page: 'in-app',
};

for (const [cmd, kind] of Object.entries(REFUSED)) refuse(cmd, kind);

answer('get_identity', () => ({ email: 'ada@example.com' }));
answer('get_publish_verdict', () => null);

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
