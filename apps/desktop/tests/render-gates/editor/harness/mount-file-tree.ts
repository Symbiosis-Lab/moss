import { expect, type Page } from '@playwright/test';
import { build, type Plugin } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveCmPeerAliases } from '../../../../scripts/esbuild-cm-peers.mjs';

/**
 * Serve the file-tree harness into a page: the branch's real stylesheets plus
 * a bundle of the SHIPPED FileTree controller.
 *
 * Everything the controller imports that would reach Tauri is replaced at
 * bundle time by the stubs below. That list is deliberately small — the point
 * is that the gesture handling, the row reconciliation and the hit boxes are
 * the real ones. A stub added here for anything that is not an IPC boundary
 * would start hollowing out the subject under test.
 *
 * The stub plugin, the stylesheet list and the bundler are exported so a
 * sibling harness that mounts the tree PLUS another controller (the create
 * menu — mount-create-menu.ts) runs against the same seam rather than a copy
 * of it; a second stub list would drift from this one the first time either
 * grew.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../../..');

const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
// editor.css @imports its shared sheets and file-tree.css; stripImports drops
// those, so every sheet the mounted chrome is styled by is listed here. The
// delete confirm modal is mounted chrome too: a delete gate presses its
// Move to Trash button, so it wears the real modal and inline-status sheets.
export const SHEETS = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/ctx-menu.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/inline-status.css'),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/file-tree.css"),
];

const MOCK_ROOT = '/mock/site';
const node = (name: string, path: string, isDir: boolean, children: unknown[] | null, isHome = false) => ({
  name, path, is_dir: isDir, modified: null, publish_date: null,
  date_source: 'None', is_home: isHome, file_id: null, children,
});
// `posts` has a backend-elected home (`is_home`, listed first as the backend
// sorts it); `posts/drafts` has none. The delete gates need one of each.
// `posts/drafts` also holds a five-deep chain ending in a 40-character name
// (the breadcrumb rename geometry gate) and a non-markdown file (the menu
// that must NOT offer Save as Template…); `posts/archive` is the second
// folder row a two-folder batch selection needs.
export const DEEP_FILE = 'posts/drafts/a/b/c/a-very-long-file-name-of-forty-chars.md';
const MOCK_TREE = node('site', MOCK_ROOT, true, [
  node('assets', `${MOCK_ROOT}/assets`, true, []),
  node('posts', `${MOCK_ROOT}/posts`, true, [
    node('index.md', `${MOCK_ROOT}/posts/index.md`, false, null, true),
    node('drafts', `${MOCK_ROOT}/posts/drafts`, true, [
      node('draft.md', `${MOCK_ROOT}/posts/drafts/draft.md`, false, null),
      node('photo.jpg', `${MOCK_ROOT}/posts/drafts/photo.jpg`, false, null),
      node('a', `${MOCK_ROOT}/posts/drafts/a`, true, [
        node('b', `${MOCK_ROOT}/posts/drafts/a/b`, true, [
          node('c', `${MOCK_ROOT}/posts/drafts/a/b/c`, true, [
            node('a-very-long-file-name-of-forty-chars.md', `${MOCK_ROOT}/${DEEP_FILE}`, false, null),
          ]),
        ]),
      ]),
    ]),
    node('archive', `${MOCK_ROOT}/posts/archive`, true, []),
    ...Array.from({ length: 8 }, (_, i) =>
      node(`post-${String(i + 1).padStart(2, '0')}.md`,
           `${MOCK_ROOT}/posts/post-${String(i + 1).padStart(2, '0')}.md`, false, null)),
  ]),
  node('index.md', `${MOCK_ROOT}/index.md`, false, null),
]);

/** Module specifier suffix → replacement source. */
const STUBS: Record<string, string> = {
  'app/bindings': `
    const TREE = ${JSON.stringify(MOCK_TREE)};
    if (window.__postFolder) {
      TREE.children.find(c => c.name === 'posts').children.unshift(window.__postFolder);
    }
    const ok = (data) => Promise.resolve({ status: 'ok', data });
    // Every command call is recorded so a gate can assert that a gesture
    // reached the host with the right arguments — the stub never mutates
    // TREE, so the DOM alone cannot show a rename or a drop happened.
    window.__calls = [];
    const CREATES = new Set(['createFolder', 'instantiateTemplate']);
    // A folder of files a plugin can show as pages: the derivation gates set
    // window.__withReports (the folder appears in the listing) and
    // window.__derivations (the state the backend would answer) before the
    // tree mounts. Other gates never set either, so the listing is unchanged.
    const REPORTS = (root) => ({
      name: 'Reports', path: root + '/Reports', is_dir: true, modified: null, publish_date: null,
      date_source: 'None', is_home: false, file_id: null, hidden: 0,
      children: [...(window.__reportsHome ? ['index.md'] : []), 'summary-2019.pdf', 'annual-2020.pdf'].map((n) => ({
        name: n, path: root + '/Reports/' + n, is_dir: false, modified: null, publish_date: null,
        date_source: 'None', is_home: n === 'index.md', file_id: null, hidden: 0, children: null,
      })),
    });
    const listing = () => {
      if (!window.__withReports) return TREE;
      return { ...TREE, children: [...TREE.children, REPORTS(TREE.path)] };
    };
    export const commands = new Proxy({}, {
      get: (_t, name) => (...args) => {
        window.__calls.push({ name, args });
        if (name === 'listTree') return ok(listing());
        if (name === 'derivationState') return ok(window.__derivations ?? []);
        // Like the backend: the decision is stored, and the next state read says so.
        if (name === 'setFolderDerivation') {
          const [folder, choice] = args;
          window.__derivations = (window.__derivations ?? []).map((d) => d.folder === folder
            ? { ...d, decision: choice === 'keep' ? 'keep' : 'show' } : d);
          return ok([]);
        }
        // The delete flow's reference scan resolves into the open modal: no
        // hits, so its Move to Trash button trashes. The command it then runs
        // is the batch one for N = 1 too.
        if (name === 'scanReferencesForDelete') return ok({ hits: [], in_cloud: [] });
        if (name === 'deleteEntries') return ok(null);
        // The template list is per-mount fixture data: a gate that mounts
        // with zero templates and one that mounts with N read the same stub.
        if (name === 'listTemplates') return ok(window.__templates ?? []);
        // A one-language site unless a gate sets window.__languages; the real
        // command always answers a record, never null.
        if (name === 'siteLanguages') return ok(window.__languages ?? { default_lang: '', trees: [] });
        if (name === 'pageTranslations') return ok([]);
        // What an import did, per mount: the tree words it from these counts.
        if (name === 'startNativeImportTask') return ok(window.__imported ?? null);
        // The create commands answer with the created entry's absolute path,
        // which the controller turns back into a registry path.
        if (CREATES.has(name)) return ok(args[args.length - 2] + '/' + args[args.length - 1]);
        if (name === 'createFiles') return ok(args[0].map((f) => f.dir + '/' + f.name));
        return ok(null);
      },
    });
  `,
  // The engine client is the same recording proxy, so a gate sees one call log.
  'ui/engine': `export { commands as engine } from 'app/bindings';`,
  // The package's module, whether named by package or reached from inside it.
  'ui/utils/moss-events': `export const onMossEvent = async () => (() => {});`,
  'ui/window-drag': `export const markDragRegion = () => {};`,
  '@crabnebula/tauri-plugin-drag': `export const startDrag = async () => {};`,
};

