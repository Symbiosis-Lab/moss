//! Home file detection for the moss content model.
//!
//! Defines which filenames are recognized as a folder's "home" (index) page.
//! This is part of moss's content model — all generators and SSG plugins use
//! these conventions, ensuring consistent folder structure regardless of which
//! SSG backend is active.
//!
//! # Priority Order
//!
//! When multiple home file candidates exist in the same folder, the first
//! match in `INDEX_STEMS` wins:
//!
//! 1. `index` — standard convention
//! 2. `readme` — Git/GitHub convention
//! 3. `_index` — Hugo convention
//! 4. `main` — general fallback
//!
//! All matching is case-insensitive: `README.md`, `Index.md`, `MAIN.md` all match.

/// Recognized file stems (case-insensitive) that act as a folder's index page.
/// Priority order: first match wins when multiple candidates exist.
///
/// This is the single source of truth for home file detection across the entire
/// moss codebase. The Tauri layer, content graph, and SSG plugins all derive
/// their behavior from this constant.
pub const INDEX_STEMS: &[&str] = &["index", "readme", "_index", "main"];

/// Known language codes — the SINGLE list governing every "is this a language?"
/// decision in moss: which top-level folder is a language tree
/// ([`lang_tree_prefix`], used by the build's `has_language_trees` AND the email
/// audience picker), which filename suffix is a language suffix
/// ([`strip_lang_suffix`]), and which folder/file is a home page.
///
/// This is moss's file-system-driven judge of a site's languages: a top-level
/// folder named one of these codes IS that language. Extend this list (and only
/// this list) to recognize a new language tree — there is no second allowlist.
///
/// This is a hardcoded list used only in moss-core (which has no access to the
/// i18n module). Bare `"zh"` is accepted as shorthand for Simplified Chinese
/// (`zh-hans`); the normalization from `zh` → `zh-hans` happens in the i18n
/// layer (`Language::from_code`), not here. This list only governs which codes
/// are recognized as languages at all.
const KNOWN_LANGUAGES: &[(&str, &str)] = &[
    // (code, endonym). The endonym is what a language switcher shows for a
    // language moss has no interface for: a reader who wants the French
    // edition is looking for "Français", not "FR". English and the two Chinese
    // editions keep their own short chips (`i18n`'s `Language::display_name`),
    // and German's chip is this same endonym, so this column is only consulted
    // for the rest.
    //
    // One table, not a list plus a lookup: a code with no endonym would render
    // a blank chip, and the two could only drift apart.

    // ISO-639-1 two-letter codes (most common languages)
    ("en", "English"), ("zh", "中文"), ("ja", "日本語"), ("ko", "한국어"),
    ("de", "Deutsch"), ("fr", "Français"), ("es", "Español"), ("it", "Italiano"),
    ("pt", "Português"), ("ru", "Русский"), ("ar", "العربية"), ("hi", "हिन्दी"),
    ("tr", "Türkçe"), ("pl", "Polski"), ("nl", "Nederlands"), ("sv", "Svenska"),
    ("da", "Dansk"), ("fi", "Suomi"), ("no", "Norsk"), ("cs", "Čeština"),
    ("hu", "Magyar"), ("ro", "Română"), ("el", "Ελληνικά"), ("vi", "Tiếng Việt"),
    ("th", "ไทย"), ("id", "Bahasa Indonesia"), ("he", "עברית"), ("uk", "Українська"),
    ("bg", "Български"), ("hr", "Hrvatski"), ("sr", "Српски"), ("sk", "Slovenčina"),
    ("sl", "Slovenščina"), ("et", "Eesti"), ("lv", "Latviešu"), ("lt", "Lietuvių"),
    // Less common but real-use language codes (Welsh, Maori, Tibetan, Scots
    // Gaelic, Basque, Catalan, Galician, Swahili) — keeps the long-tail
    // surprise rate low without expanding to all of ISO-639.
    ("cy", "Cymraeg"), ("mi", "Māori"), ("bo", "བོད་སྐད་"), ("gd", "Gàidhlig"),
    ("eu", "Euskara"), ("ca", "Català"), ("gl", "Galego"), ("sw", "Kiswahili"),
    // Region/script-tagged variants seen in practice.
    ("zh-hans", "简体中文"), ("zh-hant", "繁體中文"), ("zh-cn", "简体中文"),
    ("zh-tw", "繁體中文"), ("pt-br", "Português (Brasil)"),
    ("en-us", "English (US)"), ("en-gb", "English (UK)"),
    ("de-de", "Deutsch (Deutschland)"), ("de-at", "Deutsch (Österreich)"),
    ("de-ch", "Deutsch (Schweiz)"),
];


