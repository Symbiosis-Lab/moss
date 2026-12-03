//! Non-macOS, non-Windows (Linux + fallback) platform implementations.

pub fn apply_dock_visibility(_visible: bool) -> Result<bool, String> {
    Ok(false)
}

/// Best-effort cookie clear: the cross-platform per-cookie `delete_cookie` loop
/// (deletes non-server cookies only — server httpOnly cookies survive, the
/// limitation the macOS `WKWebsiteDataStore` path fixes). moss is macOS-primary.
pub fn clear_cookies_for_domains(
    app: &tauri::AppHandle,
    domains: &[String],
) -> Result<(), String> {
    crate::plugins::cookie_store::clear_cookies_delete_loop(app, domains)
}

/// No NSServices equivalent on this platform.
pub fn register_services(_app: &tauri::AppHandle) -> Result<(), String> {
    Ok(())
}

/// No Services registry on this platform — nothing to re-scan.
pub fn refresh_services_registration() {}

/// No AppKit terminate delegate on this platform.
pub fn install_terminate_delegate(_app: &tauri::AppHandle) {}

/// The divider drag stays on the shell's relayed moves here.
pub fn install_divider_drag(_app: &tauri::AppHandle) {}

pub fn divider_drag_phase(_app: &tauri::AppHandle, _phase: crate::events::DividerPointerPhase) {}

/// No zone over a web page here yet: its side of the line takes no press.
pub fn place_divider_grab(_app: &tauri::AppHandle, _zone: Option<crate::system::utils::LogicalFrame>) {}

pub fn divider_shell_write_goes_through(_commit: bool) -> bool {
    true
}


/// Native swipe phase stream is a macOS (NSEvent) capability; elsewhere the
/// shell falls back to the bridge's wheel-heuristic detector.
pub fn start_swipe_phase_stream(
    _app: &tauri::AppHandle,
    _sink: impl Fn(crate::system::swipe_stream::SwipePhaseEvent) + Send + Sync + 'static,
) -> Result<(), String> {
    Err("native swipe phase stream is macOS-only".to_string())
}

/// No panel probe on this platform: report "present" so the folder-picker
/// verify-then-wait never fail-fasts a dialog it cannot observe.
pub fn open_panel_on_screen() -> bool {
    true
}

/// No process-info source on this platform; the heartbeat reports these as unknown.
pub fn physical_memory_mb() -> u64 {
    0
}

pub fn os_version() -> String {
    "unknown".into()
}

pub fn thermal_state() -> &'static str {
    "unknown"
}

pub fn low_power_mode() -> bool {
    false
}

/// No File-Provider-style dataless files on this platform (Linux sync
/// clients mostly use FUSE) — nothing to opt out of.
pub fn set_dataless_fail_fast() -> bool {
    false
}

/// Nothing to opt in to: without a fail-fast policy there is nothing blocking
/// a read, and without dataless files there is nothing to materialize. The
/// prefetch worker still runs — its reads simply behave like ordinary reads.
pub fn materialize_on_this_thread() -> bool {
    false
}

/// No native window-button cluster on this platform — the chrome reconciler's
/// traffic-light path is macOS-only (see platform/macos/traffic_lights.rs).
pub fn adopt_traffic_lights(
    _container_ptr: usize,
    _button_ptrs: [usize; 3],
    _view_frame: (f64, f64, f64, f64),
    _slot_frames: [(f64, f64, f64, f64); 3],
) -> crate::platform::TrafficLightAdoption {
    crate::platform::TrafficLightAdoption::default()
}

/// No native window-button cluster on this platform — nothing to hand back.
pub fn release_traffic_lights(_container_ptr: usize, _button_ptrs: [usize; 3]) {}

/// Not available on this platform — the caller falls back to reading the file.
///
/// No File-Provider-style partial content fetching here: Linux sync clients
/// present ordinary files, so a plain read is already a whole-file read.
pub fn materialize_whole_file(_path: &std::path::Path) -> Result<(), String> {
    Err("file coordination is macOS-only".to_string())
}

