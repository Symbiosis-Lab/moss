//! The public view of a members page, before any body-derived information is
//! computed. Every reader gets the same view, including transclusion.

use std::borrow::Cow;
use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use serde_yaml::{Mapping, Value};
use super::{FrontmatterKind, FrontmatterSpan, frontmatter_span};

pub const MARKER: &str = "<!--members-only-->";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Members {
    Public,
    Subscribers,
    Paid,
}

impl Members {
    fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "public" => Some(Self::Public),
            "subscribers" => Some(Self::Subscribers),
            "paid" => Some(Self::Paid),
            _ => None,
        }
    }

    /// The legacy typed fields display invalid declarations as restricted.
    pub fn from_value(value: &Value) -> Self {
        value.as_str().and_then(Self::parse).unwrap_or(Self::Subscribers)
    }

    /// A restricted level named in a shortcode argument; anything else is none.
    pub fn restricted(value: &str) -> Option<Self> {
        Self::parse(value).filter(|level| *level != Self::Public)
    }
}

pub fn deserialize_members<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Members>, D::Error> {
    Ok(Some(Members::from_value(&Value::deserialize(d)?)))
}

/// The key of a hand-written list: its file name in NFC and lower case, 1 to
/// 40 characters, kept inline so [`Access`] stays `Copy`. Two spellings of one
/// name are the same list, and the key is what a host is told.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ListName {
    len: u8,
    bytes: [u8; Self::BYTES],
}

impl ListName {
    pub const MAX: usize = 40;
    const BYTES: usize = Self::MAX * 4;
    /// Names a later built-in audience may take, so a list can never be mistaken for one.
    /// The last three are what a simplified header reads from an empty or boolean value.
    const RESERVED: [&'static str; 13] = ["everyone", "public", "subscribers", "paid", "members", "staff", "team", "admin", "owner", "all", "null", "true", "false"];

    /// The key of `name`, or `None` where the name cannot be a file name on
    /// every system, is a reserved word or a built-in label.
    pub fn parse(name: &str) -> Option<Self> {
        use unicode_normalization::is_nfc;
        let key = Self::fold(name);
        // A key a host re-derives by the same two steps must come back unchanged.
        let stable = is_nfc(&key) && key.to_lowercase() == key;
        let illegal = |c: char| "/\\:*?\"<>|".contains(c) || c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c);
        let device = Self::is_device(key.split('.').next().unwrap_or("").trim_end());
        let valid = stable
            && (1..=Self::MAX).contains(&key.chars().count())
            && key.trim() == key
            && !key.starts_with('.')
            && !key.ends_with('.')
            && !key.contains(illegal)
            && !device
            && !Self::RESERVED.contains(&key.as_str())
            && !crate::schema::is_access_label(&key);
        if !valid { return None; }
        let mut bytes = [0; Self::BYTES];
        bytes[..key.len()].copy_from_slice(key.as_bytes());
        Some(Self { len: key.len() as u8, bytes })
    }

    /// Windows reserves these as file names, with or without an extension.
    fn is_device(stem: &str) -> bool {
        let numbered = |prefix: &str| stem.strip_prefix(prefix).is_some_and(|n| {
            let mut digits = n.chars();
            matches!((digits.next(), digits.next()), (Some(d), None) if d.is_ascii_digit() || matches!(d, '\u{b9}' | '\u{b2}' | '\u{b3}'))
        });
        matches!(stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$") || numbered("com") || numbered("lpt")
    }

    pub fn as_str(&self) -> &str {
        // The bytes were copied from a `str` at construction.
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }
}

impl std::fmt::Debug for ListName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ListName({:?})", self.as_str())
    }
}

impl Serialize for ListName {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ListName {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        Self::parse(&name).filter(|key| key.as_str() == name).ok_or_else(|| serde::de::Error::custom("not a list key"))
    }
}

/// A read decision is not the same as the audience named by an author.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    Declared(Members),
    /// Only the addresses on the site's list of this name.
    List(ListName),
    Denied,
}

/// Who a members-only version is served to, as a host is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gate {
    Subscribers,
    List(ListName),
}

