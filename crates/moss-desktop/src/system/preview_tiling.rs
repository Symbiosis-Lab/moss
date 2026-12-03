//! Preview webview tiling — the cursor constraint of https://github.com/tauri-apps/wry/issues/175, enforced.
//!
//! AppKit mouse-tracking ignores sibling occlusion: a full-window preview
//! webview under a visible action panel keeps receiving tracking callbacks,
//! and the moment the pointer stops moving it re-asserts the ARROW cursor
//! over the panel's content (CM6's I-beam, the file tree's pointer — all
//! flicker back to arrow at rest). CSS, JS cursor-forcing and ObjC swizzles
//! all fail; geometry separation is the only fix that works, so it is an
//! explicit, fenced invariant:
//!
//! > **Whenever a panel is VISIBLE, no two webviews overlap — including
//! > mid-drag.**
//!
//! ORIGIN-DRIVEN CONTINUOUS TILE. The preview is ALWAYS
//! `Tiled` while a panel is visible: full window width, native origin = the
//! boundary `x`, tracked continuously by `set_divider_position` (move-only —
//! WebKit reallocs its IOSurface only on a SIZE change, so an origin shift is a
//! free GPU layer move). There is NO `Full`-during-gesture mode, hence no
//! Full↔Tiled transition — which mattered because the boundary lives in TWO
//! OS processes (the native origin in AppKit, the CSS `--action-panel-width`
//! inset in the out-of-process WebContent) that CANNOT commit in one screen
//! refresh on macOS 14+; a Full↔Tiled transition would flash as `x` migrated
//! between those two terms. The shell pins `--action-panel-width: 0` while tiled
//! and carries the boundary in `--preview-width-inset`. `Full` is reached only
//! when NO panel is visible.

use tauri::Manager;

use crate::system::utils::{logical_rect, DividerState, PreviewPlacement};


/// Plan from the live DividerState + the live slot occupant + window size, via
/// the single calculator `panel_geometry`. Returns the full geometry
/// and the (logical_width, logical_height) it was planned against — the panel and
/// preview rects now come from ONE derivation, so they cannot disagree.
fn plan(app: &tauri::AppHandle) -> Option<(crate::system::utils::PanelGeometry, f64, f64)> {
    let window = app.get_window("main")?;
    let (logical_width, logical_height) = crate::platform::content_logical_size(&window).ok()?;
    let state = app.try_state::<DividerState>()?;
    // One lock acquisition → coherent triple; guard dropped
    // before the get_webview / panel_geometry calls below.
    let snap = state.snapshot();
    let (position, is_full_width, panel_visible) = (snap.position, snap.is_full_width, snap.panel_visible);
    let occupant = crate::system::utils::slot_occupant(
        crate::plugins::runtime::browser::panel_open(app),
        app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL).is_some(),
    );
    let geometry = crate::system::utils::panel_geometry(
        occupant,
        panel_visible,
        is_full_width,
        position,
        logical_width,
        logical_height,
    );
    Some((geometry, logical_width, logical_height))
}

