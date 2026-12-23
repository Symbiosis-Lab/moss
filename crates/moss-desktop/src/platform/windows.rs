//! Windows platform implementations.

pub use super::stubs::*;

// ---------------------------------------------------------------------------
// Snap Layouts overlay.
//
// `pub(crate)`, unlike the capabilities in `stubs.rs`: it is not a seam
// function, since it drives a native child HWND from a live `tauri::Window`
// and has no macOS/Linux analogue. `system/window_controller.rs` calls it
// under `#[cfg(target_os = "windows")]`. Its geometry lives in
// `system/window_chrome.rs` so it runs as a host test on every platform.

use crate::system::window_chrome::{
    caption_owner_label, overlay_press_decision, overlay_rect, overlay_release_decision,
    CaptionButton,
};
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetStockObject, HBRUSH, NULL_BRUSH};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetWindowLongPtrW, GetWindowRect, KillTimer,
    LoadCursorW, RegisterClassW, SetTimer, SetWindowPos, GWLP_HINSTANCE, HMENU, HTMAXBUTTON,
    HWND_TOP, IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    WM_CAPTURECHANGED, WM_LBUTTONUP, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
    WM_NCMOUSEMOVE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
};

const WINDOW_CLASS_NAME: &str = "MossSnapOverlay";

/// Poll interval for the hover-leave check, and its `SetTimer` id. moss can't
/// use `TrackMouseEvent`'s `WM_(NC)MOUSELEAVE` without adding
/// `Win32_UI_Input_KeyboardAndMouse` (a feature the crate does not
/// otherwise enable), so leave is detected by
/// polling `GetCursorPos` against the overlay's own screen rect instead,
/// armed on the first `WM_NCMOUSEMOVE` and disarmed once the poll finds the
/// cursor outside.
const LEAVE_POLL_TIMER_ID: usize = 1;
const LEAVE_POLL_MS: u32 = 150;

struct OverlayState {
    hwnd: HWND,
    app: tauri::AppHandle,
    hovering: bool,
    /// Armed by `WM_NCLBUTTONDOWN`, consumed by the `WM_LBUTTONUP` that
    /// capture reroutes the release to. See `overlay_press_decision`/
    /// `overlay_release_decision`.
    pressed: bool,
}

// SAFETY: every access happens on the main thread (the only thread that ever
// touches a Win32 window handle or runs the Tauri/GUI event loop), so a
// thread_local is the right shape — same reasoning as the per-window
// thread_locals in `platform/macos/traffic_light_inset.rs`. Unlike that
// file, moss has exactly one main shell, so one slot suffices;
// there is no per-window registry to key.
thread_local! {
    static OVERLAY: std::cell::RefCell<Option<OverlayState>> = const { std::cell::RefCell::new(None) };
}

/// Create the overlay (first call) or reposition the existing one — called
/// from `window_chrome::reconcile_chrome`'s Windows body, which every one of
/// the five reconciler call sites reaches (window creation, after every
/// `add_child`, and on resize/maximize/restore/DPI-change `Resized`), already
/// scoped to the `main` window by that function's own label check
/// The main shell is unconditionally
/// `decorations(false)` (`window_controller.rs`'s `ensure_main_shell`), so
/// there is no decorated window this could wrongly plant an overlay over.
pub(crate) fn sync_overlay(window: &tauri::Window) {
    use tauri::Manager; // app_handle() lives on the Manager trait

    let Ok(hwnd) = window.hwnd() else { return };
    // `tauri::Window::hwnd()` returns the `windows` crate's `HWND(pub *mut
    // c_void)`; windows-sys 0.59's `HWND` is a bare `*mut c_void` alias for
    // the same pointee, so `.0` needs no cast to cross the two crates.
    let parent: HWND = hwnd.0;
    let Ok(size) = window.inner_size() else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    debug_check_dpi_agrees(parent, scale);

    let (x, y, w, h) = overlay_rect(size.width as i32, scale, CaptionButton::Maximize);

    OVERLAY.with(|cell| {
        let mut slot = cell.borrow_mut();
        if let Some(state) = slot.as_ref() {
            // SAFETY: `state.hwnd` was created below and is never destroyed
            // (the main shell is app-lifetime) — still valid.
            unsafe {
                SetWindowPos(state.hwnd, HWND_TOP, x, y, w, h, SWP_SHOWWINDOW);
            }
            return;
        }
        // SAFETY: `parent` comes from `Window::hwnd()` on the live main
        // shell; class registration and creation both run on the main
        // thread, matching every other Win32 call in this module.
        let overlay_hwnd = unsafe { create_overlay(parent, x, y, w, h) };
        if overlay_hwnd.is_null() {
            log::warn!("[snap-overlay] CreateWindowExW failed — Snap Layouts overlay not created");
            return;
        }
        *slot = Some(OverlayState {
            hwnd: overlay_hwnd,
            app: window.app_handle().clone(),
            hovering: false,
            pressed: false,
        });
    });
}

