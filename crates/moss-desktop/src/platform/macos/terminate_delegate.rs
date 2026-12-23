//! Native `applicationShouldTerminate:` delegate hook.
//!
//! The dock-icon right-click → Quit and the Apple "Quit All" / logout / restart
//! sequence (`kAEQuitApplication`) both go through `NSApp terminate:` →
//! `applicationShouldTerminate:` on the app delegate. They bypass NSMenu *and*
//! Tauri's `RunEvent::ExitRequested`, so without this hook they would exit
//! WITHOUT the editor flush, breaking the silent-save data-safety guarantee.
//!
//! tao 0.34.5 owns the delegate (`TaoAppDelegateParent`, installed in
//! `EventLoop::new()`) and does NOT implement `applicationShouldTerminate:`
//! (only `applicationWillTerminate:`, which fires after the decision — too
//! late). So we ADD that one selector to tao's existing delegate class at
//! runtime via `class_addMethod`. This is an *add* (the class lacks the
//! selector), not a swizzle — nothing to forward to, and tao's instance / its
//! `AUX_DELEGATE_STATE_NAME` ivar / its other lifecycle selectors are untouched.
//!
//! Return strategy: `NSTerminateLater`, then `replyToApplicationShouldTerminate:`
//! after the async flush completes. NOT `NSTerminateCancel` (which would abort
//! the *entire* logout / Quit-All sequence system-wide).
//!
//! # Why no `define_class!`
//!
//! We are not defining a new class — we are adding a method to tao's existing
//! class. `define_class!` (used in `handler.rs` for the NSServices provider)
//! creates a brand-new subclass; here we need to attach to the live delegate so
//! tao's activation-policy / dock-visibility / reopen logic keeps reading its
//! own ivar off the same object.

use std::ffi::CStr;
use std::sync::OnceLock;

use objc2::ffi::NSUInteger;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};
use objc2_foundation::MainThreadMarker;
use tauri::AppHandle;

/// Process-static app handle for the C IMP (a bare `extern "C" fn` cannot
/// capture). Set once in [`install`]; read in [`should_terminate`].
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

/// tao's app-delegate class name in this tao 0.34.5 build. Guarded at install
/// — if a future tao renames it, the install logs loudly and skips.
///
/// # Version note (do NOT misremember this as "objc2 0.5.2-built")
/// tao 0.34.5 declares objc2 `"0.6"` and builds `TaoAppDelegateParent` with
/// objc2 0.6's `ClassBuilder`; moss's own objc2 deps are 0.6.3 / app-kit 0.3.2.
/// Both resolve **objc2 v0.6.3** in the active macOS (aarch64) build graph —
/// `cargo tree -i objc2@0.5.2` matches nothing reachable from a real macOS
/// build (objc2 0.5.2 is simply not in the active graph). The fn-pointer
/// `extern "C" → Imp` transmute below is
/// the same operation objc2's own `MethodImplementation::__imp` performs —
/// sound, not UB. Robustness here comes from the **class-NAME guard +
/// `responds_to` check** at install time, NOT from any single-version
/// assumption: even if the version graph shifted, the runtime + selectors are
/// process-global C and the guard is what keeps the add safe.
const TAO_DELEGATE_CLASS: &CStr = c"TaoAppDelegateParent";