/// Apply the planned placement to the live preview webview and tell the
/// shell to flip its inset in the same beat (`MossEvent::PreviewTiling`).
///
/// Call sites — every writer of the placement's inputs:
/// `present_panel` (tile on show), `close_editor_panel` (full on hide),
/// `set_panel_full_width` (hidden / tiled), the `Resized` handler, and
/// `preview_page_load_layout`. (There is no per-tick "gesture
/// settle" caller — the drag moves the preview origin directly in
/// `set_divider_position`; this runs only at those settled moments.)
pub fn apply_preview_placement(app: &tauri::AppHandle) {
    crate::plugins::runtime::browser::divider::sync_input(app);
    let Some((geometry, win_w, h)) = plan(app) else { return };

    // Single calculator: the occupant panel rect and the preview
    // placement BOTH come from `panel_geometry`, so the panel's right edge and
    // the preview's left edge are the same boundary by construction. Write the
    // occupant panel first (the stable edge), then place the preview. This runs
    // for ALL shown cases: Tiled (panel at the split width) AND Hidden/full-width
    // (panel = full window, less the divider's edge under a page). This is the
    // only writer of that rect.
    //
    // This write sits above the preview lookup on purpose. Document mode has no
    // preview by design, so an early return on a missing preview would leave the
    // editor unsized for every caller that relies on this function to place the
    // panel.
    if let (Some(occ), Some((px, py, pw, ph))) = (geometry.occupant, geometry.panel_rect) {
        if let Some(panel) = app.get_webview(occ.label()) {
            let _ = crate::platform::set_child_webview_bounds(&panel, logical_rect(px, py, pw, ph));
        }
    }
    crate::plugins::runtime::browser::divider::place_zone(app, geometry.occupant.zip(geometry.panel_rect));

    // No preview to place — in document mode that is the steady state, and the
    // panel rect above is the whole job.
    let Some(preview) = app.get_webview("preview") else { return };

    match geometry.preview {
        PreviewPlacement::Full => {
            // Reached only when NO panel is visible (a visible panel
            // always plans Tiled). Bounds follow the window 1:1; auto-resize
            // tracks natively between Resized events. With no panel there is no
            // boundary to inset, so the shell clears its inset — `inset: 0`.
            let _ = preview.show();
            let _ = preview.set_auto_resize(true);
            let _ = crate::platform::set_child_webview_bounds(&preview, logical_rect(0.0, 0.0, win_w, h));
            crate::events::emit_moss_event(
                app,
                crate::events::MossEvent::PreviewTiling { tiled: false, inset: 0.0 },
            );
        }
        PreviewPlacement::InsetLeft { x } => {
            // Below-titlebar occupant (browser-panel): the preview stays at
            // FULL-WINDOW (origin 0, auto-resize on) so the shell webview's
            // #moss-titlebar paints the opaque 48px strip above the panel.
            // The browser-panel sits at [0, TITLEBAR_HEIGHT, x, h-TITLEBAR_HEIGHT]
            // (already written above from `panel_rect`) and overlays the preview's
            // left region — the accepted L-shaped overlap for external pages.
            // The content band is narrowed from the left by emitting
            // PreviewTiling{tiled:false, inset:x}: the frontend translates
            // tiled:false + inset:x into --action-panel-width=x (content shifts
            // right, preview full-window). set_auto_resize(true) so native resizes
            // track without a per-Resized set_bounds call on the preview.
            // Do NOT call reconcile_rest_overlap: the browser intentionally
            // overlaps the full-window preview (the L-shape is by design; the
            // fence is only for the origin-shift Tiled flush invariant).
            let _ = preview.set_auto_resize(true);
            let _ = preview.show();
            let _ = crate::platform::set_child_webview_bounds(&preview, logical_rect(0.0, 0.0, win_w, h));
            let inset = geometry.inset; // == x
            crate::events::emit_moss_event(
                app,
                crate::events::MossEvent::PreviewTiling { tiled: false, inset },
            );
        }
        PreviewPlacement::Tiled { x, width: _ } => {
            // The occupant panel rect was already written above from the SAME
            // `panel_geometry` derivation, so the panel's right edge (0 + x) equals
            // the preview's left edge (x) by construction — flush for every
            // occupant. A visible panel ALWAYS plans Tiled; this runs only at
            // settled moments (open / resize / page-load), never per drag tick
            // (set_divider_position moves the origin directly).
            //
            // THE cursor fix + MOVE-ONLY release (no native resize → no blank):
            // keep the preview at FULL window width and shift its ORIGIN to the
            // panel edge `x`. WebKit only reallocates its IOSurface on a SIZE
            // change; an origin-only move is a pure GPU-compositor layer shift —
            // no blank, no reflow. The preview extends harmlessly off-screen-right
            // by `x`. The cursor stays correct because the frame's LEFT edge is
            // now at `x`, so its tracking area no longer covers the editor. The
            // visible iframe is narrowed to W-x via the --preview-width-inset CSS
            // var — NOT by resizing the webview. Same main-thread turn: clear
            // --action-panel-width (the origin-shift already provides the offset)
            // and pin --preview-width-inset = x. set_auto_resize off first: a
            // partial-origin child must not snap back to the window.
            // The native set_bounds (AppKit, commits next vsync) and the WebKit
            // eval-repaint (separate WebContent process, commits 1-2 frames
            // later) CANNOT be made atomic on macOS 14+ (NSDisableScreenUpdates /
            // CATransaction are no-ops for out-of-process WebContent). The eval
            // applies the tiled-state class + both inset vars in ONE repaint, and
            // the at-rest VISIBLE seam is rendered on the STABLE action-panel edge
            // (see divider.ts syncActionPanelEdge + the body.preview-tiled rule in
            // style.css) so the seam cannot jump. The residual content
            // double-shift across the swap is the irreducible cross-process skew;
            // the no-op-click guard in divider.ts runs this transition only when
            // the split actually changed.
            let _ = preview.set_auto_resize(false);
            let _ = crate::platform::set_child_webview_bounds(&preview, logical_rect(x, 0.0, win_w, h));
            // The shell inset is the boundary the calculator derived (== x here,
            // but read from geometry.inset so the calculator's value is the single
            // source the writer consumes).
            let inset = geometry.inset;
            let _ = preview.eval(&format!(
                "document.body&&document.body.classList.add('preview-tiled');\
                 document.documentElement.style.setProperty('--action-panel-width','0px');\
                 document.documentElement.style.setProperty('--preview-width-inset','{inset}px')"
            ));
            let _ = preview.show();
            // Carry the calculator's `inset` (x) in the event too —
            // not 0. The synchronous eval above already wrote --preview-width-inset
            // = x for atomicity (no sub-frame flash); the frontend's
            // applyPreviewTiling(true, x) re-asserts the SAME x via setPanelWidthVar
            // (which now has no lastOpenWidth fallback). Emitting 0 here would make
            // the frontend clobber the eval's x back to a stale value.
            crate::events::emit_moss_event(
                app,
                crate::events::MossEvent::PreviewTiling { tiled: true, inset },
            );
            // With both rects written from `x` above, no divergent-at-rest
            // writer can trip this fence; it now fires only on compositor lag
            // (set_bounds settles async — a same-turn frame read can be stale),
            // where the self-heal re-asserts the identical geometry. It retires
            // under the PanelLayout single-writer (Steps 4-5).
            #[cfg(debug_assertions)]
            reconcile_rest_overlap(app, x, win_w, h);
        }
        PreviewPlacement::Hidden => {
            // Full-width panel: a hidden NSView is the only thing that stops
            // mouse-tracking (the shell's display:none on the IFRAME never
            // did — the webview kept tracking and the cursor bug applied to
            // full-width mode too). No event: app.ts owns the 100% inset.
            let _ = preview.set_auto_resize(false);
            let _ = preview.hide();
        }
    }
    // Placement can re-show the preview above the Snap Layouts overlay; queue the
    // overlay back on top after this placement's own show and hide calls.
    #[cfg(target_os = "windows")]
    if let Some(window) = app.get_window("main") {
        crate::system::window_chrome::reconcile_chrome(&window);
    }
}

