//! The divider's grab zone over a web page: a transparent view above the
//! page's last points. A remote page gets no IPC, so it cannot carry the
//! editor's script strip, and its webview covers the shell's divider there.
//!
//! The view only supplies pointer input, on the path the editor's strip uses;
//! the shell owns the gesture. It must be the page's sibling: as the page's
//! child it loses the cursor to the page.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSCursor, NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindowOrderingMode};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::Manager;

use crate::events::{DividerPointer, DividerPointerPhase as Phase};
use crate::system::utils::LogicalFrame;

thread_local! {
    /// One per app, hidden when no page needs it and never removed: a press
    /// that outlives its page still delivers its mouse-up here.
    static VIEW: std::cell::RefCell<Option<Retained<GrabView>>> = const { std::cell::RefCell::new(None) };
}

pub struct Ivars {
    app: tauri::AppHandle,
    hovered: Cell<bool>,
}

define_class!(
    /// # Safety
    /// - `NSView` has no subclassing requirements beyond main-thread use, which
    ///   `#[thread_kind = MainThreadOnly]` enforces.
    /// - Does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "MossDividerGrabView"]
    #[ivars = Ivars]
    struct GrabView;

    unsafe impl NSObjectProtocol for GrabView {}

    impl GrabView {
        #[unsafe(method(mouseDown:))]
        fn _mouse_down(&self, event: &NSEvent) { self.send(Phase::Down, event); }

        #[unsafe(method(mouseDragged:))]
        fn _mouse_dragged(&self, event: &NSEvent) { self.send(Phase::Move, event); }

        #[unsafe(method(mouseUp:))]
        fn _mouse_up(&self, event: &NSEvent) { self.send(Phase::Up, event); }

        #[unsafe(method(mouseEntered:))]
        fn _mouse_entered(&self, event: &NSEvent) {
            self.ivars().hovered.set(true);
            self.send(Phase::Enter, event);
        }

        #[unsafe(method(mouseExited:))]
        fn _mouse_exited(&self, event: &NSEvent) {
            self.ivars().hovered.set(false);
            self.send(Phase::Leave, event);
        }

        /// The page beneath hears every move too and sets its own cursor late;
        /// WebKit leaves the cursor alone only inside a cursor rect. The
        /// replacements for this cursor need macOS 15.
        #[unsafe(method(resetCursorRects))]
        #[allow(deprecated)]
        fn _reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::resizeLeftRightCursor());
        }

        /// The wheel, momentum included, is the page's.
        #[unsafe(method(scrollWheel:))]
        fn _scroll_wheel(&self, event: &NSEvent) {
            if let Some(view) = self.view_under(event) {
                view.scrollWheel(event);
            }
        }

        /// A clear view defaults to YES, and a drag here moves the divider.
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn _mouse_down_can_move_window(&self) -> Bool { Bool::NO }
    }
);

impl GrabView {
    fn new(mtm: MainThreadMarker, app: tauri::AppHandle) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { app, hovered: Cell::new(false) });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        // SAFETY: NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the owner is the view that holds the area, so it outlives it.
        unsafe {
            let area = NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                frame,
                options,
                Some(&*(Retained::as_ptr(&this).cast::<AnyObject>())),
                None,
            );
            this.addTrackingArea(&area);
        }
        this
    }

    fn send(&self, phase: Phase, event: &NSEvent) {
        let Some(height) = self.window().and_then(|w| w.contentView()).map(|v| v.frame().size.height) else { return };
        let y = event.locationInWindow().y;
        let screen_x = NSEvent::mouseLocation().x;
        self.forward(DividerPointer { phase, screen_x, client_y: client_y(height, y) });
    }

    fn forward(&self, input: DividerPointer) {
        let _ = crate::plugins::plugin_runtime::browser::divider::forward(&self.ivars().app, input);
    }

    fn view_under(&self, event: &NSEvent) -> Option<Retained<NSView>> {
        // SAFETY: main-thread view-tree reads.
        let parent = unsafe { self.superview() }?;
        let at = parent.convertPoint_fromView(event.locationInWindow(), None);
        parent.subviews().to_vec().into_iter().rev().filter(|v| !std::ptr::eq(&**v, &**self)).find_map(|v| v.hitTest(at))
    }

    fn hide(&self) {
        self.setHidden(true);
        // A view hidden under the pointer gets no mouseExited.
        if self.ivars().hovered.replace(false) {
            self.forward(DividerPointer { phase: Phase::Leave, screen_x: 0.0, client_y: 0.0 });
        }
    }
}

/// AppKit measures a window from its bottom, the shell from its top.
fn client_y(content_height: f64, y_in_window: f64) -> f64 {
    content_height - y_in_window
}

/// The frame in `parent` for a rect measured from the window's top left.
fn frame_in_parent(parent_height: f64, flipped: bool, (x, y, w, h): LogicalFrame) -> NSRect {
    let y = if flipped { y } else { parent_height - y - h };
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// Put the zone at `zone`, directly above the page, or hide it.
pub fn place(app: &tauri::AppHandle, zone: Option<LogicalFrame>) {
    let Some(zone) = zone else {
        let _ = app.run_on_main_thread(|| VIEW.with_borrow(|v| if let Some(v) = v { v.hide() }));
        return;
    };
    let Some(page) = app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL) else { return };
    let app = app.clone();
    let _ = page.with_webview(move |native| {
        let Some(mtm) = MainThreadMarker::new() else { return };
        // SAFETY: Tauri supplies a live WKWebView (an NSView) on the main thread.
        let Some(page) = (unsafe { (native.inner() as *const NSView).as_ref() }) else { return };
        // SAFETY: as above.
        let Some(parent) = (unsafe { page.superview() }) else { return };
        let view = VIEW.with_borrow_mut(|v| v.get_or_insert_with(|| GrabView::new(mtm, app)).clone());
        view.setFrame(frame_in_parent(parent.frame().size.height, parent.isFlipped(), zone));
        // Re-adding a view ends its press, so only when the page is not below it.
        let siblings = parent.subviews();
        let index = |v: &NSView| siblings.iter().position(|s| std::ptr::eq(&*s, v));
        if index(&view) < index(page) {
            parent.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Above, Some(page));
        }
        view.setHidden(false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn y_runs_from_the_top_of_the_window() {
        assert_eq!(client_y(900.0, 900.0), 0.0);
        assert_eq!(client_y(900.0, 852.0), 48.0);
        assert_eq!(client_y(900.0, 0.0), 900.0);
    }

    #[test]
    fn the_frame_keeps_the_titlebar_clear_in_either_coordinate_system() {
        let zone = (488.0, 48.0, 12.0, 852.0);
        assert_eq!(frame_in_parent(900.0, false, zone).origin, NSPoint::new(488.0, 0.0));
        assert_eq!(frame_in_parent(900.0, true, zone).origin, NSPoint::new(488.0, 48.0));
    }
}