unsafe fn create_overlay(parent: HWND, x: i32, y: i32, w: i32, h: i32) -> HWND {
    ensure_class_registered(parent);
    let class_name = wide_null(WINDOW_CLASS_NAME);
    let title = wide_null("");
    let hinstance = GetWindowLongPtrW(parent, GWLP_HINSTANCE) as HINSTANCE;
    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        title.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
        x,
        y,
        w,
        h,
        parent,
        0 as HMENU,
        hinstance,
        std::ptr::null(),
    );
    if !hwnd.is_null() {
        // Win32 already inserts a new child at the top of the z-order, but
        // assert it explicitly — the requirement is that the
        // overlay wins the hit-test over the WebView2 sibling, not that it
        // merely starts there. NOMOVE|NOSIZE: only the z-order changes here,
        // the 0s are placeholders SetWindowPos must still accept.
        SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
    }
    hwnd
}

unsafe fn ensure_class_registered(parent: HWND) {
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    // The closure is its own item, not a continuation of this `unsafe fn`'s
    // body — it needs its own `unsafe` block regardless of the caller.
    REGISTERED.call_once(|| unsafe {
        let class_name = wide_null(WINDOW_CLASS_NAME);
        let hinstance = GetWindowLongPtrW(parent, GWLP_HINSTANCE) as HINSTANCE;
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(snap_overlay_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            // NULL_BRUSH is the whole invisibility mechanism: the overlay
            // never paints, so it is never seen — no `WS_EX_LAYERED` (breaks
            // hit-testing) and no `WS_EX_TRANSPARENT` (makes the window
            // hit-test-transparent, defeating the entire point).
            hbrBackground: GetStockObject(NULL_BRUSH) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
    });
}

fn wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// One-time sanity check between Tauri's own DPI source and Win32's: if they
/// ever disagree, the overlay is computed from the wrong scale and drifts off
/// the HTML button. Warn rather than assert — a transient disagreement during
/// a monitor DPI transition is plausible and should not crash a release
/// build (`debug_assert!`-only isn't available: this needs to fire in a
/// release build too, since it is the only observable evidence of a mismatch
/// besides the flyout silently not appearing).
fn debug_check_dpi_agrees(parent: HWND, tauri_scale: f64) {
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    // SAFETY: `parent` is a live HWND (checked by the caller via `hwnd()`).
    let win32_scale = unsafe { GetDpiForWindow(parent) } as f64 / 96.0;
    if (win32_scale - tauri_scale).abs() > 0.01 {
        log::warn!(
            "[snap-overlay] Tauri scale_factor() {tauri_scale} disagrees with \
             GetDpiForWindow {win32_scale} — the overlay may drift off the HTML \
             maximize button"
        );
    }
}

/// Read `DividerState`'s live full-width flag and resolve it to a webview
/// label via the pure `window_chrome::caption_owner_label` — the imperative
/// half (state read) is Windows-only and unproven outside a live Tauri app;
/// the decision it feeds is the part `window_chrome`'s own host tests cover.
/// Read fresh on every call, not cached in `OverlayState`, so a toggle
/// mid-hover can never leave an event addressed to a webview that just
/// stopped owning the row.
fn resolve_caption_owner_label(app: &tauri::AppHandle) -> &'static str {
    use tauri::Manager;
    let full_width = app
        .try_state::<crate::system::utils::DividerState>()
        .map(|s| s.get_is_full_width())
        .unwrap_or(false);
    // A page panel sits below the titlebar, which stays the shell's.
    caption_owner_label(full_width && !crate::plugins::runtime::browser::panel_open(app))
}

/// SAFETY: called only from `snap_overlay_wndproc`, on the main thread.
fn set_hovering(hovering: bool) {
    OVERLAY.with(|cell| {
        let mut slot = cell.borrow_mut();
        if let Some(state) = slot.as_mut() {
            if state.hovering != hovering {
                state.hovering = hovering;
                crate::events::emit_moss_event_to(
                    &state.app,
                    resolve_caption_owner_label(&state.app),
                    crate::events::MossEvent::SnapOverlayHover { hovering },
                );
            }
        }
    });
}

fn emit_click() {
    OVERLAY.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            crate::events::emit_moss_event_to(
                &state.app,
                resolve_caption_owner_label(&state.app),
                crate::events::MossEvent::SnapOverlayClick,
            );
        }
    });
}