// No gesture settle/fallback:
// under origin-driven continuous tiling the preview is ALWAYS tiled while a
// panel is visible — set_divider_position moves its origin every tick — so
// there is no "untile to Full on gesture start, re-tile on settle" dance and
// thus no Full<->Tiled transition to flash. A dual mode
// flashes on BOTH ends of every drag (the irreducible cross-process
// AppKit<->WebKit commit skew at each crossing).

/// The fence (debug builds): read the ACTUAL webview frames and, if two
/// visible webviews intersect at rest, RECONCILE rather than crash. This runs
/// inside a main-thread callback; a panic here unwinds into tao's
/// `stop_app_on_panic` and kills the whole app (a cosmetic geometry desync
/// must never do that). Instead we report loudly
/// (log + Sentry, non-fatal) and self-heal by re-asserting BOTH native rects
/// to the boundary the caller just tiled the preview to (`tiled_x`), so
/// `panel.right == preview.left` by construction.
///
/// Debug-only by design: the fence reads three native frames per at-rest
/// apply (too costly for release), and release has no `debug_assert!`
/// anyway, so release users never hit the original crash. The
/// hard "must never overlap" signal lives in the e2e harness (`tiling_report`
/// assertions), where a failure is the correct outcome. This whole fence
/// retires when the single-writer geometry lands (the SSOT refactor) — overlap
/// becomes structurally impossible. Visibility comes from the same authorities
/// the planner uses (DividerState flags; a live browser-panel label implies
/// visible). NOTE: `set_bounds` settles on the compositor asynchronously, so a
/// lone fire here can be compositor lag; it is only actionable if it PERSISTS
/// across applies.
#[cfg(debug_assertions)]
pub fn reconcile_rest_overlap(app: &tauri::AppHandle, tiled_x: f64, tiled_width: f64, h: f64) {
    use crate::plugins::commands::{ACTION_PANEL_LABEL, BROWSER_PANEL_LABEL};
    let Some(state) = app.try_state::<DividerState>() else { return };
    // No gesture-active exemption: the preview is always tiled
    // (flush at the boundary), and this fence only runs from apply_preview_
    // placement at settled moments (open / resize / page-load), never per drag
    // frame (the drag moves the preview origin directly in set_divider_position).
    let mut rects: Vec<(&str, f64, f64, f64, f64)> = Vec::new();
    // The editor action-panel webview is PERSISTENT (warm, hidden) — it still
    // exists while a browser-panel occupies the slot. So `panel_visible` alone
    // does NOT mean the editor is on screen: it is on screen only when it is the
    // SLOT OCCUPANT, i.e. no browser-panel exists. Without this guard the fence
    // would read the hidden warm editor's stale frame and report a phantom
    // overlap once the browser-panel started tiling.
    let browser_open = crate::plugins::runtime::browser::panel_open(app);
    // One lock acquisition → coherent pair; guard dropped before
    // re-entering Tauri APIs below (no lock held across any callback/await).
    let snap = state.snapshot();
    let (is_full_width, panel_visible) = (snap.is_full_width, snap.panel_visible);
    let visible = |label: &str| -> bool {
        if label == "preview" {
            !(panel_visible && is_full_width)
        } else if label == ACTION_PANEL_LABEL {
            panel_visible && !browser_open
        } else {
            true // browser-panel exists only while open
        }
    };
    for label in ["preview", ACTION_PANEL_LABEL, BROWSER_PANEL_LABEL] {
        if !visible(label) {
            continue;
        }
        let Some(webview) = app.get_webview(label) else { continue };
        let Some((pos, size)) = crate::platform::child_webview_frame(&webview) else { continue };
        if size.width == 0 || size.height == 0 {
            continue;
        }
        rects.push((
            label,
            pos.x as f64,
            pos.y as f64,
            size.width as f64,
            size.height as f64,
        ));
    }
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let (la, ax, ay, aw, ah) = rects[i];
            let (lb, bx, by, bw, bh) = rects[j];
            if !rects_overlap((ax, ay, aw, ah), (bx, by, bw, bh)) {
                continue;
            }
            // This fence runs ONLY from the Tiled arm (origin-shift, full-height
            // occupants), where the editor action-panel must be FLUSH with the
            // preview — so an action-panel↔preview overlap is a real desync we
            // self-heal (self_heal_rest_geometry writes the editor's full-height
            // rect). The browser-panel uses the InsetLeft model (full-window
            // preview, the panel INTENTIONALLY overlays it — the accepted L-shape)
            // and never reaches this fence (the InsetLeft arm does not call it), so
            // a browser-panel rect appearing here would be a hidden warm editor
            // mislabel, not a real overlap — report without an editor-shaped heal.
            let is_panel_preview =
                [la, lb].contains(&"preview") && [la, lb].contains(&ACTION_PANEL_LABEL);
            let overlap_x = (ax + aw).min(bx + bw) - ax.max(bx);
            let overlap_y = (ay + ah).min(by + bh) - ay.max(by);
            let msg = format!(
                "rest-overlap: visible webviews '{la}' and '{lb}' intersected \
                 ({overlap_x:.0}x{overlap_y:.0} px) — wry#175 desync. {}",
                if is_panel_preview {
                    "Re-asserting both rects from DividerState."
                } else {
                    "Browser-panel↔preview desync — self-heal is left to the single-writer apply_layout."
                }
            );
            log::error!("{msg}");
            crate::sentry_integration::capture_constant(if is_panel_preview {
                "rest-overlap: the editor panel and the preview intersected"
            } else {
                "rest-overlap: two visible webviews intersected"
            });
            if is_panel_preview {
                self_heal_rest_geometry(app, tiled_x, tiled_width, h);
            }
            return;
        }
    }
}

