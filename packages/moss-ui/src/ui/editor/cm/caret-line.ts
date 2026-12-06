/**
 * The caret's line, for the shell: it outlines on the preview the element that
 * line produced. The editor only says where the caret is; it never draws there.
 */

import type { Bus } from "../../host";
import type { Extension } from "@codemirror/state";
import { ViewPlugin, type EditorView, type ViewUpdate } from "@codemirror/view";
import { CARET_LINE, type CaretLine } from "../session/instrument-events";

/** `path` is the editor file's project-relative path. */
export function caretLineExtension(path: () => string, host: Pick<Bus, "emit">): Extension {
  return ViewPlugin.fromClass(class {
    private line: number | null = null;
    private readonly onVisible = () => this.say(this.lineAt(), true);

    constructor(private readonly view: EditorView) {
      document.addEventListener("visibilitychange", this.onVisible);
    }

    update(u: ViewUpdate): void {
      if (u.selectionSet || u.docChanged) this.say(this.lineAt());
    }

    destroy(): void {
      document.removeEventListener("visibilitychange", this.onVisible);
      this.say(null);
    }

    private lineAt(): number | null {
      return document.hidden ? null : this.view.state.doc.lineAt(this.view.state.selection.main.head).number;
    }

    /** Tell the shell where the caret is, when that moved (or `force`, for a shell that lost track). */
    private say(line: number | null, force = false): void {
      if (line === this.line && !force) return;
      this.line = line;
      host.emit(CARET_LINE, { path: path(), line } satisfies CaretLine);
    }
  });
}
