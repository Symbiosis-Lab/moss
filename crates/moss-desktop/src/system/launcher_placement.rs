//! Where the launcher window lands when it is shown.
//!
//! Split out of `window_controller` (which stays the only module that SHOWS
//! the launcher) — this owns only the position math and the one
//! `set_position` that applies it. Two placements exist:
//!
//! - **Centered** — the default, on the monitor the user is working on.
//! - **Offset toward the preview band** — when the App Settings form is
//!   fronted over a visible main window, so the floating settings window does
//!   not sit exactly over the editor whose font the user is adjusting.
//!
//! Both apply only when the launcher comes up from hidden. A show that finds it
//! already on screen leaves it where the person put it ([`keep_launcher`]).

use crate::startup::launcher::{LAUNCHER_HEIGHT, LAUNCHER_WIDTH};

/// How far across the main window the settings-form launcher aims: the
/// horizontal center of the preview band. The action panel (editor) holds the
/// LEFT of the split, so centering the launcher at ~70% of the main window's
/// width parks it over the preview instead of over the editor.
const PREVIEW_BAND_FRACTION: f64 = 0.7;

/// Margin kept between the offset launcher and the monitor edge, in logical
/// points, so the clamp never flushes it against the screen.
const LAUNCHER_EDGE_MARGIN: f64 = 16.0;

/// Pure placement math for the offset-toward-preview rule: aim the launcher's
/// horizontal center at `PREVIEW_BAND_FRACTION` of the main window (vertical
/// center shared), then clamp inside the monitor with a margin. Tuples are
/// `(x, y, w, h)` / `(w, h)` in logical points.
pub(crate) fn launcher_offset_toward_preview(
    main: (f64, f64, f64, f64),
    launcher: (f64, f64),
    monitor: (f64, f64, f64, f64),
) -> (f64, f64) {
    let (mx, my, mw, mh) = main;
    let (w, h) = launcher;
    let (ox, oy, ow, oh) = monitor;
    let x = mx + mw * PREVIEW_BAND_FRACTION - w / 2.0;
    let y = my + (mh - h) / 2.0;
    (
        x.min(ox + ow - w - LAUNCHER_EDGE_MARGIN).max(ox + LAUNCHER_EDGE_MARGIN),
        y.min(oy + oh - h - LAUNCHER_EDGE_MARGIN).max(oy + LAUNCHER_EDGE_MARGIN),
    )
}

/// Where a window at `window` (`x, y, w, h`) must move to lie inside `area`,
/// or `None` when it already does. A window larger than the area keeps its
/// top-left corner inside it, so the title bar stays reachable. Physical pixels
/// of one monitor, so no scale factor is involved.
pub(crate) fn pull_inside(window: (i32, i32, u32, u32), area: (i32, i32, u32, u32)) -> Option<(i32, i32)> {
    let clamp = |pos: i32, len: u32, start: i32, span: u32| {
        let end = start.saturating_add_unsigned(span).saturating_sub_unsigned(len);
        pos.min(end).max(start)
    };
    let (x, y, w, h) = window;
    let (ax, ay, aw, ah) = area;
    let to = (clamp(x, w, ax, aw), clamp(y, h, ay, ah));
    (to != (x, y)).then_some(to)
}