/// Self-heal the at-rest tiled geometry to the SAME boundary the caller just
/// tiled the preview to (`x`): the action-panel's right edge AND the preview's
/// left edge both become `x`, flush by construction. Writes native bounds
/// directly (NOT via `apply_preview_placement`, which would re-enter the
/// fence). Re-asserting BOTH rects — not just the preview — is load-bearing:
/// the desync can leave the PANEL the wrong width, which a preview-only
/// re-write cannot fix. Uses the caller's already-computed geometry (no
/// re-plan), so a concurrent state mutation cannot turn this into a silent
/// no-op. If DividerState.position raced ahead of the frames that tripped the
/// fence, the panel is briefly re-sized to `x` until the next morph tick — a
/// bounded, cosmetic correction.
///
/// EDITOR-OCCUPANT ONLY: this writes the action-panel at its full-height rect
/// (y=0). It must NOT be called while a browser-panel owns the slot — that
/// occupant sits below the titlebar and is a different webview. The fence's
/// `is_panel_preview` gate (action-panel↔preview pair only) enforces this at the
/// call site; the assert restates the invariant here so a future fence change
/// that loosens that gate fails loudly instead of healing the wrong frame.
#[cfg(debug_assertions)]
fn self_heal_rest_geometry(app: &tauri::AppHandle, x: f64, width: f64, h: f64) {
    debug_assert!(
        !crate::plugins::runtime::browser::panel_open(app),
        "self_heal_rest_geometry is action-panel-only; a browser-panel owns the slot"
    );
    if let Some(panel) = app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL) {
        let _ = crate::platform::set_child_webview_bounds(&panel, logical_rect(0.0, 0.0, x, h));
    }
    if let Some(preview) = app.get_webview("preview") {
        let _ = crate::platform::set_child_webview_bounds(&preview, logical_rect(x, 0.0, width, h));
    }
}

