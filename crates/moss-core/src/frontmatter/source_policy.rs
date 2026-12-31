//! What a reader may see of a page's source, resolved before body-derived data.
//!
//! Every reader of page source that derives public output goes through
//! [`SourcePolicy::public_source`]; a new derived output is added to
//! moss-build's `members_public_test`, which searches all output for a
//! private sentinel.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use super::members::{Access, AccessProjection, Declaration, Members, SourceAccess};
use crate::frontmatter::plain_folders::PlainFolders;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourcePolicy {
    // Declaring path -> (descendant source prefix, access).
    declarations: BTreeMap<String, (String, Declaration)>,
    plain: PlainFolders,
    // The pictures the site publishes; kept only where a plain folder asks.
    pictures: BTreeSet<String>,
}

/// What a folder home's cascade declares, including a denial when ambiguous.
pub fn declared_cascade(content: &str) -> Option<Declaration> {
    SourceAccess::read(content).cascade()
}

/// What a build knows of one folder home's `cascade:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeCascade {
    /// The home was read: what its [`declared_cascade`] says.
    Read(Option<Declaration>),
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
                HomeCascade::Pending | HomeCascade::Unreadable => Declaration::both(Access::Denied),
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

    pub fn inherited_declarations(&self, path: &str) -> Option<Declaration> {
        let (mut unified, mut legacy) = (None, None);
        for (source, (prefix, declaration)) in &self.declarations {
            if source == path || !path.starts_with(prefix) { continue; }
            let depth = prefix.len();
            if unified.is_none_or(|(nearest, _)| depth >= nearest) {
                unified = Some((depth, declaration.unified));
            }
            if let Some(access) = declaration.legacy.filter(|_| legacy.is_none_or(|(nearest, _)| depth >= nearest)) {
                legacy = Some((depth, access));
            }
        }
        Some(Declaration { unified: unified?.1, legacy: legacy.map(|(_, access)| access) })
    }

    pub fn inherited(&self, path: &str) -> Option<Access> {
        let declaration = self.inherited_declarations(path)?;
        Some(Self::effective(Some(declaration), || None))
    }

    /// Resolve the nearest declaration in each reading, then keep their
    /// common audience. A canonical-only key cannot widen the legacy reading.
    pub fn effective(own: Option<Declaration>, inherited: impl FnOnce() -> Option<Declaration>) -> Access {
        let public = Access::Declared(Members::Public);
        let outer = if own.is_some_and(|d| d.legacy.is_some()) { None } else { inherited() };
        let unified = own.or(outer).map_or(public, |d| d.unified);
        let legacy = own.and_then(|d| d.legacy).or_else(|| outer.and_then(|d| d.legacy)).unwrap_or(public);
        unified.stricter(legacy)
    }

    /// The page as the build reads it, [`Self::plain_source`] first: the
    /// allowlist cleans a plain folder's source before any access in it is read,
    /// while a folder's inherited cascade still covers its pages.
    pub fn project<'a>(&self, path: &str, content: &'a str) -> AccessProjection<'a> {
        self.read(path, content).1
    }

    /// [`Self::plain_source`] of a page, and the [`Self::project`]ion of that.
    pub fn read<'a>(&self, path: &str, content: &'a str) -> (Cow<'a, str>, AccessProjection<'a>) {
        let plain = self.plain_source(path, content);
        let projection = match &plain {
            Cow::Borrowed(content) => self.project_plain(path, content),
            Cow::Owned(content) => {
                let AccessProjection { source, access } = self.project_plain(path, content);
                AccessProjection { source: Cow::Owned(source.into_owned()), access }
            }
        };
        (plain, projection)
    }

    fn project_plain<'a>(&self, path: &str, content: &'a str) -> AccessProjection<'a> {
        let fields = SourceAccess::read(content);
        let access = Self::effective(fields.own(), || self.inherited_declarations(path));
        fields.project(content, access)
    }

    pub fn public_source<'a>(&self, path: &str, content: &'a str) -> Cow<'a, str> {
        self.project(path, content).source
    }
}

