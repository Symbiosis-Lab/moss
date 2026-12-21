//! Shared PII/path scrubbing for outbound diagnostics (Send Logs + the crash
//! reporter). One definition of "what moss redacts".

use std::sync::OnceLock;
use regex::Regex;

/// Redact emails, card numbers, and the keys and tokens moss can meet: Stripe,
/// Resend, GitHub and nostr secret keys, bearer and nostr auth headers, JWTs,
/// and secret query or fragment parameters (a review page's `?token=`, OAuth's
/// `state=` and `#access_token=`). The no-bare-`\d{4}`
/// rule is preserved (ports/line numbers).
pub fn scrub_pii(s: &str) -> String {
    static SET: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let set = SET.get_or_init(|| {
        [
            (r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}", "<email>"),
            (r"\b\d{13,19}\b", "<card>"),
            (r"\b(sk|pk|rk)_(live|test)_[A-Za-z0-9]+", "<key>"),
            (r"\bpi_[A-Za-z0-9]+_secret_[A-Za-z0-9]+", "<pi_secret>"),
            (r"\b(re_[A-Za-z0-9_]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|nsec1[02-9ac-hj-np-z]{20,})", "<key>"),
            (r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}", "<jwt>"),
            (r"(?i)\b(bearer|nostr) [A-Za-z0-9._~+/=-]{16,}", "$1 <token>"),
            (r#"(?i)([?&#](?:token|key|secret|sig|signature|access_token|id_token|refresh_token|code|state)=)[^&\s"'#]+"#, "${1}<secret>"),
        ]
        .into_iter()
        .map(|(re, to)| (Regex::new(re).unwrap(), to))
        .collect()
    });
    set.iter().fold(s.to_string(), |s, (re, to)| re.replace_all(&s, *to).into_owned())
}

/// Replace the username segment of a user-home path with `<user>` (OS username
/// is personal data). macOS `/Users/<u>/`, Linux `/home/<u>/`, Windows
/// `X:\Users\<u>\`. Non-home absolute paths untouched.
pub fn scrub_paths(s: &str) -> String {
    static SET: OnceLock<(Regex, Regex)> = OnceLock::new();
    let (unix, win) = SET.get_or_init(|| (
        Regex::new(r"(/Users/|/home/)([^/]+)").unwrap(),
        Regex::new(r"([A-Za-z]:\\Users\\)([^\\]+)").unwrap(),
    ));
    let s = unix.replace_all(s, "${1}<user>");
    win.replace_all(&s, "${1}<user>").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scrub_paths_redacts_user_home() {
        assert_eq!(scrub_paths("/Users/alice/repos/moss/src/build.rs"), "/Users/<user>/repos/moss/src/build.rs");
        assert_eq!(scrub_paths("/home/bob/.config/moss/x"), "/home/<user>/.config/moss/x");
        assert_eq!(scrub_paths(r"C:\Users\Carol\AppData\moss"), r"C:\Users\<user>\AppData\moss");
        assert_eq!(scrub_paths("/usr/lib/x"), "/usr/lib/x"); // no over-redaction
    }
    #[test]
    fn scrub_pii_redacts_email_and_card() {
        assert_eq!(scrub_pii("a@b.com card 4242424242424242"), "<email> card <card>");
    }
    #[test]
    fn scrub_pii_redacts_the_keys_and_tokens_moss_meets() {
        let cases = [
            ("api_key = re_AbCdEf123456789_xyz", "api_key = <key>"),
            ("GITHUB_TOKEN=ghp_abcdefghijklmnopqrstuvwxyz0123 set", "GITHUB_TOKEN=<key> set"),
            ("token github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuv end", "token <key> end"),
            ("nsec1qypqxpq9qtpqscx7peytzfwtdjmcv0mrz5rjpej8vjppfkqfqy8skqfv3l", "<key>"),
            ("Authorization: Bearer abcdefghijklmnop1234", "Authorization: Bearer <token>"),
            ("Authorization: Nostr eyJwdWJrZXkiOiJhYmMifQ==", "Authorization: Nostr <token>"),
            ("got eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.abcdefghijk done", "got <jwt> done"),
            ("open https://x.mosspub.com/review/?token=s3cr3t-v4lue&page=2", "open https://x.mosspub.com/review/?token=<secret>&page=2"),
            ("back at https://moss.example/cb?code=c0de&state=st4te-v4lue", "back at https://moss.example/cb?code=<secret>&state=<secret>"),
            ("landed on https://moss.example/cb#access_token=t0k3n&id_token=1d", "landed on https://moss.example/cb#access_token=<secret>&id_token=<secret>"),
        ];
        for (input, want) in cases {
            assert_eq!(scrub_pii(input), want, "{input}");
        }
        // Ordinary log text is left alone.
        for keep in ["build.summary outcome=ok total=812ms", "port 8080 pid 4242", "page=2&sort=date", "re_render queued"] {
            assert_eq!(scrub_pii(keep), keep);
        }
    }
}
