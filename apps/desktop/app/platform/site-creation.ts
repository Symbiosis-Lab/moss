/**
 * Platform seam for starting a site: import an existing source, or choose
 * a starter from its catalog and apply it to a folder.
 */

import { commands, type ImportRefusal, type ImportSource, type ImportTarget } from '../bindings';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { open as openDialog } from '@tauri-apps/plugin-dialog';

export type { StarterApplyError } from '../bindings';

export const starterCommands = {
  starterList: commands.starterList,
  starterStates: commands.starterStates,
  starterWant: commands.starterWant,
  starterRetry: commands.starterRetry,
  starterPreviewStop: commands.starterPreviewStop,
  starterApply: commands.starterApply,
};

export type { ImportTarget, ImportSource };

/** What a door says when the recogniser refuses a source. */
export const refusalMessage = (refusal: ImportRefusal): string =>
  refusal.kind === 'fromLink' ? t('launcher.import.from_link') : refusal.message;

/** What to do with readers an earlier Ghost import left waiting in the folder:
 *  discard them and sign in, import the public site only, or stop (`null`). */
export type WaitingChoice = 'discard' | 'public' | null;

export interface ImportRequest {
  source: string;
  /** The person typed, pasted or edited `source`; false when a link filled it. */
  typed: boolean;
  target: ImportTarget;
  /** The import is what the open site starts from. Holds only while that site
   *  is empty; a folder with files still takes the one page. */
  startsSite?: boolean;
  /** What the door showed; recognised here when absent. */
  recognised?: ImportSource;
  /** Asked before the folder is prepared. A door that cannot ask leaves the
   *  import to File > Import from URL, which can. */
  waiting?: (readers: number) => Promise<WaitingChoice>;
  /** Called once the folder is prepared and the import's task is about to run,
   *  so a door can let go while the import goes on. */
  started?: () => void;
}

/** A refusal before the import's task exists, which the door shows itself. */
const refused = (message: string) => ({ status: 'error' as const, error: { message, reported: false } });

/** All import doors preserve the native result and refuse invalid sources before mutation. */
export async function startImport({ source, typed, target, startsSite, recognised, waiting, started }: ImportRequest) {
  if (!recognised) {
    const found = await commands.recogniseImportSource(source, typed);
    if (found.status === 'error') return refused(refusalMessage(found.error));
    recognised = found.data;
  }
  // A new or still empty site takes the whole site; any other folder takes the
  // one page, and never readers, so it is not asked to sign in.
  const wholeSite = target.kind === 'newFolder' || (!!startsSite && await commands.openSiteIsEmpty(target.path));
  // Settled while the door that asked is still on screen: preparing the
  // folder opens it in the main window and hides the launcher.
  let signIn = wholeSite && recognised.kind === 'ghost' && recognised.admin !== null;
  if (signIn) {
    const pending = await commands.pendingImportMembers(target.path);
    if (pending.status === 'error') return refused(pending.error);
    if (pending.data) {
      if (!waiting) {
        await commands.offerImport(source, typed);
        return { status: 'error' as const, error: { message: 'File > Import from URL has taken over.', reported: true } };
      }
      const choice = await waiting(pending.data.readers);
      if (choice === null) return refused('Import cancelled.');
      if (choice === 'discard') {
        const discarded = await commands.discardImportMembers(target.path, pending.data.id);
        if (discarded.status === 'error') return refused(discarded.error);
      }
      signIn = choice === 'discard';
    }
  }
  if (target.kind === 'newFolder') {
    const prepared = await commands.prepareImportTarget(source, target);
    if (prepared.status === 'error') return refused(prepared.error);
    target = { kind: 'folder', path: prepared.data };
  }
  started?.();
  if (!signIn || !recognised.admin) return commands.startNativeImportTask(source, target, wholeSite, typed);
  return commands.startGhostImport(source, target.path, recognised.admin, typed);
}

export const cancelGhostImport = (publicOnly = false) => commands.cancelGhostImport(publicOnly);

export async function inspectImportSource(source: string, typed: boolean) {
  const result = await commands.recogniseImportSource(source, typed);
  if (result.status === 'error') throw refusalMessage(result.error);
  return result.data;
}
export async function pickImportTarget() {
  const result = await commands.launcherPickImportTarget();
  if (result.status === 'error') throw result.error;
  return result.data;
}
/** The system picker for an export file: a WordPress `.xml` or an export `.zip`. */
export async function pickImportFile(): Promise<string | null> {
  const picked = await openDialog({ multiple: false, directory: false, filters: [{ name: t('launcher.import.kind_file'), extensions: ['zip', 'xml'] }] });
  return typeof picked === 'string' ? picked : null;
}
export const takePendingImport = () => commands.takePendingImport();