impl std::fmt::Display for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Subscribers => f.write_str("subscribers"),
            Self::List(name) => write!(f, "list:{}", name.as_str()),
        }
    }
}

impl Access {
    pub fn is_restricted(self) -> bool {
        self != Self::Declared(Members::Public)
    }

    /// The rule a host can enforce for the members-only version, or `None`
    /// where no host serves one (paid, denied, or unrestricted).
    pub fn gate(self) -> Option<Gate> {
        match self {
            Self::Declared(Members::Subscribers) => Some(Gate::Subscribers),
            Self::List(name) => Some(Gate::List(name)),
            Self::Declared(_) | Self::Denied => None,
        }
    }

    pub(super) fn stricter(self, other: Self) -> Self {
        use Access::{Declared, Denied, List};
        use Members::{Paid, Public, Subscribers};
        match (self, other) {
            (Denied, _) | (_, Denied) => Denied,
            (List(a), List(b)) => if a == b { List(a) } else { Denied },
            (List(a), Declared(Public)) | (Declared(Public), List(a)) => List(a),
            // A list and a built-in audience are not comparable sets.
            (List(_), _) | (_, List(_)) => Denied,
            (Declared(Paid), _) | (_, Declared(Paid)) => Declared(Paid),
            (Declared(Subscribers), _) | (_, Declared(Subscribers)) => Declared(Subscribers),
            _ => Declared(Public),
        }
    }
}

/// The decisions at one scope, as read by both publishers and by old publishers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declaration {
    pub(super) unified: Access,
    pub(super) legacy: Option<Access>,
}

impl Declaration {
    pub fn legacy(level: Members) -> Self {
        Self::both(Access::Declared(level))
    }

    pub(super) fn both(access: Access) -> Self {
        Self { unified: access, legacy: Some(access) }
    }
}

struct Aliases<'a> {
    legacy: Option<&'a Value>,
    current: Option<&'a Value>,
    loose_legacy: bool,
    loose_current: bool,
}

impl<'a> Aliases<'a> {
    fn read(fields: &'a Mapping) -> Self {
        Self {
            legacy: fields.get("members"),
            current: fields.get("access"),
            loose_legacy: has_loose_legacy_key(fields),
            loose_current: string_keys(fields).any(|key| key != "access" && key.eq_ignore_ascii_case("access")),
        }
    }

    fn resolve(self) -> Option<Declaration> {
        let legacy = self.legacy.map(read_members).or(self.loose_legacy.then_some(Access::Denied));
        let current = self.loose_current.then_some(Access::Denied).or_else(|| self.current.map(read_access));
        let unified = match (legacy, current) {
            (Some(a), Some(b)) if a != b => Access::Denied,
            (a, b) => a.or(b)?,
        };
        Some(Declaration { unified, legacy })
    }
}

/// `members:` keeps its original spelling: no list names, no case folding.
fn read_members(value: &Value) -> Access {
    value.as_str().and_then(Members::parse).map_or(Access::Denied, Access::Declared)
}

/// `access:` is trimmed and lower-cased, and may name a list.
fn read_access(value: &Value) -> Access {
    let Some(text) = value.as_str() else { return Access::Denied };
    match text.trim().to_lowercase().as_str() {
        "everyone" | "public" => Access::Declared(Members::Public),
        "subscribers" => Access::Declared(Members::Subscribers),
        "paid" => Access::Declared(Members::Paid),
        _ => ListName::parse(text.trim()).map_or(Access::Denied, Access::List),
    }
}

fn is_alias(word: &str) -> bool {
    word.eq_ignore_ascii_case("members") || word.eq_ignore_ascii_case("access")
}

fn field_words(fields: &str) -> impl Iterator<Item = &str> {
    fields.split(|c: char| !c.is_alphanumeric() && c != '_')
}

fn names_legacy(fields: &str) -> bool {
    field_words(fields).any(|word| word.eq_ignore_ascii_case("members"))
}

fn names_access(fields: &str) -> bool {
    field_words(fields).any(is_alias)
}

