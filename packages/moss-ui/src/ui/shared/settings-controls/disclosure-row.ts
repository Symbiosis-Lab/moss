/**
 * disclosure-row.ts — one line that opens in place: a name, what it holds in
 * brief, and the body under it. A list of entries, a nested list and a folded
 * group are all this row.
 */

export interface DisclosureRowOptions {
  name: string;
  summary?: string;
  /** Said to a person who cannot see the mark a closed row with a problem carries. */
  problem?(): string | null;
  open?: boolean;
  /** Draw the body, the first time the row opens. */
  draw(body: HTMLElement): void;
  onToggle?(open: boolean): void;
}

export interface DisclosureRow {
  el: HTMLElement;
  setOpen(open: boolean): void;
  set(line: { name?: string; summary?: string; problem?: string | null }): void;
}

export function createDisclosureRow(opts: DisclosureRowOptions): DisclosureRow {
  const el = document.createElement("div");
  el.className = "moss-disclosure";
  const head = document.createElement("button");
  head.type = "button";
  head.className = "moss-disclosure__head";
  const span = (cls: string) => head.appendChild(Object.assign(document.createElement("span"), { className: `moss-disclosure__${cls}` }));
  const name = span("name");
  const summary = span("summary");
  const problem = span("problem");
  const chevron = span("chevron");
  chevron.setAttribute("aria-hidden", "true");
  const body = document.createElement("div");
  body.className = "moss-disclosure__body";
  el.append(head, body);

  let drawn = false;
  const setOpen = (open: boolean) => {
    head.setAttribute("aria-expanded", String(open));
    body.hidden = !open;
    if (open && !drawn) {
      drawn = true;
      opts.draw(body);
    }
    // What was refused inside stays typed, so the closed line says it.
    const refused = open ? null : body.querySelector(".moss-input-feedback--error")?.textContent;
    set({ problem: refused || (opts.problem?.() ?? null) });
  };
  const set: DisclosureRow["set"] = (line) => {
    if (line.name !== undefined) name.textContent = line.name;
    if (line.summary !== undefined) summary.textContent = line.summary;
    if (line.problem !== undefined) {
      problem.hidden = !line.problem || head.getAttribute("aria-expanded") === "true";
      problem.textContent = line.problem ?? "";
    }
  };
  head.addEventListener("click", () => {
    const open = head.getAttribute("aria-expanded") !== "true";
    setOpen(open);
    opts.onToggle?.(open);
  });
  set({ name: opts.name, summary: opts.summary ?? "" });
  setOpen(opts.open ?? false);
  return { el, setOpen, set };
}