/// Every language code moss recognizes as a language tree or filename suffix.
///
/// Exposed so `moss describe --json` can publish the allowlist. An agent asked
/// to add an edition has to pick the directory name *before* it can build and
/// see whether the name worked, and an unrecognized name fails silently — the
/// tree is treated as ordinary content, so there is no switcher, no `<html
/// lang>`, and no error. Inventing `english/` is the documented failure. This
/// list is the only allowlist, so publishing it is what makes the guidance
/// ("use one of these") checkable rather than a claim the agent has to trust.
pub fn known_language_codes() -> Vec<&'static str> {
    KNOWN_LANGUAGES.iter().map(|(code, _)| *code).collect()
}

/// If `path` is rooted under a known language-tree directory (e.g.
/// `"zh-hans/about.md"`), return that directory component (e.g. `"zh-hans"`).
///
/// Returns `None` when the path has no parent directory (root-level file)
/// or when the first path component is not a recognized language code.
/// Matching is case-insensitive.
///
/// Used by wikilink resolution to prefer same-language-tree candidates.
///
/// ```
/// use moss_core::home::lang_tree_prefix;
/// assert_eq!(lang_tree_prefix("zh-hans/about.md"), Some("zh-hans"));
/// assert_eq!(lang_tree_prefix("ZH-HANS/about.md"), Some("ZH-HANS"));
/// assert_eq!(lang_tree_prefix("fr/deep/page.md"), Some("fr"));
/// assert_eq!(lang_tree_prefix("posts/hello.md"), None);
/// assert_eq!(lang_tree_prefix("index.md"), None);
/// assert_eq!(lang_tree_prefix(""), None);
/// ```
pub fn lang_tree_prefix(path: &str) -> Option<&str> {
    let first = path.split('/').next()?;
    // Must have at least one more component after it (so it's a directory).
    if first.len() == path.len() {
        return None;
    }
    if is_known_language_code(first) {
        Some(first)
    } else {
        None
    }
}

/// The edition a path belongs to: its language tree, or `None` for the default
/// edition (root paths, and a tree in the site's own language, see
/// [`is_site_language`]). With `site_lang` `""`, every tree is an edition
/// ([`root_language`]).
///
/// ```
/// use moss_core::home::edition_of;
/// assert_eq!(edition_of("de/About.md", "en"), Some("de"));
/// assert_eq!(edition_of("en/About.md", "en-US"), None);
/// assert_eq!(edition_of("About.md", "en"), None);
/// ```
pub fn edition_of<'a>(path: &'a str, site_lang: &str) -> Option<&'a str> {
    lang_tree_prefix(path).filter(|tree| !is_site_language(tree, site_lang))
}

/// Whether a language tree is in the site's own language: the same primary
/// language, with Chinese split by script, since `zh-hans/` and `zh-hant/` are
/// two editions while `en/` serves an `en-US` site.
///
/// ```
/// use moss_core::home::is_site_language;
/// assert!(is_site_language("en", "en-US"));
/// assert!(is_site_language("zh-hans", "zh-CN"));
/// assert!(is_site_language("zh-hans", "zh"));
/// assert!(!is_site_language("zh-hant", "zh-CN"));
/// assert!(is_site_language("zh-tw", "zh-Hant"));
/// assert!(!is_site_language("fr", "en"));
/// assert!(is_site_language("zh-hans", "zh-Hans-HK"));
/// ```
pub fn is_site_language(tree: &str, site_lang: &str) -> bool {
    language_bucket(tree) == language_bucket(site_lang)
}

/// The language of the default edition: `site_lang`, or `""` when the site
/// root only chooses a language. That is a site with two or more language
/// trees and no page outside them, `root_pages` being every page but the
/// root's home and layout slots. With no root pages for the site language to
/// own, its tree is an edition like the others.
///
/// ```
/// use moss_core::home::root_language;
/// assert_eq!(root_language("en", ["en/About.md", "de/Über.md"]), "");
/// assert_eq!(root_language("en", ["en/About.md", "Events/Concert.md"]), "en");
/// assert_eq!(root_language("en", ["en/About.md", "en/Posts/A.md"]), "en");
/// assert_eq!(root_language("en", ["About.md"]), "en");
/// assert_eq!(root_language("en", [] as [&str; 0]), "en");
/// ```
pub fn root_language<'a, 'p>(site_lang: &'a str, root_pages: impl IntoIterator<Item = &'p str>) -> &'a str {
    let mut trees: Vec<String> = Vec::new();
    for path in root_pages {
        let Some(tree) = lang_tree_prefix(path) else { return site_lang };
        let tree = tree.to_ascii_lowercase();
        if !trees.contains(&tree) {
            trees.push(tree);
        }
    }
    if trees.len() > 1 { "" } else { site_lang }
}

/// A tag's primary language in lower case; Chinese as `zh-hans` or `zh-hant`.
fn language_bucket(tag: &str) -> String {
    let tag = tag.to_ascii_lowercase();
    let mut subtags = tag.split(['-', '_']);
    let primary = subtags.next().unwrap_or("").to_string();
    if primary != "zh" {
        return primary;
    }
    // An explicit script wins over the region: zh-Hans-HK is simplified.
    let rest: Vec<&str> = subtags.collect();
    let traditional = if rest.contains(&"hans") {
        false
    } else {
        rest.iter().any(|s| matches!(*s, "hant" | "tw" | "hk" | "mo"))
    };
    if traditional { "zh-hant".to_string() } else { "zh-hans".to_string() }
}

