//! The half of the publish lease that is not in this process.
//!
//! `Supervisor::publish_lease_until` is a number the pure policy folds over,
//! and for as long as it was ALSO the only place a lease was recorded, a
//! `moss deploy` in a terminal had nowhere to write one — so an open moss
//! window could take its recovery turn in the middle of somebody else's
//! upload. The lease is a file now
//! ([`moss_build::deploy::stack_activity`]), and this module is the only
//! thing that knows it: it writes one when a publish starts here, and reads
//! one written elsewhere back into the field at the impure boundary.
//!
//! Keeping that knowledge here is what lets [`super::Supervisor::observe`]
//! stay a pure function of one number and a clock — every policy test still
//! drives the field directly and none of them needs a filesystem.

use moss_build::deploy::stack_activity::StackActivity;

use super::{wall_secs, with_supervisor, PUBLISH_LEASE};

/// The machine's record. `None` when the home directory cannot be resolved,
/// which is the same answer as "no stack has ever been staged here": every
/// caller then behaves exactly as it did before a lease existed at all.
fn activity() -> Option<StackActivity> {
    StackActivity::machine().ok()
}

/// A publish is starting HERE. Recorded in both clocks: the supervisor's own,
/// and the machine's, so a moss in another process does not restart the stack
/// out from under these bytes.
pub(super) fn note_publish_now(now: u64) {
    with_supervisor(|s| s.note_publish(now));
    if let Some(a) = activity() {
        a.note_publish(wall_secs(), PUBLISH_LEASE);
    }
}

/// Is a publish lease standing on this machine right now — anyone's?
pub(super) fn lease_active() -> bool {
    activity().is_some_and(|a| a.publish_lease_until() > wall_secs())
}

/// Fold a lease written by ANOTHER PROCESS into this one's field.
pub(super) fn adopt(now: u64) {
    let Some(activity) = activity() else { return };
    let Some(until) = in_local_clock(activity.publish_lease_until(), wall_secs(), now) else {
        return;
    };
    with_supervisor(|s| s.extend_publish_lease(until));
}

/// The clock conversion, alone and pure. `super::now_secs` is
/// monotonic-since-launch, so it means nothing to another process; the file is
/// unix seconds, which means nothing to `observe`. However much wall time a
/// lease has left is how much monotonic time it has left. `None` for one that
/// has already run out — a file left by a publish that died last week must
/// extend nothing, or it would suppress recovery on every tick forever.
pub(super) fn in_local_clock(until_wall: u64, now_wall: u64, now: u64) -> Option<u64> {
    let remaining = until_wall.saturating_sub(now_wall);
    (remaining > 0).then(|| now + remaining)
}
