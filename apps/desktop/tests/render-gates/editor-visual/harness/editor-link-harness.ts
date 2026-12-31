/**
 * The shell between the editor harness and a preview frame: the real EditorLink,
 * with the editor's own bus on one side and the frame's bridge on the other.
 */
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { EditorLink } from '@symbiosis-lab/moss-ui/ui/shell/editor-link';
import type { PreviewManager } from '@symbiosis-lab/moss-ui/ui/preview/preview-manager';

type EditorWindow = Window & {
  __handlers: Record<string, ((e: { payload: unknown }) => void)[] | undefined>;
  __toShell: (name: string, payload: unknown) => void;
  connectPreview: (frame: HTMLIFrameElement) => void;
};
const w = window as unknown as EditorWindow;

w.connectPreview = (frame) => {
  w.__toShell = (name, payload) => host.bus.emit(name, payload);
  host.bus.on('scroll-sync:preview-to-editor', (payload) => {
    for (const handler of w.__handlers['scroll-sync:preview-to-editor'] ?? []) handler({ payload });
  });
  let sourceFile: string | null = null;
  host.bus.on<{ sourceFile: string }>('scroll-sync:editor-to-preview', (sync) => { sourceFile = sync.sourceFile; });
  const preview = {
    getActivePage: () => ({ url: frame.src, sourceFile }),
    getCurrentUrl: () => frame.src,
    claimScrollForEditor: () => true,
    holdScrollForUser: () => {},
    setLastEditorPosition: () => {},
    scrollToSourceLine: (line: number, _anchor: string | null, ...edges: boolean[]) =>
      frame.contentWindow!.postMessage({ type: 'moss-rpc-call', id: 1, method: 'scrollToSourceLine', args: [line, ...edges] }, '*'),
  };
  new EditorLink({
    preview: () => preview as unknown as PreviewManager,
    editorIsOpen: () => true,
    editorIsFullWidth: () => false,
    folderPath: () => null,
    openTarget: () => {},
    openContextMenu: () => {},
  }).connect();
};
