//! The moss-owned views the three standard window buttons live in.
//!
//! AppKit re-asserts each button's canonical origin into whatever superview
//! the button currently has, every frame, without ever consulting that
//! superview — the same values land whether the superview is `NSTitlebarView`
//! or a view moss owns.
//! Healing the drift after AppKit's write loses every frame of a resize,
//! because AppKit's write is always the last one before the layer tree
//! commits. Owning the superview doesn't remove that second writer — it only
//! changes what the second writer's numbers mean, and reinterpreting AppKit's
//! origin in a narrower superview can throw a button out of its parent's
//! bounds.
//!
//! So moss stops competing for the button's origin. Each button gets its own
//! SLOT view parked at `desired - canonical`, and AppKit's write lands exactly
//! where moss wanted it. moss writes only its own slots, which nothing else
//! touches; AppKit writes only the buttons, which moss no longer touches. There
//! is no longer a value two writers disagree about, so there is nothing left to
//! be one paint behind on.
//!
//! One slot per button, rather than Electron's single shared container
//! (https://github.com/electron/electron/issues/21781), because a shared container can only offset the
//! cluster as a unit — which is why Electron is stuck with AppKit's 23pt
//! spacing. A per-button slot absorbs a different correction for each disc, and
//! that is what buys moss its 20pt.
//!
//! The buttons are the REAL `standardWindowButton(_:)` instances, not
//! replacements, so every native behaviour that is not position stays AppKit's:
//! the close/miniaturize/zoom actions, enabled state, the green button's Tahoe
//! tiling menu, option-click. Three behaviours DO come from the superview and
//! are re-implemented here:
//!
//! - **Hover glyphs.** A standard button asks its superview `-_mouseInGroup:`
//!   to decide whether to draw its ×/−/+. Its superview is now a slot, so the
//!   slot forwards the question to the cluster, which answers it from a single
//!   tracking area spanning all three discs — hovering any one must light all
//!   three — and tells each button to ask again (`set_hovered`). `ActiveAlways`, because macOS reveals the glyphs on a BACKGROUND
//!   window's cluster too, which a hover test on the focused window still
//!   passes if you get it wrong.
//! - **Window drag / double-click.** The gaps between the discs were
//!   `NSTitlebarView` surface. `hitTest:` on both the cluster and the slots
//!   returns nil for anything that is not a button, so those points fall
//!   through to the titlebar as before.
//! - **Accessibility.** Neither the cluster nor the slots are accessibility
//!   elements; the buttons under them are exposed exactly as before.
//!
//! Geometry lives in `system/window_chrome.rs` (the chrome owner) and arrives
//! here fully computed. This module owns the views, not the numbers.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObjectProtocol, Sel};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSPoint, NSRect, NSRunLoopCommonModes, NSSize,
};

use crate::platform::TrafficLightAdoption;

#[derive(Default)]
pub struct Ivars {
    /// Whether the pointer is inside the cluster — the answer to
    /// `-_mouseInGroup:`, which is what makes the glyphs appear. One flag for
    /// all three discs: AppKit lights the whole cluster on hover, not the disc
    /// under the pointer.
    hovered: Cell<bool>,
}

#[derive(Default)]
pub struct SlotIvars {
    /// Which of the three standard buttons this slot holds, so a re-adopt finds
    /// its own slot by identity rather than by z-order — AppKit reorders the
    /// container's subviews whenever it re-adds its titlebar view.
    index: Cell<usize>,
    /// The button this slot is responsible for, as a pointer. Read only on the
    /// main thread, and only to put a stolen button back; the window and its
    /// titlebar are app-lifetime.
    button: Cell<usize>,
}

