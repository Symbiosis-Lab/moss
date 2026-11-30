//! What a switch of provider did with a part's records, in one line each.
//!
//! The provider that took the records says what it holds; the folder says what
//! stays only in it, counted without pulling anything first.

use std::path::Path;

use serde::Serialize;

use super::read_back::{kept, Part};
use crate::seta::newsletter::Carry;

/// The report of one part: the line for what the new provider holds, and the
/// line for what stays in the folder. Either is absent when there is nothing to say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SwapReport {
    pub carried: Option<String>,
    pub kept: Option<String>,
}

impl SwapReport {
    /// The lines that exist, one each.
    pub fn lines(&self) -> String {
        [&self.carried, &self.kept].into_iter().flatten().map(|l| format!("{l}\n")).collect()
    }
}

/// `provider` is the new provider's name as its manifest gives it. `carry` is
/// the newsletter service's counts; the other parts carry nothing.
pub fn swap_report(part: Part, provider: &str, carry: Option<Carry>, folder: &Path) -> SwapReport {
    let carried = match (part, carry) {
        (Part::Newsletter, Some(Carry { held: Some(held), going: Some(going), failed: Some(failed) })) if held + going + failed > 0 => {
            let more = if failed > 0 { format!("; {failed} could not be added") } else { String::new() };
            Some(format!("{provider} has {going} of {} subscribers{more}", held + going + failed))
        }
        _ => None,
    };
    let kept = kept_noun(part).and_then(|(one, many)| {
        let held = kept(folder, part);
        (held > 0).then(|| {
            let (noun, verb) = if held == 1 { (one, "stays") } else { (many, "stay") };
            let after = if part == Part::Analytics { format!("; {provider} counts from today") } else { String::new() };
            format!("Your {} {noun} {verb} in your folder{after}.", grouped(held))
        })
    });
    SwapReport { carried, kept }
}

/// What a part's records are called, once and many; the newsletter keeps none in the folder.
fn kept_noun(part: Part) -> Option<(&'static str, &'static str)> {
    match part {
        Part::Analytics => Some(("past visit", "past visits")),
        Part::Bookings => Some(("booking", "bookings")),
        Part::Comments => Some(("comment", "comments")),
        Part::Forms => Some(("form entry", "form entries")),
        Part::Newsletter => None,
    }
}

/// 2310 as "2,310".
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(file: &str, lines: &[&str]) -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
        tmp
    }

    #[test]
    fn the_newsletter_line_says_how_many_the_service_has_of_all() {
        let tmp = tempfile::TempDir::new().unwrap();
        let carry = Some(Carry { held: Some(2), going: Some(400), failed: Some(0) });
        let report = swap_report(Part::Newsletter, "SendGrid", carry, tmp.path());
        assert_eq!(report.carried.as_deref(), Some("SendGrid has 400 of 402 subscribers"));
        assert_eq!(report.kept, None);
    }

    #[test]
    fn failed_readers_are_named_only_when_there_are_some() {
        let tmp = tempfile::TempDir::new().unwrap();
        let carry = Some(Carry { held: Some(0), going: Some(400), failed: Some(12) });
        let report = swap_report(Part::Newsletter, "SendGrid", carry, tmp.path());
        assert_eq!(report.carried.as_deref(), Some("SendGrid has 400 of 412 subscribers; 12 could not be added"));
    }

    #[test]
    fn counts_that_are_absent_print_no_carry_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert_eq!(swap_report(Part::Newsletter, "SendGrid", Some(Carry::default()), tmp.path()).carried, None);
        assert_eq!(swap_report(Part::Newsletter, "SendGrid", None, tmp.path()).carried, None);
    }

    #[test]
    fn analytics_keeps_page_views_and_not_engage_records() {
        let tmp = folder_with(
            ".moss/data/events.jsonl",
            &[r#"{"id":1}"#, r#"{"id":2,"kind":"engage"}"#, r#"{"id":3}"#, r#"{"id":4,"kind":"engage"}"#, r#"{"id":5}"#, r#"{"id":6}"#, r#"{"id":7}"#],
        );
        assert_eq!(kept(tmp.path(), Part::Analytics), 5);
        let line = swap_report(Part::Analytics, "GoatCounter", None, tmp.path()).kept;
        assert_eq!(line.as_deref(), Some("Your 5 past visits stay in your folder; GoatCounter counts from today."));
    }

    #[test]
    fn bookings_keep_one_per_id() {
        let tmp = folder_with(
            ".moss/data/booking/bookings.jsonl",
            &[r#"{"changeSeq":1,"id":"a"}"#, r#"{"changeSeq":2,"id":"a"}"#, r#"{"changeSeq":3,"id":"b"}"#, r#"{"changeSeq":4,"id":"b"}"#, r#"{"changeSeq":5,"id":"a"}"#],
        );
        assert_eq!(kept(tmp.path(), Part::Bookings), 2);
    }

    #[test]
    fn comments_and_form_entries_keep_one_per_line() {
        let tmp = folder_with(".moss/data/comments/comment.jsonl", &[r#"{"id":1}"#, r#"{"id":2}"#, r#"{"id":3}"#]);
        assert_eq!(kept(tmp.path(), Part::Comments), 3);
        let forms = folder_with(".moss/data/forms/entries.jsonl", &[r#"{"seq":1}"#, r#"{"seq":2}"#]);
        assert_eq!(kept(forms.path(), Part::Forms), 2);
    }

    #[test]
    fn thousands_are_grouped() {
        assert_eq!([7, 999, 1000, 2310, 1234567].map(grouped), ["7", "999", "1,000", "2,310", "1,234,567"]);
    }
}
