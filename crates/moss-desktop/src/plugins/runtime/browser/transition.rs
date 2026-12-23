//! The drop over the panel's own page while moss closes the panel or hands it
//! to the next channel: the page stays, the drying drop is drawn over it, and
//! at the dot the caller slides the panel shut or opens the next page in place.
//! The one owner of that transition's drawing and clock; the drawing is
//! `apps/desktop/app/shared/panel-drop-page.ts`, bundled into `panel_drop.js`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::Manager;

use super::{hold, BROWSER_PANEL_LABEL};

const DROP_SCRIPT: &str = include_str!("panel_drop.js");

/// From the drop drawn to the dot. The page dries the drop on its own frame
/// clock, so a page busy with its own work can still be short of the dot when
/// this runs out; the panel goes on time regardless.
pub(crate) const DOT_MS: u64 = 2700;

/// What the drop says. The words are already in the person's language; `{n}`
/// in them counts down the seconds left. Its colours come from the page.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct DropLook {
    #[serde(default)]
    pub words: Option<String>,
    #[serde(default)]
    pub said: Option<String>,
}

/// The drop now drawn: over which panel, what it says and when it reaches the
/// dot, so a page that commits in that panel meanwhile gets it drawn again.
struct Drop {
    panel: u64,
    look: DropLook,
    started: Instant,
}

static DROP: Mutex<Option<Drop>> = Mutex::new(None);

fn script(look: &DropLook, elapsed: Duration) -> String {
    let mut options = serde_json::to_value(look).unwrap_or_default();
    options["ms"] = DOT_MS.into();
    options["from"] = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX).into();
    format!("((__mossDrop)=>{{{DROP_SCRIPT}}})({options});")
}

/// Record the drop over `panel` and return its first drawing; `None` when that
/// panel is no longer the open one.
fn begin(panel: u64, look: &DropLook, now: Instant) -> Option<String> {
    if hold::open_panel_opener(panel).is_none() { return None; }
    *DROP.lock().unwrap_or_else(|e| e.into_inner()) = Some(Drop { panel, look: look.clone(), started: now });
    Some(script(look, Duration::ZERO))
}

/// The drawing for a page that just committed in `panel`, resumed with the time
/// it has left; `None` when no drop is running over that panel.
fn redraw(panel: u64, now: Instant) -> Option<String> {
    let drop = DROP.lock().unwrap_or_else(|e| e.into_inner());
    let drop = drop.as_ref().filter(|d| d.panel == panel)?;
    Some(script(&drop.look, now.saturating_duration_since(drop.started)))
}

/// At the dot: forget the drop, so a hand-over's next page is not covered, and
/// answer whether `panel` is still open. A page that forwarded itself during
/// the drop is still this panel's to close.
fn end(panel: u64, started: Instant) -> bool {
    let mut drop = DROP.lock().unwrap_or_else(|e| e.into_inner());
    if drop.as_ref().is_some_and(|d| d.panel == panel && d.started == started) {
        *drop = None;
    }
    hold::open_panel_opener(panel).is_some()
}

/// Draw the drop over `panel`'s page and wait for the dot. True when `panel` is
/// still the open one then, so the caller may close it or hand it on; false
/// when it closed or another panel opened. The page is held: a next page
/// opened in place loads behind it, not a blank.
pub(crate) async fn shrink_drop(app: &tauri::AppHandle, panel: u64, look: &DropLook) -> bool {
    let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) else { return false };
    let started = Instant::now();
    let Some(first) = begin(panel, look, started) else { return false };
    super::with_panel_load(|s| s.hold());
    draw(&webview, &first);
    tokio::time::sleep(Duration::from_millis(DOT_MS)).await;
    end(panel, started)
}

/// Called at each native commit in `panel`: the new document gets the drop.
pub(super) fn redraw_on_commit(webview: &tauri::Webview, panel: u64) {
    if let Some(s) = redraw(panel, Instant::now()) {
        draw(webview, &s);
    }
}

fn draw(webview: &tauri::Webview, script: &str) {
    if let Err(e) = webview.eval(script) {
        log::warn!("[panel-drop] could not draw the drop: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::PANEL;

    #[test]
    fn the_script_hands_the_page_its_look_and_the_clock() {
        let look = DropLook { words: Some("Signed in · closing in {n}".into()), ..Default::default() };
        let s = script(&look, Duration::from_millis(900));
        assert!(s.starts_with("((__mossDrop)=>{"), "{}", &s[..40]);
        assert!(s.ends_with(r#"({"from":900,"ms":2700,"said":null,"words":"Signed in · closing in {n}"});"#), "{}", &s[s.len() - 120..]);
        assert!(DROP_SCRIPT.contains("__mossDrop"), "the bundle reads its options");
    }

    #[test]
    fn a_page_that_forwards_itself_during_the_drop_is_redrawn_and_still_closes() {
        let _record = hold::RECORD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let panel = 41;
        {
            let mut record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
            record.open(Some("https://example.org/signed-in".into()), None, None);
            record.identity.instance = panel;
        }
        let look = DropLook::default();
        let t0 = Instant::now();
        assert!(begin(panel, &look, t0).is_some_and(|s| s.contains(r#""from":0"#)));

        assert!(PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.commit(panel, "https://example.org/home"));
        let resumed = redraw(panel, t0 + Duration::from_millis(1000)).expect("the forwarded page gets the drop");
        assert!(resumed.contains(r#""from":1000"#), "resumed with the time it has left");
        assert!(redraw(panel + 1, t0).is_none(), "another panel's page gets no drop");

        assert!(end(panel, t0), "a commit during the hold resolves true");
        assert!(redraw(panel, t0).is_none(), "after the dot a hand-over's next page is not covered");

        let t1 = Instant::now();
        assert!(begin(panel, &look, t1).is_some());
        PANEL.lock().unwrap_or_else(|e| e.into_inner()).close();
        assert!(!end(panel, t1), "a panel closed during the drop is not the caller's");
        assert!(begin(panel, &look, t1).is_none(), "no drop over a closed panel");
    }
}