/// The starter picker's start print needs a native webview snapshot, which only
/// macOS implements; the frontend crossfades instead and never asks.
pub fn snapshot_preview_rect(_app: &tauri::AppHandle, _rect: crate::platform::SnapshotRect) -> Result<Vec<u8>, String> {
    Err("snapshot_preview_rect is only implemented on macOS".to_string())
}

/// Whether [`call_async_script`] works here.
pub const FILLS_EDITORS: bool = false;

/// Run `body` as an async function of `job` in webview `label`; only macOS has the call.
pub fn call_async_script(_app: &tauri::AppHandle, _label: &str, _body: &str, _job: &str, _timeout: std::time::Duration) -> Result<String, String> {
    Err("filling an editor in the panel is only available on macOS".to_string())
}

/// Only macOS probes a webview's content process; elsewhere the preview
/// watchdog has nothing to watch.
pub fn probe_webview_liveness(
    _app: &tauri::AppHandle,
    _label: &str,
    _probe: std::sync::Arc<crate::platform::LivenessProbe>,
    _seq: u64,
) -> bool {
    false
}

/// Bookmarks are macOS-only; a site here is known by its path alone.
pub fn make_bookmark(_path: &std::path::Path) -> Option<Vec<u8>> {
    None
}

pub fn resolve_bookmark(_data: &[u8]) -> Option<crate::platform::ResolvedBookmark> {
    None
}

/// Place a child webview of a window.
///
/// Tauri builds Linux child webviews into the window's vertical `GtkBox`,
/// which ignores child coordinates: every child gets the full window width and
/// a share of its height, and wry's `set_bounds` does nothing there
/// (tauri-apps/tauri#16132). So the first placement moves the webview into one
/// `GtkFixed` per window, which places each child at the frame last recorded
/// for it: a child never passes through any other size, so the page inside
/// never sees a resize that did not happen.
///
/// wry still believes the webview sits in the box, so its own `set_bounds`,
/// and Tauri's auto-resize built on it, stay no-ops after the move: every
/// placement has to come through here, which is why the `Resized` handler
/// re-places each child. Delete this once Tauri builds Linux children into a
/// `GtkFixed` itself (the approach of tauri-apps/tauri#16133).
pub fn set_child_webview_bounds(webview: &tauri::Webview, rect: tauri::Rect) -> tauri::Result<()> {
    let scale = webview.window().scale_factor()?;
    let pos = rect.position.to_logical::<f64>(scale);
    let size = rect.size.to_logical::<f64>(scale);
    let frame = gtk_child::Frame {
        x: pos.x.round() as i32,
        y: pos.y.round() as i32,
        w: (size.width.round() as i32).max(1),
        h: (size.height.round() as i32).max(1),
        scale,
    };
    let label = webview.label().to_string();
    webview.with_webview(move |platform| {
        use gtk::prelude::*;
        gtk_child::place(platform.inner().upcast_ref::<gtk::Widget>(), &label, frame)
    })
}

/// First placement of a child just made with `add_child`: until it is moved
/// out of the `GtkBox` it squeezes every other child.
pub fn place_new_child_webview(webview: &tauri::Webview, rect: tauri::Rect) {
    if let Err(e) = set_child_webview_bounds(webview, rect) {
        log::warn!("placing new child webview '{}' failed: {e}", webview.label());
    }
}

/// Where a child webview sits now, in physical pixels. wry reports every GTK
/// child at the origin, so this is the frame last applied here.
pub fn child_webview_frame(
    webview: &tauri::Webview,
) -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
    gtk_child::applied(webview.label()).or_else(|| Some((webview.position().ok()?, webview.size().ok()?)))
}

