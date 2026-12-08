//! What a reader may see of a page's source, resolved before body-derived data.
//!
//! Every reader of page source that derives public output goes through
//! [`SourcePolicy::public_source`]; a new derived output is added to
//! moss-build's `members_public_test`, which searches all output for a
//! private sentinel.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use serde_yaml::Value;
use super::members::{Members, public_source};
use crate::frontmatter::plain_folders::PlainFolders;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourcePolicy {
    // Declaring path -> (descendant source prefix, access).
    declarations: BTreeMap<String, (String, Members)>,
    plain: PlainFolders,
    // The pictures the site publishes; kept only where a plain folder asks.
    pictures: BTreeSet<String>,
}

/// The access a page's `cascade:` gives the pages beneath it. Front matter
/// that cannot be read with certainty restricts them, and so does a
/// `cascade:` naming members that is not a mapping: the simplified dialect
/// reads `{members: paid}` as text, and a list carries no cascade.
pub fn declared_cascade(content: &str) -> Option<Members> {
    if super::members::access_uncertain(content) { return Some(Members::Subscribers); }
    let fields = super::frontmatter_map(content);
    let cascade = fields.get("cascade")?;
    if let Some(access) = cascade.get("members") { return Some(Members::from_value(access)); }
    let names_members = match cascade {
        Value::Mapping(map) => map.keys().filter_map(Value::as_str).any(super::members::declares_members),
        Value::String(text) => super::members::declares_members(text),
        other => serde_yaml::to_string(other).is_ok_and(|text| super::members::declares_members(&text)),
    };
    names_members.then_some(Members::Subscribers)
}

/// What a build knows of one folder home's `cascade:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeCascade {
    /// The home was read: what its [`declared_cascade`] says.
    Read(Option<Members>),
    /// The home is still in the cloud, downloading.
    Pending,
    /// The home is on disk but could not be read (bytes that are not text, no permission).
    Unreadable,
}

