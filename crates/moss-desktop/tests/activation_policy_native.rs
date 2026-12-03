//! Native policy transitions and idempotence; runs on the process main thread.
#[cfg(target_os = "macos")]
fn main() {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::MainThreadMarker;
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let original = app.activationPolicy();
    assert!(app.setActivationPolicy(NSApplicationActivationPolicy::Accessory));
    assert!(!moss::platform::apply_dock_visibility(false).unwrap());
    assert!(moss::platform::apply_dock_visibility(true).unwrap());
    assert_eq!(app.activationPolicy(), NSApplicationActivationPolicy::Regular);
    assert!(!moss::platform::apply_dock_visibility(true).unwrap());
    assert!(moss::platform::apply_dock_visibility(false).unwrap());
    assert_eq!(app.activationPolicy(), NSApplicationActivationPolicy::Accessory);
    assert!(!moss::platform::apply_dock_visibility(false).unwrap());
    // Off-thread callers must fail before touching AppKit.
    assert!(std::thread::spawn(|| moss::platform::apply_dock_visibility(true)).join().unwrap().is_err());
    assert!(app.setActivationPolicy(original));
}

#[cfg(not(target_os = "macos"))]
fn main() {}
