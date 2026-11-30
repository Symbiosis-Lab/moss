/**
 * Reach, editor half: with the caret on a custom property's line in a
 * stylesheet (`--accent: #c33;`), the shell outlines what that token styles on
 * the previewed page. This only says where the caret is; it writes nothing.
 *
 * The preview holds a value the style aid wrote until the page rebuilt from
 * it arrives. Any other edit of that line (an undo, a redo, typing) is said
 * as the line's own value standing again, so the hold yields to it.
 */

import type { Bus } from "../../host";
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import type { EditorState, Extension } from '@codemirror/state';
import { ViewPlugin, type EditorView, type ViewUpdate } from '@codemirror/view';
import type { TokenScrub } from '@symbiosis-lab/moss-syntax/cm6';
import { TOKEN_REACH, TOKEN_SCRUB, type TokenAt, type TokenLine, type TokenScrubAt } from '../session/instrument-events';

type SyntaxNode = ReturnType<typeof syntaxTree>['topNode'];

/** How long a first parse of the file may take before the caret's line is read from a partial tree. */
const PARSE_MS = 50;

/** The custom property a style rule's declaration sets, or null. */
function customProperty(state: EditorState, decl: SyntaxNode): string | null {
  const name = decl.firstChild;
  return decl.name === 'Declaration' && name?.name === 'VariableName' ? state.sliceDoc(name.from, name.to) : null;
}

const declares = (state: EditorState, ruleSet: SyntaxNode, token: string): boolean => {
  for (let d = ruleSet.getChild('Block')?.firstChild ?? null; d; d = d.nextSibling) if (customProperty(state, d) === token) return true;
  return false;
};

/** The token set on line `lineNo` of a stylesheet, in a style rule; null for any other line. */
export function tokenOnLine(state: EditorState, lineNo: number): TokenLine | null {
  const tree = ensureSyntaxTree(state, state.doc.length, PARSE_MS) ?? syntaxTree(state);
  const line = state.doc.line(lineNo);
  let found: { token: string; decl: SyntaxNode } | null = null;
  tree.iterate({
    from: line.from, to: line.to,
    enter: (n) => {
      if (found) return false;
      const token = n.from >= line.from ? customProperty(state, n.node) : null;
      if (token) found = { token, decl: n.node };
    },
  });
  if (!found) return null;
  const { token, decl } = found as { token: string; decl: SyntaxNode };
  const block = decl.parent;
  const ruleSet = block?.parent;
  if (!block || ruleSet?.name !== 'RuleSet') return null;
  let ordinal = 0;
  tree.iterate({ to: ruleSet.from, enter: (n) => { if (n.name === 'RuleSet' && n.from < ruleSet.from && declares(state, n.node, token)) ordinal++; } });
  return { token, selector: state.sliceDoc(ruleSet.from, block.from).trim(), ordinal };
}

type Written = Omit<TokenScrubAt, 'value' | 'written'>;

/** One editor's reach: the plugin that says the caret's line, and the style aid's scrubs it pairs with. */
export interface TokenReach {
  extension: Extension;
  onScrub: (view: EditorView, scrub: TokenScrub) => void;
}

/** `path` is the editor file's project-relative path. */
export function tokenReach(path: () => string, host: Bus): TokenReach {
  /** The aid's last write the preview may still hold: where its line starts, and the line as said. */
  let held: { pos: number; at: Written } | null = null;

  /** Follow that write through `u`, and when another edit touches its line, say that line's own value stands. */
  function yieldWrite(u: ViewUpdate): void {
    if (!held) return;
    for (const tr of u.transactions) {
      if (!tr.docChanged) continue;
      const line = tr.startState.doc.lineAt(held.pos);
      let touched = false;
      tr.changes.iterChangedRanges((from, to) => { touched ||= from <= line.to && to >= line.from; });
      if (touched && !tr.isUserEvent('input.instrument')) {
        host.emit(TOKEN_SCRUB, { ...held.at, value: null } satisfies TokenScrubAt);
        held = null;
        return;
      }
      held.pos = tr.changes.mapPos(held.pos);
    }
  }

  const extension = ViewPlugin.fromClass(class {
    private said = '';

    constructor(private readonly view: EditorView) {
      this.say();
    }

    update(u: ViewUpdate): void {
      if (u.docChanged) yieldWrite(u);
      if (u.selectionSet || u.docChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) this.say();
    }

    destroy(): void {
      this.send({ path: path(), line: null });
    }

    private say(): void {
      const { state } = this.view;
      const line = state.doc.lineAt(state.selection.main.head).number;
      const at = tokenOnLine(state, line);
      this.send(at ? { path: path(), line, ...at } : { path: path(), line: null });
    }

    /** Only a change: the shell probes once on entering a line. */
    private send(at: TokenAt): void {
      const key = JSON.stringify(at);
      if (key === this.said) return;
      this.said = key;
      host.emit(TOKEN_REACH, at);
    }
  });

  /** Said to the shell with the line that finds the token's rule. */
  const onScrub = (view: EditorView, { at, value, written }: TokenScrub): void => {
    const line = view.state.doc.lineAt(at).number;
    const token = tokenOnLine(view.state, line);
    if (!token) return;
    const said: Written = { path: path(), line, ...token };
    if (written) held = { pos: view.state.doc.line(line).from, at: said };
    host.emit(TOKEN_SCRUB, { ...said, value, ...(written && { written }) } satisfies TokenScrubAt);
  };

  return { extension, onScrub };
}
