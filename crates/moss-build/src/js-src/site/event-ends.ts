/**
 * event-ends.ts — what the build drew for an event that had not ended turns
 * to past once it ends, without a rebuild.
 *
 * Two marks, both carrying the event's end as wall-clock time with the
 * offset of the event's `timezone:` (`2030-06-01T17:00-07:00`), so it ends at
 * the same instant for every reader. With no zone the end has no offset and
 * is read in the reader's own zone.
 *
 * - `<template data-hero-ends>` follows a hero drawn from the event and holds
 *   the hero the page falls back to (empty when it has none); a template is
 *   never drawn, so the fallback costs nothing until it is swapped in.
 * - `data-ends` sits beside `data-when="upcoming"` on an event's meta line,
 *   card or row. At its end the element becomes `data-when="past"` and loses
 *   what a past event has no use for: Tickets, Add to calendar and the
 *   Upcoming mark.
 *
 * A page left open turns at the end itself, and checks again when its tab is
 * shown, since a hidden tab's timers are held back. Without the script the
 * page stays as of the last build.
 */

const PAST_DROPS = ".moss-event-tickets, .moss-event-calendar, .moss-event-upcoming";

/** Turns what has ended at `now`, and returns the soonest end still to come. */
export function initEventEnds(root: ParentNode = document, now: number = Date.now()): number | undefined {
  let next: number | undefined;
  const ended = (end: string | undefined) => {
    const at = Date.parse(end ?? "");
    if (Number.isNaN(at)) return false;
    if (now >= at) return true;
    next = Math.min(next ?? at, at);
    return false;
  };
  root.querySelectorAll<HTMLTemplateElement>("template[data-hero-ends]").forEach((template) => {
    if (!ended(template.dataset.heroEnds)) return;
    // The drawn hero is the section before the template, and its caption, when
    // it has one, is the paragraph between them. Without that section the
    // template stays inert: the fallback is never added beside a drawn hero.
    let drawn = template.previousElementSibling;
    const caption = drawn?.matches("p.moss-hero-caption") ? drawn : null;
    if (caption) drawn = caption.previousElementSibling;
    if (!drawn?.matches(".moss-hero")) return;
    caption?.remove();
    drawn.remove();
    template.replaceWith(template.content);
  });
  root.querySelectorAll<HTMLElement>('[data-when="upcoming"][data-ends]').forEach((event) => {
    if (!ended(event.dataset.ends)) return;
    event.dataset.when = "past";
    delete event.dataset.ends;
    event.querySelectorAll(PAST_DROPS).forEach((drop) => drop.remove());
  });
  return next;
}

// setTimeout fires at once past 2^31-1 ms (24.8 days); a longer wait re-arms.
const MAX_DELAY = 2 ** 31 - 1;
let timer: ReturnType<typeof setTimeout> | undefined;
const run = () => {
  clearTimeout(timer);
  const next = initEventEnds();
  if (next !== undefined) timer = setTimeout(run, Math.min(next - Date.now(), MAX_DELAY));
};
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") run();
});
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", run);
} else {
  run();
}
document.addEventListener("moss-morph-patched", run);
