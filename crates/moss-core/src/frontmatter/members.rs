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

/// A read decision is not the same as the audience named by an author.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    Declared(Members),
    Denied,
}

impl Access {
    pub fn is_restricted(self) -> bool {
        self != Self::Declared(Members::Public)
    }

    pub(super) fn stricter(self, other: Self) -> Self {
        use Access::{Declared, Denied};
        use Members::{Paid, Public, Subscribers};
        match (self, other) {
            (Denied, _) | (_, Denied) => Denied,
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

#[derive(Default)]
struct Aliases<'a> {
    legacy: Option<&'a Value>,
    current: Option<&'a Value>,
    loose_legacy: bool,
    loose_current: bool,
}

impl<'a> Aliases<'a> {
    fn read(fields: impl Iterator<Item = (&'a str, &'a Value)>) -> Self {
        let mut raw = Self::default();
        for (key, value) in fields {
            match key {
                "members" => raw.legacy = Some(value),
                "access" => raw.current = Some(value),
                key if key.eq_ignore_ascii_case("access") => raw.loose_current = true,
                key if names_legacy(key) => raw.loose_legacy = true,
                _ => {}
            }
        }
        raw
    }

    fn resolve(self) -> Option<Declaration> {
        let read = |value: &Value| value.as_str().and_then(Members::parse).map_or(Access::Denied, Access::Declared);
        let legacy = self.legacy.map(read).or(self.loose_legacy.then_some(Access::Denied));
        let current = self.loose_current.then_some(Access::Denied).or_else(|| self.current.map(read));
        let unified = match (legacy, current) {
            (Some(a), Some(b)) if a != b => Access::Denied,
            (a, b) => a.or(b)?,
        };
        Some(Declaration { unified, legacy })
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

fn string_keys(fields: &Mapping) -> impl Iterator<Item = (&str, &Value)> {
    fields.iter().filter_map(|(key, value)| Some((key.as_str()?, value)))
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
        result
    }

    pub(super) fn own(&self) -> Option<Declaration> {
        if self.uncertain || self.repeated_page_alias { return Some(Declaration::both(Access::Denied)); }
        Aliases::read(string_keys(&self.fields)).resolve()
    }

    pub(super) fn cascade(&self) -> Option<Declaration> {
        if self.uncertain || self.repeated_cascade { return Some(Declaration::both(Access::Denied)); }
        let cascade = self.fields.get("cascade")?;
        match cascade {
            Value::Mapping(map) => Aliases::read(string_keys(map)).resolve(),
            Value::String(text) => names_access(text).then_some(Declaration::both(Access::Denied)),
            other => serde_yaml::to_string(other).is_ok_and(|text| names_access(&text)).then_some(Declaration::both(Access::Denied)),
        }
    }

    pub(super) fn project<'a>(mut self, content: &'a str, access: Access) -> AccessProjection<'a> {
        if !access.is_restricted() {
            return AccessProjection { source: Cow::Borrowed(content), access };
        }
        let Access::Declared(level) = access else { return restricted_fallback() };
        if self.malformed { return restricted_fallback(); }
        let body = super::body(content);
        let preview = body.split_once(MARKER).map_or("", |(public, _)| public);
        let original_header = self.span.and_then(|span| content.get(..span.body));
        let header = match original_header.filter(|_| self.fields.contains_key("members")) {
            Some(header) => Cow::Borrowed(header),
            None => {
                let value = if level == Members::Paid { "paid" } else { "subscribers" };
                self.fields.remove("access");
                self.fields.insert("members".into(), Value::String(value.into()));
                let Ok(header) = serde_yaml::to_string(&self.fields) else { return restricted_fallback() };
                Cow::Owned(format!("---\n{header}---\n"))
            }
        };
        AccessProjection { source: Cow::Owned(format!("{header}{preview}{MARKER}{}", notice(level))), access }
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
    let source = Cow::Owned(format!("---\nmembers: null\n---\n{MARKER}{}", notice(Members::Subscribers)));
    AccessProjection { source, access: Access::Denied }
}

fn notice(access: Members) -> &'static str {
    match access {
        Members::Public => "",
        Members::Subscribers => "\n\n<div class=\"moss-members\">\n\n:::subscribe {members=\"subscribers\"}\n:::\n\n</div>\n",
        Members::Paid => "\n\n<div class=\"moss-members\">\n\n:::subscribe {members=\"paid\"}\n:::\n\n</div>\n",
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
            ("access: unknown", Access::Denied),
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
