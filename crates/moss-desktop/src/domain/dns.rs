//! Compares the records a site needs with what DNS answered.

use crate::plugins::types::DnsRecord;
use serde::{Deserialize, Serialize};
use specta::Type;

/// One expected record, and what the world says about it.
///
/// This is the comparator's per-record answer, and it is why the comparator
/// returns a list rather than a bool: `Mismatched.actual` is the sentence the
/// ledger's active step prints — "resolves to 203.0.113.9, expected
/// 45.76.13.224". A bare `false` cannot say that, and saying it is the whole
/// point of showing the user a ledger instead of a spinner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RecordVerdict {
    /// The record is present, exactly as expected.
    Found { expected: DnsRecord },
    /// Nothing answers at this name and type — or what does answer is
    /// already accounted for by a sibling expected record, so this one is
    /// simply not added yet (four GitHub Pages A records, two pasted).
    Missing { expected: DnsRecord },
    /// Something else answers here. `actual` holds the values that no
    /// expected record claims, which is what makes "points somewhere else"
    /// distinguishable from "not pasted yet".
    Mismatched {
        expected: DnsRecord,
        actual: Vec<String>,
    },
    /// The resolver could not be asked at all — a transport failure, not an
    /// answer. Distinct from `Missing`: nothing said "no such record" here,
    /// nothing said anything. Never produced by [`records_satisfied_by`]
    /// itself (which only ever sees what actually answered); a caller that
    /// tracked which slots it could not even reach overlays this onto what
    /// would otherwise read as `Missing`.
    Inconclusive { expected: DnsRecord },
}

impl RecordVerdict {
    /// The expected record this verdict is about.
    pub fn expected(&self) -> &DnsRecord {
        match self {
            RecordVerdict::Found { expected }
            | RecordVerdict::Missing { expected }
            | RecordVerdict::Mismatched { expected, .. }
            | RecordVerdict::Inconclusive { expected } => expected,
        }
    }

    /// Whether the world already satisfies this record.
    pub fn is_found(&self) -> bool {
        matches!(self, RecordVerdict::Found { .. })
    }
}

/// Two values name the same DNS answer.
///
/// Case-insensitive (RFC 4343) and trailing-dot-insensitive, because a zone
/// file writes `user.github.io.` for what a plugin calls `user.github.io`.
fn same_value(a: &str, b: &str) -> bool {
    a.trim_end_matches('.')
        .eq_ignore_ascii_case(b.trim_end_matches('.'))
}

/// Two records sit at the same place in the zone (same type, same name).
fn same_slot(a: &DnsRecord, b: &DnsRecord) -> bool {
    a.record_type.eq_ignore_ascii_case(&b.record_type)
        && a.name.trim_end_matches('.').eq_ignore_ascii_case(b.name.trim_end_matches('.'))
}

/// Compare what moss asked for against what the world actually answers.
///
/// Extra records in `observed` are ignored — a user's MX, SPF and everything
/// else in their zone is none of moss's business. The check is containment,
/// not equality.
///
/// A record is `Mismatched` only when something answers in its slot that no
/// expected record claims. That distinction is what keeps a half-pasted set of
/// four GitHub Pages A records reading as "2 of 4 added" rather than as "your
/// domain points somewhere else".
pub fn records_satisfied_by(expected: &[DnsRecord], observed: &[DnsRecord]) -> Vec<RecordVerdict> {
    expected
        .iter()
        .map(|exp| {
            if observed.iter().any(|obs| same_slot(obs, exp) && same_value(&obs.value, &exp.value)) {
                return RecordVerdict::Found { expected: exp.clone() };
            }

            // Values answering in this slot that no expected record accounts
            // for. If every answer here is one moss asked for, the user is
            // mid-transcription rather than pointed elsewhere.
            let unclaimed: Vec<String> = observed
                .iter()
                .filter(|obs| same_slot(obs, exp))
                .filter(|obs| {
                    !expected
                        .iter()
                        .any(|e| same_slot(e, obs) && same_value(&e.value, &obs.value))
                })
                .map(|obs| obs.value.clone())
                .collect();

            if unclaimed.is_empty() {
                RecordVerdict::Missing { expected: exp.clone() }
            } else {
                RecordVerdict::Mismatched { expected: exp.clone(), actual: unclaimed }
            }
        })
        .collect()
}

/// Overlay "could not check" onto the `Missing` verdicts that correspond to a
/// slot no resolver could even be asked about — a transport failure, not an
/// answer. `records_satisfied_by` only ever sees what actually answered, so it
/// cannot make this distinction itself; the caller (the one that ran the
/// lookups) hands back which `(name, record_type)` slots it never got a
/// response from, and this is where that fact rejoins the comparator's output.
///
/// A resolver that is merely UNREACHABLE must never read as "the record is
/// missing" — that is the exact bug this overlay exists to close. `Found` and
/// `Mismatched` verdicts are untouched: both came from an answer, so there is
/// nothing to demote.
///
/// Matching mirrors [`same_slot`] (case-insensitive type, trailing-dot- and
/// case-insensitive name) so a slot named here is the same slot the
/// comparator itself would call identical.
pub fn mark_unreachable(
    verdicts: Vec<RecordVerdict>,
    unreachable_slots: &[(String, String)],
) -> Vec<RecordVerdict> {
    verdicts
        .into_iter()
        .map(|v| match v {
            RecordVerdict::Missing { expected } if is_unreachable_slot(&expected, unreachable_slots) => {
                RecordVerdict::Inconclusive { expected }
            }
            other => other,
        })
        .collect()
}

fn is_unreachable_slot(expected: &DnsRecord, unreachable_slots: &[(String, String)]) -> bool {
    unreachable_slots.iter().any(|(name, record_type)| {
        expected.record_type.eq_ignore_ascii_case(record_type)
            && expected
                .name
                .trim_end_matches('.')
                .eq_ignore_ascii_case(name.trim_end_matches('.'))
    })
}

#[cfg(test)]
#[path = "dns_tests.rs"]
mod tests;
