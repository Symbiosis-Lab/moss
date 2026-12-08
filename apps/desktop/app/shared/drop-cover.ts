/**
 * The drop over a panel's own page while moss closes the panel or hands it to
 * the next channel: the page stays in view, the drop sits at its centre on a
 * soft pool of the paper colour, with an optional line beneath. Styled inline,
 * because it is also drawn inside pages moss does not own (`panel-drop-page.ts`).
 * It takes the pointer, so nothing is half-done on a page that is going.
 */

import { dropCanvas } from './breathing-drop';

/** The ink and paper colours, as CSS colours. */
export interface DropColours { ink: string; paper: string }

export interface DropCover {
  el: HTMLElement;
  canvas: HTMLCanvasElement;
  /** The visible line under the drop, empty until a caller writes it. */
  words: HTMLElement;
  /** Said once to a screen reader. */
  said: HTMLElement;
}

export function dropCover({ ink, paper }: DropColours, className = ''): DropCover {
  const el = document.createElement('div');
  el.className = className;
  el.style.cssText = `position:fixed;inset:0;z-index:var(--z-modal, 2147483647);display:grid;place-items:center;overflow:hidden;color:${ink};font:15px/1.4 system-ui,-apple-system,sans-serif;`;
  const pool = document.createElement('div');
  pool.style.cssText = `position:absolute;left:50%;top:50%;width:440px;height:440px;translate:-50% -50%;background:radial-gradient(closest-side,${paper} 45%,transparent);pointer-events:none;`;
  const canvas = dropCanvas(className ? `${className}__drop` : '');
  canvas.style.cssText = 'position:relative;width:min(176px,40vw);aspect-ratio:1;';
  const words = document.createElement('span');
  words.setAttribute('role', 'timer');
  words.style.cssText = 'position:absolute;top:calc(50% + min(88px,20vw) + 16px);font-variant-numeric:tabular-nums;white-space:nowrap;';
  const said = document.createElement('p');
  said.setAttribute('role', 'status');
  said.style.cssText = 'position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);margin:0;';
  el.append(pool, canvas, words, said);
  return { el, canvas, words, said };
}
