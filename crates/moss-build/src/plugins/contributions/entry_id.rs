//! The id of a new `map` entry, made from the name a person gives it. One
//! function for every writer, so the settings form and the command line make
//! the same id from the same name.

use regex::Regex;
use sha2::{Digest, Sha256};

/// An id for `name` that `pattern` accepts and `taken` does not hold, or
/// `None` when the pattern admits none.
///
/// A name in plain ASCII gives its words. Any other gives `map_key` and a
/// hash of the name, because an id is the identity of what records point at:
/// another name must not be given a removed entry's id. A number is added
/// only beside a live entry of the same id.
pub fn entry_id(name: &str, map_key: &str, pattern: &Regex, taken: impl Fn(&str) -> bool) -> Option<String> {
    candidates(name, map_key).into_iter().filter(|base| pattern.is_match(base)).find_map(|base| {
        if !taken(&base) {
            return Some(base);
        }
        let joints = if base.contains('_') { ['_', '-'] } else { ['-', '_'] };
        joints.iter().flat_map(|joint| (2..=99).map(move |n| (joint, n))).map(|(joint, n)| format!("{base}{joint}{n}")).find(|id| pattern.is_match(id) && !taken(id))
    })
}

/// Can [`entry_id`] answer for any name? A manifest whose pattern refuses
/// every hashed form is refused when read.
pub(crate) fn pattern_can_hold(map_key: &str, pattern: &Regex) -> bool {
    ["0000000", "fffffff"].iter().all(|hash| hashed(map_key, hash).iter().any(|id| pattern.is_match(id)))
}

fn candidates(name: &str, map_key: &str) -> Vec<String> {
    let name = name.trim();
    let mut out = Vec::new();
    if name.chars().all(|c| c.is_ascii() || !c.is_alphanumeric()) {
        let lower = name.to_ascii_lowercase();
        let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        if !words.is_empty() {
            out.extend([words.join("-"), words.join("_")]);
        }
    }
    let digest = Sha256::digest(name.as_bytes());
    let hash: String = digest.iter().map(|b| format!("{b:02x}")).collect::<String>().chars().take(7).collect();
    out.extend(hashed(map_key, &hash));
    out
}

fn hashed(map_key: &str, hash: &str) -> [String; 2] {
    [format!("{}-{hash}", map_key.replace('_', "-")), format!("{map_key}_{hash}")]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str, key: &str, pattern: &str, taken: &[&str]) -> Option<String> {
        entry_id(name, key, &Regex::new(pattern).unwrap(), |id| taken.contains(&id))
    }
    const HYPHENS: &str = "^[a-z0-9-]{1,40}$";
    const UNDERSCORES: &str = "^[a-z][a-z0-9_]{0,39}$";

    #[test]
    fn a_plain_name_gives_its_words_in_the_form_the_pattern_accepts() {
        assert_eq!(id("Guided walk", "services", HYPHENS, &[]).unwrap(), "guided-walk");
        assert_eq!(id("Where to meet?", "fields", UNDERSCORES, &[]).unwrap(), "where_to_meet");
        assert_eq!(id("Guided walk", "services", HYPHENS, &["guided-walk"]).unwrap(), "guided-walk-2");
        assert_eq!(id("Name", "fields", UNDERSCORES, &["name"]).unwrap(), "name_2");
    }

    #[test]
    fn a_name_the_pattern_cannot_spell_gives_an_id_of_its_own() {
        let one = id("导览", "services", HYPHENS, &[]).unwrap();
        let other = id("包车", "services", HYPHENS, &[]).unwrap();
        assert!(one.starts_with("services-"), "{one}");
        assert_ne!(one, other, "a removed entry's id must not go to another name");
        assert_eq!(id("导览", "services", HYPHENS, &[&other]).unwrap(), one);
        // "Tour" alone would be one id for every tour named in Chinese after it.
        assert_ne!(id("Tour 一", "services", HYPHENS, &[]), id("Tour 二", "services", HYPHENS, &[]));
        assert!(id("2 guests", "fields", UNDERSCORES, &[]).unwrap().starts_with("fields_"));
        assert!(id(&"long name ".repeat(9), "services", HYPHENS, &[]).unwrap().starts_with("services-"));
    }

    #[test]
    fn a_pattern_that_admits_no_made_id_is_known_when_the_manifest_is_read() {
        let holds = |pattern: &str| pattern_can_hold("services", &Regex::new(pattern).unwrap());
        assert!(holds(HYPHENS) && holds(UNDERSCORES));
        assert!(!holds("^[0-9]+$"));
        assert_eq!(id("导览", "services", "^[0-9]+$", &[]), None);
    }
}
