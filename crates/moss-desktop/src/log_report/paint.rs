//! The time from an edit to the preview's paint, written as moss's
//! `edit_to_paint` record on the `build` target. The webview reports only how
//! it painted; the clock and the record stay on this side, so no page or path
//! crosses into the line.

use moss_build::build::{record, BuildTrigger};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

/// An edit waits in `pending` until its build starts, then in `armed` until
/// the preview paints. A newer edit's build replaces an unanswered one, so a
/// paint that never came cannot stretch the next edit's time.
struct Stamps {
    pending: Option<Instant>,
    armed: Option<(Instant, &'static str)>,
}

impl Stamps {
    /// A rebuild was asked for; an edit's keeps the oldest unbuilt edit's time.
    fn requested(&mut self, trigger: &BuildTrigger) {
        if matches!(trigger, BuildTrigger::ContentOnly(_) | BuildTrigger::Structural(_)) {
            self.pending.get_or_insert_with(Instant::now);
        }
    }

    /// No build follows the pending edit: what it changed is already built, or
    /// nobody is looking, so the wait would not be the person's.
    fn dropped(&mut self) {
        self.pending = None;
    }

    /// A build started; it carries the pending edit, if any.
    fn started(&mut self, trigger: &BuildTrigger) {
        if let Some(at) = self.pending.take() {
            self.armed = Some((at, record::trigger_word(trigger)));
        }
    }

    /// The record for the edit this paint answers; `None` when none waits.
    fn painted(&mut self, paint: Paint) -> Option<String> {
        let (at, trigger) = self.armed.take()?;
        let mut r = record::Record::new(&record::EDIT_TO_PAINT);
        r.word("outcome", paint.word());
        r.word("trigger", trigger);
        r.ms("total", i64::try_from(at.elapsed().as_millis()).unwrap_or(i64::MAX));
        Some(r.line())
    }
}

static STAMPS: Mutex<Stamps> = Mutex::new(Stamps { pending: None, armed: None });

fn stamps() -> MutexGuard<'static, Stamps> {
    STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn requested(trigger: &BuildTrigger) {
    stamps().requested(trigger);
}

pub(crate) fn dropped() {
    stamps().dropped();
}

pub(crate) fn started(trigger: &BuildTrigger) {
    stamps().started(trigger);
}

/// How the preview answered an edit; the words are moss's [`record::PAINTS`].
#[derive(Debug, Clone, Copy, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Paint {
    Morph,
    Reload,
    MorphFailedReload,
    None,
}

impl Paint {
    fn word(self) -> &'static str {
        match self {
            Self::Morph => "morph",
            Self::Reload => "reload",
            Self::MorphFailedReload => "morph_failed_reload",
            Self::None => "none",
        }
    }
}

#[tauri::command]
#[specta::specta]
pub fn report_paint(paint: Paint) {
    if let Some(line) = stamps().painted(paint) {
        log::info!(target: "build", "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit() -> BuildTrigger {
        BuildTrigger::ContentOnly(vec!["posts/a.md".into()])
    }

    // Its own stamps: every worker test in this crate drives the global ones.
    #[test]
    fn a_paint_answers_the_edit_its_build_carried_once() {
        let all = [Paint::Morph, Paint::Reload, Paint::MorphFailedReload, Paint::None];
        let words: Vec<_> = all.iter().map(|p| p.word()).collect();
        assert_eq!(words, record::PAINTS, "one variant per word moss's table allows");
        let mut s = Stamps { pending: None, armed: None };
        assert_eq!(s.painted(Paint::Morph), None, "no edit waits");

        s.requested(&edit());
        s.started(&edit());
        let line = s.painted(Paint::MorphFailedReload).expect("the edit's paint");
        assert!(line.starts_with("edit_to_paint.summary outcome=morph_failed_reload trigger=content total="), "{line}");
        assert!(!line.contains('/'), "{line}");
        assert_eq!(s.painted(Paint::Reload), None, "a second paint answers nothing");

        s.requested(&edit());
        s.dropped();
        s.started(&BuildTrigger::Full);
        assert_eq!(s.painted(Paint::Morph), None, "a dropped edit is not timed by a later build");

        s.requested(&BuildTrigger::Full);
        s.started(&BuildTrigger::Full);
        assert_eq!(s.painted(Paint::Morph), None, "only an edit starts the clock");
    }
}
