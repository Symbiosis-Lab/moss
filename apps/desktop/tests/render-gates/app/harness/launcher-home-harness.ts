/**
 * Harness for the launcher home gate: the SHIPPED launcher markup (lifted out
 * of launcher.html by the spec as `__LAUNCHER_MAIN_HTML__`) with the shipped
 * site list and drop overlay mounted on it. Only the Rust answers are stubbed:
 * the spec hands the rows and the held item's verdict in through `api`.
 */
import './launcher-answers';
import { mountSites } from '../../../../app/launcher/sites';
import { mountDrop } from '../../../../app/launcher/drop';
import { mountUpdateLine } from '../../../../app/launcher/update-line';
import { mountImportDoor } from '../../../../app/launcher/import-door';
import { askOnFirstOpen } from '../../../../app/launcher/first-open-consent';
import { refusalMessage } from '../../../../app/platform/site-creation';
import { __fireTauriEvent } from './tauri-stub/event';
import { t, setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import type { DropVerdict, SiteRow, UpdateLine } from '../../../../app/platform/launcher-window';

declare const __LAUNCHER_MAIN_HTML__: string;

document.body.insertAdjacentHTML('afterbegin', __LAUNCHER_MAIN_HTML__);
document.body.classList.add('own-titlebar');

let rows: SiteRow[] = [];
let verdict: DropVerdict = { kind: 'Several', count: 2 };

/** The relabel `applyStaticStrings` (launcher.ts) does; launcher.ts boots the
 *  real window at module scope, so it cannot be imported here. */
function relabel(): void {
  const set = (id: string, key: Parameters<typeof t>[0]) => {
    const node = document.getElementById(id);
    if (node) node.textContent = t(key);
  };
  set('launcher-pick-button', 'launcher.open_folder');
  set('launcher-new-button', 'launcher.new_site');
  set('launcher-hint-text', 'launcher.drop_hint');
  const tagline = document.querySelector('.launcher__tagline');
  if (tagline) tagline.textContent = t('launcher.tagline');
}

initTooltips();

const sites = mountSites(document.getElementById('launcher-sites')!, {
  list: async () => rows,
  open: async () => { ((window as unknown as { __opened?: number }).__opened = ((window as unknown as { __opened?: number }).__opened ?? 0) + 1); },
  remove: async () => {},
  reveal: async () => {},
  locate: async () => ({ kind: 'Cancelled' }),
  setStatus: () => {},
  isHome: () => true,
  now: () => new Date('2026-10-28T12:00:00.000Z'),
});
const drop = mountDrop(document.getElementById('launcher-drop')!, {
  classify: async () => verdict,
  open: () => new Promise(() => {}),
  importSource: async () => {},
  dragAddress: async () => null,
  isHome: () => true,
  setStatus: () => {},
});

const importDoor = mountImportDoor(document.getElementById('launcher-import')!, {
  available: () => true,
  exclusive: async (action) => action(),
  pickFile: async () => null,
  // Rust's answer for an address on the person's network (scrape_tests.rs
  // proves the rule): theirs when typed; `FromLink` when a link filled it,
  // worded as the desktop words it. Any other address waits forever.
  // A chosen folder records the import instead of starting one.
  inspect: (source, typed) => {
    const host = new URL(source).hostname;
    if (!host.startsWith('192.168.')) return new Promise(() => {});
    return typed
      ? Promise.resolve({ kind: 'site', host, title: null, admin: null, local: true })
      : Promise.reject(refusalMessage({ kind: 'fromLink' }));
  },
  pickTarget: async () => '/Sites/new',
  start: async (source, typed) => { started.push({ source, typed }); },
});
const started: { source: string; typed: boolean }[] = [];

// The shipped line over the stubbed seam: `update_line` answers with
// `__mossUpdateLine` (launcher-answers.ts).
(globalThis as unknown as { __TAURI__: { core: unknown } }).__TAURI__ = { core: {} };
mountUpdateLine(document.getElementById('launcher-update')!, 'home');

interface HomeApi {
  /** A toast whose message ends in a copy button for `value`. */
  copyToast(value: string): void;
  show(next: SiteRow[], locale: AppLocale): Promise<void>;
  hold(next: DropVerdict): Promise<void>;
  /** Hand home an update line, the way Rust's signal does. */
  update(line: UpdateLine | null): Promise<void>;
  /** Open the import door on `value`, as a pasted address does, or as a
   *  `moss://import` link does when `fromLink`. */
  offer(value: string, fromLink?: boolean): Promise<void>;
  /** Ask the first-open question over a save that takes `saveMs`, or that
   *  fails after it. Resolves once the question is up. */
  ask(saveMs: number, fails?: boolean): Promise<void>;
  /** The answers the question saved, or tried to. */
  answers: boolean[];
  /** The imports the door started, in order. */
  started: { source: string; typed: boolean }[];
}
const api: HomeApi = {
  async show(next, locale) {
    setLocale(locale);
    relabel();
    rows = next;
    await sites.reload();
  },
  async update(line) {
    (globalThis as { __mossUpdateLine?: UpdateLine | null }).__mossUpdateLine = line;
    __fireTauriEvent('update-line-changed', null);
    await new Promise((r) => setTimeout(r, 0));
  },
  answers: [],
  async ask(saveMs, fails = false) {
    const reports = {
      answer: null as boolean | null,
      save: async (answer: boolean) => {
        api.answers.push(answer);
        await new Promise((r) => setTimeout(r, saveMs));
        if (fails) throw 'disk full';
        reports.answer = answer;
      },
    };
    (globalThis as { __mossReports?: typeof reports }).__mossReports = reports;
    void askOnFirstOpen();
    await new Promise((r) => setTimeout(r, 0));
  },
  started,
  copyToast(value) {
    showToast({ what: 'Saved', severity: 'NeedsAction' }, { inlineCopy: value });
  },
  async offer(value, fromLink = false) {
    importDoor.offer(value, false, fromLink);
    await new Promise((r) => setTimeout(r, 0));
  },
  async hold(next) {
    verdict = next;
    drop.handle({ type: 'enter', paths: ['/x'], position: { x: 0, y: 0 } });
    await new Promise((r) => setTimeout(r, 0));
  },
};
(window as unknown as { __home: HomeApi }).__home = api;
document.body.dataset.mounted = 'yes';