export const stubPlugin: Plugin = {
  name: 'moss-tauri-stubs',
  setup(build) {
    build.onResolve({ filter: /.*/ }, (args) => {
      const full = args.path.startsWith('.')
        ? resolve(args.resolveDir, args.path).slice(ROOT.length + 1)
        : args.path;
      const key = Object.keys(STUBS).find(k => full === k || full.endsWith(k));
      return key === undefined ? null : { path: key, namespace: 'moss-stub' };
    });
    build.onLoad({ filter: /.*/, namespace: 'moss-stub' }, (args) => ({
      contents: STUBS[args.path], loader: 'js',
    }));
  },
};

// esbuild refuses plugins in the synchronous API, so each bundle is a promise
// built once per harness entry for the whole file rather than once per test.
const bundles = new Map<string, Promise<string>>();
export function bundleHarness(entry: string): Promise<string> {
  let p = bundles.get(entry);
  if (!p) {
    p = build({
      entryPoints: [resolve(HERE, entry)],
      bundle: true,
      format: 'iife',
      platform: 'browser',
      target: 'safari15',
      alias: resolveCmPeerAliases(),
      plugins: [stubPlugin],
      write: false,
    }).then(r => r.outputFiles[0].text);
    bundles.set(entry, p);
  }
  return p;
}
const bundled = (): Promise<string> => bundleHarness('file-tree-harness.ts');