/// SAFETY: called only from `snap_overlay_wndproc`, on the main thread.
/// Reads and clears `pressed` in one step — the `WM_LBUTTONUP` handler is
/// the only reader, and it must never see a press meant for a later click.
fn take_pressed() -> bool {
    OVERLAY.with(|cell| {
        cell.borrow_mut()
            .as_mut()
            .map(|state| std::mem::take(&mut state.pressed))
            .unwrap_or(false)
    })
}

/// SAFETY: called only from `snap_overlay_wndproc`, on the main thread.
fn set_pressed(pressed: bool) {
    OVERLAY.with(|cell| {
        if let Some(state) = cell.borrow_mut().as_mut() {
            state.pressed = pressed;
        }
    });
}

unsafe fn cursor_within(hwnd: HWND) -> bool {
    let mut pt: POINT = std::mem::zeroed();
    if GetCursorPos(&mut pt) == 0 {
        return false;
    }
    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut rect) == 0 {
        return false;
    }
    pt.x >= rect.left && pt.x < rect.right && pt.y >= rect.top && pt.y < rect.bottom
}

/// The overlay's own window procedure. `WM_NCHITTEST` unconditionally
/// answers `HTMAXBUTTON` — the one line that makes Windows offer the Snap
/// Layouts flyout — and hover/click are forwarded as moss events so the HTML
/// button underneath can mirror `:hover`/`:active` and call
/// `toggleMaximize()`. `DefWindowProcW` does NOT perform the maximize toggle
/// on its own here: that non-client button state machine belongs to a real
/// TOP-LEVEL caption, and this overlay is a child window borrowing only the
/// hit-test code, not the behaviour — so the click is driven by hand instead
/// of forwarding to it.
///
/// The click completes on `WM_LBUTTONUP`, not `WM_NCLBUTTONUP`. Per that
/// message's own documentation, "If a window has captured the mouse, this
/// message is not posted" — and once the Snap Layouts flyout is showing,
/// its own hover/dismiss tracking is exactly the kind of thing that takes
/// capture, which silently dropped the button's `WM_NCLBUTTONUP` and left a
/// click while the flyout was open looking like it re-opened the flyout
/// instead of toggling. `WM_NCLBUTTONDOWN` claims capture first — capture is
/// exclusive, so claiming it up front denies it to the flyout — which
/// reroutes the matching release to the CLIENT message `WM_LBUTTONUP`
/// instead. Same fix Chromium uses for its own HTMAXBUTTON/HTCLOSE/
/// HTMINBUTTON handling (`HWNDMessageHandler::HandleMouseEventInternal`).
/// `overlay_press_decision`/`overlay_release_decision` (`window_chrome.rs`)
/// are the pure press/release arbitration; this function only supplies the
/// Win32 side effects.
unsafe extern "system" fn snap_overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTMAXBUTTON as LRESULT,
        WM_NCMOUSEMOVE => {
            set_hovering(true);
            SetTimer(hwnd, LEAVE_POLL_TIMER_ID, LEAVE_POLL_MS, None);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER => {
            if wparam == LEAVE_POLL_TIMER_ID && !cursor_within(hwnd) {
                set_hovering(false);
                KillTimer(hwnd, LEAVE_POLL_TIMER_ID);
            }
            0
        }
        WM_NCLBUTTONDOWN => {
            // SAFETY: `hwnd` is this overlay's own live handle, main thread.
            SetCapture(hwnd);
            set_pressed(overlay_press_decision());
            0
        }
        WM_LBUTTONUP => {
            let was_pressed = take_pressed();
            let within = cursor_within(hwnd);
            let (next_pressed, should_click) = overlay_release_decision(was_pressed, within);
            set_pressed(next_pressed);
            if was_pressed {
                // SAFETY: only released when this overlay is the one that
                // claimed it, on `WM_NCLBUTTONDOWN` above.
                ReleaseCapture();
            }
            if should_click {
                emit_click();
            }
            0
        }
        WM_CAPTURECHANGED => {
            // Capture was taken away from us (or released) by some other
            // path — never leave a stale press armed for a click that will
            // now never see its `WM_LBUTTONUP`.
            set_pressed(false);
            0
        }
        // No longer expected once capture reroutes the release to
        // `WM_LBUTTONUP` above, but still swallowed rather than forwarded —
        // matches every other caption-button message here.
        WM_NCLBUTTONUP => 0,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Whether [`call_async_script`] works here.
pub const FILLS_EDITORS: bool = false;

/// Place a child webview of a window. AppKit and WebView2 honour `set_bounds`
/// directly; the Linux sibling has to work around GTK.
pub fn set_child_webview_bounds(webview: &tauri::Webview, rect: tauri::Rect) -> tauri::Result<()> {
    webview.set_bounds(rect)
}

/// First placement of a child just made with `add_child`, which already
/// placed it here.
pub fn place_new_child_webview(_webview: &tauri::Webview, _rect: tauri::Rect) {}

/// Where a child webview sits now, in physical pixels.
pub fn child_webview_frame(
    webview: &tauri::Webview,
) -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
    Some((webview.position().ok()?, webview.size().ok()?))
}

