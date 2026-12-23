//! Turns the 3×-recurring WindowLabelAlreadyExists("main") race into a CI unit
//! test (a pure in-memory form of the invariant). A label registry replays
//! the op-list produced by `window_controller::ops_for` and asserts no op
//! requires a label that is still registered. Pairs with the grep-invariant
//! tests (window_invariant_test.rs) which catch *source* violations; this one
//! catches *behavioral* sequencing.

use moss::system::window_controller::{ops_for, plan_open, Op};
use moss::system::MainWindowState;
use std::collections::HashSet;

/// Models Tauri label registration. `destroy_main_async` leaves the label
/// registered (frees only on the async round-trip — NOT modelled as freed);
/// `close_child_sync` frees immediately.
#[derive(Default)]
struct Registry {
    live: HashSet<String>,
}

impl Registry {
    fn build_main_once(&mut self) -> Result<(), String> {
        self.register("main")
    }
    fn add_child(&mut self, l: &str) -> Result<(), String> {
        self.register(l)
    }
    fn register(&mut self, l: &str) -> Result<(), String> {
        if !self.live.insert(l.to_string()) {
            return Err(format!("WindowLabelAlreadyExists(\"{l}\")"));
        }
        Ok(())
    }
    fn close_child_sync(&mut self, l: &str) {
        self.live.remove(l);
    }
    /// destroy_main_async: deliberately does NOT free synchronously.
    fn destroy_main_async(&self) { /* label stays registered until round-trip */
    }

    fn apply(&mut self, op: &Op) -> Result<(), String> {
        match op {
            Op::BuildMainOnce => self.build_main_once(),
            Op::AddChild(l) => self.add_child(l),
            Op::CloseChildSync(l) => {
                self.close_child_sync(l);
                Ok(())
            }
            Op::NavigateExisting(_) | Op::ReuseScript => Ok(()),
        }
    }
}

#[test]
fn mount_fresh_preview_never_collides_across_repeated_cycles() {
    let mut reg = Registry::default();
    reg.apply(&Op::BuildMainOnce).unwrap(); // first launch
    reg.apply(&Op::AddChild("preview")).unwrap(); // initial preview
                                                  // Repeated close -> re-pick (Dormant -> MountFreshPreview), the exact
                                                  // alternation that regressed the persistent-window fix.
    for _ in 0..5 {
        let plan = plan_open(MainWindowState::Dormant, false, false);
        for op in ops_for(plan) {
            reg.apply(&op).expect("op-list must never collide");
        }
    }
}

#[test]
fn destroy_then_build_main_is_detected_as_a_collision() {
    // Synthesises the buggy transition to prove the simulator HAS teeth:
    // destroy main (async, not freed) then immediately build main again.
    let mut reg = Registry::default();
    reg.apply(&Op::BuildMainOnce).unwrap();
    reg.destroy_main_async(); // label NOT freed yet
    let err = reg.build_main_once().unwrap_err(); // would collide
    assert!(err.contains("WindowLabelAlreadyExists(\"main\")"));
}

#[test]
fn two_persistent_top_level_labels_never_rebuilt() {
    // `main` AND `launcher` are top-level labels, each built exactly
    // once at startup and never destroyed — a second build of either is the
    // forbidden churn (destroy frees only on the async round-trip).
    let mut reg = Registry::default();
    reg.apply(&Op::BuildMainOnce).unwrap();
    reg.register("launcher").unwrap();
    reg.destroy_main_async(); // label NOT freed
    assert!(reg.build_main_once().is_err());
    assert!(reg.register("launcher").is_err());
}
