import type { ChangeSet, EditorState } from '@codemirror/state';

/** Inserting or deleting a line break invalidates the preview's line addresses. */
export function shiftsLines({ startState, changes }: { startState: EditorState; changes: ChangeSet }): boolean {
  let shifted = false;
  changes.iterChanges((from, to, _a, _b, inserted) => {
    if (inserted.lines > 1 || startState.doc.lineAt(from).number !== startState.doc.lineAt(to).number) shifted = true;
  });
  return shifted;
}
