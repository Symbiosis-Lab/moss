//! Native scroll-wheel phase stream for the preview swipe gesture.
//!
//! DOM `wheel` events carry no `NSEventPhase`/`momentumPhase`, so JS cannot
//! tell fingers-lifted from momentum-coasting, nor detect gesture start —
//! which is why every native-feeling swipe implementation (Safari's
//! ViewGestureController, Chromium's HistorySwiper, Firefox's SwipeTracker)
//! is built on native phase info. This module observes — never consumes —
//! scroll-wheel events via a local NSEvent monitor and forwards the phase
//! metadata to the shell webview, which runs the gesture tracker and arrow
//! UI (apps/desktop/app/preview/swipe-indicator.ts).
//!
//! Traffic shaping: only precise-delta (trackpad/Magic Mouse) events are
//! forwarded; finger-driven events (`phase != none`) stream in full, while
//! momentum events forward only their `began`/`ended` transitions — the
//! shell needs "momentum started/stopped" to swallow tails, not every
//! coasting delta. Legacy wheel mice and momentum-changed spam never cross
//! the IPC boundary.

use std::ptr::NonNull;
use std::sync::{Arc, Mutex, PoisonError};

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventPhase};

use crate::system::swipe_stream::SwipePhaseEvent;

/// The active event sink. Replaced wholesale when the shell (re)subscribes —
/// e.g. after a webview reload — so the single monitor always feeds the
/// current channel. Arc so the monitor block clones it out and drops the
/// lock BEFORE calling — never holding a std Mutex across user code inside
/// an AppKit dispatch (same-thread relock would deadlock the main thread).
static SINK: Mutex<Option<Arc<dyn Fn(SwipePhaseEvent) + Send + Sync>>> = Mutex::new(None);

/// Monitor install latch. The NSEvent monitor lives for the app's lifetime
/// (there is no teardown path — the sink swap above handles resubscription),
/// so install exactly once.
static MONITOR_INSTALLED: Mutex<bool> = Mutex::new(false);

fn phase_name(phase: NSEventPhase) -> &'static str {
    if phase.contains(NSEventPhase::Began) {
        "began"
    } else if phase.contains(NSEventPhase::Changed) {
        "changed"
    } else if phase.contains(NSEventPhase::Ended) {
        "ended"
    } else if phase.contains(NSEventPhase::Cancelled) {
        "cancelled"
    } else if phase.contains(NSEventPhase::MayBegin) {
        "maybegin"
    } else if phase.contains(NSEventPhase::Stationary) {
        "stationary"
    } else {
        "none"
    }
}

/// Install (once) the local scroll-wheel monitor and route events into
/// `sink`. Subsequent calls just swap the sink.
pub fn start_swipe_phase_stream(
    app: &tauri::AppHandle,
    sink: impl Fn(SwipePhaseEvent) + Send + Sync + 'static,
) -> Result<(), String> {
    // Poisoning is advisory here (the guarded data is a swap-only Option) —
    // recover instead of panicking, especially since the monitor block runs
    // inside AppKit dispatch where an unwind across the extern-C boundary
    // aborts the process.
    *SINK
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(sink));

    {
        let mut installed = MONITOR_INSTALLED
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *installed {
            return Ok(());
        }
        *installed = true;
    }

    let result = app.run_on_main_thread(move || {
        // SAFETY: run_on_main_thread guarantees the main thread; NSEvent
        // monitor registration is main-thread-only AppKit API.
        let block = RcBlock::new(move |ev: NonNull<NSEvent>| -> *mut NSEvent {
            let event = unsafe { ev.as_ref() };

            // Trackpad/Magic Mouse only — legacy notched wheels have no
            // phases and are not swipe input.
            if !unsafe { event.hasPreciseScrollingDeltas() } {
                return ev.as_ptr();
            }
            let phase = unsafe { event.phase() };
            let momentum = unsafe { event.momentumPhase() };
            let finger_driven = phase != NSEventPhase::empty();
            let momentum_transition = momentum.contains(NSEventPhase::Began)
                || momentum.contains(NSEventPhase::Ended)
                || momentum.contains(NSEventPhase::Cancelled);
            if !finger_driven && !momentum_transition {
                return ev.as_ptr();
            }

            // Clone the sink out and RELEASE the lock before calling it.
            let sink = SINK
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let Some(send) = sink {
                let location = unsafe { event.locationInWindow() };
                send(SwipePhaseEvent {
                    delta_x: unsafe { event.scrollingDeltaX() },
                    delta_y: unsafe { event.scrollingDeltaY() },
                    phase: phase_name(phase).to_string(),
                    momentum_phase: phase_name(momentum).to_string(),
                    location_x: location.x,
                    location_y: location.y,
                    timestamp_ms: unsafe { event.timestamp() } * 1000.0,
                    swipe_tracking_enabled: unsafe {
                        NSEvent::isSwipeTrackingFromScrollEventsEnabled()
                    },
                    direction_inverted_from_device: unsafe {
                        event.isDirectionInvertedFromDevice()
                    },
                });
            }

            // Observe only: always hand the event back untouched.
            ev.as_ptr()
        });

        // SAFETY: mask + block match the documented signature; the returned
        // monitor token and the block are intentionally leaked — the monitor
        // is app-lifetime by design (see MONITOR_INSTALLED).
        let monitor: Option<objc2::rc::Retained<AnyObject>> = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::ScrollWheel,
                &block,
            )
        };
        std::mem::forget(monitor);
        std::mem::forget(block);
    });

    if let Err(e) = result {
        // Scheduling failed — release the latch so a later subscribe can
        // retry the install instead of reporting success forever without a
        // monitor.
        *MONITOR_INSTALLED
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = false;
        return Err(format!("failed to reach main thread: {e}"));
    }
    Ok(())
}