/// Which edition of one site each path is in, built once per build from the
/// site language and the addresses of the site's own pages.
///
/// A segment spelled like a language code is an edition only when some page
/// of the site sits in a tree by that name: a term kind keyed `he` publishes
/// `/he/…` pages that belong to the default edition.
///
/// ```
/// use moss_core::home::Editions;
/// let editions = Editions::new("en", ["de/about/index.html", "en/show/index.html", "posts/a/index.html"]);
/// assert_eq!(editions.of("de/partners/ada/index.html"), "de");
/// assert_eq!(editions.of("en/show/index.html"), "");
/// assert_eq!(editions.of("he/ada/index.html"), "");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Editions {
    trees: Vec<String>,
}

impl Editions {
    pub fn new<'a>(site_lang: &str, page_paths: impl IntoIterator<Item = &'a str>) -> Self {
        let mut trees: Vec<String> = page_paths
            .into_iter()
            .filter_map(|path| edition_of(path, site_lang))
            .map(str::to_ascii_lowercase)
            .collect();
        trees.sort_unstable();
        trees.dedup();
        Self { trees }
    }

    /// The edition `path` is in: its tree in lower case, `""` for the default
    /// edition.
    pub fn of(&self, path: &str) -> String {
        let first = path.split('/').next().unwrap_or("").to_ascii_lowercase();
        if path.len() > first.len() && self.trees.contains(&first) { first } else { String::new() }
    }
}

/// True for a root-level homepage url_path: `index.html` or `<seg>/index.html`
/// where `<seg>` is a language tree (exactly one segment before index.html).
/// `<lang>/sub/index.html` is a sub-page, not a language root.
pub fn is_language_root(url_path: &str) -> bool {
    if url_path == "index.html" {
        return true;
    }
    match url_path.strip_suffix("/index.html") {
        // Single segment (no further '/') AND a recognized language tree.
        Some(prefix) => {
            !prefix.contains('/') && lang_tree_prefix(url_path).is_some()
        }
        None => false,
    }
}

/// True when `path` sits at the top of its edition: directly at the site root,
/// or directly inside an edition's language tree (`"de/About.md"`). The default
/// language's own tree is no edition, so nothing in it is top level.
///
/// An edition's top level plays the part the site root plays for the default
/// language: its pages join that edition's navigation and are left out of that
/// edition's home listing.
///
/// ```
/// use moss_core::home::is_edition_top_level;
/// assert!(is_edition_top_level("About.md", "en"));
/// assert!(is_edition_top_level("de/About.md", "en"));
/// assert!(!is_edition_top_level("en/About.md", "en"));
/// assert!(!is_edition_top_level("de/Partners/Ada.md", "en"));
/// assert!(!is_edition_top_level("posts/hello.md", "en"));
/// ```
pub fn is_edition_top_level(path: &str, site_lang: &str) -> bool {
    match path.split_once('/') {
        Some((_, rest)) => edition_of(path, site_lang).is_some() && !rest.contains('/'),
        None => true,
    }
}

/// Strip a known language suffix from a file stem.
///
/// Returns the bare stem if the suffix after the last `.` is a recognized
/// language code, otherwise returns `None`.
///
/// ```
/// assert_eq!(moss_core::home::strip_lang_suffix("index.zh-hans"), Some("index"));
/// assert_eq!(moss_core::home::strip_lang_suffix("index.v2"), None);
/// assert_eq!(moss_core::home::strip_lang_suffix("index"), None);
/// ```
pub fn strip_lang_suffix(stem: &str) -> Option<&str> {
    let (head, suffix) = stem.rsplit_once('.')?;
    if is_known_language_code(suffix) {
        Some(head)
    } else {
        None
    }
}

/// The language suffix itself — the other half of [`strip_lang_suffix`].
///
/// ```
/// assert_eq!(moss_core::home::lang_suffix("index.ja"), Some("ja"));
/// assert_eq!(moss_core::home::lang_suffix("index.v2"), None);
/// ```
pub fn lang_suffix(stem: &str) -> Option<&str> {
    let (_, suffix) = stem.rsplit_once('.')?;
    if is_known_language_code(suffix) {
        Some(suffix)
    } else {
        None
    }
}

/// Whether `code` is a language moss recognizes at all.
///
/// "Recognizes" is a wider question than "has an interface for". moss ships UI
/// strings in four languages; it recognizes ~50 as tree names and filename
/// suffixes. A `ja/` tree is real — wikilinks resolve within it,
/// [`strip_lang_suffix`] honors it, [`lang_tree_prefix`] returns it — it simply
/// gets the default edition's chrome, because there are no Japanese strings to
/// render it with. Keeping the two questions apart is what stopped a Japanese
/// page being served as `lang="zh-Hant"`.
///
/// ```
/// assert!(moss_core::home::is_known_language_code("ja"));
/// assert!(moss_core::home::is_known_language_code("ZH-Hant"));
/// assert!(!moss_core::home::is_known_language_code("english"));
/// ```
pub fn is_known_language_code(code: &str) -> bool {
    let code = code.to_lowercase();
    KNOWN_LANGUAGES.iter().any(|(c, _)| *c == code)
}