/// Attach to the console of the process that started this one, so a command
/// typed into cmd or PowerShell prints there; the release binary is a GUI
/// program with no console. Standard handles that are already set (output
/// redirected to a file or pipe) are left alone. Started from Explorer there is
/// no parent console and this does nothing.
pub fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: no arguments to validate; failure only means there is no console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// The installed copy of the Path script beside moss.exe; a development build
/// has none, so the terminal switch is not offered there.
fn path_script() -> Option<std::path::PathBuf> {
    let script = std::env::current_exe().ok()?.parent()?.join("moss-path.ps1");
    script.is_file().then_some(script)
}

/// Runs `moss-path.ps1 <action>` without a console window; its exit code is the
/// answer, and its output the reason when it fails.
fn run_path_script(script: &std::path::Path, action: &str) -> Result<i32, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let powershell = std::env::var_os("SystemRoot")
        .map(|root| std::path::PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .unwrap_or_else(|| "powershell.exe".into());
    let out = std::process::Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .arg(action)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("run moss-path.ps1 {action}: {e}"))?;
    match out.status.code() {
        Some(code @ (0 | 10 | 11)) => Ok(code),
        code => Err(format!(
            "moss-path.ps1 {action} exited {code:?}: {}",
            String::from_utf8_lossy(&out.stdout).trim()
        )),
    }
}

/// The user's Path as stored, `%VARIABLES%` unexpanded; `None` when it is unset.
fn user_path() -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, name) = (wide("Environment"), wide("Path"));
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut bytes = 0u32;
    // SAFETY: both names are NUL-terminated and outlive the calls; the second
    // call writes at most `bytes` bytes into a buffer of that size.
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), flags, std::ptr::null_mut(), std::ptr::null_mut(), &mut bytes) != 0 {
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), flags, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut bytes) != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

/// Whether new terminals find moss: `None` where the switch does not apply.
pub fn terminal_path_on() -> Option<bool> {
    let dir = path_script()?.parent()?.to_string_lossy().into_owned();
    Some(user_path().is_some_and(|path| crate::platform::path_lists_dir(&path, &dir)))
}

/// Puts moss on, or takes it off, the user's Path.
pub fn set_terminal_path(on: bool) -> Result<(), String> {
    let script = path_script().ok_or("moss is not installed here")?;
    if run_path_script(&script, if on { "on" } else { "off" })? != 0 {
        broadcast_environment_change();
    }
    Ok(())
}

/// Tells Explorer the environment changed, so a terminal it starts next sees the new Path.
fn broadcast_environment_change() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };
    let area: Vec<u16> = "Environment\0".encode_utf16().collect();
    let mut result = 0usize;
    // SAFETY: `area` is a NUL-terminated UTF-16 string that outlives the call.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            area.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            5000,
            &mut result,
        );
    }
}

/// Windows drops the native caption outright (`decorations(false)`).
pub fn adopt_client_titlebar(_window: &tauri::Window) {}

/// Only Linux desktops say where window buttons go.
pub fn read_window_button_layout() -> Option<String> {
    None
}

/// Read the main-frame URL, so a same-document change (history.pushState,
/// a hash) reaches the address. Called only inside `with_webview`, on the UI thread.
pub fn idle_webview_url(native: &tauri::webview::PlatformWebview) -> Option<String> {
    // WebView2 has no loading flag; an early read is safe only because
    // Identity::refresh_same_document refuses an origin change from it.
    // SAFETY: Tauri supplies a live controller for the duration of this callback.
    // `Source` returns a CoTaskMem string that this function owns and frees.
    unsafe {
        let view = native.controller().CoreWebView2().ok()?;
        // A zeroed PWSTR is null; its type comes from `Source`, so no crate names it.
        let mut uri = std::mem::zeroed();
        view.Source(&mut uri).ok()?;
        // `to_string` measures with wcslen, which a null pointer would crash.
        if uri.is_null() { return None; }
        let url = uri.to_string().ok();
        windows_sys::Win32::System::Com::CoTaskMemFree(uri.0 as *const _);
        url.filter(|url| !url.is_empty())
    }
}

/// The webview's own teardown releases its page here.
pub(super) fn close_webview_page(_native: &tauri::webview::PlatformWebview) {}
