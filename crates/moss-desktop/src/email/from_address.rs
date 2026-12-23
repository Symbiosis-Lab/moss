//! From-address local-part derivation for newsletter sends.
//!
//! The From address is `{local_part}@mosspub.com` where `local_part` is a
//! sanitized slug derived from the site id. The same slug rule is mirrored on
//! the server side so the two independently produce the same value
//! without a network round-trip.
//!
//! Rule (canonical):
//!   1. Lowercase the input.
//!   2. Replace every run of characters NOT in `[a-z0-9]` with a single `-`.
//!   3. Trim leading and trailing `-`.
//!   4. Truncate to 64 characters.
//!   5. Re-trim trailing `-` (a separator may land exactly at byte 64).
//!   6. If the result is empty, return `"newsletter"`.

/// Derive the From-address local-part from a site id.
///
/// The site id is the value stored in `.moss/state.toml [deployment].site_id`.
///
/// See module-level doc for the canonical slug rule.  The returned value is
/// safe to use as `{local_part}@mosspub.com`.
pub fn email_local_part(site_id: &str) -> String {
    // Step 1: lowercase.
    let lower = site_id.to_lowercase();

    // Step 2: replace every run of non-[a-z0-9] characters with a single '-'.
    // We build the slug character-by-character to avoid a regex dependency.
    let mut slug = String::with_capacity(lower.len());
    let mut in_sep = false;
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            // 'a'-'z' or '0'-'9' — keep as-is.
            slug.push(ch);
            in_sep = false;
        } else {
            // Any non-[a-z0-9] character (including non-ASCII like CJK).
            if !in_sep {
                slug.push('-');
                in_sep = true;
            }
            // consecutive non-[a-z0-9] chars are collapsed into a single '-'.
        }
    }

    // Step 3: trim leading/trailing '-'.
    let trimmed = slug.trim_matches('-');

    // Step 4: truncate to 64 characters (char-boundary safe because slug is
    // all ASCII at this point — every char is exactly one byte).
    let truncated = trimmed.get(..64).unwrap_or(trimmed);

    // Step 5: re-trim trailing '-'. A run-collapsing separator may have landed
    // exactly at byte 64 (e.g. "a" * 63 + " blog" → after step 2 the slug is
    // "a" * 63 + "-blog"; after step 3+4 it becomes "a" * 63 + "-" at position
    // 64). The leading '-' cannot appear at this point because step 3 already
    // removed it.
    let retrimmed = truncated.trim_end_matches('-');

    // Step 6: empty → fallback.
    if retrimmed.is_empty() {
        "newsletter".to_string()
    } else {
        retrimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_words_with_space() {
        assert_eq!(email_local_part("Chao Xi"), "chao-xi");
    }

    #[test]
    fn all_non_ascii_falls_back_to_newsletter() {
        // "潮汐" contains no ASCII alphanumeric characters.
        assert_eq!(email_local_part("潮汐"), "newsletter");
    }

    #[test]
    fn mixed_separators_collapsed() {
        // Dots, plus, and @ are all non-[a-z0-9]; runs collapse to one '-'.
        assert_eq!(email_local_part("a.b+c@x"), "a-b-c-x");
    }

    #[test]
    fn empty_string_falls_back_to_newsletter() {
        assert_eq!(email_local_part(""), "newsletter");
    }

    #[test]
    fn long_separator_only_input_falls_back() {
        // 80 '-' chars are non-alphanumeric → after collapse+trim → empty.
        let input = "-".repeat(80);
        let result = email_local_part(&input);
        assert_eq!(result, "newsletter", "all-separator input should fall back");
        assert!(result.len() <= 64, "result length must be <= 64");
    }

    #[test]
    fn long_alphanumeric_input_is_truncated() {
        // 80 'a' chars should produce exactly 64 'a' chars.
        let input = "a".repeat(80);
        let result = email_local_part(&input);
        assert_eq!(result.len(), 64);
        assert!(result.chars().all(|c| c == 'a'));
    }

    #[test]
    fn uppercase_is_lowercased() {
        assert_eq!(email_local_part("MyBlog"), "myblog");
    }

    #[test]
    fn leading_trailing_separators_trimmed() {
        assert_eq!(email_local_part("  hello  "), "hello");
    }

    #[test]
    fn trailing_dash_after_truncation_is_removed() {
        // "a" * 63 + " blog": after collapse the slug is "a"*63 + "-blog"
        // (66 chars). After pre-trim (no-op; no leading '-') and truncation to
        // 64 bytes we get "a"*63 + "-". The re-trim in step 5 must strip that
        // trailing '-', leaving exactly 63 'a' chars.
        assert_eq!(email_local_part(&("a".repeat(63) + " blog")), "a".repeat(63));
    }
}