/// The language's name in ITSELF — `Deutsch`, not `German` and not `DE`.
///
/// `None` only for a code outside the allowlist, which the callers on the
/// switcher path have already rejected. Case-insensitive, because a tag
/// arrives here canonicalized (`en-GB`) while the table is keyed lowercase.
pub fn endonym(code: &str) -> Option<&'static str> {
    let code = code.to_lowercase();
    KNOWN_LANGUAGES.iter().find(|(c, _)| *c == code).map(|(_, name)| *name)
}

/// Check if a filename stem (without extension) is a recognized home file.
///
/// Matching is case-insensitive.
///
/// ```
/// assert!(moss_core::home::is_index_stem("index"));
/// assert!(moss_core::home::is_index_stem("README"));
/// assert!(!moss_core::home::is_index_stem("about"));
/// ```
pub fn is_index_stem(stem: &str) -> bool {
    INDEX_STEMS.contains(&stem.to_lowercase().as_str())
}

/// An index stem in any language: `index`, `readme`, and their
/// language-suffixed forms like `index.zh-hans`. Matching is case-insensitive.
///
/// Separate from [`is_home_file`] because the two answer different questions.
/// This one asks whether the stem is boilerplate — a name carrying no text
/// worth keeping, so a caller may reach for the folder's name instead.
/// `is_home_file` also says yes to a self-named folder note, whose stem IS
/// the title; a caller that conflates the two throws that title away.
///
/// ```
/// assert!(moss_core::home::is_index_stem_any_lang("index.zh-hans"));
/// assert!(moss_core::home::is_index_stem_any_lang("README"));
/// assert!(!moss_core::home::is_index_stem_any_lang("Garden Path"));
/// ```
pub fn is_index_stem_any_lang(stem: &str) -> bool {
    is_index_stem(stem) || strip_lang_suffix(stem).is_some_and(is_index_stem)
}

/// Check if a file stem acts as a home/index file in a given folder context.
///
/// Returns true for any [`is_index_stem_any_lang`] stem, and also for a
/// self-named folder note. Matching is case-insensitive.
pub fn is_home_file(stem: &str, parent_folder_name: &str) -> bool {
    if is_index_stem_any_lang(stem) {
        return true;
    }

    // Self-named folder note. Compared as slugs, not raw lowercase strings:
    // a folder on disk is conventionally kebab-case (`garden-path/`) while
    // the note inside it carries the human title (`Garden Path.md`) — the
    // same normalization `generate_slug` already applies to every URL
    // segment in the site. A raw-string compare never matched that pair
    // (a real site's root folder-note): the file silently
    // stopped being the folder's home and fell back to an ordinary slugged
    // page, which is what let a ROOT vault with no other home candidate
    // synthesize an empty index at `/`.
    !parent_folder_name.is_empty()
        && crate::content_graph::generate_slug(stem) == crate::content_graph::generate_slug(parent_folder_name)
}

/// Find the home file among filenames, with folder-name awareness.
///
/// Like [`detect_home_file`], but also recognizes self-named folder notes
/// (e.g., `recipes.md` inside a folder named `recipes`). Priority order:
///
/// 1. INDEX_STEMS × .md (index.md > readme.md > _index.md > main.md)
/// 2. Language-suffixed index stems × .md (index.zh-hans.md > readme.en.md > ...)
/// 3. index.{pages,docx}
/// 4. Self-named: `foldername.md` (where foldername matches parent folder)
/// 5. First document alphabetically
pub fn detect_home_file_in_folder<'a>(
    filenames: &[&'a str],
    folder_name: &str,
) -> Option<&'a str> {
    // Priority 1: bare index stems × .md
    for stem in INDEX_STEMS {
        let target_md = format!("{}.md", stem);
        if let Some(&f) = filenames.iter().find(|f| f.to_lowercase() == target_md) {
            return Some(f);
        }
    }

    // Priority 2: language-suffixed index stems × .md
    // e.g., index.zh-hans.md, readme.en.md
    for stem in INDEX_STEMS {
        if let Some(&f) = filenames.iter().find(|f| {
            let lower = f.to_lowercase();
            if let Some(name_without_ext) = lower.strip_suffix(".md") {
                if let Some(bare) = strip_lang_suffix(name_without_ext) {
                    return bare == *stem;
                }
            }
            false
        }) {
            return Some(f);
        }
    }

    // Priority 3: index × non-markdown
    for ext in &["pages", "docx"] {
        let target = format!("index.{}", ext);
        if let Some(&f) = filenames.iter().find(|f| f.to_lowercase() == target) {
            return Some(f);
        }
    }

    // Priority 4: self-named folder note. Slug-compared, not raw-lowercase —
    // see `is_home_file`'s comment: a kebab-case folder (`garden-path/`)
    // and the titled note inside it (`Garden Path.md`) are the same
    // identity once normalized through the same `generate_slug` every URL
    // segment already goes through.
    let folder_slug = crate::content_graph::generate_slug(folder_name);
    if let Some(&f) = filenames.iter().find(|f| {
        let lower = f.to_lowercase();
        match lower.strip_suffix(".md") {
            Some(stem) => crate::content_graph::generate_slug(stem) == folder_slug,
            None => false,
        }
    }) {
        return Some(f);
    }

    // Priority 5: first document alphabetically
    let mut doc_files: Vec<&&str> = filenames
        .iter()
        .filter(|f| {
            let lower = f.to_lowercase();
            lower.ends_with(".md")
                || lower.ends_with(".pages")
                || lower.ends_with(".docx")
                || lower.ends_with(".doc")
        })
        .collect();
    doc_files.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));

    doc_files.first().map(|f| **f)
}

