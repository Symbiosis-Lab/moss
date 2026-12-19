//! The divider drag follows the native mouse. Relayed through the editor's
//! page, each position reached the window 3–37 ms late, a different amount
//! every frame, so the seam stopped and jumped.
//!
//! The shell still owns the gesture: the click threshold, the overshoot bump,
//! the snaps and the commit. This module only supplies the moves, from the
//! shell's first transient write of a drag until the native mouse-up, and the
//! shell's own transient writes are dropped meanwhile. Both compute the
//! position from the same grab point and the same pointer events.
//!
//! A native drag lives inside one native press: the press's mouse-down clears
//! any earlier one and its mouse-up ends it. It never waits for the shell's
//! commit, since a snap ends the gesture without one.

use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock, PoisonError};

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};

use crate::system::utils::{MIN_PANEL_WIDTH, WEBVIEW_GAP};

/// One drag, from the relay's Down to the native mouse-up.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    /// The pointer's x at mouse-down, in window points.
    grab_x: f64,
    /// The panel's width and the window's at Down, as the shell's drag reads
    /// them (`get_divider_info`).
    start: f64,
    total: f64,
    /// Set by the shell's first transient write: past the click threshold and
    /// allowed to drag.
    engaged: bool,
}

impl Drag {
    /// The shell's clamp (`clampSplit` in divider.ts): both panes keep
    /// `MIN_PANEL_WIDTH` (= `MOBILE_WIDTH`), floored there on a narrow window.
    fn position(&self, x: f64) -> Option<f64> {
        let max = (self.total - WEBVIEW_GAP - MIN_PANEL_WIDTH).max(MIN_PANEL_WIDTH);
        self.engaged.then(|| (self.start + x - self.grab_x).clamp(MIN_PANEL_WIDTH, max))
    }
}

/// The left button as the monitor sees it, and the drag riding that press.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Press {
    /// The x of the current press, `None` while the button is up.
    down_x: Option<f64>,
    drag: Option<Drag>,
}

#[derive(Debug, Clone, Copy)]
enum Mouse { Down(f64), Dragged(f64), Up }

impl Press {
    /// One native event; a drag returns the boundary it moves to.
    fn native(&mut self, event: Mouse) -> Option<f64> {
        match event {
            Mouse::Down(x) => *self = Press { down_x: Some(x), drag: None },
            Mouse::Up => *self = Press::default(),
            Mouse::Dragged(x) => return self.drag.and_then(|d| d.position(x)),
        }
        None
    }

    /// The relay's Down arms a drag at its press; one that arrives after the
    /// press ended has nothing to drive.
    fn arm(&mut self, start: f64, total: f64) {
        self.drag = self.down_x.map(|grab_x| Drag { grab_x, start, total, engaged: false });
    }

    /// Whether a shell `set_divider_position` goes through. A commit always
    /// does and ends native driving, since a snap or a commit decides the
    /// geometry; the first move engages the drag; later moves are relayed
    /// positions older than the native one.
    fn shell_write(&mut self, commit: bool) -> bool {
        match &mut self.drag {
            Some(_) if commit => {
                self.drag = None;
                true
            }
            Some(d) if !d.engaged => {
                d.engaged = true;
                true
            }
            Some(_) => false,
            None => true,
        }
    }
}

static PRESS: Mutex<Press> = Mutex::new(Press { down_x: None, drag: None });
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

fn press() -> std::sync::MutexGuard<'static, Press> {
    PRESS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The relay's Down arms a drag; Cancel ends it. The relay's Up follows the
/// native mouse-up, which has already ended it.
pub fn phase(app: &tauri::AppHandle, phase: crate::events::DividerPointerPhase) {
    use crate::events::DividerPointerPhase as P;
    match phase {
        P::Down => {
            let Ok((start, total)) = crate::plugins::plugin_runtime::divider_info(app) else { return };
            press().arm(start, total);
        }
        P::Cancel => press().drag = None,
        _ => {}
    }
}

/// See [`Press::shell_write`].
pub fn shell_write_goes_through(commit: bool) -> bool {
    press().shell_write(commit)
}

