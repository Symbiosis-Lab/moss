/**
 * segmented.ts — one choice out of a few, all of them in view. It stands in a
 * row where a select would, and hands over to that select when its labels do
 * not fit (a translation, a phone).
 */

import { createPillSelect, type PillSelectOption } from "../ui/pill-select";

export interface SegmentedOptions {
  options: PillSelectOption[];
  value: string;
  ariaLabel: string;
  onChange?: (value: string) => void;
}

export interface Segmented {
  el: HTMLElement;
  value(): string;
}

export function createSegmented(opts: SegmentedOptions): Segmented {
  let value = opts.value;
  const el = document.createElement("div");
  el.className = "moss-segmented";

  const group = document.createElement("div");
  group.className = "moss-segmented__group";
  group.setAttribute("role", "radiogroup");
  group.setAttribute("aria-label", opts.ariaLabel);

  const select = createPillSelect({ options: opts.options, value, ariaLabel: opts.ariaLabel, onChange: (next) => choose(next) });
  select.hidden = true;

  const buttons = opts.options.map((option) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "moss-segmented__option";
    button.setAttribute("role", "radio");
    button.dataset.value = option.value;
    button.textContent = option.label;
    button.addEventListener("click", () => choose(option.value));
    group.appendChild(button);
    return button;
  });

  const paint = () => {
    for (const button of buttons) {
      const on = button.dataset.value === value;
      button.setAttribute("aria-checked", String(on));
      button.tabIndex = on ? 0 : -1;
    }
    select.value = value;
  };
  const choose = (next: string) => {
    if (next === value) return;
    value = next;
    paint();
    opts.onChange?.(next);
  };
  group.addEventListener("keydown", (e) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const at = (buttons.findIndex((b) => b.dataset.value === value) + step + buttons.length) % buttons.length;
    buttons[at]!.focus();
    choose(buttons[at]!.dataset.value!);
  });

  paint();
  el.append(group, select);
  if (typeof ResizeObserver !== "undefined") {
    // Measured hidden-but-laid-out, so the group's own width is known while the select shows.
    new ResizeObserver(() => {
      if (el.clientWidth === 0) return;
      const fits = group.scrollWidth <= el.clientWidth;
      el.classList.toggle("moss-segmented--narrow", !fits);
      group.inert = !fits;
      select.hidden = fits;
    }).observe(el);
  }
  return { el, value: () => value };
}