/// Marker-aware variant of [`detect_home_file_in_folder`].
///
/// A file whose frontmatter carries the `home: true` marker wins over every
/// filename-based rule, mirroring the renderer's *marker-based* election order
/// (marker › index › self-named › fallback). This keeps plugin-facing
/// detection in agreement with the built site even across folder renames: a
/// marked file stays the home when its name no longer matches the folder.
///
/// Note: this does NOT replicate the renderer's translation-inheritance
/// promotion (a marker-less translation of a marked home inheriting home-ness);
/// only explicit `home: true` markers are honored here.
///
/// `marked` holds the basenames (matched case-insensitively) in this folder
/// whose frontmatter set `home: true`. When several are marked the
/// alphabetically-first wins (deterministic; the build separately warns on
/// multi-home collisions). With no marked files this is identical to
/// [`detect_home_file_in_folder`].
pub fn detect_home_file_in_folder_marked<'a>(
    filenames: &[&'a str],
    folder_name: &str,
    marked: &[&str],
) -> Option<&'a str> {
    if !marked.is_empty() {
        let mut hits: Vec<&'a str> = filenames
            .iter()
            .copied()
            .filter(|f| marked.iter().any(|m| m.eq_ignore_ascii_case(f)))
            .collect();
        hits.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        if let Some(&f) = hits.first() {
            return Some(f);
        }
    }
    detect_home_file_in_folder(filenames, folder_name)
}

/// Resolve the site name from the home page, structurally.
///
/// This is the single decision that both the static `<title>` path and the
/// bundled-SPA `og:title` path route through, so the two never disagree.
///
/// Inputs:
/// - `homepage_filename`: the home file's basename (e.g. `"index.md"`,
///   `"山居.md"`), or `None` when the project has no home page.
/// - `homepage_title`: the home page's title candidate — either the genuine
///   frontmatter `title:` (callers that read frontmatter directly, e.g.
///   `resolve_site_name`) or the pipeline's already-resolved `doc.title` (the
///   render sites). For an index home with no `title:`, the resolved candidate
///   is the folder name; for a genuine `title:` it is that title. `None`/empty when unavailable.
/// - `folder_name`: the project's root folder basename — the structural
///   fallback.
///
/// Decision:
/// 1. No candidate title → `folder_name` (normalized via
///    [`crate::heading::filename_text`] for hyphen/underscore → space).
/// 2. The home file is an index-stem / self-named folder note AND the candidate
///    is a bare stem fallback (equals the folder-name fallback, or is itself a
///    raw index stem like "index"/"readme") → `folder_name`. This is the
///    STRUCTURAL guard: it keys off the FILENAME being an index home, so a page
///    GENUINELY titled "Index" in a non-index file is NOT suppressed.
/// 3. Otherwise → the candidate title (a genuine user-chosen title, including a
///    `title:` set on an index home).
pub fn site_name(
    homepage_filename: Option<&str>,
    homepage_title: Option<&str>,
    folder_name: &str,
) -> String {
    let folder_label = crate::heading::filename_text(folder_name);
    let folder_label = if folder_label.is_empty() {
        folder_name.to_string()
    } else {
        folder_label
    };

    let title = match homepage_title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t,
        None => return folder_label, // (1)
    };

    let is_index_home = homepage_filename
        .map(|f| {
            let stem = std::path::Path::new(f)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(f);
            is_home_file(stem, folder_name)
        })
        .unwrap_or(false);

    // (2) Structural guard: only on an index/self-named home, and only when the
    // candidate is a filename fallback (the resolved folder-name fallback, or a
    // bare index stem that leaked from a non-root-aware path). A genuine title:
    // on an index home (candidate != fallback, not a raw stem) flows to (3).
    if is_index_home && (title == folder_label || is_index_stem(title)) {
        return folder_label;
    }

    title.to_string() // (3)
}

