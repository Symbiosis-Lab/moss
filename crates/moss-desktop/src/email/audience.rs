// Who a send goes to. Two questions, both answered here: which audience the
// configured send mode targets (`resolve_audience`, pure), and which audiences
// the site HAS (`site_audiences`, reads the build's artifact).
//
// The two types are intentionally separate:
//   - `EmailSendMode` is config shape (TOML round-trip, UI binding).
//   - `Audience` is request shape (Buttondown send target).
// Keeping the resolver isolated means changes to one shape do not ripple
// into the other.

use crate::domain::config::EmailSendMode;
use crate::domain::seta::client::SetaError;
use crate::email::types::{Audience, Exclusion};
use crate::build::features::email::EmailAudience;

/// Map the stored send-mode config to the audience targeted by the next
/// article send.
pub fn resolve_audience(mode: &EmailSendMode) -> Audience {
    match mode {
        EmailSendMode::All => Audience::All,
        EmailSendMode::Scope { value } => Audience::Scope(value.clone()),
        EmailSendMode::Test { address } => Audience::Test(address.clone()),
    }
}

/// The audience as it goes on the wire: `Except { base, addresses }` when
/// there is anyone to leave out of an `All` / `Scope` send, otherwise `base`
/// unchanged. Send-id derivation and the in-flight check keep using `base`.
pub fn wire_audience(base: &Audience, left_out: &[String]) -> Audience {
    match base {
        Audience::All | Audience::Scope(_) if !left_out.is_empty() => {
            Audience::Except(Exclusion { base: Box::new(base.clone()), addresses: left_out.to_vec() })
        }
        _ => base.clone(),
    }
}

/// Whether a letter goes to imported readers. They belong to the root section, and the server
/// matches a section exactly.
pub fn reaches_imported(sent: &Audience) -> bool {
    match sent {
        Audience::All => true,
        Audience::Scope(section) => section.is_empty(),
        Audience::Except(most) => reaches_imported(&most.base),
        Audience::Test(_) => false,
    }
}

fn retry_hint(sent: &Audience) -> &'static str {
    // A broadcast retry reuses the in-flight send id, and the server skips
    // the readers that attempt already reached.
    if matches!(sent, Audience::Test(_)) {
        "Try again in a few minutes."
    } else {
        "Try again in a few minutes; no one it already reached will get it twice."
    }
}

pub fn not_accepted(sent: &Audience) -> String {
    format!("The email service didn't accept the send. {}", retry_hint(sent))
}

/// The composer error for a failed send.
///
/// A 400 on an `except` audience means an older server does not know the
/// kind and sent nothing; it is never retried with the base audience.
/// `dispatch_failed` means the email service refused the send after the
/// server tried. A 5xx without a message of ours is a page some proxy served
/// in moss's place (Cloudflare's, when it gets no answer), which the user
/// must never see as markup.
pub fn send_error(e: SetaError, sent: &Audience) -> String {
    let retry = retry_hint(sent);
    match (&e, sent) {
        (SetaError::Api { status: 400, .. }, Audience::Except(_)) => {
            "Leaving people out isn't available on the server yet. Tick everyone back in to send.".to_string()
        }
        (SetaError::Api { message, .. }, _) if message == "dispatch_failed" => {
            not_accepted(sent)
        }
        (SetaError::Api { status, message }, _)
            if *status >= 500 && (message.is_empty() || message.trim_start().starts_with('<')) =>
        {
            format!("moss's server didn't answer (HTTP {status}). {retry}")
        }
        // A refused send comes with a sentence for the author; other 409s are bare codes.
        (SetaError::Api { status: 409, message }, _) if message.contains(' ') => message.clone(),
        _ => e.to_string(),
    }
}

/// The audiences a creator can target / add subscribers to: the site's
/// default/root audience (scope `""`) plus each named language section.
///
/// The named sections are the SAME ones the build derives — read from the
/// build-persisted `.moss/build.nosync/site-languages.json` so the email picker can
/// never disagree with how the build actually scopes pages. Each section is
/// `{scope, lang}`: the wire scope is the top-level folder, `lang` its code for
/// labeling. The site's primary language is the root entry; nothing consults
/// `[site] lang`, which records only what the author typed and
/// is normally absent. Single-language sites return just the root (→ no
/// language picker).
///
/// If no build has run yet, falls back to a fresh derive via the same judge
/// over a lightweight page scan, with the root left UNLABELED rather than
/// guessing a language the build has not measured.
pub fn site_audiences(project_path: &str) -> Vec<EmailAudience> {
    crate::build::features::email::read_site_languages(std::path::Path::new(project_path))
        .unwrap_or_else(|| {
            // No build has run yet: same list, same judge, built by the same
            // function the build writes it with — `None` is what leaves the
            // root unlabeled.
            let pages = crate::email::page_loader::load_pages_for_email(project_path);
            crate::build::features::email::site_audience_list(None, &pages)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all() {
        assert!(matches!(resolve_audience(&EmailSendMode::All), Audience::All));
    }

    #[test]
    fn scope() {
        let a = resolve_audience(&EmailSendMode::Scope { value: "zh-hans".into() });
        match a {
            Audience::Scope(l) => assert_eq!(l, "zh-hans"),
            _ => panic!("expected Audience::Scope"),
        }
    }

    #[test]
    fn test_mode() {
        let a = resolve_audience(&EmailSendMode::Test { address: "me@x.com".into() });
        match a {
            Audience::Test(addr) => assert_eq!(addr, "me@x.com"),
            _ => panic!("expected Audience::Test"),
        }
    }

    #[test]
    fn a_broadcast_failure_says_a_retry_will_not_mail_anyone_twice() {
        let api = |status, message: &str| SetaError::Api { status, message: message.into() };
        assert_eq!(
            send_error(api(503, "dispatch_failed"), &Audience::All),
            "The email service didn't accept the send. Try again in a few minutes; no one it already reached will get it twice."
        );
        // Cloudflare's own 502, as opposed to the origin's, is a blank page.
        assert_eq!(
            send_error(api(502, ""), &Audience::Scope("en".into())),
            "moss's server didn't answer (HTTP 502). Try again in a few minutes; no one it already reached will get it twice."
        );
        assert_eq!(send_error(api(500, "write failed"), &Audience::All), "API error: 500 - write failed");
    }
}
