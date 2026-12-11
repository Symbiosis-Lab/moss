/**
 * The options panel a press on a block's hung `:::` opens: Per line, Width and Scroll sideways as
 * rows of choices. Each choice rewrites the fence line's settings as text, so the text stays the
 * truth; an option the panel does not know is kept as written. Which rows a block gets comes from
 * the generated shortcode catalog, never from a list of blocks here.
 */

import type { EditorView } from '@codemirror/view';
import { SHORTCODES, WIDTH_TOKENS, fenceCount, fenceLineWith, fenceLineWithCount, scanAttrBlock } from '@symbiosis-lab/moss-syntax';
import { t, type UiStringMap } from '../../i18n';
import { armOutsideDismiss } from '../../shared/ui/dismiss-outside';
import { clampIntoViewport } from '../../shared/ui/ctx-menu';
import { setRevealFlash, clearRevealFlashLater } from '../cm-reveal-flash';

interface Choice {
  label: string;
  pressed: boolean;
  /** The fence line with this choice made. */
  apply(line: string): string;
}

interface Row {
  label: string;
  choices: Choice[];
}

const FENCE_OPEN = /^\s*:{3,}\s*([A-Za-z][\w-]*)/;
/** Each width word and the width it sets; choosing a width replaces any word already written. */
const WIDTH_OF: ReadonlyMap<string, string> = new Map(WIDTH_TOKENS);
const WIDTH_WORDS = [...WIDTH_OF.keys()];
const WIDTH_LABEL: Record<string, keyof UiStringMap> = {
  wide: 'blockOptions.width.wide',
  page: 'blockOptions.width.page',
  screen: 'blockOptions.width.screen',
};

/** The rows of choices for an opening fence line; empty when the block has none, or its settings do not close on this line. */
export function blockOptionRows(line: string): Row[] {
  const name = FENCE_OPEN.exec(line)?.[1];
  const entry = SHORTCODES.find((s) => s.name === name);
  if (!entry) return [];
  const open = line.indexOf('{');
  const scan = open < 0 ? { items: [] } : scanAttrBlock(line.slice(open));
  if (!scan) return [];
  const has = (key: string) => scan.items.filter((it) => it.key === key);
  const rows: Row[] = [];

  const perLine = entry.attrs.find((a) => a.name === 'per-line' && a.range);
  const counted = perLine?.range ? fenceCount(line) : null;
  if (perLine?.range && counted) {
    const { count } = counted;
    const choices: Choice[] = [];
    for (let n = perLine.range[0]; n <= perLine.range[1]; n++) {
      // The count already shown is no change: a ratio such as 1:2 stays as typed.
      choices.push({ label: String(n), pressed: count === n, apply: (l) => (count === n ? l : fenceLineWithCount(l, n)) });
    }
    rows.push({ label: t('blockOptions.perLine'), choices });
  }

  const widths = entry.attrs.filter((a) => a.group === 'width');
  if (widths.length > 0) {
    const last = scan.items.filter((it) => it.value === null && WIDTH_OF.has(it.key)).at(-1)?.key;
    const now = last ? WIDTH_OF.get(last) : 'body';
    rows.push({
      label: t('blockOptions.width'),
      choices: [
        { label: t('blockOptions.width.text'), pressed: now === 'body', apply: (l) => fenceLineWith(l, { remove: WIDTH_WORDS }) },
        ...widths.map((w) => ({
          // A width the panel has no name for yet shows its own word.
          label: WIDTH_LABEL[w.name] ? t(WIDTH_LABEL[w.name]) : w.name,
          pressed: now === w.name,
          apply: (l: string) => fenceLineWith(l, { remove: WIDTH_WORDS, add: w.name }),
        })),
      ],
    });
  }

  if (entry.attrs.some((a) => a.name === 'scroll' && a.flag)) {
    const on = has('scroll').length > 0;
    rows.push({
      label: t('blockOptions.scroll'),
      choices: [
        { label: t('blockOptions.off'), pressed: !on, apply: (l) => fenceLineWith(l, { remove: ['scroll'] }) },
        { label: t('blockOptions.on'), pressed: on, apply: (l) => fenceLineWith(l, { remove: ['scroll'], add: 'scroll' }) },
      ],
    });
  }
  return rows;
}

let closeActive: (() => void) | null = null;

/**
 * Open the panel under `grip` for the opening fence at `pos`. False when the block has no options,
 * so the caller keeps its plain press.
 */