export const TREE_ROOT = MOCK_ROOT;

/**
 * Answer the delete confirm modal with Move to Trash. The modal opens in the
 * delete gesture's own frame and the (stubbed, clean) reference scan resolves
 * into it; nothing reaches `deleteEntries` until this button is pressed, so a
 * gate that asserts the command before calling this is asserting a delete
 * that never asked.
 */
export async function confirmTrash(page: Page): Promise<void> {
  await page.click('.moss-modal--delete-confirm.visible button[data-action="trash"]');
  await expect(page.locator('.moss-modal--delete-confirm')).toHaveCount(0);
}

/** `bindings.FolderDerivation`, for the gates that mount a folder of derivable files. */
export type DerivationFixture = {
  folder: string; derivation_id: string; noun_one: string; noun_other: string; count: number;
  decision: 'undecided' | 'show' | 'keep'; stubs_missing: number;
  skipped: { file: string; reason: string; message: string }[];
  failed: { file: string; message: string }[];
};

/** The `Reports/` folder (invented names), with the state the gate wants it in. */
export function reportsDerivation(over: Partial<DerivationFixture> = {}): DerivationFixture {
  return {
    folder: 'Reports/', derivation_id: 'pdf', noun_one: 'PDF', noun_other: 'PDFs', count: 23,
    decision: 'undecided', stubs_missing: 0, skipped: [], failed: [], ...over,
  };
}

export async function mountFileTree(
  page: Page,
  opts: { derivations?: DerivationFixture[]; width?: number; height?: number; reportsHome?: boolean; postFolder?: { name: string; others: string[] } } = {},
): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8">' +
      // A panel-sized root: the spine allocator measures this width, and the
      // surface the harness wraps it in owns the height.
      `<style>html,body{margin:0;height:100%}#moss-tree-root{width:${opts.width ?? 320}px;height:${opts.height ?? 220}px}</style>` +
      '</head><body></body></html>',
  );
  if (opts.postFolder) {
    const { name, others } = opts.postFolder;
    const path = `${MOCK_ROOT}/posts/${name}`;
    const folder = node(name, path, true, [
      node(`${name}.md`, `${path}/${name}.md`, false, null, true),
      ...others.map(file => node(file, `${path}/${file}`, false, null)),
    ]);
    await page.evaluate(f => { Object.assign(window, { __postFolder: f }); }, folder);
  }
  if (opts.derivations) {
    await page.evaluate((d) => {
      // No __TAURI__: the tree reads derivations from the engine in a browser too.
      Object.assign(window, { __withReports: true, __derivations: d.derivations, __reportsHome: d.home });
    }, { derivations: opts.derivations, home: opts.reportsHome ?? false });
  }
  for (const content of SHEETS) await page.addStyleTag({ content });
  await page.addScriptTag({ content: await bundled() });
  await expect(page.locator('body[data-tree-ready]')).toHaveCount(1);
  // Open `posts` through its real chevron — the tree starts breadcrumb-only,
  // and an expansion forced through a private field would skip the very
  // handler the gate is here to exercise.
  await page.click('.nav-bc-strip .seg.bc[data-path="posts"] .chev');
  await expect(page.locator('.nav-body .seg.leaf')).not.toHaveCount(0);
}
