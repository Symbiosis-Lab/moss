//! When moss looks for an update: shortly after launch, then about once a day
//! while it runs, and soon after the computer wakes. moss lives in the menu
//! bar for days, so a check made only at launch goes stale for
//! exactly the people who never quit it.
//!
//! The loop ticks every [`TICK`] and asks [`Schedule::due`], which reads the
//! wall clock. A single 24-hour sleep would not do: the monotonic clock behind
//! tokio's timers stops while the Mac sleeps, so "24 h" would stretch by every
//! nap. The same wall-clock reading is how a wake is noticed: a gap between
//! two ticks much longer than [`TICK`] means the machine was asleep.

use crate::infra::app_config::AutoUpdatePreference;
use std::time::{Duration, SystemTime};

/// From launch to the first check: long enough to stay out of the way of
/// opening a folder.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(5);
/// How often the loop asks whether a check is due.
const TICK: Duration = Duration::from_secs(15 * 60);
/// About a day between checks, spread by up to [`JITTER`] either way so a
/// release is not fetched by every running copy in the same minute.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const JITTER: Duration = Duration::from_secs(60 * 60);
/// A gap between ticks longer than this was spent asleep.
const WAKE_GAP: Duration = Duration::from_secs(20 * 60);
/// A wake checks only if the last check is at least this old, so a laptop
/// that naps every few minutes does not check every few minutes.
const WAKE_FLOOR: Duration = Duration::from_secs(60 * 60);

pub struct Schedule {
    interval: Duration,
    last_check: Option<SystemTime>,
    last_tick: Option<SystemTime>,
}

impl Schedule {
    /// `jitter` is clamped to `0..=2 × JITTER`; the interval is
    /// `DAY - JITTER + jitter`.
    pub fn new(jitter: Duration) -> Self {
        Self { interval: DAY - JITTER + jitter.min(2 * JITTER), last_check: None, last_tick: None }
    }

    /// Whether to check now. Records the check when it says yes. `Never`
    /// says no, and the first tick after it is lifted says yes.
    pub fn due(&mut self, now: SystemTime, pref: AutoUpdatePreference) -> bool {
        let woke = self.last_tick.is_some_and(|tick| elapsed(tick, now) > WAKE_GAP);
        self.last_tick = Some(now);
        if matches!(pref, AutoUpdatePreference::Never) {
            self.last_check = None;
            return false;
        }
        let due = match self.last_check {
            None => true,
            // A clock set back would otherwise hold off every check until it
            // caught up again.
            Some(last) => match now.duration_since(last) {
                Err(_) => true,
                Ok(since) => since >= self.interval || (woke && since >= WAKE_FLOOR),
            },
        };
        if due {
            self.last_check = Some(now);
        }
        due
    }
}

fn elapsed(from: SystemTime, to: SystemTime) -> Duration {
    to.duration_since(from).unwrap_or_default()
}

/// Run the checks for as long as moss runs.
pub fn spawn(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let jitter = Duration::from_secs(rand::random::<u64>() % (2 * JITTER.as_secs() + 1));
        let mut schedule = Schedule::new(jitter);
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        loop {
            let pref = crate::infra::app_config::read_auto_update_preference(&app);
            if schedule.due(SystemTime::now(), pref) {
                super::check_for_updates_background(&app).await;
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use AutoUpdatePreference::{Never, Notify};

    const HOUR: Duration = Duration::from_secs(60 * 60);

    /// A clock that only moves when told to, and the loop's tick on top of it.
    struct Clock {
        now: SystemTime,
        schedule: Schedule,
    }

    impl Clock {
        fn new() -> Self {
            Self { now: SystemTime::UNIX_EPOCH + DAY * 20_000, schedule: Schedule::new(JITTER) }
        }

        /// Run ticks until `span` has passed, as an awake machine does, and
        /// count the checks.
        fn run(&mut self, span: Duration, pref: AutoUpdatePreference) -> usize {
            let end = self.now + span;
            let mut checks = 0;
            while self.now < end {
                self.now += TICK;
                checks += usize::from(self.schedule.due(self.now, pref));
            }
            checks
        }

        /// The machine sleeps for `span`; the first tick after waking answers.
        fn sleep_then_tick(&mut self, span: Duration) -> bool {
            self.now += span + TICK;
            self.schedule.due(self.now, Notify)
        }
    }

    #[test]
    fn checks_at_launch_and_not_again_within_the_day() {
        let mut clock = Clock::new();
        assert!(clock.schedule.due(clock.now, Notify), "the launch check");
        assert_eq!(clock.run(DAY - TICK, Notify), 0);
    }

    #[test]
    fn checks_about_once_a_day_while_running() {
        let mut clock = Clock::new();
        clock.schedule.due(clock.now, Notify);
        assert_eq!(clock.run(DAY * 7, Notify), 7, "one check a day for a week in the menu bar");
    }

    #[test]
    fn the_day_is_jittered_by_up_to_an_hour_either_way() {
        assert_eq!(Schedule::new(Duration::ZERO).interval, DAY - HOUR);
        assert_eq!(Schedule::new(2 * JITTER).interval, DAY + HOUR);
        assert_eq!(Schedule::new(HOUR * 10).interval, DAY + HOUR, "clamped");
    }

    #[test]
    fn checks_on_waking_from_sleep() {
        let mut clock = Clock::new();
        clock.schedule.due(clock.now, Notify);
        clock.run(HOUR * 3, Notify);
        assert!(clock.sleep_then_tick(HOUR * 8), "an overnight sleep is followed by a check");
    }

    #[test]
    fn a_wake_soon_after_a_check_does_not_check_again() {
        let mut clock = Clock::new();
        clock.schedule.due(clock.now, Notify);
        assert!(!clock.sleep_then_tick(Duration::from_secs(20 * 60)), "a short nap right after the check");
    }

    #[test]
    fn a_sleep_past_the_day_is_one_check_not_several() {
        let mut clock = Clock::new();
        clock.schedule.due(clock.now, Notify);
        assert!(clock.sleep_then_tick(DAY * 3));
        assert_eq!(clock.run(DAY - TICK * 2, Notify), 0);
    }

    #[test]
    fn never_means_no_check_at_launch_after_a_day_or_on_wake() {
        let mut clock = Clock::new();
        assert!(!clock.schedule.due(clock.now, Never));
        assert_eq!(clock.run(DAY * 3, Never), 0);
        clock.now += HOUR * 8;
        assert!(!clock.schedule.due(clock.now, Never));
    }

    #[test]
    fn lifting_never_checks_at_the_next_tick() {
        let mut clock = Clock::new();
        clock.run(HOUR, Never);
        assert_eq!(clock.run(TICK, Notify), 1);
    }

    #[test]
    fn a_clock_set_back_does_not_stop_the_checks() {
        let mut clock = Clock::new();
        clock.schedule.due(clock.now, Notify);
        clock.now -= DAY * 30;
        assert!(clock.schedule.due(clock.now, Notify));
    }

    /// The loop is what `setup()` starts; without that call none of the above
    /// runs in the app.
    #[test]
    fn setup_starts_the_schedule() {
        let lib = include_str!("../lib.rs");
        assert!(lib.contains("updater::schedule::spawn(app.handle())"), "lib.rs no longer starts the update schedule");
    }
}
