/**
 * The chips after the edit button (the environment badge, "Plugins off") flow
 * from the title row's start, but the address pill is placed on the preview's
 * axis and only knows the room before it through its width cap. Their width
 * follows their words and the language, so CSS cannot reserve it: write it as
 * `--moss-title-chips-width` (each visible chip plus the row's gap after it).
 */
export function reserveTitleChips(): void {
  const bar = document.getElementById("moss-titlebar");
  if (!bar) return;
  const chips = [...bar.querySelectorAll<HTMLElement>(":scope > .moss-env-chip, :scope > .moss-plugins-chip")];
  // A chip that shows or hides changes size, so the observer also sees it come and go.
  const write = (): void => {
    const gap = parseFloat(getComputedStyle(bar).columnGap) || 0;
    const width = chips.reduce((sum, chip) => {
      const w = chip.getBoundingClientRect().width; // unrounded, unlike offsetWidth
      return w ? sum + w + gap : sum;
    }, 0);
    bar.style.setProperty("--moss-title-chips-width", `${width}px`);
  };
  const observer = new ResizeObserver(write);
  for (const chip of chips) observer.observe(chip);
}
