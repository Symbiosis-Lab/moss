//! NSServices handler for macOS context menu integration.
//!
//! Receives file paths from Finder via NSPasteboard when the user selects
//! "Preview Website" from the context menu, hands the decoded path to
//! [`vault::paths`](crate::vault::paths) (which owns the root decision), and
//! triggers a build via `spawn_build_window()`.
//!
//! The `file://` decoding is unit tested in
//! [`path_extractor`](crate::system::path_extractor); everything else here —
//! NSPasteboard, NSURL, the Tauri AppHandle — runs through the real macOS
//! Services subsystem and can't be mocked, so it's covered by manual testing
//! instead: right-click a folder in Finder → "Preview Website" should open a
//! fullscreen preview window with the site built.
//!
//! macOS keys Services menu items by their `NSMenuItem` text, so after a
//! rename an installed app can keep offering the OLD item (or both) until the
//! Services cache is flushed (`/System/Library/CoreServices/pbs -flush`), and
//! any Keyboard → Services shortcut or enable/disable state bound to the old
//! name does not carry over.
//!
//! Debug logging for this path goes to `/tmp/moss_services_debug.log`.

use objc2::{define_class, msg_send, rc::Retained, ClassType};
use objc2_app_kit::NSPasteboard;
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSURL};
use std::sync::OnceLock;

use crate::system::path_extractor::target_from_urls;

// Global storage for Tauri app handle so NSServices handler can access it
static APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

/// Store the app handle for use by the NSServices handler
///
/// This must be called during app initialization before NSServices are used
pub fn set_app_handle(app: tauri::AppHandle) {
    if APP_HANDLE.set(app).is_err() {
        log::warn!("App handle already initialized");
    }
}

define_class!(
    /// Service handler class for macOS NSServices
    ///
    /// This class inherits from NSObject and implements the service handler method
    /// that macOS calls when "Preview Website" is selected from the context menu.
    ///
    /// # Safety
    /// - Superclass NSObject has no subclassing requirements
    /// - ServiceHandler does not implement Drop
    #[unsafe(super(NSObject))]
    #[name = "MossServiceHandler"]
    pub struct ServiceHandler;

    impl ServiceHandler {
        /// Handle "Preview Website" service invocation from Finder
        ///
        /// This method is called by macOS when the user selects "Preview Website" from
        /// the context menu. The method signature matches the NSMessage key in Info.plist:
        /// `publishFolder:userData:error:`
        ///
        /// # Safety
        /// The signature must exactly match the NSServices protocol expectations:
        /// - Selector: `publishFolder:userData:error:`
        /// - arg0: `*mut NSPasteboard` - NSServices passes mutable pointer to pasteboard
        /// - arg1: `*mut NSObject` - userData parameter (unused in our case)
        /// - arg2: `*mut *mut NSObject` - error out-parameter (unused in our case)
        ///
        /// Type mismatches cause Undefined Behavior. This signature has been verified
        /// against Apple's NSServices documentation and the working c2pa-preview implementation.
        ///
        /// # Arguments
        /// * `pasteboard` - Raw pointer to NSPasteboard containing file URLs from Finder
        /// * `_user_data` - Additional data (unused, but required by NSServices protocol)
        /// * `_error` - Output parameter for errors (unused in our implementation)
        #[unsafe(method(publishFolder:userData:error:))]
        fn _publish_folder(
            &self,
            pasteboard: *mut NSPasteboard,
            _user_data: *mut NSObject,
            _error: *mut *mut NSObject,
        ) {
            // SAFETY: pasteboard pointer is valid for the duration of this call
            // as guaranteed by the NSServices protocol. We immediately convert to
            // a reference with appropriate lifetime.
            let pboard = unsafe { &*pasteboard };
            handle_service_request(pboard);
        }
    }
);

impl ServiceHandler {
    /// Create a new service handler instance
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: mtm.alloc() returns a valid allocated but uninitialized object;
        // msg_send![obj, init] initializes it per NSObject contract. Retained holds +1 ref.
        unsafe {
            let obj = mtm.alloc();
            let obj: Retained<Self> = msg_send![obj, init];
            obj
        }
    }
}

/// Write debug message to log file for troubleshooting.
///
/// Only active in debug builds. In release builds this is a no-op to avoid
/// writing full user paths (e.g. `/Users/<name>/...`) to `/tmp/` in plain text.
#[cfg(debug_assertions)]
pub(super) fn debug_log(message: &str) {
    use std::io::Write;
    let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let log_message = format!("[{}] {}\n", timestamp, message);

    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/moss_services_debug.log")
        .and_then(|mut f| f.write_all(log_message.as_bytes()));
}