fn uncertain_prefix(content: &str) -> bool {
    let candidate = content.trim_start_matches('\u{feff}').trim_start();
    let mut lines = candidate.lines();
    let first = lines.next().unwrap_or("").trim();
    let head = || std::iter::once(first).chain(lines.clone().take_while(|line| line.trim() != "---"));
    let starts_fields = crate::frontmatter_typed::is_frontmatter_field_line(first) || first.starts_with("---");
    let legacy_key = first.split([':', ' ', '\t']).next().unwrap_or("").trim_matches(['\'', '"', '{']);
    let current_key = first.split_once(':').is_some_and(|(key, _)| key.trim().trim_matches(['\'', '"', '{']).eq_ignore_ascii_case("access"));
    (starts_fields || legacy_key.eq_ignore_ascii_case("members")) && head().any(names_legacy)
        || (starts_fields || current_key) && head().any(|line| field_words(line).any(|word| word.eq_ignore_ascii_case("access")))
}

fn string_map(fields: HashMap<String, Value>) -> Mapping {
    fields.into_iter().map(|(key, value)| (key.into(), value)).collect()
}

fn yaml_fields(raw: &str) -> Result<Mapping, serde_yaml::Error> {
    let fields: Mapping = serde_yaml::from_str(raw)?;
    if fields.keys().all(|key| key.as_str().is_some()) {
        Ok(fields)
    } else {
        // Keep the string-key parser's acceptance rules without losing the
        // duplicate-key check of Mapping.
        serde_yaml::from_str(raw).map(string_map)
    }
}

fn string_keys(fields: &Mapping) -> impl Iterator<Item = &str> {
    fields.keys().filter_map(Value::as_str)
}

fn has_loose_legacy_key(fields: &Mapping) -> bool {
    !fields.contains_key("members") && string_keys(fields).any(names_legacy)
}

pub struct AccessProjection<'a> {
    pub source: Cow<'a, str>,
    pub access: Access,
}

pub(super) struct SourceAccess {
    span: Option<FrontmatterSpan>,
    fields: Mapping,
    malformed: bool,
    uncertain: bool,
    repeated_page_alias: bool,
    repeated_cascade: bool,
}

impl SourceAccess {
    pub(super) fn read(content: &str) -> Self {
        let span = frontmatter_span(content);
        let mut result = Self {
            fields: Mapping::new(), span, malformed: false, uncertain: false,
            repeated_page_alias: false, repeated_cascade: false,
        };
        let Some(span) = &result.span else {
            result.uncertain = uncertain_prefix(content);
            return result;
        };
        let raw = content.get(span.fields.clone()).unwrap_or("");
        match span.kind {
            FrontmatterKind::Yaml => match yaml_fields(raw) {
                Ok(fields) => result.fields = fields,
                Err(_) => {
                    result.malformed = true;
                    result.uncertain = names_access(raw);
                }
            },
            FrontmatterKind::Simplified => {
                let mut seen = std::collections::HashSet::new();
                for (key, _) in crate::frontmatter_typed::simplified_field_pairs(content) {
                    if seen.insert(key) { continue; }
                    result.repeated_page_alias |= is_alias(key);
                    result.repeated_cascade |= key == "cascade" && names_access(raw);
                }
                result.fields = string_map(super::frontmatter_map(content));
            }
        }
        result.uncertain |= has_loose_legacy_key(&result.fields);
        result
    }

    pub(super) fn own(&self) -> Option<Declaration> {
        if self.uncertain || self.repeated_page_alias { return Some(Declaration::both(Access::Denied)); }
        Aliases::read(&self.fields).resolve()
    }

    pub(super) fn cascade(&self) -> Option<Declaration> {
        if self.uncertain || self.repeated_cascade { return Some(Declaration::both(Access::Denied)); }
        let cascade = self.fields.get("cascade")?;
        match cascade {
            Value::Mapping(map) => Aliases::read(map).resolve(),
            Value::String(text) => names_access(text).then_some(Declaration::both(Access::Denied)),
            other => serde_yaml::to_string(other).is_ok_and(|text| names_access(&text)).then_some(Declaration::both(Access::Denied)),
        }
    }

