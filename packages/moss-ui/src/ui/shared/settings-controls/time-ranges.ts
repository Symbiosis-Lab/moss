/**
 * time-ranges.ts — the times of one day, as a switch and a row per range.
 * Kept as `09:00-17:00` strings; an empty list is a switch that is off.
 */

import { createToggle } from "../ui/toggle";
import { createTimeChooser } from "./setting-choosers";
import { t } from "../../i18n/index";

const RANGE = /^(\d\d:\d\d)-(\d\d:\d\d)$/;

/** Can every stored range be drawn as two times? */
export const areTimeRanges = (values: unknown[]): values is string[] => values.every((v) => typeof v === "string" && RANGE.test(v));

const minutes = (time: string) => Number(time.slice(0, 2)) * 60 + Number(time.slice(3));
const clock = (at: number) => `${String(Math.floor(at / 60)).padStart(2, "0")}:${String(at % 60).padStart(2, "0")}`;
const LAST = 24 * 60;

/** The hour after the last range, up to eight of them, or nothing once the day is full. */
function following(ranges: string[]): string | null {
  const last = ranges.length > 0 ? minutes(ranges[ranges.length - 1]!.split("-")[1]!) : 8 * 60;
  const from = last + 60;
  if (from >= LAST) return null;
  return `${clock(from)}-${clock(Math.min(from + (ranges.length > 0 ? 4 : 8) * 60, LAST))}`;
}

export interface TimeRangesOptions {
  ranges: string[];
  label: string;
  /** Save the new list, or say why not; the row is put back when it fails. */
  save(next: string[], problem: string | null): Promise<boolean>;
}

export function createTimeRanges(opts: TimeRangesOptions): HTMLElement {
  let ranges = opts.ranges;
  const el = document.createElement("div");
  el.className = "moss-time-ranges";

  const commit = async (next: string[]) => {
    const backwards = next.some((range) => {
      const [from, to] = range.split("-");
      return minutes(from!) >= minutes(to!);
    });
    const ok = await opts.save(next, backwards ? t("site_settings.time_order") : null);
    if (ok) ranges = next;
    // A refused pair stays as chosen, so either end can be put right.
    if (ok || !backwards) draw(ranges);
  };
  const mark = (text: string, name: string, press: () => void) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "moss-time-ranges__mark";
    button.textContent = text;
    button.setAttribute("aria-label", `${opts.label}, ${name}`);
    button.addEventListener("click", press);
    return button;
  };
  const draw = (shown: string[]) => {
    const toggle = createToggle({
      checked: shown.length > 0,
      ariaLabel: opts.label,
      onChange: (on) => void commit(on ? [following([])!] : []),
    });
    const rows = document.createElement("div");
    rows.className = "moss-time-ranges__rows";
    const working = [...shown];
    shown.forEach((range, i) => {
      const [from, to] = RANGE.exec(range)!.slice(1) as [string, string];
      const ends = { from, to };
      const end = (which: "from" | "to") =>
        createTimeChooser({
          current: ends[which],
          end: which === "to",
          ariaLabel: `${opts.label}, ${t(which === "from" ? "site_settings.time_from" : "site_settings.time_to")}`,
          onChange: (time) => {
            ends[which] = time;
            working[i] = `${ends.from}-${ends.to}`;
            void commit([...working]);
          },
        });
      const line = document.createElement("div");
      line.className = "moss-setting-line";
      const dash = Object.assign(document.createElement("span"), { textContent: "–", className: "moss-field-unit" });
      line.append(end("from"), dash, end("to"));
      if (shown.length > 1) line.append(mark("×", t("site_settings.remove"), () => void commit(working.filter((_, at) => at !== i))));
      const next = i === shown.length - 1 ? following(shown) : null;
      if (next) line.append(mark("+", t("site_settings.add_time"), () => void commit([...working, next])));
      rows.append(line);
    });
    el.replaceChildren(toggle, rows);
  };
  draw(ranges);
  return el;
}