mod gtk_child {
    use gtk::glib;
    use gtk::prelude::*;
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    #[derive(Clone, Copy, Debug)]
    pub(super) struct Frame {
        pub x: i32,
        pub y: i32,
        pub w: i32,
        pub h: i32,
        pub scale: f64,
    }

    /// The frame applied to each child, keyed by webview label, which is also
    /// the widget's name once adopted.
    static APPLIED: LazyLock<Mutex<HashMap<String, Frame>>> = LazyLock::new(Default::default);

    fn frame_of(label: &str) -> Option<Frame> {
        APPLIED.lock().ok()?.get(label).copied()
    }

    pub(super) fn applied(label: &str) -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
        let f = frame_of(label)?;
        Some((
            tauri::LogicalPosition::new(f.x as f64, f.y as f64).to_physical(f.scale),
            tauri::LogicalSize::new(f.w as f64, f.h as f64).to_physical(f.scale),
        ))
    }

    /// Runs on the main thread (inside `with_webview`).
    pub(super) fn place(widget: &gtk::Widget, label: &str, frame: Frame) {
        if let Ok(mut applied) = APPLIED.lock() {
            applied.insert(label.to_string(), frame);
        }
        let Some(parent) = widget.parent() else { return };
        let fixed = match parent.downcast::<gtk::Fixed>() {
            Ok(fixed) => fixed,
            Err(parent) => match parent.downcast::<gtk::Box>() {
                Ok(vbox) => adopt(&vbox, widget, label),
                Err(_) => return,
            },
        };
        // Directly: GTK drops a resize queued during an allocation, which is
        // when a window resize places the children.
        allocate(widget, &fixed.allocation(), frame);
    }

    /// Give `widget` its frame inside `area`. Allocations are in the window's
    /// surface coordinates, which include the client-side shadow, so the frame
    /// is offset by the Fixed's own origin.
    fn allocate(widget: &gtk::Widget, area: &gtk::Allocation, frame: Frame) {
        if widget.is_visible() {
            widget.size_allocate(&gtk::Allocation::new(area.x() + frame.x, area.y() + frame.y, frame.w, frame.h));
        }
    }

    /// Move `widget` out of the window's `GtkBox` into the window's one
    /// `GtkFixed`, keeping creation order (later children draw on top). The
    /// child requests 1x1 because a `GtkFixed` makes its children's size
    /// requests the window's minimum size, which would then never shrink.
    fn adopt(vbox: &gtk::Box, widget: &gtk::Widget, label: &str) -> gtk::Fixed {
        let fixed = vbox
            .children()
            .into_iter()
            .find_map(|c| c.downcast::<ChildFixed>().ok())
            .map(|fixed| fixed.upcast::<gtk::Fixed>())
            .unwrap_or_else(|| {
                let fixed: gtk::Fixed = ChildFixed::new().upcast();
                vbox.pack_start(&fixed, true, true, 0);
                fixed.show();
                fixed
            });
        widget.set_widget_name(label);
        vbox.remove(widget);
        widget.set_size_request(1, 1);
        fixed.put(widget, 0, 0);
        fixed
    }

    glib::wrapper! {
        /// The window's one `GtkFixed` for child webviews. Its stock allocation
        /// gives each child its 1x1 request first; this one gives each its frame.
        pub struct ChildFixed(ObjectSubclass<imp::ChildFixed>) @extends gtk::Fixed, gtk::Container, gtk::Widget;
    }

    impl ChildFixed {
        fn new() -> Self {
            glib::Object::new()
        }
    }

    mod imp {
        use gtk::glib;
        use gtk::prelude::*;
        use gtk::subclass::prelude::*;

        #[derive(Default)]
        pub struct ChildFixed;

        #[glib::object_subclass]
        impl ObjectSubclass for ChildFixed {
            const NAME: &'static str = "MossChildFixed";
            type Type = super::ChildFixed;
            type ParentType = gtk::Fixed;
        }

        impl ObjectImpl for ChildFixed {}
        impl ContainerImpl for ChildFixed {}
        impl FixedImpl for ChildFixed {}

        impl WidgetImpl for ChildFixed {
            /// Never chains up: the stock handler gives each child its 1x1 request.
            fn size_allocate(&self, alloc: &gtk::Allocation) {
                let fixed = self.obj();
                fixed.set_allocation(alloc);
                for child in fixed.children() {
                    let frame = super::frame_of(&child.widget_name());
                    debug_assert!(frame.is_some(), "child webview {} has no frame", child.widget_name());
                    if let Some(frame) = frame {
                        super::allocate(&child, alloc, frame);
                    }
                }
            }
        }
    }
}

