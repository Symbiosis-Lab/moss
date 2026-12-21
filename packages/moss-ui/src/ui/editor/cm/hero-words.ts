/**
 * The hero-words instrument, editor half: with the caret on a `:::hero` opening
 * line the shell draws a box over the preview where the hero's words are, and
 * when the box is dropped at start, centre or end the shell asks for the
 * `align=` rewrite here. The editor makes the write; the shell never does.
 */

import type { Bus } from "../../host";
import { isolateHistory } from '@codemirror/commands';
import type { Extension } from '@codemirror/state';
import { ViewPlugin, type EditorView, type ViewUpdate } from '@codemirror/view';
import {
  HERO_ALIGN, HERO_ALIGNS, HERO_WORDS, isLine,
  type HeroAlignRequest, type HeroWordsAt,
  type HeroAlign,
} from '../session/instrument-events';
import { fenceLineWith } from '@symbiosis-lab/moss-syntax';
import { pictureAtCaretField } from './picture-context';

/** `path` is the editor file's project-relative path. */
export function heroWordsExtension(path: () => string, host: Bus): Extension {
  const plugin = ViewPlugin.fromClass(class {
    private line: number | null = null;
    /** A page whose body opens with a hero starts with the caret on it; the box waits until the caret is put there. */
    private caretMoved = false;
    private readonly off: () => void;
    private readonly onVisible = () => this.say(this.openerLine(), true);

    constructor(private readonly view: EditorView) {
      this.off = host.on<HeroAlignRequest>(HERO_ALIGN, (r) => this.align(r));
      document.addEventListener('visibilitychange', this.onVisible);
    }

    update(u: ViewUpdate): void {
      if (u.selectionSet) this.caretMoved = true;
      // Every update, not only caret and text moves: a reparse cut off by its time budget finishes later, in an update of its own.
      this.say(this.openerLine());
    }

    destroy(): void {
      this.off();
      document.removeEventListener('visibilitychange', this.onVisible);
      this.say(null);
    }

    private openerLine(): number | null {
      if (!this.caretMoved || document.hidden) return null;
      const hero = this.view.state.field(pictureAtCaretField);
      return hero?.opener ? hero.frameLine : null;
    }

    /** Tell the shell where the caret is, when that moved (or `force`, for a shell that lost track). */
    private say(line: number | null, force = false): void {
      if (line === this.line && !force) return;
      this.line = line;
      host.emit(HERO_WORDS, { path: path(), line } satisfies HeroWordsAt);
    }

    private align({ line, align }: HeroAlignRequest): void {
      if (!isLine(line) || line !== this.line || !HERO_ALIGNS.includes(align)) return;
      const row = this.view.state.doc.line(line);
      const insert = heroLineWithAlign(row.text, align);
      if (insert === row.text) return;
      this.view.dispatch({ changes: { from: row.from, to: row.to, insert }, userEvent: 'input.instrument', annotations: isolateHistory.of('full') });
    }
  });
  return plugin;
}

/** `line` with `align` (absent is the start) as the hero's alignment; unchanged when its attributes run over several lines. */
export function heroLineWithAlign(line: string, align: HeroAlign): string {
  return fenceLineWith(line, { remove: ['align'], add: align === 'start' ? undefined : `align=${align}` });
}