/// True only when two rects share more than 1px of area on BOTH axes. The 1px
/// slack absorbs physical-pixel rounding of complementary logical rects (a
/// seam-side kiss); 2 physical px (= 1 logical pt at 2x) IS a real violation.
/// Pure — unit-tested below.
#[cfg(any(debug_assertions, test))]
fn rects_overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    let (ax, ay, aw, ah) = a;
    let (bx, by, bw, bh) = b;
    let overlap_x = (ax + aw).min(bx + bw) - ax.max(bx);
    let overlap_y = (ay + ah).min(by + bh) - ay.max(by);
    overlap_x > 1.0 && overlap_y > 1.0
}

#[cfg(test)]
mod tests {
    use super::rects_overlap;

    #[test]
    fn complementary_tiled_rects_are_flush_not_overlapping() {
        // panel [0,0,500,1000] and preview tiled [500,0,900,1000] → flush.
        assert!(!rects_overlap(
            (0.0, 0.0, 500.0, 1000.0),
            (500.0, 0.0, 900.0, 1000.0)
        ));
    }

    #[test]
    fn panel_wider_than_tile_is_an_overlap() {
        // panel grew to 660 while preview tiled at 500 → 160px overlap.
        assert!(rects_overlap(
            (0.0, 0.0, 660.0, 1000.0),
            (500.0, 0.0, 900.0, 1000.0)
        ));
    }

    #[test]
    fn one_pixel_seam_kiss_is_not_an_overlap() {
        // a 1px physical-rounding kiss must not trip the fence.
        assert!(!rects_overlap(
            (0.0, 0.0, 501.0, 1000.0),
            (500.0, 0.0, 900.0, 1000.0)
        ));
    }

    #[test]
    fn retina_two_physical_px_is_an_overlap() {
        // frames are PHYSICAL px; 2px (= 1 logical pt at 2x scale) of overlap
        // is a real violation and must be caught (> 1.0 threshold).
        assert!(rects_overlap(
            (0.0, 0.0, 502.0, 1000.0),
            (500.0, 0.0, 900.0, 1000.0)
        ));
    }
}

/// Bridge observability for the e2e harness (`e2e_panel action:"tiling"`):
/// the planned placement + the actual frames, JSON-ish, debug builds only.
#[cfg(debug_assertions)]
pub fn tiling_report(app: &tauri::AppHandle) -> String {
    // "planned" reports the PREVIEW PLACEMENT (the e2e contract), not the whole
    // PanelGeometry struct — plan() now returns the unified geometry.
    let planned = plan(app)
        .map(|(g, _, _)| format!("{:?}", g.preview))
        .unwrap_or_else(|| "unplannable".into());
    let mut frames = Vec::new();
    for label in ["preview", "action-panel", "browser-panel"] {
        if let Some(webview) = app.get_webview(label) {
            if let Some((pos, size)) = crate::platform::child_webview_frame(&webview) {
                frames.push(format!(
                    "{{\"label\":\"{label}\",\"x\":{},\"y\":{},\"w\":{},\"h\":{}}}",
                    pos.x, pos.y, size.width, size.height
                ));
            }
        }
    }
    format!(
        "{{\"planned\":\"{planned}\",\"frames\":[{}]}}",
        frames.join(",")
    )
}
