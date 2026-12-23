//! Unit tests for `clamp_rect` and `snapshot_width`, the pure parts of the
//! starter snapshot (see `starters_snapshot` in `platform/macos.rs`) — no window needed. macOS
//! only, like the module: Linux CI compiles this file away.

use super::starters_snapshot::{clamp_rect, snapshot_width};
use crate::platform::SnapshotRect;

fn rect(x: f64, y: f64, w: f64, h: f64) -> SnapshotRect {
    SnapshotRect { x, y, w, h }
}

#[test]
fn a_rect_already_inside_bounds_is_unchanged() {
    let r = rect(10.0, 20.0, 100.0, 50.0);
    assert_eq!(clamp_rect(r, 800.0, 600.0), r);
}

#[test]
fn negative_origin_is_clamped_to_zero() {
    let got = clamp_rect(rect(-50.0, -20.0, 100.0, 50.0), 800.0, 600.0);
    assert_eq!(got, rect(0.0, 0.0, 100.0, 50.0));
}

#[test]
fn a_rect_wider_or_taller_than_the_bounds_is_clipped_to_them() {
    let got = clamp_rect(rect(0.0, 0.0, 2000.0, 2000.0), 800.0, 600.0);
    assert_eq!(got, rect(0.0, 0.0, 800.0, 600.0));
}

#[test]
fn an_origin_past_the_bounds_leaves_zero_width_and_height_rather_than_negative() {
    let got = clamp_rect(rect(900.0, 700.0, 100.0, 100.0), 800.0, 600.0);
    assert_eq!(got.x, 800.0);
    assert_eq!(got.y, 600.0);
    assert_eq!(got.w, 0.0);
    assert_eq!(got.h, 0.0);
}

#[test]
fn negative_width_or_height_is_clamped_to_zero_not_flipped() {
    let got = clamp_rect(rect(10.0, 10.0, -50.0, -50.0), 800.0, 600.0);
    assert_eq!(got.w, 0.0);
    assert_eq!(got.h, 0.0);
}

#[test]
fn a_rect_straddling_the_bottom_right_corner_keeps_only_the_part_inside_bounds() {
    let got = clamp_rect(rect(750.0, 550.0, 100.0, 100.0), 800.0, 600.0);
    assert_eq!(got, rect(750.0, 550.0, 50.0, 50.0));
}

#[test]
fn degenerate_zero_bounds_never_produce_a_negative_rect() {
    let got = clamp_rect(rect(10.0, 10.0, 100.0, 100.0), 0.0, 0.0);
    assert_eq!(got, rect(0.0, 0.0, 0.0, 0.0));
}

#[test]
fn the_snapshot_is_requested_at_the_rects_own_width_so_it_is_1x() {
    assert_eq!(snapshot_width(rect(0.0, 0.0, 960.0, 880.0)), 960.0);
    assert_eq!(snapshot_width(rect(0.0, 0.0, 960.4, 880.0)), 960.0);
}

#[test]
fn a_degenerate_width_still_asks_for_a_positive_snapshot() {
    assert_eq!(snapshot_width(rect(0.0, 0.0, 0.0, 10.0)), 1.0);
}
