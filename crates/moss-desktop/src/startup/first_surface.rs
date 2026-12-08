//! Cold-start "first surface" flash-suppression.
//!
//! On launch the speculative launcher-dispatch (a timer in `lib.rs setup`) can
//! show the launcher before a CONCRETE folder intent (right-click->Preview Website via
//! NSServices, `moss://` deep link, single-instance `moss preview <folder>`,
//! update-restore) has arrived. Concrete intents `claim()` the moment they begin;
//! the launcher dispatch, after a short grace, only proceeds if still unclaimed --
//! suppressing the launcher FLASH. NOTE: late intents (after the launcher shows)
//! are handled correctly regardless of this flag — the open mounts the preview
//! and hides the launcher window; this only avoids the visual flash.
//! The flag is process-global and never reset in production (moss is
//! tray-resident; the cold-start dispatch runs once per process), so there is no
//! second-launch hazard.

use std::sync::atomic::{AtomicBool, Ordering};

static CLAIMED: AtomicBool = AtomicBool::new(false);

/// Claim the first surface for a concrete folder intent. Returns true if THIS
/// caller won the claim (was previously unclaimed). Idempotent, race-free.
pub fn claim() -> bool {
    CLAIMED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

/// Whether a concrete intent has already claimed the first surface.
pub fn is_claimed() -> bool {
    CLAIMED.load(Ordering::Acquire)
}

#[cfg(test)]
pub fn reset_for_test() {
    CLAIMED.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_claim_wins_subsequent_lose() {
        reset_for_test();
        assert!(!is_claimed());
        assert!(claim(), "first claim wins");
        assert!(is_claimed());
        assert!(!claim(), "second claim loses");
    }
}
