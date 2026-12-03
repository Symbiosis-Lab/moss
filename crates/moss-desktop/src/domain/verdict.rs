//! The shared outcome vocabulary both domain-check engines fold their probes
//! into: `setup/` (a domain bought through moss) and `connect/` (a domain the
//! user already owned). They keep their own probe machinery — this module
//! does not merge them — but a probe of either kind ends in one of exactly
//! three outcomes, and only one of them may ever change a recorded verdict.
//!
//! ## The three outcomes
//!
//! - **Confirmed** — the network answered, and the answer is right.
//! - **Contradicted** — the network answered, and the answer is wrong: a
//!   record points somewhere else, or a resolver disagrees with the rest.
//! - **Inconclusive** — nothing was learned: a timeout, an unreachable
//!   resolver, offline. This is `net_diagnosis::ProbeStatus::Unknown` and the
//!   setup engine's `is_network_error` said in one word each engine already
//!   half-had; naming it once is the point of this module.
//!
//! A recorded verdict is evidence-gated: only `Contradicted` may overturn a
//! good one, and only after it repeats (see [`contradiction_confirmed`]).
//! `Inconclusive` is not a weaker kind of bad news — it is not news at all.

/// One probe's outcome, folded to the three states a persisted verdict cares
/// about. `Copy` because callers pass it around unretained: this is a verdict
/// on a single reading, not something with its own state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeVerdict {
    /// The network answered, and the answer is right.
    Confirmed,
    /// The network answered, and the answer is wrong.
    Contradicted,
    /// Nothing was learned. Not evidence, in either direction.
    Inconclusive,
}

/// A contradiction must repeat, at least this many seconds apart, before it
/// overturns a good verdict. One bad reading is a blip; a second one this far
/// from the first rules out the same blip being counted twice.
pub const CONTRADICTION_CONFIRM_GAP_SECS: i64 = 60;

/// Does a fresh contradiction, arriving `now`, confirm a pending one first
/// seen at `pending_since`? `None` means no contradiction is pending yet —
/// this one is the first, so it does not confirm anything on its own; the
/// caller records it as pending and waits for a second.
///
/// Pure: no clock reads, no I/O. The caller supplies `now` so this is testable
/// without waiting sixty real seconds.
pub fn contradiction_confirmed(pending_since: Option<i64>, now: i64) -> bool {
    match pending_since {
        Some(t) => now.saturating_sub(t) >= CONTRADICTION_CONFIRM_GAP_SECS,
        None => false,
    }
}

/// Fold a head-count of resolvers into a verdict.
///
/// `agree` and `disagree` count only resolvers that actually answered —
/// silently, one that could not be reached casts no vote either way, which is
/// what keeps "one resolver was down" from ever reading as "the answer is
/// wrong." A contradiction requires a real majority of the resolvers that DID
/// answer to disagree; a tie is not a majority, so it reads as confirmed
/// rather than as a coin flip toward "wrong."
pub fn resolver_consensus(agree: usize, disagree: usize) -> ProbeVerdict {
    if agree == 0 && disagree == 0 {
        return ProbeVerdict::Inconclusive;
    }
    if disagree > agree {
        return ProbeVerdict::Contradicted;
    }
    ProbeVerdict::Confirmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolver_consensus_ignores_a_single_dissenter_among_four() {
        // Three of four resolvers agree; the fourth disagreeing is not a
        // majority, so this reads as confirmed, not contradicted.
        assert_eq!(resolver_consensus(3, 1), ProbeVerdict::Confirmed);
    }

    #[test]
    fn resolver_consensus_needs_a_real_majority_not_a_tie() {
        assert_eq!(resolver_consensus(2, 2), ProbeVerdict::Confirmed);
    }

    #[test]
    fn resolver_consensus_contradicts_on_majority_disagreement() {
        assert_eq!(resolver_consensus(1, 3), ProbeVerdict::Contradicted);
        assert_eq!(resolver_consensus(0, 4), ProbeVerdict::Contradicted);
    }

    #[test]
    fn resolver_consensus_is_inconclusive_when_nobody_answered() {
        assert_eq!(resolver_consensus(0, 0), ProbeVerdict::Inconclusive);
    }

    #[test]
    fn a_contradiction_with_no_prior_sighting_does_not_confirm() {
        assert!(!contradiction_confirmed(None, 1_000));
    }

    #[test]
    fn a_repeat_inside_the_gap_does_not_confirm() {
        assert!(!contradiction_confirmed(Some(1_000), 1_059));
    }

    #[test]
    fn a_repeat_at_or_past_the_gap_confirms() {
        assert!(contradiction_confirmed(Some(1_000), 1_060));
        assert!(contradiction_confirmed(Some(1_000), 2_000));
    }
}
