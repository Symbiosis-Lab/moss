//! Rollups: a window of support-stream lines folded into fewer before they
//! are sent. Both close on [`ROLLUP_WINDOW`] through the stream buffer's
//! flush, and the local log keeps every line.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long lines fold into one rollup.
pub(super) const ROLLUP_WINDOW: Duration = Duration::from_secs(60);

/// A record moss wrote: its kind, and fields that are each a key of moss's
/// table for that kind with a value of its type.
#[derive(Debug, Clone)]
pub(super) struct Record {
    pub(super) kind: &'static Kind,
    fields: Vec<(&'static str, Value)>,
}

use moss_build::build::record::{Kind, Value, PAINTS, TRIGGERS};

impl Record {
    /// A `deploy.summary`: one per publish, so it streams as written.
    pub(super) fn is_deploy(&self) -> bool {
        self.kind.name == moss_build::build::record::DEPLOY.name
    }

    fn word(&self, name: &str) -> Option<&str> {
        self.fields.iter().find_map(|(n, v)| match v {
            Value::Word(w) if *n == name => Some(w.as_str()),
            _ => None,
        })
    }

    fn number(&self, name: &str) -> Option<i64> {
        self.fields.iter().find_map(|(n, v)| match v {
            Value::Count(c) if *n == name => i64::try_from(*c).ok(),
            Value::Ms(ms) if *n == name => Some(*ms),
            _ => None,
        })
    }
}

/// The record an INFO line carries, when moss's own parser accepts its whole
/// message; a line with any other token is `None`, never trimmed.
pub(super) fn parse_record(line: &str) -> Option<Record> {
    let (_, message) = line.trim_end().split_once(&format!("[{}] ", log::Level::Info))?;
    let (kind, fields) = moss_build::build::record::parse(message)?;
    Some(Record { kind, fields })
}

/// The fields of a `build.summary` line the rollup reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BuildSummary {
    /// One of moss's [`TRIGGERS`].
    pub(super) trigger: &'static str,
    pub(super) ok: bool,
    pub(super) total_ms: u64,
    pub(super) cpu_ms: Option<u64>,
    pub(super) footprint_mb: Option<u64>,
}

impl BuildSummary {
    pub(super) fn of(record: &Record) -> Option<Self> {
        if record.kind.name != moss_build::build::record::BUILD.name {
            return None;
        }
        let word = record.word("trigger")?;
        let trigger = *TRIGGERS.iter().find(|t| **t == word)?;
        let ok = record.word("outcome")? == "ok";
        let total_ms = u64::try_from(record.number("total")?).ok()?;
        let count = |name| record.number(name).and_then(|n| u64::try_from(n).ok());
        Some(Self { trigger, ok, total_ms, cpu_ms: count("cpu_ms"), footprint_mb: count("footprint_mb") })
    }
}

/// An `edit_to_paint.summary`: which of moss's [`PAINTS`] and how long.
pub(super) fn paint_of(record: &Record) -> Option<(usize, u64)> {
    if record.kind.name != moss_build::build::record::EDIT_TO_PAINT.name {
        return None;
    }
    let word = record.word("outcome")?;
    let outcome = PAINTS.iter().position(|p| *p == word)?;
    Some((outcome, u64::try_from(record.number("total")?).ok()?))
}

/// A `build.summary` line's fields, when the whole line is moss's record.
#[cfg(test)]
pub(super) fn parse_build_summary(line: &str) -> Option<BuildSummary> {
    BuildSummary::of(&parse_record(line)?)
}

/// A window of `build.summary` lines: one rollup is streamed for each 60 to
/// 200 builds an hour of editing writes. The local log keeps every one.
pub(super) struct BuildRollup {
    pub(super) start: Instant,
    totals_ms: Vec<u64>,
    /// In [`TRIGGERS`]' order.
    by_trigger: Vec<PerTrigger>,
    /// The slowest successful content build's line, the one line the rollup
    /// stands in for that is still streamed.
    worst: Option<(u64, String)>,
    /// Each paint's time, in [`PAINTS`]' order: one line per save would trace
    /// the person's editing rhythm.
    paints_ms: Vec<Vec<u64>>,
    worst_paint: Option<(u64, String)>,
}

#[derive(Default)]
struct PerTrigger {
    builds: usize,
    /// Each build's process CPU.
    cpu_ms: Vec<u64>,
    footprint_max_mb: Option<u64>,
}

/// Triggers whose builds come in runs, so they are counted rather than each
/// streamed; a content build's slowest line is still sent.
pub(super) const COUNTED: [&str; 3] = [CONTENT, "images-settled", "videos-settled"];
const CONTENT: &str = "content";

impl BuildRollup {
    pub(super) fn new(start: Instant) -> Self {
        Self { start, totals_ms: Vec::new(), by_trigger: TRIGGERS.iter().map(|_| PerTrigger::default()).collect(), worst: None,
            paints_ms: PAINTS.iter().map(|_| Vec::new()).collect(), worst_paint: None }
    }

