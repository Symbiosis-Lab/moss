/**
 * Email composer body editor.
 *
 * Mounts a CM6 markdown editor inside the composer's body slot, initialized
 * with the email DRAFT body. This is a separate CM6 instance from the main
 * editor panel and is bound to the draft (`.moss/data/email/drafts`), never
 * the article — the composer auto-saves edits to the draft.
 *
 * CodeMirror constraints:
 *   - One instance at a time. `destroy()` calls `EditorView.destroy()`.
 *   - External content updates go through `CmEditor.applyExternal()` (not used
 *     here: edits originate from the user typing in the composer).
 *
 * This module is intentionally tiny and standalone so the composer surface
 * (which owns the header/footer) can call into it without bleeding the
 * editor's lifecycle concerns into its own file.
 */

import { EditorView } from "@codemirror/view";

import { CmEditor } from "@symbiosis-lab/moss-ui/ui/editor/cm-editor";
import { emailGuardExtension } from "../../editor/cm-email-guard";

export interface MountBodyEditorOptions {
  /** The DOM node into which CM6 mounts (the modal's body slot). */
  container: HTMLElement;
  /** Initial markdown content — the draft body as the composer opened. */
  initialContent: string;
  /**
   * Called on every user-origin document change. The composer uses this to
   * schedule a draft auto-save. NOT called for the initial
   * mount and NOT called for any future external-origin updates (i.e.
   * anything routed through `CmEditor.applyExternal()` carries the
   * `externalUpdate` annotation that the CM6 wrapper's update listener
   * skips — see cm-editor.ts:87-93).
   */
  onChange: () => void;
  /**
   * Getter for the registry-relative path of the article being composed
   * (e.g. `"works/post.md"`). Mirrors the `getFromFile` option in the main
   * `CmEditor` — threaded into `createReferenceResolver` so `livePreviewExtension`
   * can render inline images via `moss-source://`. Without this the
   * composer body falls back to raw-markdown rendering for `![[image.jpg]]`
   * and `![](image.jpg)` embeds.
   *
   * The draft IS a copy of the article body, so its asset references are
   * project-relative to the ARTICLE'S directory, NOT to any draft path.
   * Use `ctx.articleId` (the original article's relative path) here.
   *
   * When omitted, image/asset resolution is disabled — this matches the
   * previous behaviour and is safe for callers that do not have a project path.
   */
  getFromFile?: () => string;
}

export interface BodyEditorHandle {
  /** Current document contents as a markdown string. */
  getContent(): string;
  /**
   * Underlying CodeMirror `EditorView`. Exposed for tests and for the send
   * path (which reads the doc and may need to dispatch scroll/focus). Callers
   * SHOULD NOT dispatch content-changing transactions through this directly
   * without an `externalUpdate` annotation — use `CmEditor.applyExternal()`
   * semantics instead.
   */
  getView(): EditorView;
  /**
   * Tear down the EditorView. Always call on composer close (Cancel, Send
   * success, panel switch): one instance at a time.
   */
  destroy(): void;
  /** Hold the body while a send is in flight. */
  setHeld(held: boolean): void;
}

/**
 * Mount a fresh CM6 markdown editor in `container`, initialized with
 * `initialContent`. Returns a handle the composer uses to read the buffer
 * and tear down.
 *
 * The instance is independent of the panel editor: the composer edits the
 * email draft, never the article, so the two never need to re-sync.
 */
export function mountBodyEditor(opts: MountBodyEditorOptions): BodyEditorHandle {
  const editor = new CmEditor({
    container: opts.container,
    content: opts.initialContent,
    onChange: opts.onChange,
    // Thread the article-relative path through so livePreviewExtension can
    // render inline images via moss-source://. The draft body
    // references assets relative to the ARTICLE (not the draft path), so we
    // use the article's path as the resolver context. When getFromFile is
    // omitted the reference resolver is not created and images render as raw
    // text — safe fallback for callers without a project path.
    getFromFile: opts.getFromFile,
    extraExtensions: [emailGuardExtension()],
    // Disable CriticMarkup comment UI in the email composer. Comments are
    // stripped from the email render path (accept_criticmarkup in newsletter.rs),
    // so showing comment authoring UI here would be misleading — the recipient
    // never sees them.
    comments: false,
  });

  return {
    getContent: () => editor.getContent(),
    getView: () => editor.getView(),
    destroy: () => editor.destroy(),
    setHeld: (held) => editor.setHeld(held),
  };
}