    pub(super) fn project<'a>(mut self, content: &'a str, access: Access) -> AccessProjection<'a> {
        if !access.is_restricted() {
            return AccessProjection { source: Cow::Borrowed(content), access };
        }
        if matches!(access, Access::Denied) || self.malformed { return restricted_fallback(); }
        let body = super::body(content);
        let preview = body.split_once(MARKER).map_or("", |(public, _)| public);
        let original_header = self.span.and_then(|span| content.get(..span.body));
        let header = match original_header.filter(|_| self.fields.contains_key("members") && !matches!(access, Access::List(_))) {
            Some(header) => Cow::Borrowed(header),
            None => {
                // A list rule is spelled `access:` only: `members:` cannot name a list.
                match access {
                    Access::List(name) => {
                        self.fields.remove("members");
                        self.fields.insert("access".into(), Value::String(name.as_str().into()));
                    }
                    _ => {
                        let value = if access == Access::Declared(Members::Paid) { "paid" } else { "subscribers" };
                        self.fields.remove("access");
                        self.fields.insert("members".into(), Value::String(value.into()));
                    }
                }
                let Ok(header) = serde_yaml::to_string(&self.fields) else { return restricted_fallback() };
                Cow::Owned(format!("---\n{header}---\n"))
            }
        };
        AccessProjection { source: Cow::Owned(format!("{header}{preview}{MARKER}{}", notice(access))), access }
    }
}

pub fn declared_access(content: &str) -> Option<Declaration> {
    SourceAccess::read(content).own()
}

/// Retain the boundary marker so applying the projection again is idempotent.
pub fn public_source(content: &str) -> Cow<'_, str> {
    super::source_policy::SourcePolicy::default().public_source("", content)
}

fn restricted_fallback<'a>() -> AccessProjection<'a> {
    let source = Cow::Owned(format!("---\nmembers: null\n---\n{MARKER}{}", notice(Access::Declared(Members::Subscribers))));
    AccessProjection { source, access: Access::Denied }
}

fn notice(access: Access) -> &'static str {
    use Access::{Declared, Denied, List};
    match access {
        Declared(Members::Public) => "",
        List(_) => "\n\n<div class=\"moss-members\">\n\n:::subscribe {door=\"list\"}\n:::\n\n</div>\n",
        Denied => "",
        Declared(Members::Subscribers) => "\n\n<div class=\"moss-members\">\n\n:::subscribe {members=\"subscribers\"}\n:::\n\n</div>\n",
        Declared(Members::Paid) => "\n\n<div class=\"moss-members\">\n\n:::subscribe {members=\"paid\"}\n:::\n\n</div>\n",
    }
}

