/**
 * Create a page or a folder for the page the person is on: the one function
 * behind the insert menu's page and folder rows and the missing-link fix.
 *
 * The engine owns where it goes (the page's folder when the page is that
 * folder's own page, else the page first becomes a folder); this only names
 * the new entry through the create flow's naming, runs the engine's one
 * command inside the tree's lifecycle when the open page moves, and names a
 * move in a toast with the one Undo.
 */

import { t } from '../i18n/index';
import { showAck } from '../shared/ui/toast/toast-manager';
import { runAction } from '../shared/ui/run-action';
import { generatedBasename, hasDatePrefixConvention, todayIso } from './create-flow';
import { baseName, toAbsolute, toRelative } from './path-domain';
import { RENAME_TOAST_DURATION_MS, type RenameToastSummary } from './tree/rename-toast';

type Result<T> = { status: 'ok'; data: T } | { status: 'error'; error: string };

export type NewKind = 'page' | 'folder';

export interface CreatedForPage {
  /** Project-relative path of the page made (a folder's own page for a folder). */
  path: string;
  /** What to write to reach it from the page: `[[Title]]`, or `![[Name/]]`. */
  reference: string;
  summary: RenameToastSummary;
}

export interface CreateForPageDeps {
  projectRoot(): string;
  destination(pageAbs: string): Promise<Result<{ dir: string; becomes_folder: boolean }>>;
  listDirectory(absDir: string): Promise<Result<Array<{ name: string }>>>;
  create(args: {
    page: string;
    kind: NewKind;
    name: string;
    frontmatter: Record<string, string>;
    slot: { from: number; to: number } | null;
  }): Promise<Result<CreatedForPage>>;
  /** Runs `run` inside the tree's rename lifecycle for the open page's move
   *  (flush, retarget, refresh), then `onDone` with its summary. */
  moveThroughTree(
    from: string,
    to: string,
    run: () => Promise<Result<RenameToastSummary>>,
    onDone: (summary: RenameToastSummary) => void,
  ): Promise<void>;
  refreshTree(): Promise<void>;
  /** The one Undo for everything the command did. */
  undo(summary: RenameToastSummary): Promise<void>;
}

export interface CreateForPageOptions {
  /** The title is the file name exactly, as a link already written spells it. */
  exact?: boolean;
  /** Where the reference replaces the text on disk (byte offsets). */
  slot?: { from: number; to: number };
}

/** Creates `title` for `page` (project-relative) and returns the reference to write. */
export async function createForPage(
  deps: CreateForPageDeps,
  page: string,
  kind: NewKind,
  title: string,
  opts: CreateForPageOptions = {},
): Promise<{ path: string; reference: string }> {
  const root = deps.projectRoot();
  const pageAbs = toAbsolute(page, root);
  const dest = await deps.destination(pageAbs);
  if (dest.status !== 'ok') throw new Error(dest.error);

  const listed = dest.data.becomes_folder ? null : await deps.listDirectory(toAbsolute(dest.data.dir, root));
  const names = listed?.status === 'ok' ? listed.data.map((e) => e.name) : [];
  const datePrefix = kind === 'page' && !opts.exact && hasDatePrefixConvention(names);
  const trimmed = title.trim();
  const name = kind === 'folder' ? trimmed : generatedBasename(trimmed, { datePrefix, today: todayIso() });
  if (!name) throw new Error('A page needs a name');
  const args = { page: pageAbs, kind, name, frontmatter: (datePrefix ? { title: trimmed } : {}) as Record<string, string>, slot: opts.slot ?? null };

  const pageName = baseName(page).replace(/\.md$/i, '');
  const undoToast = (summary: RenameToastSummary) => showAck(t('create.page_is_folder', { name: pageName }), {
    duration: RENAME_TOAST_DURATION_MS,
    actions: [{ label: t('versions.undo'), onClick: () => void runAction({ name: 'page.create-undo', key: 'rename-undo', run: () => deps.undo(summary) }) }],
  });

  let made: CreatedForPage | undefined;
  const run = async (): Promise<Result<RenameToastSummary>> => {
    const r = await deps.create(args);
    if (r.status !== 'ok') return r;
    made = r.data;
    return { status: 'ok', data: r.data.summary };
  };
  if (dest.data.becomes_folder) {
    const to = `${dest.data.dir}/${baseName(page)}`;
    await deps.moveThroughTree(toRelative(pageAbs, root), to, run, undoToast);
  } else {
    const r = await run();
    if (r.status !== 'ok') throw new Error(r.error);
    await deps.refreshTree();
  }
  if (!made) throw new Error('The page was not created');
  return { path: made.path, reference: made.reference };
}
