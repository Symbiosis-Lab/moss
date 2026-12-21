// The email composer for the docs: the app's own composer, mounted where the editor's webview
// mounts it, over the canned list and draft in answers.ts. Send test and Send now are refused as
// sends, and the note beside the button says what they need.
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import './answers';
import { noteRefusals } from './refusal';
import { mountComposer } from '../../app/editor/email-composer-surface';
import { fillHost, type UiHost } from '@symbiosis-lab/moss-ui/ui/host';
import { invoke } from '../../tests/render-gates/app/harness/tauri-stub/core';

const lang = new URLSearchParams(location.search).get('lang') ?? 'en';
setLocale(lang as AppLocale);
noteRefusals(lang);
// The engine's calls go to the stub; no engine event ever arrives on a docs page.
fillHost({ engine: { call: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args), on: async () => () => {} } } as unknown as UiHost);

const slot = document.getElementById('moss-editor-cm') as HTMLElement;
mountComposer(slot, { projectRoot: '/fieldnotes', articleId: 'posts/first-frost.md', deployedUrl: 'https://fieldnotes.example.com/posts/first-frost/' })
  .then(() => { document.documentElement.dataset.ready = '1'; });
