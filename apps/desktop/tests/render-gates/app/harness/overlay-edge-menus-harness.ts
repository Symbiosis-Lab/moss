/** Opens the shipped floating boxes at a point, for the overlay-edge gate. */
import { showLoginFailureOverlay } from '../../../../app/login-failure-overlay';
import type { Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { openBlockOptions } from '@symbiosis-lab/moss-ui/ui/editor/cm/block-options';
import { commentExtension, insertCommentAndEdit } from '@symbiosis-lab/moss-ui/ui/editor/cm-comment';
import { slashMenuExtension, toggleInsertMenu } from '@symbiosis-lab/moss-ui/ui/editor/cm-slash-menu';
import { openPopover, popoverBodies, popoverShellExtension } from '@symbiosis-lab/moss-ui/ui/editor/cm/embed/popover/popover-shell';
import { routeDropIndicator } from '@symbiosis-lab/moss-ui/ui/editor/editor-main';
import { openOverlay } from '@symbiosis-lab/moss-ui/ui/editor/overlay';
import { openCtxMenu } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';
import { mossConfirm } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';
import { mountDevicePanel } from '../../../../../../packages/moss-ui/src/browser/device-panel';
import { showAck } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { openInputPopover } from '@symbiosis-lab/moss-ui/ui/shared/ui/input-popover';

/** One row that opens a much longer and wider list. */
const entries = [{
  kind: 'submenu' as const,
  label: 'More',
  entries: Array.from({ length: 12 }, (_, i) => ({ label: `A choice with a rather long name, number ${i + 1}`, action: () => {} })),
}];

/** A 20px control at a point, for the boxes that hang from one. */
function control(x: number, y: number): HTMLElement {
  const el = document.createElement('button');
  el.style.cssText = `position:fixed;left:${x}px;top:${y - 20}px;width:20px;height:20px;padding:0`;
  return document.body.appendChild(el);
}

/** An editor whose first line sits at a point. */
function editor(x: number, y: number, doc: string, extensions: Extension): EditorView {
  const parent = document.createElement('div');
  parent.style.cssText = `position:fixed;left:${x}px;top:${y - 20}px;width:300px`;
  document.body.appendChild(parent);
  return new EditorView({ doc, extensions, parent });
}

Object.assign(globalThis, {
  openInput: (x: number, y: number) => openInputPopover({
    label: 'Link', at: { x, y }, validate: () => 'This address does not look right. Check it and try again.', onSubmit: () => {},
  }),
  openGrowing: (x: number, y: number) => openOverlay({
    className: 'ctx-menu moss-menu growing',
    build: (root) => { root.textContent = 'Short'; },
    position: { kind: 'cursor', x, y },
  }),
  openBlock: (x: number, y: number) => openBlockOptions(
    new EditorView({ doc: ':::grid\nOne\n:::', parent: document.body }), control(x, y), 0,
  ),
  openMenu: (x: number, y: number) => openCtxMenu({ entries, position: { kind: 'point', x, y } }),
  openDropdown: (x: number, y: number) => openCtxMenu({ entries, position: { kind: 'below', anchor: control(x, y), align: 'right' } }),
  openWideRow: (x: number, y: number) => openCtxMenu({
    entries: [{ label: 'A choice with a very long name that goes on. '.repeat(4), action: () => {} }],
    position: { kind: 'below', anchor: control(x, y), align: 'right' },
  }),
  openToast: () => {
    const shelf = document.createElement('div');
    shelf.id = 'moss-toast-container';
    document.body.append(shelf);
    showAck('One sentence of a long message. '.repeat(12));
  },
  openDevicePanel: () => {
    const button = document.body.appendChild(document.createElement('button'));
    mountDevicePanel(button, { public_url: 'https://a-rather-long-site-name.example.com' });
    button.click();
  },
  // The cover lies over an open panel, which is never under 390 wide.
  openLoginFailure: () => {
    document.documentElement.style.setProperty('--action-panel-width', '390px');
    void showLoginFailureOverlay('likely_restricted', 'blog.example.com');
  },
  openComment: (x: number, y: number) => {
    const view = editor(x, y, 'Hello', commentExtension());
    view.dispatch({ selection: { anchor: 0, head: 5 } });
    insertCommentAndEdit(view);
  },
  openInsert: (x: number, y: number) => { toggleInsertMenu(editor(x, y, '', slashMenuExtension())); },
  openEmbed: (x: number, y: number) => {
    const body = { kind: 'note', make: () => ({ dom: document.createElement('p') }) };
    openPopover(
      editor(x, y, '![[a]]', [popoverShellExtension(), popoverBodies.of(body)]),
      { from: 0, to: 6, kind: 'note', mode: 'pinned', title: 'A note', label: 'Page' },
    );
  },
  openEmbedInScroller: () => {
    const body = { kind: 'note', make: () => ({ dom: document.createElement('p') }) };
    const sized = EditorView.theme({ '&': { height: '300px' }, '.cm-scroller': { overflow: 'auto' } });
    const view = editor(40, 60, `${'\n'.repeat(5)}![[a]]${'\n'.repeat(80)}`, [sized, popoverShellExtension(), popoverBodies.of(body)]);
    openPopover(view, { from: 5, to: 11, kind: 'note', mode: 'pinned', title: 'A note', label: 'Page' });
  },
  openDropHint: (x: number, y: number) => {
    const pane = document.createElement('div');
    pane.id = 'moss-editor-cm';
    pane.style.cssText = `position:fixed;left:${x - 20}px;top:0;width:40px;height:${y + 20}px`;
    document.body.append(pane);
    routeDropIndicator(y, x);
  },
  openConfirm: () => { void mossConfirm('A question', { confirmLabel: 'Delete', body: 'One more sentence about it. '.repeat(400) }); },
});