impl ListName {
    /// The name in NFC, then lower case: what matching, uniqueness and a host use.
    pub fn fold(name: &str) -> String {
        use unicode_normalization::UnicodeNormalization;
        name.nfc().collect::<String>().to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontmatter::frontmatter_map;

    #[test]
    fn members_projection_is_fail_closed_and_idempotent_in_both_dialects() {
        for head in ["---\nmembers: subscribers\n---\n", "members: paid\n---\n"] {
            for (body, public) in [("private-unique-secret", false), ("public preview\n<!--members-only-->private-unique-secret", true)] {
                let source = format!("{head}{body}");
                let out = public_source(&source);
                assert!(!out.contains("private-unique-secret"));
                assert_eq!(out.contains("public preview"), public);
                assert_eq!(public_source(&out), out);
            }
        }
        assert_eq!(public_source("ordinary public body"), "ordinary public body");
    }

    #[test]
    fn access_alias_projects_valid_levels_and_denies_ambiguity() {
        use crate::frontmatter::source_policy::SourcePolicy;
        let policy = SourcePolicy::default();
        for (fields, expected) in [
            ("access: public", Access::Declared(Members::Public)),
            ("access: paid", Access::Declared(Members::Paid)),
            ("access: subscribers\nmembers: subscribers", Access::Declared(Members::Subscribers)),
            ("access: public\nmembers: subscribers", Access::Denied),
            ("access: subscribers\nmembers: paid", Access::Denied),
            ("access: null\nmembers: public", Access::Denied),
            ("access: null", Access::Denied),
            ("access: Bad/Name", Access::Denied),
            ("access: Applicants 2", list("applicants 2")),
            ("access: staff", Access::Denied),
            ("access: members", Access::Denied),
            ("access:  Everyone ", Access::Declared(Members::Public)),
            ("access: applicants", list("applicants")),
            ("access: ' Applicants '", list("applicants")),
            ("access: applicants\nmembers: subscribers", Access::Denied),
            ("access: applicants\nmembers: public", Access::Denied),
            ("members: applicants", Access::Denied),
            ("access: paid\naccess: public", Access::Denied),
        ] {
            for opening in ["---\n", ""] {
                let source = format!("{opening}{fields}\ntitle: Case title\n---\nCase preview\n{MARKER}Case body");
                let projection = policy.project("post.md", &source);
                assert_eq!(projection.access, expected, "{fields}");
                assert_eq!(projection.source.contains("Case body"), !expected.is_restricted(), "{fields}");
                assert_eq!(projection.source.contains("Case preview"), expected != Access::Denied, "{fields}");
                assert_eq!(projection.source.contains("Case title"), expected != Access::Denied, "{fields}");
                assert_eq!(public_source(&projection.source), projection.source);
                if expected == Access::Denied {
                    assert_eq!(policy.project("post.md", &projection.source).access, Access::Denied);
                }
            }
        }
        for prose in ["Access to the example is described here.", "Access\n---\nA public description."] {
            assert_eq!(public_source(prose), prose);
        }
    }

    fn list(name: &str) -> Access {
        Access::List(ListName::parse(name).unwrap())
    }

    #[test]
    fn list_names_take_any_language_the_file_system_allows_and_keep_access_copy() {
        let refused = [
            "", " a", "a ", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b", "a\u{0}b", "a\u{7f}b", "a\u{85}b",
            "a\u{202e}b", "a\u{2067}b", ".hidden", "dot.", "con", "CON.backup", "Aux", "nul", "com1", "LPT9", "com\u{b9}", "lpt\u{b2}", "conin$", "CONOUT$",
            &"a".repeat(41), "all", "owner", "paid", "everyone", "null", "true", "false", "Everyone", "所有人", "订阅者", "訂閱者", "Subscribers", "Abonnenten", "Alle", "ALLE", "CON ", "con.backup",
        ];
        for bad in refused {
            assert!(ListName::parse(bad).is_none(), "{bad:?}");
        }
        for fine in ["a-1", "申请人", "Applicants 2", "com10", "console", "a.b", "é"] {
            assert!(ListName::parse(fine).is_some(), "{fine:?}");
        }
        assert_eq!(ListName::parse(&"申".repeat(40)).unwrap().as_str(), "申".repeat(40));
        assert!(ListName::parse(&"申".repeat(41)).is_none());
        // The key is NFC, then lower case, however the name was typed.
        assert_eq!(ListName::parse("Applicants"), ListName::parse("applicants"));
        assert_eq!(ListName::parse("Cafe\u{301}").unwrap().as_str(), "caf\u{e9}");
        assert_eq!(ListName::parse("CAF\u{c9}"), ListName::parse("Cafe\u{301}"));
        // Lower-casing follows the language's own rules, and a host re-deriving the key agrees.
        assert_eq!(ListName::parse("ΣΑΣ").unwrap().as_str(), "σας");
        assert_eq!(ListName::parse("\u{130}").unwrap().as_str(), "i\u{307}");
        let access = list("a-1");
        let copy = access;
        assert_eq!(serde_json::to_string(&copy).unwrap(), r#"{"List":"a-1"}"#);
        assert_eq!(serde_json::from_str::<Access>(r#"{"List":"a-1"}"#).unwrap(), access);
        assert!(serde_json::from_str::<Access>(r#"{"List":"Bad"}"#).is_err());
    }

    #[test]
    fn a_list_narrows_public_and_clashes_with_everything_else() {
        use Members::{Paid, Public, Subscribers};
        let (a, b) = (list("a"), list("b"));
        assert_eq!(a.stricter(Access::Declared(Public)), a);
        assert_eq!(Access::Declared(Public).stricter(a), a);
        assert_eq!(a.stricter(a), a);
        for other in [b, Access::Declared(Subscribers), Access::Declared(Paid), Access::Denied] {
            assert_eq!(a.stricter(other), Access::Denied);
            assert_eq!(other.stricter(a), Access::Denied);
        }
    }

    #[test]
    fn the_gate_names_what_a_host_enforces() {
        assert_eq!(Access::Declared(Members::Subscribers).gate().unwrap().to_string(), "subscribers");
        assert_eq!(list("applicants").gate().unwrap().to_string(), "list:applicants");
        for none in [Access::Declared(Members::Public), Access::Declared(Members::Paid), Access::Denied] {
            assert!(none.gate().is_none());
        }
    }

    #[test]
    fn a_list_page_keeps_a_stub_with_a_sign_in_box() {
        let source = "---\naccess: applicants\ntitle: T\n---\nPublic part\n<!--members-only-->Secret";
        let projected = public_source(source);
        assert!(projected.contains("Public part") && !projected.contains("Secret"));
        assert!(projected.contains(":::subscribe {door=\"list\"}"));
        assert!(!projected.contains("members:"));
        assert_eq!(public_source(&projected), projected);
    }

    #[test]
    fn legacy_loose_keys_keep_their_conservative_reading() {
        for source in [
            "members paid\n---\nExample body",
            "---\npage-members: paid\n---\nExample body",
            "---\n[unexpected, key]: value\nmembers: public\n---\nExample body",
        ] {
            let declaration = declared_access(source).unwrap();
            assert_eq!(declaration.legacy, Some(Access::Denied));
            assert!(!public_source(source).contains("Example body"));
        }
    }

    #[test]
    fn malformed_members_never_become_public_through_recovery() {
        for value in ["wrong", "false", "null", "[]", "", "{bad"] {
            let source = format!("---\nmembers: {value}\nweight: wrong\n---\nprivate-unique-secret");
            assert!(!public_source(&source).contains("private-unique-secret"), "{value}");
        }
        for source in ["---\nmembers: paid\nprivate-unique-secret", "---\n'members': [\n---\nprivate-unique-secret", "---\n{members: paid, bad: [}\n---\nprivate-unique-secret", "members: paid\nbad line\n---\nprivate-unique-secret"] {
            assert!(!public_source(source).contains("private-unique-secret"));
        }
    }

    #[test]
    fn uncertain_members_keep_no_authored_metadata() {
        for value in ["null", "false", "[]", "unknown", "'unknown'"] {
            let source = format!("---\ntitle: Public title\nmembers: {value}\ndescription: secret\ncover: secret\n---\nsecret preview\n{MARKER}secret");
            let projected = public_source(&source);
            assert!(!projected.contains("secret"), "{value}");
            assert!(!projected.contains("Public title"));
            assert_eq!(Members::from_value(&frontmatter_map(&projected)["members"]), Members::Subscribers);
            assert_eq!(public_source(&projected), projected);
        }
        for source in ["--- \nmembers: paid\nsecret", "members\n---\nsecret", "'members': paid\n---\nsecret", "members:paid\n---\nsecret", "MEMBERS: public\n---\nsecret", "  ---\n 'members' : public\nbad: [\n---\nsecret", "\u{feff}--- \r\nmembers: paid\r\nsecret", "---\nmembers paid\n---\nsecret"] {
            let projected = public_source(source);
            assert!(!projected.contains("secret"), "{source}");
            assert!(projected.contains("members: null"));
        }
    }

    #[test]
    fn typed_members_survive_an_invalid_neighbour_and_null() {
        for value in ["subscribers", "paid", "null", "false", "[]"] {
            let yaml = format!("members: {value}\nweight: wrong");
            let map = serde_yaml::from_str(&yaml).unwrap();
            let (fm, _) = crate::frontmatter_typed::project_typed(&map);
            assert!(fm.members.is_some(), "{value}");
            let simplified = format!("members: {value}\n---\nbody");
            assert!(crate::frontmatter_typed::parse_simplified_frontmatter(&simplified).0.members.is_some());
        }
    }
}
