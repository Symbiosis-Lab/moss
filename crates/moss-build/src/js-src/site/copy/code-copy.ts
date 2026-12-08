/**
 * code-copy.ts: a Copy button on every code block and on a line of code that
 * stands alone.
 *
 * The button holds no text: code.css draws its words from its attributes, so a
 * selection across the block never picks them up. A list item that opens with
 * a lone code span is naming a term, so it gets no button.
 */
import { canCopy, copyFrom, copyWords } from "./copied";

const COPYABLE = ".moss-code, .moss-code-line:not(li > :first-child)";

function addButtons(): void {
  const [copy, copied] = copyWords();
  for (const box of document.querySelectorAll(COPYABLE)) {
    if (box.querySelector(":scope > .moss-copy")) continue;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "moss-copy";
    button.setAttribute("aria-label", copy);
    button.dataset.done = copied;
    box.append(button);
  }
}

if (canCopy()) {
  addButtons();
  // The preview's morph takes the buttons out with everything else the build did not write.
  document.addEventListener("moss-morph-patched", addButtons);
  document.addEventListener("click", (event) => {
    const button = (event.target as Element | null)?.closest<HTMLElement>(".moss-copy");
    const code = button?.parentElement?.querySelector("code");
    if (button && code) copyFrom(button, (code.textContent ?? "").replace(/\n$/, ""));
  });
}