export function openBlockOptions(view: EditorView, grip: HTMLElement, pos: number): boolean {
  if (blockOptionRows(view.state.doc.lineAt(pos).text).length === 0) return false;
  closeActive?.();
  const panel = document.createElement('div');
  panel.className = 'moss-menu cm-block-options';
  panel.setAttribute('role', 'dialog');
  panel.setAttribute('aria-label', t('blockOptions.label'));
  // Edits elsewhere need a press in the editor, which closes the panel; a choice keeps the line's start.
  const at = view.state.doc.lineAt(pos).from;
  const lineNow = () => view.state.doc.lineAt(Math.min(at, view.state.doc.length));

  const choose = (choice: Choice) => {
    const line = lineNow();
    const insert = choice.apply(line.text);
    if (insert === line.text) return;
    view.dispatch({
      changes: { from: line.from, to: line.to, insert },
      effects: setRevealFlash.of({ fromLine: line.number, toLine: line.number }),
      userEvent: 'input.block-options',
    });
    clearRevealFlashLater(view);
    render();
  };

  const render = (focus?: { row: number; choice: number }) => {
    const rows = blockOptionRows(lineNow().text);
    if (rows.length === 0) { close(); return; }
    panel.replaceChildren();
    rows.forEach((row, r) => {
      const el = document.createElement('div');
      el.className = 'cm-block-options-row';
      const label = document.createElement('span');
      label.id = `cm-block-options-${r}`;
      label.textContent = row.label;
      const group = document.createElement('div');
      group.className = 'moss-segmented__group cm-block-options-choices';
      group.setAttribute('role', 'radiogroup');
      group.setAttribute('aria-labelledby', label.id);
      row.choices.forEach((choice, c) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'moss-segmented__option';
        b.textContent = choice.label;
        b.setAttribute('role', 'radio');
        b.setAttribute('aria-checked', String(choice.pressed));
        b.tabIndex = choice.pressed || (c === 0 && !row.choices.some((x) => x.pressed)) ? 0 : -1;
        b.dataset.row = String(r);
        b.dataset.choice = String(c);
        // A mousedown would take focus from the editor and move its selection; the click still lands.
        b.addEventListener('mousedown', (e) => e.preventDefault());
        b.addEventListener('click', () => {
          choose(choice);
          if (closeActive === close) focusChoice(r, c);
        });
        group.append(b);
      });
      el.append(label, group);
      panel.append(el);
    });
    if (focus) focusChoice(focus.row, focus.choice);
  };

  const focusChoice = (row: number, choice: number) => {
    panel.querySelector<HTMLButtonElement>(`button[data-row="${row}"][data-choice="${choice}"]`)?.focus();
  };

  panel.addEventListener('keydown', (e) => {
    const b = (e.target as HTMLElement).closest<HTMLButtonElement>('button[data-row]');
    if (e.key === 'Escape') {
      e.preventDefault();
      close();
      view.focus();
      return;
    }
    if (!b) return;
    const row = Number(b.dataset.row);
    const choice = Number(b.dataset.choice);
    const counts = [...panel.querySelectorAll('.cm-block-options-choices')].map((g) => g.children.length);
    // Arrows move focus only: every choice writes the file, so it waits for Enter, Space or a click.
    const step = { ArrowRight: [0, 1], ArrowLeft: [0, -1], ArrowDown: [1, 0], ArrowUp: [-1, 0] }[e.key];
    if (!step) return;
    e.preventDefault();
    const r = (row + step[0] + counts.length) % counts.length;
    const c = step[0] === 0 ? (choice + step[1] + counts[r]) % counts[r] : Math.min(choice, counts[r] - 1);
    focusChoice(r, c);
  });

  const disarm = armOutsideDismiss({ inside: [panel, grip], covers: [panel], onDismiss: () => close() });
  function close() {
    if (closeActive !== close) return;
    closeActive = null;
    disarm();
    panel.remove();
  }
  closeActive = close;

  render();
  document.body.append(panel);
  const r = grip.getBoundingClientRect();
  panel.style.position = 'fixed';
  panel.style.left = `${r.left}px`;
  panel.style.top = `${r.bottom + 4}px`;
  clampIntoViewport(panel);
  const pressed = panel.querySelector<HTMLButtonElement>('button[tabindex="0"]');
  pressed?.focus();
  return true;
}