/// Install the left-mouse monitor once, on the main thread.
pub fn install(app: &tauri::AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    let _ = app.run_on_main_thread(|| {
        let block = RcBlock::new(|ev: NonNull<NSEvent>| -> *mut NSEvent {
            let event = unsafe { ev.as_ref() };
            let x = unsafe { event.locationInWindow() }.x;
            match unsafe { event.r#type() } {
                NSEventType::LeftMouseDown => { press().native(Mouse::Down(x)); }
                NSEventType::LeftMouseUp => { press().native(Mouse::Up); }
                _ => on_drag(x),
            }
            ev.as_ptr()
        });
        let monitor: Option<objc2::rc::Retained<AnyObject>> = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::LeftMouseDown | NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp,
                &block,
            )
        };
        std::mem::forget(monitor);
        std::mem::forget(block);
    });
}

/// On the main thread, from the monitor. The lock is released before the write.
fn on_drag(x: f64) {
    let Some(app) = APP.get() else { return };
    if crate::system::panel_animator::is_closing() {
        return;
    }
    let Some(position) = press().native(Mouse::Dragged(x)) else { return };
    use tauri::Manager;
    let Some(w) = app.get_window("main") else { return };
    let (Ok(size), Ok(scale)) = (w.inner_size(), w.scale_factor()) else { return };
    let (win_w, win_h) = (size.width as f64 / scale, size.height as f64 / scale);
    if let Err(e) = crate::system::panel_animator::write_boundary(app, position, win_w, win_h, false) {
        log::warn!(target: "plugin", "[divider] native drag write failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press at x 600 on the editor's strip, armed by the relay's Down.
    fn armed() -> Press {
        let mut p = Press::default();
        p.native(Mouse::Down(600.0));
        p.arm(500.0, 1400.0);
        p
    }

    #[test]
    fn native_moves_wait_for_the_shell_to_engage() {
        let mut p = armed();
        assert_eq!(p.native(Mouse::Dragged(640.0)), None);
        assert!(p.shell_write(false), "the engaging write goes through");
        assert_eq!(p.native(Mouse::Dragged(640.0)), Some(540.0));
    }

    #[test]
    fn engaged_drag_drops_the_shells_moves_and_ends_at_its_commit() {
        let mut p = armed();
        p.shell_write(false);
        assert!(!p.shell_write(false), "a relayed move is dropped while native drives");
        assert!(p.shell_write(true), "the shell's commit goes through");
        assert_eq!(p.drag, None);
        assert!(p.shell_write(false), "outside a drag every write goes through");
    }

    #[test]
    fn position_keeps_both_panes_at_least_mobile_width() {
        let mut p = armed();
        p.shell_write(false);
        assert_eq!(p.native(Mouse::Dragged(0.0)), Some(MIN_PANEL_WIDTH));
        assert_eq!(p.native(Mouse::Dragged(5000.0)), Some(1400.0 - WEBVIEW_GAP - MIN_PANEL_WIDTH));
        let mut narrow = Press::default();
        narrow.native(Mouse::Down(600.0));
        narrow.arm(500.0, 600.0);
        narrow.shell_write(false);
        assert_eq!(narrow.native(Mouse::Dragged(5000.0)), Some(MIN_PANEL_WIDTH), "floored like the shell's clamp");
    }

    /// After an editor-side drag that snapped, a drag on
    /// the preview's grab zone must move the divider, not only the inset.
    #[test]
    fn a_snap_without_a_commit_leaves_the_next_drag_to_the_shell() {
        let mut p = armed();
        p.shell_write(false);
        assert_eq!(p.native(Mouse::Dragged(150.0)), Some(MIN_PANEL_WIDTH));
        p.native(Mouse::Up);
        assert!(p.shell_write(false), "the snap's merge frames reach the window");

        // A press on the preview's strip: the relay sends no Down.
        p.native(Mouse::Down(900.0));
        assert!(p.shell_write(false), "the shell's drag moves the divider");
        assert!(p.shell_write(false));
        assert_eq!(p.native(Mouse::Dragged(950.0)), None, "nothing native drives it");
    }

    #[test]
    fn a_relay_down_after_its_press_ended_arms_nothing() {
        let mut p = Press::default();
        p.native(Mouse::Down(600.0));
        p.native(Mouse::Up);
        p.arm(500.0, 1400.0);
        assert_eq!(p.drag, None);
        assert!(p.shell_write(false));
    }
}
