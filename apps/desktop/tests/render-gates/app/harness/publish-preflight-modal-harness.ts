/** Mounts the shipped preflight report with deliberately long occurrence text. */

import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { PublishPreflightModal, RemovedAddressModal } from '../../../../app/workflows/deploy/publish-preflight-modal';

const LONG_PATH = '文章/長篇資料夾名稱/需要在窄而短的桌面視窗中完整保留關閉按鈕/來源檔案名稱非常長而且沒有自然斷行的路徑.md';
const LONG_REFERENCE = '素材/' + '未解析的參考名稱'.repeat(12) + '.png';

const projection = {
  build_generation: 7,
  missing_references: Array.from({ length: 18 }, (_, index) => ({
  // The first path fits its row; the rest are cut short.
  source_path: index === 0 ? 'notes.md' : `${LONG_PATH}-${index + 1}`,
  reference: LONG_REFERENCE,
  source_span: { start_byte: index * 80, end_byte: index * 80 + 70, line: index + 1 },
  source_revision: `${index}`.repeat(64),
  })),
};

let current: { close(): void } | null = null;

function open(): void {
  current?.close();
  setLocale('zh-hant');
  const modal = new PublishPreflightModal({ projection, onOpenAtLine: () => {} });
  modal.open();
  current = modal;
}

/** One row of each cause, in the owner's locale, the way the gate opens it. */
function openRemoved(locale: 'zh-hans' | 'zh-hant' | 'de' | 'en' = 'zh-hans', count = 3, longDestination = false): void {
  current?.close();
  setLocale(locale);
  const to = longDestination
    ? '/' + 'writing/archive/a-very-long-new-address-with-many-segments/'.repeat(3)
    : '/blog/new-post/';
  const all = [
    { path: 'essay/index.html', address: '/essay/', cause: { kind: 'generated' as const } },
    { path: 'blog/old-post/index.html', address: '/blog/old-post/', cause: { kind: 'moved' as const, to } },
    { path: 'notes.html', address: '/notes.html', cause: { kind: 'still_in_folder' as const, source: 'notes.md' } },
  ];
  current = openReport(all.slice(0, count));
}

/** A members-only page that would be served to everyone, beside a lost page. */
function openOpened(): void {
  current?.close();
  setLocale('en');
  const removals = [
    { path: 'essay/index.html', address: '/essay/', cause: { kind: 'generated' as const } },
    { path: 'letters/index.html', address: '/letters/', cause: { kind: 'opened' as const } },
  ];
  current = openReport(removals);
}

function openReport(removals: ConstructorParameters<typeof RemovedAddressModal>[0]['removals']): RemovedAddressModal {
  const modal = new RemovedAddressModal({ removals, host: 'www.example.com', onAccept: async () => true });
  modal.open();
  return modal;
}

(window as unknown as { publishPreflightHarness: { open: typeof open; openRemoved: typeof openRemoved; openOpened: typeof openOpened } })
  .publishPreflightHarness = { open, openRemoved, openOpened };