impl SourcePolicy {
    /// `homes` are the folder homes the build elected. A home's declaration
    /// covers its folder's subtree, never the home itself, and no other
    /// page's `cascade:` has a scope.
    ///
    /// A home that cannot be read restricts its folder. One still downloading
    /// restricts it only on a site that uses members: `site_uses_members`
    /// (another page or the site's settings say so), or a read home declaring
    /// a cascade. Elsewhere it restricts nothing, so a site without members
    /// never shows its pages as members-only while a home downloads.
    pub fn from_homes<'a>(homes: impl IntoIterator<Item = (&'a str, HomeCascade)>, site_uses_members: bool) -> Self {
        let homes: Vec<_> = homes.into_iter().collect();
        let uses_members = site_uses_members || homes.iter().any(|(_, home)| matches!(home, HomeCascade::Read(Some(_))));
        let declarations = homes.into_iter().filter_map(|(home, cascade)| {
            let access = match cascade {
                HomeCascade::Read(access) => access?,
                HomeCascade::Pending if !uses_members => return None,
                HomeCascade::Pending | HomeCascade::Unreadable => Members::Subscribers,
            };
            let prefix = home.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
            Some((home.to_string(), (prefix, access)))
        }).collect();
        Self { declarations, plain: PlainFolders::default(), pictures: BTreeSet::new() }
    }

    /// The same policy on a site whose settings name these folders. A page in one
    /// shows only the `pictures` the site publishes, paths under the site folder:
    /// a missing one would refuse the publish, so one visitor could stop the site.
    pub fn with_plain<'a>(self, plain: PlainFolders, pictures: impl IntoIterator<Item = &'a str>) -> Self {
        let pictures = if plain.is_empty() { BTreeSet::new() } else { pictures.into_iter().map(composed).collect() };
        Self { plain, pictures, ..self }
    }

    /// The same policy with the plain folders and pictures of `other`.
    pub fn with_plain_of(self, other: &Self) -> Self {
        Self { plain: other.plain.clone(), pictures: other.pictures.clone(), ..self }
    }

    /// The page's source as moss reads it: cleaned in a plain folder, and as
    /// written elsewhere. Whoever reads a page's source from disk asks this
    /// before anything in it is believed; [`Self::public_source`] does as well.
    pub fn plain_source<'a>(&self, path: &str, content: &'a str) -> Cow<'a, str> {
        if !self.plain.is_plain(path) { return Cow::Borrowed(content); }
        let folder = crate::resolve::parent_dir(path);
        let has_picture = |at: &str| {
            let at = composed(at);
            self.pictures.contains(&at) || self.pictures.contains(&composed(&format!("{folder}/{at}")))
        };
        Cow::Owned(super::plain_text::clean(content, self.plain.is_guest(path), &has_picture))
    }

    pub fn plain(&self) -> &PlainFolders {
        &self.plain
    }

    pub fn inherited(&self, path: &str) -> Option<Members> {
        self.declarations.iter().filter(|(source, (prefix, _))| {
            source.as_str() != path && path.starts_with(prefix)
        }).max_by_key(|(_, (prefix, _))| prefix.len()).map(|(_, (_, access))| *access)
    }

    /// [`Self::plain_source`] of a page, and [`Self::public_source`] of that.
    pub fn read<'a>(&self, path: &str, content: &'a str) -> (Cow<'a, str>, Cow<'a, str>) {
        let plain = self.plain_source(path, content);
        let public = match &plain {
            Cow::Borrowed(content) => self.public_part(path, content),
            Cow::Owned(content) => Cow::Owned(self.public_part(path, content).into_owned()),
        };
        (plain, public)
    }

    /// Explicit page access wins, including public. A declaration never applies
    /// to its own page. Reprojection retains the public boundary marker.
    pub fn public_source<'a>(&self, path: &str, content: &'a str) -> Cow<'a, str> {
        self.read(path, content).1
    }

    fn public_part<'a>(&self, path: &str, content: &'a str) -> Cow<'a, str> {
        let projected = public_source(content);
        let mut fields: BTreeMap<_, _> = super::frontmatter_map(&projected).into_iter().collect();
        if fields.contains_key("members") { return projected; }
        let Some(access) = self.inherited(path) else { return projected };
        if access == Members::Public { return projected; }
        if super::parse(&projected).frontmatter_error.is_some() {
            return super::members::restricted_fallback(None);
        }
        fields.insert("members".into(), serde_yaml::Value::String(if access == Members::Paid { "paid" } else { "subscribers" }.into()));
        let Ok(header) = serde_yaml::to_string(&fields) else { return super::members::restricted_fallback(None) };
        let source = format!("---\n{header}---\n{}", super::body(&projected));
        Cow::Owned(public_source(&source).into_owned())
    }
}

