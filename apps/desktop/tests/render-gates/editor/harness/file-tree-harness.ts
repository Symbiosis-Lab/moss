// Harness for the file-tree gesture gate.
//
// It mounts the SHIPPED FileTree controller against a mock listTree payload
// and wires the one production feedback loop the gate depends on: editor-main
// answers `editor:file-selected` by loading the file and calling highlight(),
// which re-renders the tree. Without that loop a click costs nothing and the
// gate would pass on a tree that rebuilds itself wholesale.
//
// Everything that would reach Tauri is stubbed at bundle time (see
// mount-file-tree.ts). The subject under test is the real controller: its
// delegated gesture handlers, its EntryId-keyed row reconciliation, and the
// real stylesheet's hit boxes.

import { FileTree } from "@symbiosis-lab/moss-ui/ui/editor/tree/index";
import { host } from '@symbiosis-lab/moss-ui/ui/host';

// "Move to…" asks the host for a folder; the bundle has no dialog, so nothing is chosen.
host.pickFolder = async () => null;
import { EntryRegistry } from "@symbiosis-lab/moss-ui/ui/editor/entry-registry";

const ROOT = '/mock/site';

const registry = new EntryRegistry();
const tree = new FileTree(registry);

// The nav chrome the way editor.html lays it out: the tree mounts into the
// grid inside the surface, and the divider below the surface is the sash.
// editor-main hands both to setupDragHandle right after mount. `no-transition`
// is the class the sash itself puts on the surface during a drag to stop its
// height easing; the harness leaves it on throughout, because a gate reads
// geometry the moment it acts, and a divider still gliding into place is not
// where the pointer lands.
document.body.innerHTML =
  '<div class="nav-surface no-transition" id="nav-surface"><div class="nav-grid" id="moss-tree-root"></div></div>' +
  '<div class="divider" id="divider"></div>';
const root = document.getElementById('moss-tree-root')!;
const surface = document.getElementById('nav-surface')!;
const divider = document.getElementById('divider')!;

// Every editor:file-selected the controller dispatched, in order.
const opened: string[] = [];

const mount = async () => {
  await tree.mount(root, ROOT, false);
  tree.setupDragHandle(divider, surface);
  tree.highlight(`${ROOT}/posts/post-01.md`);
};

void (async () => {
  await mount();

  // The production loop: a tree click dispatches editor:file-selected, the
  // editor loads it, and highlight() renders the tree at the new anchor.
  // Registered once, on the container that outlives unmount(): the length of
  // `opened` is therefore the number of dispatches the controller made, which
  // is what the remount gate reads.
  root.addEventListener('editor:file-selected', (e) => {
    const filePath = (e as CustomEvent<{ filePath?: string }>).detail?.filePath;
    if (typeof filePath !== 'string') return;
    opened.push(filePath);
    tree.highlight(`${ROOT}/${filePath}`);
  });

  (window as unknown as { __tree: unknown }).__tree = {
    tree,
    registry,
    opened,
    remount: async () => { tree.unmount(); await mount(); },
  };
  document.body.dataset.treeReady = 'true';
})();