define_class!(
    /// Container for the three slot views, and the owner of the hover state.
    ///
    /// # Safety
    /// - `NSView` has no subclassing requirements beyond main-thread use, which
    ///   `#[thread_kind = MainThreadOnly]` enforces.
    /// - Does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "MossTrafficLightsView"]
    #[ivars = Ivars]
    pub struct TrafficLightsView;

    unsafe impl NSObjectProtocol for TrafficLightsView {}

    impl TrafficLightsView {
        /// Asked by a slot on a button's behalf. Private, and unchanged since
        /// the buttons grew hover glyphs; if a future macOS renames it the
        /// discs simply stay blank, which is what verification step 8 is
        /// looking for.
        ///
        /// Returned as `objc2::runtime::Bool`, not Rust `bool`: ObjC `BOOL` is
        /// `signed char`, Rust `bool` encodes as `Encoding::Bool`, and the
        /// `relax-sign-encoding` feature moss enables does not cover that pair.
        #[unsafe(method(_mouseInGroup:))]
        fn _mouse_in_group(&self, _button: *mut NSView) -> Bool {
            Bool::new(self.ivars().hovered.get())
        }

        #[unsafe(method(mouseEntered:))]
        fn _mouse_entered(&self, _event: *mut NSEvent) {
            self.set_hovered(true);
        }

        #[unsafe(method(mouseExited:))]
        fn _mouse_exited(&self, _event: *mut NSEvent) {
            self.set_hovered(false);
        }

        /// Transparent to everything but the buttons. Without this the view
        /// swallows the 6pt gaps between the discs, where dragging moves the
        /// window and double-clicking runs the system's title-bar action.
        #[unsafe(method(hitTest:))]
        fn _hit_test(&self, point: NSPoint) -> *mut NSView {
            // SAFETY: main-thread AppKit call into our own superclass.
            let hit: *mut NSView = unsafe { msg_send![super(self), hitTest: point] };
            if std::ptr::eq(hit.cast_const(), (self as *const Self).cast()) {
                std::ptr::null_mut()
            } else {
                hit
            }
        }

        /// Belt-and-braces: `InVisibleRect` keeps the rect in sync by itself, so
        /// this only has to notice an area going missing.
        #[unsafe(method(updateTrackingAreas))]
        fn _update_tracking_areas(&self) {
            // SAFETY: main-thread AppKit call into our own superclass.
            unsafe {
                let _: () = msg_send![super(self), updateTrackingAreas];
            }
            if self.trackingAreas().count() == 0 {
                self.install_tracking_area();
            }
        }

        /// The view contributes no accessibility node of its own; the buttons
        /// under it are exposed exactly as they were in `NSTitlebarView`.
        #[unsafe(method(isAccessibilityElement))]
        fn _is_accessibility_element(&self) -> Bool {
            Bool::NO
        }

        /// Belt-and-braces with `hitTest:`: AppKit also derives a window's
        /// draggable region from its view tree, and the default for a view that
        /// implements mouse handlers is NO. The cluster's gaps must keep
        /// dragging the window.
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn _mouse_down_can_move_window(&self) -> Bool {
            Bool::YES
        }
    }
);

