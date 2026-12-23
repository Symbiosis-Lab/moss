//! The Tauri half of the publish stall detector.
//!
//! The clock itself is `moss_build::infra::liveness`, next to the seta client
//! that bumps it. What stayed here is the one piece that
//! needs a `tauri::AppHandle`: the listener that turns build-progress events
//! into bumps.

pub(crate) use moss_build::infra::liveness::{
    bounded_by_stall, bump, bump_count, STALL_TIMEOUT,
};

/// `MossEvent` kinds that prove *build* work is alive.
///
/// A whitelist, not a blacklist: a beat emitted by the waiting itself would
/// make the wait self-certifying and unbounded.
const BUILD_LIVENESS_KINDS: &[&str] = &[
    "BackgroundProgress",
    "VideoConversionProgress",
    "BuildComplete",
    "AssetReady",
    "AssetsSettled",
    "PluginProgress",
];

/// Does this `MossEvent` JSON payload prove build progress? Pure, so the
/// whitelist is testable without a Tauri runtime.
pub(crate) fn is_build_liveness_event(payload: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(payload) else {
        return false;
    };
    value
        .get("kind")
        .and_then(|k| k.as_str())
        .is_some_and(|kind| BUILD_LIVENESS_KINDS.contains(&kind))
}

/// RAII: while alive, build-progress events on the typed bus bump the clock.
///
/// This is what makes the *pre-upload* waits (drain in-flight work, wait for a
/// watch rebuild to settle) stall-bounded rather than duration-bounded. Those
/// waits observe only a boolean ("is something running?"), which cannot tell a
/// 97 s rebuild from a wedged one; the build's own progress events can.
pub(crate) struct BuildLiveness {
    app: tauri::AppHandle,
    id: tauri::EventId,
}

impl BuildLiveness {
    pub(crate) fn attach(app: &tauri::AppHandle) -> Self {
        use tauri::Listener;
        let id = app.listen(crate::events::MOSS_EVENT_CHANNEL, |event| {
            if is_build_liveness_event(event.payload()) {
                bump();
            }
        });
        bump();
        Self { app: app.clone(), id }
    }
}

impl Drop for BuildLiveness {
    fn drop(&mut self) {
        use tauri::Listener;
        self.app.unlisten(self.id);
    }
}

/// Serializes every test that reads the process-global clock. The clock is one
/// counter for the whole process, so a test asserting "nothing bumped for N ms"
/// observes any concurrently-running test that bumps. Tests in `deploy_tests.rs`
/// that assert on staleness must take this too.
///
/// `moss_build::infra::liveness` declares its own twin of this static, and that
/// is not duplication to fold: a `#[cfg(test)]` item compiles only into its own
/// crate's test binary, so this one guards the app's tests and that one guards
/// moss-build's. They are never live in the same process. Deleting either
/// silently unguards that crate's staleness tests.
#[cfg(test)]
pub(crate) static CLOCK_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