/// Find the home file among a list of filenames in a single folder.
///
/// Convenience wrapper around [`detect_home_file_in_folder`] without
/// folder-name context. Self-named folder notes won't be recognized;
/// use `detect_home_file_in_folder` when the folder name is available.
pub fn detect_home_file<'a>(filenames: &[&'a str]) -> Option<&'a str> {
    detect_home_file_in_folder(filenames, "")
}

/// The language codes used by folder-index synthesis and the build's interface
/// language resolver. This intentionally differs from the broader edition list.
pub fn folder_language_code(code: &str) -> Option<&'static str> {
    let lower = code.to_lowercase();
    if lower == "de" || lower.starts_with("de-") { return Some("de"); }
    match lower.as_str() {
        "en" => Some("en"),
        "zh" | "zh-hans" | "zh-cn" => Some("zh-hans"),
        "zh-hant" | "zh-tw" => Some("zh-hant"),
        _ => None,
    }
}

/// The directory an edition in `tag` is published under: the code
/// [`folder_language_code`] folds it to (`zh-CN` to `zh-hans`, `de-AT` to
/// `de`), else the tag itself. Whether a page is in the site's own edition is
/// [`is_site_language`]'s answer, not a comparison of these codes.
///
/// ```
/// assert_eq!(moss_core::home::edition_code("zh-Hans"), "zh-hans");
/// assert_eq!(moss_core::home::edition_code("pt-BR"), "pt-br");
/// ```
pub fn edition_code(tag: &str) -> String {
    folder_language_code(tag).map_or_else(|| tag.to_lowercase(), str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- is_index_stem ---

    #[test]
    fn test_is_index_stem_all_recognized() {
        assert!(is_index_stem("index"));
        assert!(is_index_stem("readme"));
        assert!(is_index_stem("_index"));
        assert!(is_index_stem("main"));
    }

    #[test]
    fn test_is_index_stem_case_insensitive() {
        assert!(is_index_stem("INDEX"));
        assert!(is_index_stem("README"));
        assert!(is_index_stem("Readme"));
        assert!(is_index_stem("MAIN"));
        assert!(is_index_stem("_Index"));
    }

    #[test]
    fn test_is_index_stem_rejects_non_stems() {
        assert!(!is_index_stem("about"));
        assert!(!is_index_stem("home"));
        assert!(!is_index_stem(""));
    }

    // --- detect_home_file ---

    #[test]
    fn test_detect_home_index_md_wins() {
        let files = vec!["README.md", "index.md", "main.md"];
        assert_eq!(detect_home_file(&files), Some("index.md"));
    }

    #[test]
    fn test_detect_home_readme_over_underscore_index() {
        let files = vec!["_index.md", "README.md"];
        assert_eq!(detect_home_file(&files), Some("README.md"));
    }

    #[test]
    fn test_detect_home_underscore_index_over_main() {
        let files = vec!["main.md", "_index.md"];
        assert_eq!(detect_home_file(&files), Some("_index.md"));
    }

    #[test]
    fn test_detect_home_case_insensitive() {
        let files = vec!["INDEX.MD"];
        // Should match even with uppercase
        assert_eq!(detect_home_file(&files), Some("INDEX.MD"));
    }

    #[test]
    fn test_detect_home_index_pages() {
        let files = vec!["index.pages"];
        assert_eq!(detect_home_file(&files), Some("index.pages"));
    }

    #[test]
    fn test_detect_home_md_over_pages() {
        let files = vec!["index.pages", "readme.md"];
        // readme.md (stem priority 2, .md) beats index.pages (non-md fallback)
        assert_eq!(detect_home_file(&files), Some("readme.md"));
    }

    #[test]
    fn test_detect_home_no_candidates() {
        let files = vec!["photo.jpg", "style.css"];
        assert_eq!(detect_home_file(&files), None);
    }

    #[test]
    fn test_detect_home_fallback_to_first_doc_alphabetically() {
        let files = vec!["zebra.md", "about.md"];
        assert_eq!(detect_home_file(&files), Some("about.md"));
    }

    #[test]
    fn test_detect_home_empty_list() {
        let files: Vec<&str> = vec![];
        assert_eq!(detect_home_file(&files), None);
    }

    // --- detect_home_file_in_folder ---

    #[test]
    fn test_detect_self_named_folder_note() {
        let files = vec!["recipes.md", "pasta.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "recipes"),
            Some("recipes.md")
        );
    }

    #[test]
    fn test_index_beats_self_named() {
        let files = vec!["recipes.md", "index.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "recipes"),
            Some("index.md")
        );
    }

    #[test]
    fn test_self_named_case_insensitive() {
        let files = vec!["Recipes.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "recipes"),
            Some("Recipes.md")
        );
    }

    #[test]
    fn test_readme_beats_self_named() {
        let files = vec!["recipes.md", "readme.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "recipes"),
            Some("readme.md")
        );
    }

    #[test]
    fn test_self_named_beats_alphabetical_fallback() {
        // Without folder context, "about.md" wins alphabetically.
        // With folder context, "recipes.md" wins as self-named.
        let files = vec!["about.md", "recipes.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "recipes"),
            Some("recipes.md")
        );
    }

    /// Same fixture as `is_home_file`'s slug test, at the folder-detection
    /// level `compute_home_file_winners` calls: a titled root note beats
    /// alphabetical fallback against its kebab-case folder even though
    /// neither string is a literal substring of the other.
    #[test]
    fn test_self_named_beats_alphabetical_fallback_across_hyphen_and_space() {
        let files = vec!["Archive.md", "Garden Path.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "garden-path"),
            Some("Garden Path.md")
        );
    }

    // --- detect_home_file_in_folder_marked (home: true marker) ---

    #[test]
    fn test_marker_beats_index() {
        // marker › index › self-named: a `home: true` file wins over index.md.
        assert_eq!(
            detect_home_file_in_folder_marked(
                &["index.md", "home.md", "a.md"],
                "anyfolder",
                &["home.md"],
            ),
            Some("home.md")
        );
    }

    #[test]
    fn test_marker_survives_folder_rename() {
        // Folder renamed to "newname": "oldname.md" is no longer self-named, but
        // its `home: true` marker keeps it the home (the rename robustness case).
        assert_eq!(
            detect_home_file_in_folder_marked(&["oldname.md", "b.md"], "newname", &["oldname.md"]),
            Some("oldname.md")
        );
    }

    #[test]
    fn test_no_marker_matches_filename_detection() {
        // Empty marker set → identical to the filename-only detector.
        let files = ["index.md", "z.md"];
        assert_eq!(
            detect_home_file_in_folder_marked(&files, "f", &[]),
            detect_home_file_in_folder(&files, "f"),
        );
    }

    #[test]
    fn test_multiple_markers_pick_alphabetically_first() {
        // Deterministic when several files are marked (build warns separately).
        assert_eq!(
            detect_home_file_in_folder_marked(&["b.md", "a.md"], "f", &["b.md", "a.md"]),
            Some("a.md")
        );
    }

    // --- is_home_file ---

    #[test]
    fn test_is_home_file_index_stem() {
        assert!(is_home_file("index", "anything"));
        assert!(is_home_file("readme", "anything"));
    }

    #[test]
    fn test_is_home_file_self_named() {
        assert!(is_home_file("recipes", "recipes"));
        assert!(is_home_file("山居", "山居"));
    }

    #[test]
    fn test_is_home_file_self_named_case_insensitive() {
        assert!(is_home_file("Recipes", "recipes"));
        assert!(is_home_file("recipes", "Recipes"));
    }

    /// A site's root folder-note: a titled file (`Garden
    /// Path.md`, spaces and capitals) inside a kebab-case vault folder
    /// (`garden-path/`). Both slugify to the same string, so this is the
    /// same self-named identity a raw lowercase compare cannot see.
    #[test]
    fn test_is_home_file_self_named_across_case_space_and_hyphen() {
        assert!(is_home_file("garden path", "garden-path"));
        assert!(is_home_file("Garden Path", "garden-path"));
    }

    /// The slug normalization must not turn genuinely different names into a
    /// false match — only names that collapse to the same slug are "the
    /// same" self-named note.
    #[test]
    fn test_is_home_file_self_named_slug_mismatch_still_rejected() {
        assert!(!is_home_file("archive", "garden-path"));
        assert!(!is_home_file("garden paths", "garden-path"));
    }

    #[test]
    fn test_is_home_file_no_match() {
        assert!(!is_home_file("about", "recipes"));
        assert!(!is_home_file("about", ""));
    }

    #[test]
    fn test_is_home_file_empty_folder_name() {
        // Empty folder name should not match anything except index stems
        assert!(is_home_file("index", ""));
        assert!(!is_home_file("about", ""));
    }

    #[test]
    fn test_in_folder_delegates_to_detect_home_file_for_index_stems() {
        // When index stems exist, folder name doesn't matter
        let files = vec!["index.md", "other.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "myfolder"),
            Some("index.md")
        );
    }

    // --- i18n: language-suffixed home files ---

    #[test]
    fn test_is_home_file_with_zh_hans_suffix() {
        assert!(is_home_file("index.zh-hans", "anything"));
    }

    #[test]
    fn test_is_home_file_with_en_suffix() {
        assert!(is_home_file("index.en", "anything"));
    }

    #[test]
    fn test_is_home_file_with_zh_hant_suffix() {
        assert!(is_home_file("readme.zh-hant", "anything"));
    }

    #[test]
    fn test_is_home_file_non_language_suffix_rejected() {
        // "v2" is not a language code — should NOT be treated as home file
        assert!(!is_home_file("index.v2", "anything"));
    }

    #[test]
    fn test_detect_home_bare_stem_wins_over_lang_suffix() {
        // When both bare index.md and index.zh-hans.md exist, bare wins
        let files = vec!["index.md", "index.zh-hans.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "root"),
            Some("index.md")
        );
    }

    #[test]
    fn test_detect_home_lang_suffix_recognized_when_no_bare() {
        // When only a language-suffixed index exists, it should still be home
        let files = vec!["index.zh-hans.md", "about.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "root"),
            Some("index.zh-hans.md")
        );
    }

    // --- Task 2.6: `zh` as shorthand for `zh-hans` ---

    #[test]
    fn test_strip_lang_suffix_zh_shorthand_accepted() {
        // `.zh` should be recognized as a language suffix (shorthand for zh-hans)
        assert_eq!(strip_lang_suffix("about.zh"), Some("about"));
    }

    #[test]
    fn test_strip_lang_suffix_zh_hans_still_works() {
        // Backward compat: zh-hans still works
        assert_eq!(strip_lang_suffix("about.zh-hans"), Some("about"));
    }

    #[test]
    fn test_strip_lang_suffix_zh_hant_still_works() {
        // zh-hant stays distinct (strip_lang_suffix only returns stem)
        assert_eq!(strip_lang_suffix("about.zh-hant"), Some("about"));
    }

    #[test]
    fn test_strip_lang_suffix_zh_tw_still_works() {
        // zh-tw stays distinct (strip_lang_suffix only returns stem)
        assert_eq!(strip_lang_suffix("about.zh-tw"), Some("about"));
    }

    #[test]
    fn test_is_home_file_with_zh_shorthand_suffix() {
        // `index.zh.md` stem is `index.zh` — should be recognized as home
        assert!(is_home_file("index.zh", "anything"));
    }

    #[test]
    fn test_detect_home_zh_shorthand_recognized() {
        // index.zh.md (shorthand) should be recognized as home when no bare exists
        let files = vec!["index.zh.md", "about.md"];
        assert_eq!(
            detect_home_file_in_folder(&files, "root"),
            Some("index.zh.md")
        );
    }

    // --- site_name: one structural decision for <title> + og:title ---

    #[test]
    fn test_site_name_root_index_no_title_uses_folder() {
        // The bug: a root index.md with no frontmatter title. Post root-aware
        // fix the title is already "My Site", but even if a stem leaked in,
        // the structural index-stem check resolves to the folder name.
        assert_eq!(
            site_name(Some("index.md"), Some("My Site"), "My Site"),
            "My Site"
        );
        assert_eq!(site_name(Some("index.md"), Some("index"), "My Site"), "My Site");
        assert_eq!(site_name(Some("index.md"), None, "My Site"), "My Site");
    }

    #[test]
    fn test_site_name_frontmatter_title_on_index_home_wins() {
        // A genuine `title: My Blog` on a root `index.md` must be the site name
        // — the structural index-stem guard only fires for stem FALLBACKS, not
        // real titles.
        assert_eq!(
            site_name(Some("index.md"), Some("My Blog"), "site-folder"),
            "My Blog"
        );
    }

    #[test]
    fn test_site_name_titled_index_not_suppressed() {
        // A page GENUINELY titled "Index" living in a non-index file must keep
        // its title — the old value-string heuristic wrongly suppressed this.
        assert_eq!(
            site_name(Some("about.md"), Some("Index"), "My Site"),
            "Index"
        );
    }

    #[test]
    fn test_site_name_frontmatter_title_wins_for_article_home() {
        // A self-named or non-index home file with a real title keeps it.
        assert_eq!(
            site_name(Some("about.md"), Some("My Blog"), "folder"),
            "My Blog"
        );
    }

    #[test]
    fn test_site_name_self_named_home_uses_folder() {
        // `recipes/recipes.md` style self-named home — folder name wins.
        assert_eq!(
            site_name(Some("recipes.md"), Some("recipes"), "recipes"),
            "recipes"
        );
    }

    #[test]
    fn test_site_name_no_homepage_falls_back_to_folder() {
        assert_eq!(site_name(None, None, "My Site"), "My Site");
    }

    #[test]
    fn test_site_name_folder_name_normalized() {
        // Folder name hyphens/underscores normalize to spaces.
        assert_eq!(site_name(Some("index.md"), None, "my-site"), "my site");
    }

    #[test]
    fn test_site_name_readme_home_uses_folder() {
        assert_eq!(
            site_name(Some("README.md"), Some("README"), "Docs"),
            "Docs"
        );
    }

    /// A real site end to end (moss's 2026-09-14 fix): a self-named
    /// root folder-note whose stem case doesn't match the disk folder name
    /// must keep its own casing as the site name. `homepage_title` here is
    /// the pipeline's already-resolved `doc.title`, i.e. the output of
    /// `heading::filename_text_with_root` once that function stops
    /// substituting the folder name for a self-named note.
    #[test]
    fn test_site_name_self_named_mismatched_case_keeps_own_title() {
        assert_eq!(
            site_name(
                Some("Garden Path.md"),
                Some("Garden Path"),
                "garden-path"
            ),
            "Garden Path"
        );
    }
}
