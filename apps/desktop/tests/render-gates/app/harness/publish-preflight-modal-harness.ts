/** Mounts the shipped preflight report with deliberately long occurrence text. */

import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { PublishPreflightModal, RemovedAddressModal, UnlinkedFoldersModal } from '../../../../app/workflows/deploy/publish-preflight-modal';
import type { PendingRemoval, PendingRemovals, UnlinkedFolder } from '../../../../app/platform/fs';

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
  current = openReport({ removals: all.slice(0, count), redirects: [] });
}

/** A members-only page that would be served to everyone, beside a lost page. */
function openOpened(): void {
  current?.close();
  setLocale('en');
  const removals = [
    { path: 'essay/index.html', address: '/essay/', cause: { kind: 'generated' as const } },
    { path: 'letters/index.html', address: '/letters/', cause: { kind: 'opened' as const } },
  ];
  current = openReport({ removals, redirects: [] });
}

/** A moved page, or a folder of them, with its proposed redirect; the spec
 *  answers the Redirect press itself with `answerRedirect`. */
function openRedirect(folder: boolean, withLost: boolean): void {
  current?.close();
  setLocale('en');
  const to = folder ? '/writing/' : '/blog/new-post/';
  const moved: PendingRemoval[] = (folder ? ['blog/one/', 'blog/two/', 'blog/three/'] : ['blog/old-post/']).map((address) => ({
    path: `${address}index.html`,
    address: `/${address}`,
    cause: { kind: 'moved' as const, to: folder ? address.replace('blog/', '/writing/') : to },
  }));
  const lost: PendingRemoval[] = withLost ? [{ path: 'essay/index.html', address: '/essay/', cause: { kind: 'generated' as const } }] : [];
  const redirects = [{ from: folder ? '/blog/' : '/blog/old-post/', to, paths: moved.map((m) => m.path) }];
  current = openReport({ removals: [...lost, ...moved], redirects }, () =>
    new Promise<PendingRemovals | null>((resolve) => { pendingAnswer = () => resolve({ removals: lost, redirects: [] }); }));
}

let pendingAnswer: (() => void) | null = null;
function answerRedirect(): void {
  pendingAnswer?.();
  pendingAnswer = null;
}

/** How many times the modal carried on with the publish. */
let continued = 0;

function openReport(pending: PendingRemovals, onRedirect = async (): Promise<PendingRemovals | null> => null): RemovedAddressModal {
  const modal = new RemovedAddressModal({ pending, host: 'www.example.com', onRedirect, onCleared: () => { continued += 1; }, onAccept: async () => true });
  modal.open();
  return modal;
}

/** Folders whose pages lost their previous/next links: one nested in a linked
 *  folder, the others plain. */
function openUnlinked(locale: 'zh-hans' | 'zh-hant' | 'de' | 'en', count: number): void {
  current?.close();
  setLocale(locale);
  const folders: UnlinkedFolder[] = [
    { folder: 'Essays/Letters from the north', home: 'Essays/Letters from the north/index.md', step_in: 'Essays' },
    { folder: '文章', home: '文章/index.md', step_in: null },
    { folder: 'Notes', home: 'Notes/index.md', step_in: null },
    ...Array.from({ length: 6 }, (_, i) => ({ folder: `Shelf ${i + 1}`, home: `Shelf ${i + 1}/index.md`, step_in: null })),
  ];
  const modal = new UnlinkedFoldersModal({ folders: folders.slice(0, count), onAnswer: async (home) => folders.slice(0, count).filter((f) => f.home !== home), onPublish: () => { continued += 1; } });
  modal.open();
  current = modal;
}

(window as unknown as { publishPreflightHarness: Record<string, unknown> })
  .publishPreflightHarness = { open, openRemoved, openUnlinked, openOpened, openRedirect, answerRedirect, continued: () => continued };