fn composed(path: &str) -> String {
    unicode_normalization::UnicodeNormalization::nfc(path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn homes(sources: &[(&str, String)]) -> SourcePolicy {
        SourcePolicy::from_homes(sources.iter().map(|(path, text)| (*path, HomeCascade::Read(declared_cascade(text)))), false)
    }

    #[test]
    fn nearest_ancestor_and_explicit_page_access_win() {
        let sources = [
            ("index.MD", "---\ncascade: {members: subscribers}\n---\nRoot"),
            ("notes/index.markdown", "---\ncascade: {members: paid}\n---\nParent"),
            ("notes/open/index.mdown", "---\ncascade: {members: public}\n---\nParent"),
        ].map(|(path, text)| (path, text.to_string()));
        let policy = homes(&sources);
        assert_eq!(policy.inherited("index.MD"), None);
        assert_eq!(policy.inherited("notes/index.markdown"), Some(Members::Subscribers));
        assert_eq!(policy.inherited("notes/article.mkd"), Some(Members::Paid));
        assert_eq!(policy.inherited("notes/open/article.md"), Some(Members::Public));
        let explicit = "---\nmembers: public\n---\nprivate-word";
        assert_eq!(policy.public_source("notes/article.md", explicit), explicit);
        assert!(!policy.public_source("notes/article.md", "private-word").contains("private-word"));
        assert!(!policy.public_source("notes/open/article.md", "---\nmembers: paid\n---\nprivate-word").contains("private-word"));
    }

    #[test]
    fn malformed_ancestor_members_fail_closed_and_valid_overrides_win() {
        for fields in [
            "broken: [\ncascade: {members: subscribers}",
            "broken: [\nmembers: paid",
            "broken: [\ndescription: MEMBERS",
            "cascade: {members: public}\nbroken: [",
        ] {
            let sources = [
                ("notes/index.md", format!("---\n{fields}\n---\nParent")),
                ("notes/open/index.md", "---\ncascade: {members: public}\n---\nOpen".to_string()),
            ];
            let policy = homes(&sources);
            assert_eq!(policy.inherited("notes/article.md"), Some(Members::Subscribers), "{fields}");
            assert_eq!(policy.inherited("notes/index.md"), None);
            assert_eq!(policy.inherited("elsewhere/article.md"), None);
            let child = "Visible preview\n<!--members-only-->private-word";
            let projected = policy.public_source("notes/article.md", child);
            assert!(projected.contains("Visible preview"));
            assert!(!projected.contains("private-word"));
            for access in ["public", "paid", "subscribers"] {
                let explicit = format!("---\nmembers: {access}\n---\n{child}");
                let projected = policy.public_source("notes/article.md", &explicit);
                assert_eq!(projected.contains("private-word"), access == "public");
                assert_eq!(super::super::frontmatter_map(&projected)["members"].as_str(), Some(access));
            }
            assert_eq!(policy.public_source("notes/open/article.md", child), child);
        }
    }

    #[test]
    fn unclosed_ancestor_members_fail_closed() {
        for source in [
            "---\ncascade: {members: subscribers}\nParent",
            "--- \ncascade: {members: public}\nParent",
            "cascade: {members: subscribers}",
        ] {
            let policy = homes(&[("notes/index.md", source.to_string())]);
            assert_eq!(policy.inherited("notes/article.md"), Some(Members::Subscribers), "{source}");
            let projected = policy.public_source("notes/article.md", "Visible preview\n<!--members-only-->private-word");
            assert!(!projected.contains("private-word"), "{source}");
        }
    }

    #[test]
    fn absent_members_and_body_mentions_do_not_create_a_cascade() {
        for source in [
            "---\nbroken: [\n---\nMembers in the body",
            "---\ntitle: Public\n---\nmembers: subscribers",
            "A body mentioning members\ncascade: {members: subscribers}",
        ] {
            let policy = homes(&[("index.md", source.to_string())]);
            assert_eq!(policy.inherited("article.md"), None, "{source}");
            assert_eq!(policy.public_source("article.md", "Public body"), "Public body");
        }
    }

    #[test]
    fn an_unread_home_and_a_textual_cascade_restrict_the_folder() {
        let unread = SourcePolicy::from_homes([("notes/index.md", HomeCascade::Pending)], true);
        assert!(!unread.public_source("notes/article.md", "private-word").contains("private-word"));
        for source in [
            "cascade: {members: public}\n---\nSimplified",
            "cascade: {Members: public}\n---\nSimplified",
            "---\ncascade: {Members: public}\n---\nYaml",
            "---\ncascade: [{members: public}]\n---\nYaml",
        ] {
            assert_eq!(declared_cascade(source), Some(Members::Subscribers), "{source}");
        }
        assert_eq!(declared_cascade("cascade: {nav: false}\n---\nSimplified"), None);
        assert_eq!(declared_cascade("---\ncascade: {members: paid}\n---\nYaml"), Some(Members::Paid));
    }

    #[test]
    fn a_pending_home_restricts_only_on_a_site_that_uses_members() {
        let unread = ("notes/index.md", HomeCascade::Pending);
        assert_eq!(SourcePolicy::from_homes([unread], false).inherited("notes/article.md"), None);
        let unreadable = ("notes/index.md", HomeCascade::Unreadable);
        assert_eq!(SourcePolicy::from_homes([unreadable], false).inherited("notes/article.md"), Some(Members::Subscribers));
        assert_eq!(SourcePolicy::from_homes([unread], true).inherited("notes/article.md"), Some(Members::Subscribers));
        for declared in [Members::Public, Members::Paid] {
            let policy = SourcePolicy::from_homes([unread, ("essays/index.md", HomeCascade::Read(Some(declared)))], false);
            assert_eq!(policy.inherited("notes/article.md"), Some(Members::Subscribers), "{declared:?}");
        }
        let plain = SourcePolicy::from_homes([unread, ("essays/index.md", HomeCascade::Read(None))], false);
        assert_eq!(plain.inherited("notes/article.md"), None);
    }
}
