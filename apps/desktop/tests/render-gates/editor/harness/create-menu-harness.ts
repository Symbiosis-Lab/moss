// Harness for the titlebar ＋▾ create-menu gate.
//
// It mounts the SHIPPED FileTree controller (the create flow reads its
// breadcrumb anchor for the destination) and a SHIPPED CreateFlow, wired the
// way editor-main.ts wires it: the same deps, the same `wire()` against the
// same `#editor-create-btn` / `#editor-create-caret` ids, inside the real
// `.nav-right` chrome from editor.html. The subject under test is the caret's
// toggle, the shared ctx-menu primitive it opens, and the real stylesheet's
// placement of that menu against a real viewport edge.
//
// Everything that would reach Tauri is stubbed at bundle time (see
// mount-file-tree.ts, whose stub list this harness shares). The deps the flow
// takes are the editor-main ones with the editor-side state (registry, pending
// renames, chip-bar store, heading controller) reduced to what a menu gate can
// observe: every command goes through the recording `commands` proxy.

import { FileTree } from "@symbiosis-lab/moss-ui/ui/editor/tree/index";
import { EntryRegistry } from "@symbiosis-lab/moss-ui/ui/editor/entry-registry";
import { CreateFlow } from "@symbiosis-lab/moss-ui/ui/editor/create-flow";
import { engine } from "@symbiosis-lab/moss-ui/ui/engine";
import { commands as hostCommands } from '../../../../app/bindings';
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { createOneFile } from "@symbiosis-lab/moss-ui/ui/editor/tree/index";

const commands = engine;
// The host members these menus read: the desktop can import a site from a URL,
// and "Move to…" finds no folder dialog in the bundle.
host.importSite = (url, folder) => hostCommands.startNativeImportTask(url, { kind: 'folder', path: folder }, false, true);
host.pickFolder = async () => null;
const ROOT = '/mock/site';
const SITE = (window as unknown as { __site?: boolean }).__site !== false;

const registry = new EntryRegistry();
const tree = new FileTree(registry);

// The nav chrome as editor.html lays it out: the breadcrumb grid, and the
// `.nav-right` cluster absolutely positioned over its right end — the SVGs
// verbatim, because the cluster's width is what puts the caret where it is.
// The layout button starts hidden exactly as it ships (display:none until
// full-width mode), so the caret's right neighbour is the empty save anchor.
document.body.innerHTML =
  '<div class="nav-surface no-transition" id="nav-surface">' +
    '<div class="nav-grid" id="moss-tree-root"></div>' +
    '<div class="nav-right" id="nav-right">' +
      '<button class="editor-create-btn" id="editor-create-btn" data-tooltip-position="bottom" data-tooltip-kbd="⌘N">' +
        '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v5h6"/><path d="M12 18v-6"/><path d="M9 15h6"/></svg>' +
      '</button>' +
      '<button class="editor-create-btn editor-create-caret" id="editor-create-caret">' +
        '<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>' +
      '</button>' +
      '<button class="editor-layout-btn" id="editor-layout-btn" style="display: none">' +
        '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>' +
      '</button>' +
      '<span id="moss-save-status" data-inline-task-anchor="save"></span>' +
    '</div>' +
  '</div>' +
  '<div class="divider" id="divider"></div>' +
  // Somewhere for an outside click to land that is neither the menu nor its
  // anchor — the editor pane's place in the layout.
  '<div id="outside" style="height:200px"></div>' +
  // Where an import's result line is drawn, as editor.html carries it.
  '<div id="moss-toast-container" role="status" aria-live="polite"></div>';
const root = document.getElementById('moss-tree-root')!;
const surface = document.getElementById('nav-surface')!;
const divider = document.getElementById('divider')!;

let currentFile: string | null = 'posts/post-01.md';

const createFlow = new CreateFlow({
  projectRoot: () => ROOT,
  fileTree: () => tree,
  openNewEntry: async (filePath) => {
    currentFile = filePath;
    tree.highlight(`${ROOT}/${filePath}`);
    createFlow.onFileLoaded(filePath);
  },
  currentFilePath: () => currentFile,
  loadSettled: () => Promise.resolve(),
  upsert: (rel) => registry.upsert(rel, false),
  pathOf: (id) => registry.pathOf(id),
  renameEntry: async () => ({ status: 'ok' as const, data: null }),
  showInPreview: () => {},
  setTitleField: () => {},
  setHeadingSaved: () => {},
  listDirectory: (absDir) => commands.listDirectory(absDir, true),
  createFile: (absDir, name) => createOneFile(commands, absDir, name),
  instantiateTemplate: (id, absDir, name) => commands.instantiateTemplate(id, absDir, name),
  deleteEntry: (absPath) => commands.deleteEntry(absPath),
  // The recording proxy answers listTemplates from window.__templates.
  templates: SITE ? commands : null,
  languages: commands,
  createTranslation: (sourceAbs, lang) => commands.createTranslation(sourceAbs, lang),
});

void (async () => {
  await tree.mount(root, ROOT, false, SITE);
  tree.setupDragHandle(divider, surface);
  tree.highlight(`${ROOT}/posts/post-01.md`);
  createFlow.wire();

  // The production loop editor-main runs: a file-selected dispatch loads the
  // file and re-anchors the tree. A create's `isNewFile` open lands here too.
  document.addEventListener('editor:file-selected', (e) => {
    const filePath = (e as CustomEvent<{ filePath?: string }>).detail?.filePath;
    if (typeof filePath !== 'string') return;
    currentFile = filePath;
    tree.highlight(`${ROOT}/${filePath}`);
    createFlow.onFileLoaded(filePath);
  });

  (window as unknown as { __createMenu: unknown }).__createMenu = { tree, registry, createFlow };
  document.body.dataset.createReady = 'true';
})();