define_class!(
    /// Holds exactly one standard window button, offset so that the origin
    /// AppKit insists on writing into it renders where moss asked for.
    ///
    /// # Safety
    /// - `NSView` has no subclassing requirements beyond main-thread use, which
    ///   `#[thread_kind = MainThreadOnly]` enforces.
    /// - Does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "MossTrafficLightSlotView"]
    #[ivars = SlotIvars]
    pub struct SlotView;

    unsafe impl NSObjectProtocol for SlotView {}

    impl SlotView {
        /// The button asks its immediate superview, which is now this slot.
        /// Forwarded to the cluster so all three discs light together.
        #[unsafe(method(_mouseInGroup:))]
        fn _mouse_in_group(&self, button: *mut NSView) -> Bool {
            // SAFETY: main-thread view-tree read.
            let Some(cluster) = (unsafe { self.superview() }) else {
                return Bool::NO;
            };
            match cluster.downcast_ref::<TrafficLightsView>() {
                Some(c) => Bool::new(c.ivars().hovered.get()),
                // Detached mid-transition. Answering NO only costs a glyph.
                None => {
                    let _ = button;
                    Bool::NO
                }
            }
        }

        /// Same contract as the cluster's: a slot is a holder, never a target.
        /// It has to be bigger than its button — `hitTest:` rejects a point
        /// outside a view's bounds before testing its subviews — so without
        /// this it would swallow titlebar drags in the margin it adds.
        #[unsafe(method(hitTest:))]
        fn _hit_test(&self, point: NSPoint) -> *mut NSView {
            // SAFETY: main-thread AppKit call into our own superclass.
            let hit: *mut NSView = unsafe { msg_send![super(self), hitTest: point] };
            if std::ptr::eq(hit.cast_const(), (self as *const Self).cast()) {
                std::ptr::null_mut()
            } else {
                hit
            }
        }

        #[unsafe(method(isAccessibilityElement))]
        fn _is_accessibility_element(&self) -> Bool {
            Bool::NO
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn _mouse_down_can_move_window(&self) -> Bool {
            Bool::YES
        }

        /// The reparent trigger, and the reason it cannot be a notification.
        ///
        /// AppKit does not only rewrite the buttons' origins — it also pulls
        /// them back into `NSTitlebarView` outright, and it does so WITHOUT
        /// changing their frames. `NSViewFrameDidChangeNotification` is posted
        /// on a frame change and on nothing else, so the per-button
        /// frame observers are structurally blind to a steal; before this hook
        /// existed, moss recovered only when some OTHER button in the same pass
        /// happened to also get a frame write and dragged a full re-adopt along
        /// with it. `-willRemoveSubview:` is the only callback that sees it.
        #[unsafe(method(willRemoveSubview:))]
        fn _will_remove_subview(&self, subview: *mut NSView) {
            // SAFETY: main-thread AppKit call into our own superclass.
            unsafe {
                let _: () = msg_send![super(self), willRemoveSubview: subview];
            }
            self.schedule_reclaim();
        }

        /// Deferred by exactly one runloop pass, never synchronous: this runs
        /// from inside AppKit's `-addSubview:`, mid-removal, and re-adding the
        /// button here would re-enter `-removeFromSuperview` on a view AppKit
        /// is still unlinking. A zero-delay perform lands in the runloop's
        /// timer phase, which is ahead of the Core Animation commit observer,
        /// so the reclaimed button still renders in the right place on the very
        /// next frame — and `performSelector:` retains the target, so a slot
        /// torn down by `release` before it fires cannot dangle.
        #[unsafe(method(mossReclaimButton))]
        fn _moss_reclaim_button(&self) {
            let ptr = self.ivars().button.get();
            if ptr == 0 {
                return;
            }
            // SAFETY: live retained button on the main thread; the window and
            // its titlebar buttons are app-lifetime.
            let button: Retained<NSView> = unsafe { Retained::retain(ptr as *mut NSView).unwrap() };
            // SAFETY: main-thread view-tree read.
            let already = unsafe { button.superview() }
                .is_some_and(|sv| std::ptr::eq(&*sv, &**self as *const NSView));
            if already {
                return;
            }
            // A slot detached from the cluster is a `release` in progress —
            // fullscreen owns the buttons now, so leave them where macOS put
            // them. SAFETY: main-thread view-tree read.
            if unsafe { self.superview() }.is_none() {
                return;
            }
            self.addSubview(&button);
            note_reclaim(self.ivars().index.get());
        }
    }
);

thread_local! {
    /// Whether a steal has been reclaimed yet in this process.
    static RECLAIM_LOGGED: Cell<bool> = const { Cell::new(false) };
}

/// The field signal for the reclaim path, once per process.
///
/// It cannot live where the other one does. A steal healed here never reaches
/// `adopt`, so `TrafficLightAdoption::reparented` stays false and the reporting
/// in `traffic_light_inset` sees nothing — which would read as "AppKit stopped
/// taking the buttons back" when the truth is "the hook caught it first". The
/// day this line stops appearing on a new macOS, `-willRemoveSubview:` has
/// become dead code and can go.
fn note_reclaim(index: usize) {
    if RECLAIM_LOGGED.with(|c| c.replace(true)) {
        return;
    }
    log::info!(
        "[tl] AppKit took standard window button {index} back out of its slot; \
         reclaimed on the next runloop pass"
    );
}

impl TrafficLightsView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(Ivars::default());
        // SAFETY: NSView's designated initializer, on the main thread.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        this.install_tracking_area();
        this
    }

    fn install_tracking_area(&self) {
        // SAFETY: main thread; `InVisibleRect` makes the rect argument advisory,
        // and the area is owned by (and released with) this view.
        unsafe {
            let area = NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                self.bounds(),
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(self),
                None,
            );
            self.addTrackingArea(&area);
        }
    }

    /// Flip the hover flag and make each button ask `-_mouseInGroup:` again.
    ///
    /// Since macOS 26 a standard button draws through a hosting view that
    /// re-asks only on `-mouseEnteredOrExited`, the message `NSThemeFrame` sends
    /// each button when the pointer crosses its own group; a redraw alone keeps
    /// the old glyph (offscreen probe on 27.0.1). Older systems
    /// consult it while drawing, so the invalidate stays for them.
    fn set_hovered(&self, hovered: bool) {
        if self.ivars().hovered.get() == hovered {
            return;
        }
        self.ivars().hovered.set(hovered);
        for slot in self.subviews().iter() {
            for button in slot.subviews().iter() {
                if button.respondsToSelector(sel!(mouseEnteredOrExited)) {
                    // SAFETY: main thread; a no-argument void message the
                    // button just said it implements.
                    unsafe {
                        let _: () = msg_send![&*button, mouseEnteredOrExited];
                    }
                }
                button.setNeedsDisplay(true);
            }
        }
    }
}

