// Picker-backed inserts (Picture or file, Gallery, Hero): the host owns the
// file dialog and the vault import (editor-main), this module only turns the
// returned paths into text at the caret.

import { Facet } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { renderShortcodeAttrValue } from '@symbiosis-lab/moss-syntax';
import { embedFor, type RefFor } from '../cm-drop';
import { baseName } from '../path-domain';
import type { MediaPickKind } from '../cm-shortcode-catalog';

export type { MediaPickKind };

export interface MediaHooks {
  /** Open the system file picker (filters/multiplicity by kind), import the
   * files into the vault, and return their project-relative paths under the
   * collision-safe final names — or null/[] on cancel. */
  pickMedia(kind: MediaPickKind): Promise<string[] | null>;
  /** A picked file's path and embed from the page being edited (cm-drop.ts). */
  refFor?: RefFor;
  /** Called after a picker-backed insert lands, so the caller can flush the
   * save immediately (one watcher rebuild sees asset + embed together). */
  afterMediaInsert?(): void | Promise<void>;
}

/** The host's picker, read by the insert menu; absent where the host has none. */
export const mediaHooksFacet = Facet.define<MediaHooks, MediaHooks | null>({
  combine: (all) => all[0] ?? null,
});

/** Gallery block from embed lines (`mediaEmbeds`), one per picked file. */
export function buildGalleryInsert(embeds: string[]): string {
  return ':::gallery {per-line=3}\n' + embeds.join('\n') + '\n:::';
}

/**
 * One embed line per picked project path, in the standard `![](path)` form
 * (embedFor), `![[name]]` where the backend refuses a destination.
 */
export async function mediaEmbeds(
  paths: string[],
  refFor: RefFor | undefined,
): Promise<string[]> {
  return Promise.all(paths.map((p) => embedFor(p, refFor)));
}

/** Where a block goes: the caret on an empty line, else a new line after the caret's, which a moved caret can be inside. */
function blockPlace(view: EditorView): { at: number; lead: string } {
  const caret = view.state.selection.main.head;
  const line = view.state.doc.lineAt(caret);
  return line.text.trim() === '' ? { at: caret, lead: '' } : { at: line.to, lead: '\n' };
}

/** Hero block from the picker. Plain dispatch (not a CM6 snippet — snippet
 * syntax has no escape for `${…}` in filenames); "Title" is selected
 * manually so typing replaces it immediately.
 *
 * One file keeps the `image=` attribute form, rendered by the shared
 * `renderShortcodeAttrValue` (the attr grammar's bareword set is ASCII-only,
 * so real picked names carrying spaces or CJK come back quoted, with `"` and
 * `\` escaped as `read_quoted` in `attrs.rs` expects).
 * Several files use the body-lines grammar — consecutive leading media
 * lines are the hero's crossfading slides (videos become ambient loops). */
export function insertHeroAtCaret(view: EditorView, names: string[], embeds: string[]): void {
  if (names.length === 0) return;
  const { at, lead } = blockPlace(view);
  let prefix: string;
  if (names.length === 1) {
    prefix = `:::hero {image=${renderShortcodeAttrValue(names[0])}}\n# `;
  } else {
    prefix = `:::hero\n${embeds.join('\n')}\n# `;
  }
  const text = `${lead}${prefix}Title\nSubtitle\n:::`;
  const start = at + lead.length + prefix.length;
  view.dispatch({
    changes: { from: at, insert: text },
    selection: { anchor: start, head: start + 'Title'.length },
  });
  view.focus();
}

/** Open the host's picker and write what it returns at the caret. */
export async function pickAndInsert(view: EditorView, kind: MediaPickKind, hooks: MediaHooks): Promise<void> {
  const paths = await hooks.pickMedia(kind);
  if (!paths || paths.length === 0) return;
  // Every media line is the standard form, written as the path from the page.
  const names = paths.map(baseName);
  const embeds = await mediaEmbeds(kind === 'media' ? paths.slice(0, 1) : paths, hooks.refFor);
  // The editor may have been remounted while the native dialog was open
  // (e.g. a CLI-routed folder switch): dispatching into a destroyed view is
  // a silent no-op, so bail before inserting against the wrong document.
  if (!view.dom.isConnected) return;
  if (kind === 'hero') {
    insertHeroAtCaret(view, names, embeds);
  } else {
    const { at, lead } = blockPlace(view);
    const text = lead + (kind === 'media' ? embeds[0] : buildGalleryInsert(embeds));
    view.dispatch({
      changes: { from: at, insert: text },
      selection: { anchor: at + text.length },
    });
    view.focus();
  }
  await hooks.afterMediaInsert?.();
}