/// The process already writes to the terminal that started it.
pub fn attach_parent_console() {}

/// The terminal switch is Windows-only: no installer puts moss on Path here.
pub fn terminal_path_on() -> Option<bool> {
    None
}

pub fn set_terminal_path(_on: bool) -> Result<(), String> {
    Err("not available on this platform".into())
}

/// Hide the window manager's title bar so the webview's own top row is the
/// header bar, as a GTK app with a `GtkHeaderBar` has it. An empty custom
/// titlebar keeps GTK's client-side frame (shadow, rounded corners, resize
/// edges), all of which `decorations(false)` would drop. Hidden, it takes no
/// height; `no_show_all` keeps a later `show_all` from showing it.
pub fn adopt_client_titlebar(window: &tauri::Window) {
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        use gtk::prelude::*;
        let Ok(gtk_window) = w.gtk_window() else { return };
        let empty = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        empty.set_no_show_all(true);
        gtk_window.set_titlebar(Some(&empty));
        empty.hide();
    });
}

/// Call `allocated` with the logical width and height of each allocation of
/// the window's box, the content area inside the client-side shadow.
pub(super) fn on_box_allocated(window: &tauri::Window, allocated: impl Fn(i32, i32) + Send + 'static) {
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        use gtk::prelude::*;
        let Ok(vbox) = w.default_vbox() else { return };
        vbox.connect_size_allocate(move |_, a| allocated(a.width(), a.height()));
    });
}

/// Where the desktop puts window buttons: GTK's `gtk-decoration-layout`, which
/// GNOME sets from its own setting and KDE from its window decoration. Main
/// thread only, like all of GtkSettings.
pub fn read_window_button_layout() -> Option<String> {
    use gtk::prelude::*;
    let layout: Option<String> = gtk::Settings::default()?.property("gtk-decoration-layout");
    Some(layout.unwrap_or_default())
}

/// Links dragged onto the launcher are read on macOS only.
pub fn dragged_link() -> Option<String> {
    None
}

/// Read the idle main-frame URL, so a same-document change (history.pushState,
/// a hash) reaches the address. Called only inside `with_webview`, on the UI thread.
pub fn idle_webview_url(native: &tauri::webview::PlatformWebview) -> Option<String> {
    use gtk::glib::prelude::ObjectExt;
    let view = native.inner();
    // While loading, `uri` can be provisional; it is not a commit.
    if view.property::<bool>("is-loading") { return None; }
    view.property::<Option<String>>("uri")
}

pub fn isolate_page_from_user_fonts(_native: &tauri::webview::PlatformWebview) {}

/// No out-of-sight state that keeps a page running, and no native click yet:
/// the caller hides the page and clicks with a script.
/// A page out of sight would stall here, so a panel asked to show after its
/// fill shows on load.
pub fn webview_parks() -> bool { false }

pub fn park_webview(_native: &tauri::webview::PlatformWebview, _parked: bool) {}

pub fn click_webview(_native: &tauri::webview::PlatformWebview, _x: f64, _y: f64) {}

pub fn drag_webview(_native: &tauri::webview::PlatformWebview, _drag: super::FileDrag) {}

/// The webview's own teardown releases its page here.
pub(super) fn close_webview_page(_native: &tauri::webview::PlatformWebview) {}