impl SlotView {
    fn new(mtm: MainThreadMarker, frame: NSRect, index: usize, button_ptr: usize) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(SlotIvars::default());
        // SAFETY: NSView's designated initializer, on the main thread.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.ivars().index.set(index);
        this.ivars().button.set(button_ptr);
        this
    }

    fn schedule_reclaim(&self) {
        // Common modes, not the default mode: a window resize runs the runloop
        // in `NSEventTrackingRunLoopMode` for the whole drag, and a
        // default-mode perform would not fire until the user let go.
        let modes = NSArray::from_slice(&[unsafe { NSRunLoopCommonModes }]);
        let sel: Sel = sel!(mossReclaimButton);
        // SAFETY: main-thread perform on self, with a selector this class
        // implements. `performSelector:` retains the target until it fires.
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel,
                withObject: std::ptr::null::<AnyObject>(),
                afterDelay: 0.0f64,
                inModes: &*modes,
            ];
        }
    }
}

/// The classes, for identifying already-installed views among subviews.
/// Registered on first use by `define_class!`.
fn cluster_view_class() -> &'static AnyClass {
    <TrafficLightsView as objc2::ClassType>::class()
}

/// Put the three buttons in moss's slot views, creating them if needed, and
/// place everything at the geometry `window_chrome` computed.
///
/// Idempotent, and deliberately re-entrant-safe: `reconcile_chrome` calls this
/// many times during a resize drag, and each call is a handful of pointer
/// compares plus (usually) no writes at all. Reuses the existing views rather
/// than building second ones, so a hypothetical tug-of-war with AppKit cannot
/// accumulate orphan views with live tracking areas at frame rate.
///
/// `slot_frames` already encode AppKit's canonical origins — see
/// `window_chrome::traffic_light_slot_frame`. Nothing here writes a button's
/// frame, and that is the point: the button's origin belongs to AppKit now.
///
/// MUST run on the main thread.
pub(super) fn adopt(
    container_ptr: usize,
    button_ptrs: [usize; 3],
    view_frame: (f64, f64, f64, f64),
    slot_frames: [(f64, f64, f64, f64); 3],
) -> TrafficLightAdoption {
    let mut report = TrafficLightAdoption::default();
    let Some(mtm) = MainThreadMarker::new() else {
        log::warn!("[tl] adopt called off the main thread");
        return report;
    };
    if container_ptr == 0 || button_ptrs.iter().any(|p| *p == 0) {
        return report;
    }
    // SAFETY: live retained AppKit views, main thread. The window is
    // app-lifetime, and so is its titlebar container.
    let container: Retained<NSView> =
        unsafe { Retained::retain(container_ptr as *mut NSView).unwrap() };
    let buttons: Vec<Retained<NSView>> = button_ptrs
        .iter()
        .map(|p| unsafe { Retained::retain(*p as *mut NSView).unwrap() })
        .collect();

    let frame = rect(view_frame);

    // Whether the cluster was already standing distinguishes a first install
    // (buttons legitimately still AppKit's) from AppKit having taken a button
    // back out of a live slot (the signal this check exists to catch).
    let (view, view_existed) = match existing_cluster_view(&container) {
        Some(v) => {
            if v.frame() != frame {
                v.setFrame(frame);
            }
            // Re-assert z-order, not just frame and parentage. AppKit's titlebar
            // tiling calls `addSubview:` on `NSTitlebarView`, which moves that
            // view to the front of the container — leaving moss's cluster
            // BEHIND it, occluded and unhittable. Neither `reparented` nor
            // `repositioned` would notice, so the field signal is blind to it;
            // re-adding is the cheap way to be immune instead of watchful.
            // `addSubview:` on an existing subview only reorders.
            if !is_frontmost(&container, &v) {
                container.addSubview(&v);
            }
            (v, true)
        }
        None => {
            let v = TrafficLightsView::new(mtm, frame);
            container.addSubview(&v);
            (Retained::into_super(v), false)
        }
    };

    for (i, button) in buttons.iter().enumerate() {
        let want = rect(slot_frames[i]);
        let slot = match existing_slot_view(&view, i) {
            Some(s) => {
                if s.frame() != want {
                    // A slot only has to move when AppKit changes the canonical
                    // origin it writes into the button — i.e. when the premise
                    // this whole design rests on has shifted under it. Worth
                    // reporting; not worth failing over, because moving the
                    // slot is exactly the right response.
                    report.repositioned |= view_existed;
                    s.setFrame(want);
                }
                s.ivars().button.set(button_ptrs[i]);
                s
            }
            None => {
                let s = SlotView::new(mtm, want, i, button_ptrs[i]);
                view.addSubview(&s);
                s
            }
        };
        // SAFETY: main-thread view-tree read.
        let owned = unsafe { button.superview() }.is_some_and(|sv| std::ptr::eq(&*sv, &**slot));
        if !owned {
            report.reparented |= view_existed;
            // `addSubview:` reparents — no explicit removal needed.
            slot.addSubview(button);
        }
    }
    report
}

