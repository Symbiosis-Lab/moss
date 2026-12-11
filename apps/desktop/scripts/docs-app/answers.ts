// What the docs app answers in place of the app, and what it refuses. A surface that reads data
// answers here with canned data; anything that would send, publish, sign in or open a dialog is
// refused here with its kind, so the note can say what the press needs. A command in neither
// list still refuses, as `in-app`.
import { answer, refuse, type RefusalKind } from '../../tests/render-gates/app/harness/tauri-stub/core';

export const REFUSED: Record<string, RefusalKind> = {
  deploy_site: 'publish',
  close_editor_panel: 'in-app',
  get_available_channels: 'in-app',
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
