//! Which folders hold such pages: `[build] plain` and `[build] guest`.
use unicode_normalization::UnicodeNormalization;

/// The folders `[build] plain` and `[build] guest` name. A page below a plain
/// folder holds text, links and pictures only. A guest folder is one anyone may
/// write in: it is plain without being named so, and no file in it is an index
/// page, a partial or a footer. Only the pages directly in a named guest folder
/// are published: a folder a visitor makes inside one stays out until it is named too.
///
/// Names are kept composed and lower-cased, since two computers may spell one
/// folder differently and a folder missed here publishes a stranger's files whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PlainFolders {
    plain: Vec<String>,
    guest: Vec<String>,
}

/// One spelling for every way a disk or a person writes a path.
fn folded(path: &str) -> String {
    let composed: String = path.nfc().collect();
    crate::slug::normalize_separators(&composed).to_lowercase().nfc().collect()
}

fn holds(folders: &[String], path: &str) -> bool {
    if folders.is_empty() { return false; }
    let path = folded(path);
    folders.iter().any(|folder| path.strip_prefix(folder.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

/// `name` as the setting keeps it; `None` when it names no folder inside the site.
fn folder_name(name: &str) -> Option<String> {
    let name = folded(name.trim());
    let parts: Vec<&str> = name.split('/').filter(|part| !part.is_empty() && *part != ".").collect();
    (!name.starts_with('/') && !parts.is_empty() && !parts.contains(&"..")).then(|| parts.join("/"))
}

impl PlainFolders {
    /// `Err` is the first name that is no folder inside the site.
    pub fn new(plain: &[String], guest: &[String]) -> Result<Self, String> {
        let read = |names: &[String]| names.iter().map(|name| folder_name(name).ok_or_else(|| name.clone())).collect::<Result<Vec<_>, _>>();
        Ok(Self { plain: read(plain)?, guest: read(guest)? })
    }

    pub fn is_empty(&self) -> bool {
        self.plain.is_empty() && self.guest.is_empty()
    }

    /// Whether `path`, under the site folder, is a plain folder or lies in one,
    /// or is a guest folder or a page directly in one.
    pub fn is_plain(&self, path: &str) -> bool {
        if self.in_guest_tree(path) { return self.is_guest(path); }
        holds(&self.plain, path) || self.is_guest(path)
    }

    /// Whether `path` is a named guest folder or a page file directly in one.
    pub fn is_guest(&self, path: &str) -> bool {
        let path = folded(path);
        let named = |path: &str| self.guest.iter().any(|folder| folder == path);
        named(&path) || path.rsplit_once('/').is_some_and(|(parent, _)| named(parent))
    }

    /// Whether `path` is a named guest folder.
    pub fn is_guest_folder(&self, path: &str) -> bool {
        let path = folded(path);
        self.guest.contains(&path)
    }

    /// Whether `path` is a named guest folder inside no other: the site links to
    /// it before anyone writes there, so it has its page while it holds none.
    pub fn is_guest_root(&self, path: &str) -> bool {
        self.is_guest_folder(path) && !path.rsplit_once('/').is_some_and(|(parent, _)| self.in_guest_tree(parent))
    }

    /// Whether `path` is a guest folder or lies anywhere below one, named or not.
    pub fn in_guest_tree(&self, path: &str) -> bool {
        holds(&self.guest, path)
    }

    /// Whether the page file at `path` would be more than a page to moss, which
    /// no file a stranger wrote is: the site's footer or a mail, and in a guest
    /// folder any name that is a folder's own index page, however it is spaced,
    /// a file of the system's own or a copy a sync left.
    pub fn is_reserved_name(&self, path: &str) -> bool {
        if !self.is_plain(path) { return false; }
        let path = crate::slug::normalize_separators(path);
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        let folder = folder.rsplit('/').next().unwrap_or(folder);
        crate::source_edit::policy::is_excluded_from_pages(&path.to_lowercase())
            || (self.is_guest(&path) && (crate::home::is_home_file(stem.trim(), folder) || name.contains("(conflicted copy")))
    }

    /// The named folders that are none of `folders`, paths under the site folder.
    /// One inside a guest folder is not missed: a visitor can delete it, and one
    /// visitor must not stop every publish.
    pub fn missing_from<'a>(&self, folders: impl IntoIterator<Item = &'a str>) -> Vec<&str> {
        let there: std::collections::HashSet<String> = folders.into_iter().map(folded).collect();
        let below_guest = |name: &str| self.guest.iter().any(|folder| name.strip_prefix(folder.as_str()).is_some_and(|rest| rest.starts_with('/')));
        self.plain.iter().chain(&self.guest).map(String::as_str).filter(|name| !there.contains(*name) && !below_guest(name)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(plain: &[&str], guest: &[&str]) -> Result<PlainFolders, String> {
        let owned = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        PlainFolders::new(&owned(plain), &owned(guest))
    }

    #[test]
    fn a_folder_holds_everything_beneath_it_however_its_name_is_spelled() {
        let set = folders(&["./Geschenke/"], &["Wünsche/Neu"]).unwrap();
        for path in ["Geschenke", "Geschenke/a.md", "geschenke/Gruppe/a.md", "Geschenke\\a.md"] {
            assert!(set.is_plain(path), "{path}");
            assert!(!set.is_guest(path), "{path}");
        }
        for path in ["Wu\u{308}nsche/Neu", "Wu\u{308}nsche/Neu/a.md", "WÜNSCHE/neu/a.md"] {
            assert!(set.is_plain(path) && set.is_guest(path), "{path}");
        }
        // Below a guest folder only a folder the settings name is read.
        for path in ["WÜNSCHE/neu/tief/a.md", "wünsche/neu/tief/mehr/a.md"] {
            assert!(set.in_guest_tree(path) && !set.is_plain(path) && !set.is_guest(path), "{path}");
        }
        for path in ["", "index.md", "Geschenkeliste/a.md", "Mehr/Geschenke/a.md", "Wünsche/a.md"] {
            assert!(!set.is_plain(path), "{path}");
        }
    }

    #[test]
    fn only_the_index_of_a_folder_that_is_not_a_guest_folder_keeps_its_meaning() {
        let set = folders(&["Geschenke", "de"], &["Geschenke/Neu"]).unwrap();
        for path in ["Geschenke/Neu/index.md", "Geschenke/Neu/README.md", "Geschenke/Neu/index.en.md", "Geschenke/Neu/neu.md",
            "Geschenke/Neu/ index.md", "Geschenke/Neu/Kiste (conflicted copy 2).md", "de/footer.md", "de/Footer.md", "de/welcome-email.md"] {
            assert!(set.is_reserved_name(path), "{path}");
        }
        for path in ["Geschenke/index.md", "Geschenke/Gruppe/gruppe.md", "Geschenke/Neu/gabe.md", "Geschenke/Neu/Iconic Bar.md", "footer.md", "index.md"] {
            assert!(!set.is_reserved_name(path), "{path}");
        }
    }

    #[test]
    fn a_name_outside_the_site_or_for_all_of_it_is_refused() {
        for name in ["", " ", ".", "/", "/etc", "..", "a/../../b", "..\\b"] {
            assert_eq!(folders(&[], &[name]), Err(name.to_string()));
        }
    }

    #[test]
    fn a_folder_inside_a_guest_folder_that_is_gone_stops_nothing() {
        let set = folders(&["Geschenke"], &["Geschenke/Neu", "Geschenke/Neu/Alt", "Gäste"]).unwrap();
        assert_eq!(set.missing_from(["Geschenke", "Geschenke/Neu", "Gäste"]), Vec::<&str>::new());
        assert_eq!(set.missing_from(["Geschenke", "Geschenke/Neu/Alt", "Gäste"]), ["geschenke/neu"]);
        assert_eq!(set.missing_from(["Geschenke", "Geschenke/Neu", "Geschenke/Neu/Alt"]), ["gäste"]);
    }

    #[test]
    fn a_renamed_or_misspelled_folder_is_missing_and_a_decomposed_one_is_not() {
        let set = folders(&["Geschenke"], &["Geschenke/Für alle"]).unwrap();
        assert!(set.missing_from(["Geschenke", "Geschenke/Fu\u{308}r Alle"]).is_empty());
        assert_eq!(set.missing_from(["Geschenke", "Geschenke/Für Alle neu"]), ["geschenke/für alle"]);
        assert_eq!(set.missing_from(["Geschenk", "Geschenke/Für alle"]), ["geschenke"]);
    }
}