/// Is `view` the last (frontmost) of `container`'s subviews?
fn is_frontmost(container: &NSView, view: &NSView) -> bool {
    let subviews = container.subviews();
    let n = subviews.count();
    n > 0 && std::ptr::eq(&*subviews.objectAtIndex(n - 1), view)
}

/// Hand the buttons back to AppKit and stand down.
///
/// macOS owns the window buttons in fullscreen — it moves them into its own
/// auto-hiding titlebar — so moss's views withdraw for the duration. Called at
/// `WillEnterFullScreen`; the re-adopt happens at `DidExitFullScreen`.
///
/// No origins are restored on the way out, and none need to be: moss never
/// writes a button's origin under this design, so every button still carries
/// the canonical `NSTitlebarView` origin AppKit itself put there. Reparenting
/// alone puts it back exactly where AppKit expects. (The previous design had to
/// undo its own writes here, or the fullscreen enter animation snapshotted the
/// buttons 20pt left of where they belonged.)
///
/// MUST run on the main thread.
pub(super) fn release(container_ptr: usize, button_ptrs: [usize; 3]) {
    if MainThreadMarker::new().is_none() {
        log::warn!("[tl] release called off the main thread");
        return;
    }
    if container_ptr == 0 {
        return;
    }
    // SAFETY: live retained AppKit views, main thread.
    let container: Retained<NSView> =
        unsafe { Retained::retain(container_ptr as *mut NSView).unwrap() };
    let Some(view) = existing_cluster_view(&container) else {
        return;
    };
    // Re-read the AppKit titlebar view live rather than caching it at install:
    // a fullscreen transition can leave a different instance behind.
    let home = appkit_titlebar_view(&container).unwrap_or_else(|| container.clone());
    for ptr in button_ptrs.iter().filter(|p| **p != 0) {
        // SAFETY: live retained button, main thread.
        let button: Retained<NSView> = unsafe { Retained::retain(*ptr as *mut NSView).unwrap() };
        home.addSubview(&button);
    }
    // Tear the views down rather than hiding them. Hiding would leave a live
    // tracking area answering `-_mouseInGroup:` for buttons it no longer owns,
    // and — the reason that matters — the next adoption would then see a
    // standing cluster whose buttons are AppKit's and report it as AppKit
    // having stolen them, firing the adoption warning on every fullscreen
    // cycle. Rebuilding costs four views per cycle. A `mossReclaimButton`
    // already queued for a slot is harmless: it checks for a detached slot and
    // does nothing.
    view.removeFromSuperview();
}

fn rect((x, y, w, h): (f64, f64, f64, f64)) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn existing_cluster_view(container: &NSView) -> Option<Retained<NSView>> {
    let class = cluster_view_class();
    container.subviews().iter().find(|v| v.isKindOfClass(class))
}

/// By stored index, never by position: AppKit reorders the container's subviews
/// on its own schedule, and a slot found by z-order would hand the close button
/// the zoom button's offset.
fn existing_slot_view(cluster: &NSView, index: usize) -> Option<Retained<SlotView>> {
    cluster
        .subviews()
        .iter()
        .filter_map(|v| v.downcast_ref::<SlotView>().map(Retained::from))
        .find(|s: &Retained<SlotView>| s.ivars().index.get() == index)
}

fn appkit_titlebar_view(container: &NSView) -> Option<Retained<NSView>> {
    let class = AnyClass::get(c"NSTitlebarView")?;
    container.subviews().iter().find(|v| v.isKindOfClass(class))
}