/// Install the `applicationShouldTerminate:` hook on tao's app delegate.
///
/// Call ONCE, on the MAIN thread, from the same startup path that registers
/// NSServices (it holds a `MainThreadMarker`). Idempotent-safe: a second call
/// finds the selector already present and skips (logs).
///
/// # Resilience (five gates)
/// - Gate #1: confirm the live delegate's class is literally
///   `TaoAppDelegateParent` (logged); guard the add on the class existing.
/// - If the class already responds to `applicationShouldTerminate:` (a future
///   tao added it), log loudly and SKIP — we never overwrite tao's own IMP
///   (that path is unverified and risks breaking tao's lifecycle; better to
///   leave dock-Quit as the documented best-effort residual than ship a blind
///   `class_replaceMethod`).
pub fn install(app: &AppHandle) {
    // Store the handle first so the IMP can read it the instant it fires.
    if APP_HANDLE.set(app.clone()).is_err() {
        log::warn!("terminate_delegate::install called twice — ignoring second call");
        return;
    }

    let mtm = match MainThreadMarker::new() {
        Some(mtm) => mtm,
        None => {
            log::warn!(
                "terminate_delegate::install must run on the main thread; \
                 dock-Quit flush hook NOT installed"
            );
            return;
        }
    };

    // Gate #1: read the LIVE delegate's class name and confirm it is tao's.
    // We add to the *class*, but logging the live delegate's class is the
    // empirical confirmation that the object NSApp will message is an instance
    // of the class we patched.
    let ns_app = NSApplication::sharedApplication(mtm);
    match ns_app.delegate() {
        Some(delegate) => {
            // `delegate` is a `Retained<ProtocolObject<dyn NSApplicationDelegate>>`.
            // `ProtocolObject: AsRef<AnyObject>` gives the underlying object;
            // `AnyObject::class()` then reads its *dynamic* class.
            let obj: &AnyObject = AsRef::<AnyObject>::as_ref(&*delegate);
            let cls = obj.class();
            log::info!(
                "terminate_delegate: live NSApp.delegate class = {}",
                cls.name().to_string_lossy()
            );
        }
        None => {
            log::warn!(
                "terminate_delegate: NSApp.delegate is nil at install time; \
                 proceeding to patch the class by name anyway"
            );
        }
    }

    // Look up tao's delegate class by name (robust — does not require an
    // instance). `class_addMethod` mutates the class, so all instances
    // (present + future) pick up the selector.
    let cls: &AnyClass = match AnyClass::get(TAO_DELEGATE_CLASS) {
        Some(cls) => cls,
        None => {
            log::warn!(
                "terminate_delegate: class {:?} not found — tao's delegate may \
                 have been renamed; dock-Quit flush hook NOT installed \
                 (dock-Quit remains best-effort)",
                TAO_DELEGATE_CLASS
            );
            return;
        }
    };

    let sel_should_terminate = sel!(applicationShouldTerminate:);

    // If tao (or a future version) already implements the selector, do NOT
    // overwrite it — skip and log. (See the resilience note above.)
    if cls.responds_to(sel_should_terminate) {
        log::warn!(
            "terminate_delegate: {} already responds to \
             applicationShouldTerminate: — a future tao may own it now; \
             skipping the add to avoid clobbering tao's lifecycle. dock-Quit \
             flush hook NOT installed.",
            cls.name().to_string_lossy()
        );
        return;
    }

    // The IMP. `class_addMethod` wants `Imp = unsafe extern "C-unwind" fn()`;
    // our typed `extern "C" fn(&AnyObject, Sel, *mut AnyObject) -> NSUInteger`
    // is ABI-compatible with the ObjC method calling convention (id self, SEL
    // _cmd, id sender → NSUInteger). Transmute the fn pointer to `Imp`.
    //
    // SAFETY: the function-pointer transmute reinterprets a concrete C-ABI fn
    // as the type-erased `Imp` the runtime expects. The pointee signature
    // matches the type encoding below ("Q@:@"): NSUInteger return, then the
    // implicit `self`/`_cmd` and the explicit `sender` id.
    let imp: Imp = unsafe {
        std::mem::transmute::<
            extern "C" fn(&AnyObject, Sel, *mut AnyObject) -> NSUInteger,
            Imp,
        >(should_terminate)
    };

    // Type encoding: "Q@:@" — Q = NSUInteger (return), @ = self (id),
    // : = _cmd (SEL), @ = sender (id). Null-terminated C string.
    let types = c"Q@:@";

    // SAFETY: `cls` is the live `TaoAppDelegateParent` class (looked up above,
    // confirmed to NOT already implement the selector). `imp` matches the
    // `types` encoding. `class_addMethod` returns NO only if the method already
    // exists (we checked) — we still log on failure.
    let added: bool = unsafe {
        objc2::ffi::class_addMethod(
            // `class_addMethod` takes `*mut AnyClass`; the runtime mutates the
            // class's method list. Casting `&AnyClass` to `*mut` is the
            // standard objc2 pattern for this FFI (the class object is process-
            // global and the runtime serializes method-list mutation).
            cls as *const AnyClass as *mut AnyClass,
            sel_should_terminate,
            imp,
            types.as_ptr(),
        )
        .as_bool()
    };

    if added {
        log::info!(
            "terminate_delegate: installed applicationShouldTerminate: on {} \
             (dock-Quit / Quit-All now flush the editor before exit)",
            cls.name().to_string_lossy()
        );
    } else {
        log::warn!(
            "terminate_delegate: class_addMethod returned NO for {} — selector \
             NOT installed; dock-Quit remains best-effort",
            cls.name().to_string_lossy()
        );
    }
}