#[cfg(not(debug_assertions))]
pub(super) fn debug_log(_message: &str) {
    // no-op in release builds
}

/// Handle the service request by extracting paths and creating preview window
///
/// This is separated from the obj-c method to allow easier error handling in Rust.
/// Takes a safe `&NSPasteboard` reference — the unsafe pointer-to-reference
/// conversion is done at the call site.
fn handle_service_request(pboard: &NSPasteboard) {
    debug_log("🔧 handle_service_request CALLED");

    // Use modern readObjectsForClasses_options API to get NSURL objects
    // This is the standard way to read file URLs from NSPasteboard
    let classes = NSArray::from_slice(&[NSURL::class()]);
    // SAFETY: pboard is a valid &NSPasteboard reference (converted at the call site).
    // classes is a valid NSArray of class objects. None is valid for options.
    let urls_result = unsafe { pboard.readObjectsForClasses_options(&classes, None) };

    match urls_result {
        Some(urls_array) => {
            debug_log(&format!("✅ Got {} URL objects from pasteboard", urls_array.len()));

            // Convert NSURL objects to file path strings
            let mut file_urls = Vec::new();
            for i in 0..urls_array.len() {
                let url_obj = urls_array.objectAtIndex(i);

                // Downcast to NSURL
                if let Some(url) = url_obj.downcast_ref::<NSURL>() {
                    // Get file path as string
                    if let Some(path) = url.path() {
                        let path_str = path.to_string();
                        debug_log(&format!("   URL path: {}", path_str));
                        // Format as file:// URL for consistency with existing code
                        file_urls.push(format!("file://{}", path_str));
                    } else {
                        debug_log("⚠️  URL has no path");
                    }
                } else {
                    debug_log("⚠️  Failed to downcast to NSURL");
                }
            }

            if file_urls.is_empty() {
                debug_log("❌ No valid file URLs extracted from pasteboard");
                return;
            }

            debug_log(&format!("✅ Extracted {} file URLs", file_urls.len()));

            // Use existing business logic to validate and extract path
            match target_from_urls(file_urls) {
                Ok(target) => {
                    debug_log(&format!("✅ Extracted project root: {}", target.root.as_str()));
                    if let Some(ref t) = target.target_file {
                        debug_log(&format!("✅ Target file: {}", t));
                    }
                    log::info!("✅ NSServices: Received path - root: {}, target: {:?}",
                             crate::types::runtime::redact_home_dir(target.root.as_str()),
                             target.target_file);

                    // Direct function call instead of deep link indirection
                    spawn_build_window(target.root.as_str(), target.target_file.as_deref());
                }
                Err(e) => {
                    debug_log(&format!("Failed to extract path: {}", e));
                    log::error!("❌ NSServices: Failed to extract path: {}", e);
                }
            }
        }
        None => {
            debug_log("readObjectsForClasses returned None - no files on pasteboard");
            log::error!("❌ NSServices: No files provided to service");
        }
    }
}

/// Spawn async task to create preview window with build
///
/// This directly calls our Rust function instead of using deep link indirection,
/// avoiding race conditions and ensuring the window is created reliably.
///
/// # Arguments
/// * `folder_path` - The project root folder to build
/// * `target_file` - Optional file path (relative to project root) to navigate to after build
fn spawn_build_window(folder_path: &str, target_file: Option<&str>) {
    debug_log("🔧 spawn_build_window CALLED");
    crate::startup::first_surface::claim();

    let app_handle = match APP_HANDLE.get() {
        Some(handle) => {
            debug_log("✅ APP_HANDLE is initialized");
            handle.clone()
        }
        None => {
            debug_log("APP_HANDLE is NOT initialized (this is the bug!)");
            log::error!("❌ NSServices: App handle not initialized");
            return;
        }
    };

    let path = folder_path.to_string();
    let target = target_file.map(|s| s.to_string());
    debug_log(&format!("🔧 Spawning async task for path: {}, target: {:?}", path, target));

    // Spawn async task to create preview window
    tauri::async_runtime::spawn(async move {
        debug_log("🔧 Async task started");

        match crate::system::build_with_preview_window(&app_handle, &path, target.as_deref()).await {
            Ok(_) => {
                debug_log("Preview window created successfully");
                log::info!("🖥️ NSServices: Preview window created successfully");
            }
            Err(e) => {
                debug_log(&format!("Failed to create preview window: {}", e));
                log::error!("❌ NSServices: Failed to create preview window: {}", e);
            }
        }
    });

    debug_log("✅ Async task spawned successfully");
}