    /// Counts the build; returns its line when it must be streamed as is: a
    /// failed build, or one of a trigger not in [`COUNTED`].
    pub(super) fn add(&mut self, build: BuildSummary, line: String) -> Option<String> {
        self.totals_ms.push(build.total_ms);
        if let Some(t) = TRIGGERS.iter().position(|t| *t == build.trigger).and_then(|i| self.by_trigger.get_mut(i)) {
            t.builds += 1;
            t.cpu_ms.extend(build.cpu_ms);
            t.footprint_max_mb = t.footprint_max_mb.max(build.footprint_mb);
        }
        if !COUNTED.contains(&build.trigger) || !build.ok {
            return Some(line);
        }
        if build.trigger != CONTENT {
            return None;
        }
        if self.worst.as_ref().is_none_or(|(worst, _)| build.total_ms > *worst) {
            self.worst = Some((build.total_ms, line));
        }
        None
    }

    /// Counts a paint; the slowest one's line rides with the slowest build's.
    pub(super) fn add_paint(&mut self, (outcome, total_ms): (usize, u64), line: String) {
        self.paints_ms[outcome].push(total_ms);
        if self.worst_paint.as_ref().is_none_or(|(worst, _)| total_ms > *worst) {
            self.worst_paint = Some((total_ms, line));
        }
    }

    /// The rollup line and the slowest content build's and paint's lines; a
    /// lone build or paint needs no rollup.
    pub(super) fn lines(mut self) -> Vec<String> {
        let worst = self.worst.map(|(_, line)| line).into_iter().chain(self.worst_paint.map(|(_, line)| line));
        let n = self.totals_ms.len();
        if n < 2 && self.paints_ms.iter().map(Vec::len).sum::<usize>() < 2 {
            return worst.collect();
        }
        self.totals_ms.sort_unstable();
        let t = &self.totals_ms;
        // The stream's keys are lowercase words joined by `_`.
        let names: Vec<String> = TRIGGERS.iter().map(|t| t.replace('-', "_")).collect();
        let mut rollup = format!("{}[support-stream] perf.builds count={n}", crate::diagnostics::stamp());
        if n > 0 {
            for (name, t) in names.iter().zip(&self.by_trigger) {
                rollup.push_str(&format!(" {name}={}", t.builds));
            }
            rollup.push_str(&format!(" total_p50={}ms total_p95={}ms total_max={}ms", t[p50(n)], t[p95(n)], t[n - 1]));
        }
        for (name, t) in names.iter().zip(&mut self.by_trigger) {
            let cpu = &mut t.cpu_ms;
            if !cpu.is_empty() {
                cpu.sort_unstable();
                rollup.push_str(&format!(" {name}_cpu_p50={}ms {name}_cpu_p95={}ms", cpu[p50(cpu.len())], cpu[p95(cpu.len())]));
            }
            if let Some(mb) = t.footprint_max_mb {
                rollup.push_str(&format!(" {name}_footprint_max_mb={mb}"));
            }
        }
        for (name, p) in PAINTS.iter().zip(&mut self.paints_ms) {
            if !p.is_empty() {
                p.sort_unstable();
                let n = p.len();
                rollup.push_str(&format!(" {name}_paint_p50={}ms {name}_paint_p95={}ms {name}_paint_max={}ms", p[p50(n)], p[p95(n)], p[n - 1]));
            }
        }
        rollup.push('\n');
        std::iter::once(rollup).chain(worst).collect()
    }
}

/// The index of the median and of the 95th percentile in `n` sorted values.
fn p50(n: usize) -> usize {
    (n - 1) / 2
}

fn p95(n: usize) -> usize {
    (n * 95).div_ceil(100) - 1
}

/// A window of warning and error lines: each distinct line is sent once,
/// with ` count=N` when it came N > 1 times. Distinct means equal without the
/// `[date][time]` stamp, so the level, target, call site and any constant
/// message all count; a line seen once is sent byte for byte as it came.
pub(super) struct SiteRollup {
    pub(super) start: Instant,
    /// The first line of each site, in arrival order, and how often it came.
    sites: Vec<(String, u64)>,
    index: HashMap<String, usize>,
}

impl SiteRollup {
    pub(super) fn new(start: Instant) -> Self {
        Self { start, sites: Vec::new(), index: HashMap::new() }
    }

    pub(super) fn add(&mut self, line: String) {
        let key = without_stamp(&line).to_owned();
        match self.index.get(&key) {
            Some(&i) => self.sites[i].1 += 1,
            None => {
                self.index.insert(key, self.sites.len());
                self.sites.push((line, 1));
            }
        }
    }

    pub(super) fn lines(self) -> impl Iterator<Item = String> {
        self.sites.into_iter().map(|(mut line, n)| {
            if n > 1 {
                line.truncate(line.trim_end_matches('\n').len());
                line.push_str(&format!(" count={n}\n"));
            }
            line
        })
    }
}

/// `line` without a leading `[YYYY-MM-DD][HH:MM:SS]`.
fn without_stamp(line: &str) -> &str {
    let b = line.as_bytes();
    let stamped = b.len() >= 22 && b[0] == b'[' && b[11] == b']' && b[12] == b'[' && b[21] == b']';
    line.get(22..).filter(|_| stamped).unwrap_or(line)
}
