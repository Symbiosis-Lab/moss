#!/usr/bin/env node
// Reads moss's launch timing from an app log and prints, per launch, how long
// after `main` was entered each window showed and painted.
//
//   node scripts/startup-paint.mjs <moss.log> [--pid N] [--t0-unix-ms N] [--max-paint-ms N] [--max-content-paint-ms N]
//
// `paint` is the first moment a shown window had drawn: the later of its show
// and its webview's first frame. With --t0-unix-ms (taken just before the
// launch) every number is also given from that moment, which counts process
// creation. `content_paint` is the first frame that showed the waiting screen
// or the ready UI: the first frame itself when index.html's static screen was
// in it, else the first stage mark. With --max-paint-ms (or
// --max-content-paint-ms) the exit code is 1 when paint (content paint) is later.

import { readFileSync } from "node:fs";

const args = process.argv.slice(2);
const opt = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? Number(args[i + 1]) : undefined;
};
const file = args.find((a, i) => !a.startsWith("--") && !args[i - 1]?.startsWith("--"));
if (!file) {
  console.error("usage: startup-paint.mjs <moss.log> [--pid N] [--t0-unix-ms N] [--max-paint-ms N]");
  process.exit(2);
}

const launches = [];
let cur = null;
for (const line of readFileSync(file, "utf8").split(/\r?\n/)) {
  let m = line.match(/startup\.timing pid=(\d+) main_entry_unix_ms=(\d+) elapsed_ms=(\d+)/);
  if (m) {
    cur = { pid: +m[1], entry: +m[2], setup_ms: +m[3], marks: {} };
    launches.push(cur);
    continue;
  }
  if (!cur) continue;
  m = line.match(/startup\.first_show window=(\w+) ms=(\d+)/);
  if (m && !cur.first_show) cur.first_show = { window: m[1], ms: +m[2] };
  m = line.match(/startup\.mark surface=(\w+) stage=(\w+) unix_ms=(\d+) first_frame_unix_ms=(\d+)(?: first_frame_content=(\d))?/);
  if (m) {
    const key = `${m[1]}_${m[2]}`;
    if (!(key in cur.marks)) cur.marks[key] = +m[3] - cur.entry;
    const frameKey = `${m[1]}_first_frame`;
    if (+m[4] > 0 && !(frameKey in cur.marks)) cur.marks[frameKey] = +m[4] - cur.entry;
    if (m[5] === "1") cur.firstFrameContent ??= m[1];
  }
}

const pid = opt("--pid");
const launch = pid ? launches.find((l) => l.pid === pid) : launches.at(-1);
if (!launch) {
  console.error("no startup.timing line found");
  process.exit(2);
}

const shown = launch.first_show;
const frame = shown ? launch.marks[`${shown.window}_first_frame`] : undefined;
const paint = shown && frame !== undefined ? Math.max(shown.ms, frame) : undefined;
const stageMarks = shown ? ["waiting", "ready"].map((s) => launch.marks[`${shown.window}_${s}`]).filter((v) => v !== undefined) : [];
const contentFrame = shown && launch.firstFrameContent === shown.window ? frame : Math.min(...stageMarks);
const contentPaint = shown && Number.isFinite(contentFrame) ? Math.max(shown.ms, contentFrame) : undefined;
const t0 = opt("--t0-unix-ms");
const out = {
  pid: launch.pid,
  setup_ms: launch.setup_ms,
  first_show: shown ?? null,
  paint_ms: paint ?? null,
  content_paint_ms: contentPaint ?? null,
  ...launch.marks,
};
if (t0 !== undefined) out.entry_after_t0_ms = launch.entry - t0;
console.log(JSON.stringify(out));

for (const [flag, label, value] of [["--max-paint-ms", "paint", paint], ["--max-content-paint-ms", "content paint", contentPaint]]) {
  const max = opt(flag);
  if (max !== undefined && (value === undefined || value > max)) {
    console.error(`${label} ${value ?? "never"} ms exceeds ${max} ms`);
    process.exit(1);
  }
}