/// `path` in the one Unicode form paths are compared in.
pub fn composed(path: &str) -> String {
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
        assert_eq!(policy.inherited("notes/index.markdown"), Some(Access::Declared(Members::Subscribers)));
        assert_eq!(policy.inherited("notes/article.mkd"), Some(Access::Declared(Members::Paid)));
        assert_eq!(policy.inherited("notes/open/article.md"), Some(Access::Declared(Members::Public)));
        let explicit = "---\nmembers: public\n---\nprivate-word";
        assert_eq!(policy.public_source("notes/article.md", explicit), explicit);
        assert!(!policy.public_source("notes/article.md", "private-word").contains("private-word"));
        assert!(!policy.public_source("notes/open/article.md", "---\nmembers: paid\n---\nprivate-word").contains("private-word"));
    }

    #[test]
    fn canonical_access_uses_the_nearest_declaration_in_each_reading() {
        let policy = homes(&[
            ("index.md", "---\ncascade: {members: paid}\n---\nRoot"),
            ("notes/index.md", "---\ncascade: {access: subscribers}\n---\nNotes"),
            ("notes/open/index.md", "---\ncascade: {access: public}\n---\nOpen"),
            ("notes/free/index.md", "---\ncascade: {members: public, access: public}\n---\nFree"),
        ].map(|(path, text)| (path, text.to_string())));
        let paid = Access::Declared(Members::Paid);
        let public = Access::Declared(Members::Public);
        assert_eq!(policy.inherited("index.md"), None);
        assert_eq!(policy.inherited("notes/index.md"), Some(paid));
        assert_eq!(policy.inherited("notes/article.md"), Some(paid));
        assert_eq!(policy.inherited("notes/open/article.md"), Some(paid));
        assert_eq!(policy.inherited("notes/free/article.md"), Some(public));
        for fields in ["access: public", "access: subscribers"] {
            let source = format!("---\n{fields}\n---\nPreview\n{0}One example", super::super::members::MARKER);
            let projection = policy.project("notes/article.md", &source);
            assert_eq!(projection.access, paid, "{fields}");
            assert!(projection.source.contains("Preview"));
            assert!(!projection.source.contains("One example"));
            assert_eq!(policy.public_source("notes/article.md", &projection.source), projection.source);
        }
        for fields in ["members: public", "members: public\naccess: public"] {
            let source = format!("---\n{fields}\n---\nWhole example");
            let projection = policy.project("notes/article.md", &source);
            assert_eq!(projection.access, public);
            assert_eq!(projection.source, source);
        }
    }

    #[test]
    fn nearest_canonical_cascade_can_choose_any_audience_the_legacy_reader_allows() {
        let policy = homes(&[
            ("index.md", "---\ncascade: {members: subscribers}\n---\nRoot"),
            ("notes/index.md", "---\ncascade: {access: paid}\n---\nNotes"),
            ("notes/open/index.md", "---\ncascade: {access: public}\n---\nOpen"),
        ].map(|(path, text)| (path, text.to_string())));
        assert_eq!(policy.inherited("notes/article.md"), Some(Access::Declared(Members::Paid)));
        assert_eq!(policy.inherited("notes/open/article.md"), Some(Access::Declared(Members::Subscribers)));
    }

    #[test]
    fn ambiguous_canonical_cascade_gives_no_preview_on_a_descendant() {
        let policy = homes(&[("notes/index.md", "---\ncascade: {members: paid, access: subscribers}\n---\nHome".to_string())]);
        let source = "---\ntitle: Example title\n---\nExample preview\n<!--members-only-->Example body";
        assert_eq!(policy.project("notes/index.md", source).source, source);
        let projection = policy.project("notes/article.md", source);
        assert_eq!(projection.access, Access::Denied);
        assert!(!projection.source.contains("Example"));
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
            assert_eq!(policy.inherited("notes/article.md"), Some(Access::Denied), "{fields}");
            assert_eq!(policy.inherited("notes/index.md"), None);
            assert_eq!(policy.inherited("elsewhere/article.md"), None);
            let child = "Visible preview\n<!--members-only-->private-word";
            let projected = policy.public_source("notes/article.md", child);
            assert!(!projected.contains("Visible preview"));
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
    fn a_loose_legacy_cascade_still_restricts_canonical_overrides() {
        let policy = homes(&[("notes/index.md", "---\ncascade: {page-members: paid}\n---\nHome".to_string())]);
        let report = "---\naccess: public\n---\nExample body";
        assert_eq!(policy.project("notes/report.md", report).access, Access::Denied);
    }

    #[test]
    fn loose_legacy_header_uncertainty_reaches_the_home_s_descendants() {
        for fields in ["note-members: paid", "note-members: paid\ncascade: {members: public}"] {
            let policy = homes(&[("notes/index.md", format!("---\n{fields}\n---\nHome"))]);
            assert_eq!(policy.inherited("notes/index.md"), None, "{fields}");
            assert_eq!(policy.inherited("notes/report.md"), Some(Access::Denied), "{fields}");
            assert_eq!(policy.project("notes/report.md", "Example body").access, Access::Denied, "{fields}");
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
            assert_eq!(policy.inherited("notes/article.md"), Some(Access::Denied), "{source}");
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
            assert_eq!(declared_cascade(source), Some(Declaration::both(Access::Denied)), "{source}");
        }
        assert_eq!(declared_cascade("cascade: {nav: false}\n---\nSimplified"), None);
        assert_eq!(declared_cascade("---\ncascade: {members: paid}\n---\nYaml"), Some(Declaration::legacy(Members::Paid)));
    }

    #[test]
    fn a_pending_home_restricts_only_on_a_site_that_uses_members() {
        let unread = ("notes/index.md", HomeCascade::Pending);
        assert_eq!(SourcePolicy::from_homes([unread], false).inherited("notes/article.md"), None);
        let unreadable = ("notes/index.md", HomeCascade::Unreadable);
        assert_eq!(SourcePolicy::from_homes([unreadable], false).inherited("notes/article.md"), Some(Access::Denied));
        assert_eq!(SourcePolicy::from_homes([unread], true).inherited("notes/article.md"), Some(Access::Denied));
        for declared in [Members::Public, Members::Paid] {
            let policy = SourcePolicy::from_homes([unread, ("essays/index.md", HomeCascade::Read(Some(Declaration::legacy(declared))))], false);
            assert_eq!(policy.inherited("notes/article.md"), Some(Access::Denied), "{declared:?}");
        }
        let plain = SourcePolicy::from_homes([unread, ("essays/index.md", HomeCascade::Read(None))], false);
        assert_eq!(plain.inherited("notes/article.md"), None);
    }

    #[test]
    fn an_inherited_cascade_covers_a_guest_page_and_its_own_fields_are_dropped_first() {
        let plain = PlainFolders::new(&[], &["guests".to_string()]).unwrap();
        let policy = homes(&[("index.md", "---\ncascade: {access: paid}\n---\nRoot".to_string())]).with_plain(plain, []);
        let page = "---\naccess: public\n---\nVisible\n<!--members-only-->private-word";
        let (cleaned, projection) = policy.read("guests/note.md", page);
        assert!(!cleaned.contains("access: public"));
        assert_eq!(projection.access, Access::Declared(Members::Paid));
        assert!(!projection.source.contains("private-word"));
        assert_eq!(policy.public_source("guests/note.md", page), projection.source);
        assert_eq!(policy.inherited("guests/note.md"), Some(Access::Declared(Members::Paid)));
    }
}
