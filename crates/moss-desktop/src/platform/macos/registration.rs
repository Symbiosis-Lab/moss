//! Service registration with NSApplication
//!
//! Handles registering the NSServices handler with the macOS system.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2_app_kit::NSApplication;
use objc2_foundation::MainThreadMarker;

use super::handler::{debug_log, ServiceHandler};

/// Register NSServices handler on app startup
///
/// This function:
/// 1. Stores the app handle for the handler to use
/// 2. Gets the NSApplication instance
/// 3. Creates a ServiceHandler instance
/// 4. Sets it as the services provider
/// 5. Attempts to refresh the services cache
///
/// # Arguments
/// * `app` - Tauri application handle
///
/// # Returns
/// * `Ok(())` - Service registered successfully
/// * `Err(String)` - Registration failed
pub fn register_services(app: &tauri::AppHandle) -> Result<(), String> {
    debug_log("🔧 register_services CALLED");

    // Store app handle for handler to use when creating windows
    super::handler::set_app_handle(app.clone());
    debug_log("✅ APP_HANDLE stored successfully");

    // MainThreadMarker::new() is safe — it checks the current thread at runtime.
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| "NSServices must be registered on main thread".to_string())?;

    // sharedApplication is safe in objc2 when MainThreadMarker is provided.
    let ns_app = NSApplication::sharedApplication(mtm);

    // ServiceHandler::new() has its own internal unsafe block with safety docs.
    let handler: Retained<ServiceHandler> = ServiceHandler::new(mtm);

    // SAFETY: msg_send! for setServicesProvider: requires that `handler` is a valid
    // ObjC object implementing the expected service selector. ServiceHandler is
    // defined via define_class! with the publishFolder:userData:error: method.
    unsafe {
        let _: () = msg_send![&ns_app, setServicesProvider: &*handler];
    }

    debug_log("NSServices handler registered with NSApplication");
    log::info!("✅ NSServices handler registered");

    // Verify handler responds to our service selector
    use objc2::sel;
    let selector = sel!(publishFolder:userData:error:);
    // SAFETY: respondsToSelector: is a standard ObjC introspection method.
    // handler is a valid Retained<ServiceHandler>.
    let responds: bool = unsafe {
        msg_send![&*handler, respondsToSelector: selector]
    };
    debug_log(&format!("🔍 Handler respondsToSelector(publishFolder:userData:error:) = {}", responds));
    if !responds {
        debug_log("❌ WARNING: Handler does NOT respond to selector!");
    }

    // MEMORY MANAGEMENT: Intentionally leak the handler to keep it alive forever
    //
    // Why this is necessary:
    // 1. NSApplication's setServicesProvider: stores only a WEAK reference to the service provider
    // 2. This is by design - Apple allows service providers to be changed at runtime
    // 3. NSApplication does NOT assume ownership or retain the provider
    // 4. If we let `handler` go out of scope, Rust will drop it (deallocate the memory)
    // 5. NSApplication would then have a dangling pointer → crash when service is invoked
    //
    // The solution:
    // - Use std::mem::forget() to prevent Rust from running the destructor
    // - This "leaks" the memory in Rust's view, but that's intentional
    // - The handler must live for the entire application lifetime anyway
    // - This pattern is common in FFI when interfacing with C/Objective-C APIs
    //   that expect objects to remain valid indefinitely
    //
    // Note: mem::forget is a safe function — no unsafe block needed.
    std::mem::forget(handler);

    // NOTE: no unconditional refresh here. `platform::services_cache::reconcile`
    // runs at startup, checks whether the OS's snapshot actually disagrees with
    // this bundle, and asks for a re-scan only then.

    Ok(())
}

/// Ask the OS to re-scan bundles for Services registrations.
///
/// # Why not `killall pbs`
///
/// Restarting `pbs` (`killall -u <user> pbs`) does not work: it makes `pbs`
/// reload the cache it already has, not re-scan bundles, so a stale Services
/// cache with an empty label set survives any number of launches.
///
/// `NSUpdateDynamicServices()` is the documented request, it is in-process
/// (no subprocess, no signalling a shared daemon), and it was verified to work:
/// the stale entry flipped to v0.7.23 with its labels populated. It returns in
/// ~0.5 ms because the scan itself happens in `pbs`.
///
/// Call only when `platform::services_cache` has found an actual mismatch. Any
/// thread will do: its retries call this from the verify thread (see
/// `services_cache::spawn_verify` for why that is safe).
pub fn refresh_services_registration() {
    // allow:platform-objc2 the documented Services-rescan request
    objc2_app_kit::NSUpdateDynamicServices();
    log::debug!("Requested a Services re-scan (NSUpdateDynamicServices)");
}