/// A show that finds the launcher already on screen keeps the person's
/// position, pulling the window back only where it hangs off its monitor's
/// work area.
pub fn keep_launcher(win: &tauri::WebviewWindow) {
    let moved = (|| -> Option<(i32, i32)> {
        let pos = win.outer_position().ok()?;
        let size = win.outer_size().ok()?;
        // No current monitor means the window lies on none (a display was
        // unplugged under it); bring it onto the primary.
        let monitor = win
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| win.primary_monitor().ok().flatten())?;
        let area = monitor.work_area();
        pull_inside(
            (pos.x, pos.y, size.width, size.height),
            (area.position.x, area.position.y, area.size.width, area.size.height),
        )
    })();
    if let Some((x, y)) = moved {
        let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

/// Place the launcher for this show:
///
/// - Settings form fronted over a VISIBLE main window (`open_settings`) →
///   offset toward the preview band.
/// - Otherwise → center on the monitor the user is working on: the visible
///   `main` window's monitor when there is one (Settings over a folder on a
///   second display stays on that display), else the launcher's own monitor, else Tauri's
///   primary-centered `center()`.
///
/// Home and App Settings share one window size, so both paths place the same
/// box.
pub fn place_launcher(app: &tauri::AppHandle, win: &tauri::WebviewWindow, open_settings: bool) {
    use tauri::Manager;

    let main_visible = app
        .get_window("main")
        .filter(|m| m.is_visible().unwrap_or(false));

    let size = (LAUNCHER_WIDTH, LAUNCHER_HEIGHT);

    if open_settings {
        if let Some(main) = &main_visible {
            let offset = (|| -> Option<()> {
                let scale = main.scale_factor().ok()?;
                let mpos = main.outer_position().ok()?.to_logical::<f64>(scale);
                let msize = main.outer_size().ok()?.to_logical::<f64>(scale);
                let monitor = main.current_monitor().ok().flatten()?;
                let mon_scale = monitor.scale_factor();
                let mon_pos = monitor.position().to_logical::<f64>(mon_scale);
                let mon_size = monitor.size().to_logical::<f64>(mon_scale);
                let (x, y) = launcher_offset_toward_preview(
                    (mpos.x, mpos.y, msize.width, msize.height),
                    size,
                    (mon_pos.x, mon_pos.y, mon_size.width, mon_size.height),
                );
                win.set_position(tauri::LogicalPosition::new(x, y)).ok()
            })();
            if offset.is_some() {
                return;
            }
            // Any geometry read failed — fall through to plain centering.
        }
    }

    let host_monitor = main_visible
        .and_then(|m| m.current_monitor().ok().flatten())
        .or_else(|| win.current_monitor().ok().flatten());
    match host_monitor {
        Some(monitor) => {
            let scale = monitor.scale_factor();
            let mpos = monitor.position().to_logical::<f64>(scale);
            let msize = monitor.size().to_logical::<f64>(scale);
            let x = mpos.x + (msize.width - size.0) / 2.0;
            let y = mpos.y + (msize.height - size.1) / 2.0;
            let _ = win.set_position(tauri::LogicalPosition::new(x, y));
        }
        None => {
            let _ = win.center();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_placement_aims_at_the_preview_band_and_centers_vertically() {
        // Main window 1600×1000 at (100, 50) on a 2560×1440 monitor at origin.
        // Launcher settings form 480×400. Horizontal center of the launcher
        // must land at 70% of the main window's width; vertical center shared.
        let (x, y) = launcher_offset_toward_preview(
            (100.0, 50.0, 1600.0, 1000.0),
            (480.0, 400.0),
            (0.0, 0.0, 2560.0, 1440.0),
        );
        assert_eq!(x + 240.0, 100.0 + 1600.0 * PREVIEW_BAND_FRACTION);
        assert_eq!(y, 50.0 + (1000.0 - 400.0) / 2.0);
    }

    #[test]
    fn offset_placement_clamps_inside_the_monitor_with_a_margin() {
        // Main window flush against the right edge of a small monitor: the
        // aim point would push the launcher off-screen; the clamp holds it
        // LAUNCHER_EDGE_MARGIN in from the edge instead.
        let (x, y) = launcher_offset_toward_preview(
            (640.0, 0.0, 800.0, 600.0),
            (480.0, 400.0),
            (0.0, 0.0, 1440.0, 600.0),
        );
        assert_eq!(x, 1440.0 - 480.0 - LAUNCHER_EDGE_MARGIN);
        assert_eq!(y, 100.0); // vertical center still fits — unclamped
    }

    // Work area of a 1512×982 Retina screen in physical pixels, under a
    // 74 px menu bar.
    const AREA: (i32, i32, u32, u32) = (0, 74, 3024, 1890);

    #[test]
    fn a_window_inside_the_work_area_stays_where_it_is() {
        assert_eq!(pull_inside((200, 300, 960, 920), AREA), None);
        assert_eq!(pull_inside((0, 74, 3024, 1890), AREA), None);
    }

    #[test]
    fn a_window_hanging_off_an_edge_is_pulled_back_on_that_axis_only() {
        assert_eq!(pull_inside((2500, 300, 960, 920), AREA), Some((3024 - 960, 300)));
        assert_eq!(pull_inside((-40, 1500, 960, 920), AREA), Some((0, 74 + 1890 - 920)));
        assert_eq!(pull_inside((200, 10, 960, 920), AREA), Some((200, 74)));
    }

    #[test]
    fn a_window_on_another_monitors_coordinates_lands_inside_this_one() {
        // A display unplugged under it leaves coordinates far outside.
        assert_eq!(pull_inside((5000, -900, 960, 920), AREA), Some((3024 - 960, 74)));
    }

    #[test]
    fn a_window_larger_than_the_area_keeps_its_top_left_corner_inside() {
        assert_eq!(pull_inside((-100, 0, 4000, 2000), AREA), Some((0, 74)));
    }

    #[test]
    fn a_work_area_at_negative_coordinates_clamps_the_same_way() {
        let left_display = (-2560, 0, 2560, 1415);
        assert_eq!(pull_inside((-2700, 100, 960, 920), left_display), Some((-2560, 100)));
        assert_eq!(pull_inside((-1000, 100, 960, 920), left_display), None);
    }
}
