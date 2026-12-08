//! Turning the plugin's per-chunk download callbacks into the progress the
//! toast draws.
//!
//! Split from `updater.rs` because it is a self-contained rate-limiting
//! decision with one caller.

/// How far the download must advance between progress events when the server
/// declared no total: 512 KB, roughly 75 events across a 38 MB installer.
const PROGRESS_BYTE_STEP: u64 = 512 * 1024;

/// Percent complete, or `None` when the server declared no usable total.
pub(super) fn percent_of(downloaded: u64, content_length: Option<u64>) -> Option<u64> {
    let total = content_length?;
    if total == 0 {
        return None;
    }
    Some(downloaded.saturating_mul(100) / total)
}

/// Decides which of the download's per-chunk callbacks become IPC events.
///
/// The plugin's on-chunk callback fires per network chunk — thousands of times
/// for a 38 MB installer — and every event is broadcast to every webview. One
/// event each would flood the bridge to redraw a bar with at most 100 distinct
/// states.
///
/// Two rules, because a percentage is not always available: with a
/// `Content-Length` we emit once per whole percent; without one — chunked
/// transfer, or a proxy that stripped the header, which is exactly the
/// intercepted-connection case this path exists for — there is no percent to
/// change, so we fall back to once per [`PROGRESS_BYTE_STEP`]. The first chunk
/// always emits, so the toast shows movement immediately.
#[derive(Default)]
pub struct ProgressThrottle {
    last_percent: Option<u64>,
    last_emitted_at: Option<u64>,
}

impl ProgressThrottle {
    pub fn should_emit(&mut self, downloaded: u64, content_length: Option<u64>) -> bool {
        let percent = percent_of(downloaded, content_length);
        let due = match (percent, self.last_emitted_at) {
            (_, None) => true,
            (Some(_), _) => percent != self.last_percent,
            (None, Some(at)) => downloaded.saturating_sub(at) >= PROGRESS_BYTE_STEP,
        };
        if due {
            self.last_percent = percent;
            self.last_emitted_at = Some(downloaded);
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_of_is_none_without_a_usable_total() {
        // No Content-Length at all, and the degenerate zero-length header: both
        // mean "no percentage", never a divide-by-zero or a fake 0%.
        assert_eq!(percent_of(1_000, None), None);
        assert_eq!(percent_of(0, Some(0)), None);
    }

    #[test]
    fn percent_of_covers_the_boundaries() {
        assert_eq!(percent_of(0, Some(100)), Some(0));
        assert_eq!(percent_of(50, Some(100)), Some(50));
        assert_eq!(percent_of(100, Some(100)), Some(100));
        // Truncating division: 99.9% is 99, never a premature 100.
        assert_eq!(percent_of(999, Some(1000)), Some(99));
        // A byte count far past anything real must not overflow the `* 100`.
        assert_eq!(percent_of(1u64 << 50, Some(1u64 << 49)), Some(200));
    }

    #[test]
    fn throttle_emits_once_per_whole_percent_when_a_total_is_known() {
        let mut t = ProgressThrottle::default();
        let total = Some(1_000u64);
        assert!(t.should_emit(1, total), "first chunk always shows movement");
        assert!(!t.should_emit(2, total), "still 0%");
        assert!(t.should_emit(10, total), "crossed into 1%");
        assert!(!t.should_emit(19, total), "still 1%");
        assert!(t.should_emit(20, total));
    }

    /// The no-Content-Length case (chunked, or a proxy that stripped the
    /// header): there is no percent to change, so without a byte fallback every
    /// single chunk became an IPC event broadcast to every webview.
    #[test]
    fn throttle_falls_back_to_byte_steps_without_a_content_length() {
        let mut t = ProgressThrottle::default();
        assert!(t.should_emit(16 * 1024, None), "first chunk emits");
        assert!(!t.should_emit(32 * 1024, None));
        assert!(!t.should_emit(16 * 1024 + PROGRESS_BYTE_STEP - 1, None));
        assert!(t.should_emit(16 * 1024 + PROGRESS_BYTE_STEP, None));
        assert!(!t.should_emit(16 * 1024 + PROGRESS_BYTE_STEP + 1, None));
    }
}