/// The added `applicationShouldTerminate:` implementation. Runs on the main
/// thread (AppKit delivers terminate: there).
///
/// Returns `NSTerminateLater` (2) to defer the exit while the async editor
/// flush runs; the spawned flush tail later calls
/// `replyToApplicationShouldTerminate:`.
///
/// # When does AppKit actually call this?
/// Only on a *real* `-terminate:` — dock-icon right-click → Quit, Apple
/// "Quit All", logout/restart (`kAEQuitApplication`). **tao never sends
/// `-terminate:`**: its own exit path is `[NSApp stop:]` + `process::exit`
/// (see tao's `EventLoop` run loop), so moss's ⌘Q MenuItem / tray Quit /
/// programmatic `app.exit(0)` never enter this IMP — they tear down through
/// `begin_shutdown(Quit)` and exit without AppKit's terminate machinery.
///
/// The `NSTerminateNow` guard branch below is therefore load-bearing only for a
/// REAL terminate that *races* an already-armed `QUITTING`: e.g. a second
/// dock-Quit while the first dock-Quit's flush is in flight, or a logout that
/// arrives while a Quit is already tearing down. In that case the runloop is
/// already on its way out, so we must NOT re-defer.
///
/// # Safety / ABI
/// Signature matches the "Q@:@" encoding registered in [`install`]: the runtime
/// passes `self` (the delegate instance) and `_cmd` implicitly, then `sender`.
/// We never dereference `this` or `sender` — they are inert here.
extern "C" fn should_terminate(
    _this: &AnyObject,
    _cmd: Sel,
    _sender: *mut AnyObject,
) -> NSUInteger {
    // A real terminate raced an already-armed QUITTING (a second dock-Quit /
    // logout arriving while a Quit is already in flight). tao never sends
    // -terminate: for moss's own ⌘Q / tray / programmatic exit, so this branch
    // is NOT how those paths reach the IMP — it is purely the racing-terminate
    // guard. Do not re-defer; let AppKit proceed to terminate.
    if crate::system::shutdown::quitting_already_set() {
        log::info!(
            "terminate_delegate: applicationShouldTerminate: — a Quit is already \
             in flight; returning NSTerminateNow"
        );
        return NSApplicationTerminateReply::TerminateNow.0;
    }

    let Some(app) = APP_HANDLE.get() else {
        // Cannot reach the coordinator — fail safe by letting AppKit terminate
        // (better than hanging the logout).
        log::warn!(
            "terminate_delegate: applicationShouldTerminate: fired but APP_HANDLE \
             is unset; returning NSTerminateNow"
        );
        return NSApplicationTerminateReply::TerminateNow.0;
    };

    log::info!(
        "terminate_delegate: applicationShouldTerminate: — deferring exit for \
         the editor flush (NSTerminateLater)"
    );

    // Arm QUITTING, spawn the flush; on success the tail replies
    // `replyToApplicationShouldTerminate(true)` instead of `app.exit(0)`.
    crate::system::shutdown::begin_terminate_delegate_shutdown(app);

    NSApplicationTerminateReply::TerminateLater.0
}
