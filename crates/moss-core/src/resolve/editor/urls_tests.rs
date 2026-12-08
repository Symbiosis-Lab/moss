use super::*;

fn article(source_path: &str) -> Article {
    Article { source_path: source_path.into() }
}

#[test]
fn exact_and_normalized_from_articles_and_pages() {
    let mut m = UrlMap::default();
    m.articles.insert("research/".into(), article("Research.md"));
    m.pages.insert("news/".into(), "News/News.md".into());
    let idx = ArticleMapIndex::from_map(&m);
    assert!(idx.lookup_exact("research/"));
    assert!(idx.lookup_exact("news/"));
    assert!(!idx.lookup_exact("Research/"));
    assert_eq!(idx.lookup_normalized("/Research/"), Some("/research/".into()));
    assert_eq!(idx.resolve_reference_to_url("Research", "main.md"), Some("/research/".into()));
}

#[test]
fn ambiguous_normalized_returns_none() {
    let mut m = UrlMap::default();
    m.articles.insert("research/".into(), article("Research.md"));
    m.articles.insert("RESEARCH/".into(), article("RESEARCH.md"));
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.lookup_normalized("/research/"), None); // ambiguous → silent
}

/// Keys may be stored with a trailing slash, the home page under the empty key;
/// a fragment or query is dropped; the lookup is case-sensitive.
#[test]
fn source_path_for_url_reads_both_key_forms_and_drops_fragment_and_query() {
    let mut m = UrlMap::default();
    m.articles.insert("research/".into(), article("Research.md"));
    m.pages.insert("news/".into(), "News/News.md".into());
    m.pages.insert(String::new(), "main.md".into());
    for (url, source) in [("/research/", Some("Research.md")), ("research/", Some("Research.md")),
        ("/research/#heading", Some("Research.md")), ("/research/?q=foo", Some("Research.md")),
        ("/news/", Some("News/News.md")), ("/", Some("main.md")), ("/nope/", None), ("/Research/", None)] {
        assert_eq!(m.source_path_for_url(url).as_deref(), source, "{url}");
    }
}

/// An article and a page under the same key: the article's source wins.
#[test]
fn source_path_for_url_prefers_an_article_to_a_page() {
    let mut m = UrlMap::default();
    m.articles.insert("about/".into(), article("About.md"));
    m.pages.insert("about".into(), "about/index.md".into());
    assert_eq!(m.source_path_for_url("/about/").as_deref(), Some("About.md"));
}

// ── Folder embeds: the index page's source ─────────────────────────────

#[test]
fn folder_index_source_crosses_a_slug_override_from_either_spelling() {
    // `年鑑/年鑑.md` carries `url: annals`, so the build published it at
    // `annals/`; an author may type either the URL or the on-disk name.
    let mut m = UrlMap::default();
    m.pages.insert("annals/".into(), "年鑑/年鑑.md".into());
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.folder_index_source("年鑑"), Some("年鑑/年鑑.md"));
    assert_eq!(idx.folder_index_source("/annals/"), Some("年鑑/年鑑.md"));
}

#[test]
fn folder_index_source_slugifies_and_ignores_case_and_knows_the_root() {
    let mut m = UrlMap::default();
    m.pages.insert("field-notes/".into(), "Field Notes/index.md".into());
    m.pages.insert("".into(), "index.md".into());
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.folder_index_source("Field Notes"), Some("Field Notes/index.md"));
    assert_eq!(idx.folder_index_source("field notes"), Some("Field Notes/index.md"));
    assert_eq!(idx.folder_index_source(""), Some("index.md"));
}

#[test]
fn folder_index_source_is_none_for_a_synthesized_or_unknown_folder() {
    let mut m = UrlMap::default();
    m.articles.insert("posts/a/".into(), article("posts/a.md"));
    m.generated.push("posts/".into());
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.folder_index_source("posts"), None);
    assert_eq!(idx.folder_index_source("nowhere"), None);
}

// ── Generated pages and moved terms ────────────────────────────────────

/// A synthesized index page (index-less folder, generated term page, the
/// namespace root) is a deployed URL with no source: it resolves exactly and
/// by case, but never by stem — there is nothing to open.
#[test]
fn generated_pages_resolve_without_a_source() {
    let mut m = UrlMap::default();
    m.generated = vec!["writings/".into(), "authors/".into(), "authors/林小滿/".into()];
    let idx = ArticleMapIndex::from_map(&m);
    assert!(idx.lookup_exact("/writings/"));
    assert!(idx.lookup_exact("authors/林小滿"));
    assert_eq!(idx.lookup_normalized("/Writings/"), Some("/writings/".into()));
    assert_eq!(idx.resolve_reference_to_url("writings", "main.md"), None);
    assert_eq!(idx.lookup_moved("/writings/"), None);
}

/// A claimed term's generated URL is gone; the index points it at the claim
/// page. An unclaimed term is not moved, and its generated page still resolves.
#[test]
fn claimed_term_url_is_moved_to_the_claiming_page() {
    let mut m = UrlMap::default();
    m.articles.insert("about/jo/".into(), article("關於/作者/jo.md"));
    m.generated = vec!["authors/".into(), "authors/sorrel/".into()];
    m.moved.insert("authors/林小滿".into(), "about/jo/".into());
    // The home page claiming a term: its pretty URL key is empty, the site root.
    m.moved.insert("tags/home".into(), String::new());
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.lookup_moved("/tags/home/"), Some("/".into()));
    assert!(!idx.lookup_exact("/authors/林小滿/"), "the generated URL no longer exists");
    assert_eq!(idx.lookup_moved("/authors/林小滿/"), Some("/about/jo/".into()));
    assert_eq!(idx.lookup_moved("/authors/sorrel/"), None);
    assert!(idx.lookup_exact("/authors/sorrel/"));
}

// ── Folder-index wikilinks (UrlMap::folder_indexes) ────────────────────

/// A bare top-level folder with children but no index of its own resolves
/// through `folder_indexes`, case-insensitively — unlike `generated`, which
/// never joins the stem set (see `generated_pages_resolve_without_a_source`).
#[test]
fn folder_index_resolves_bare_and_case_insensitively() {
    let mut m = UrlMap::default();
    m.folder_indexes.insert("writings".into(), "writings".into());
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.resolve_reference_to_url("writings", "main.md"), Some("/writings/".into()));
    assert_eq!(idx.resolve_reference_to_url("Writings", "main.md"), Some("/writings/".into()));
}

/// A page whose filename stem collides with a folder name wins — `by_stem`
/// is checked first and `folder_indexes` is a fallback, so the two maps
/// never merge into one ambiguous bucket.
#[test]
fn a_same_named_page_wins_over_its_folder() {
    let mut m = UrlMap::default();
    m.folder_indexes.insert("writings".into(), "writings".into());
    m.articles.insert("other/writings".into(), article("Other/Writings.md"));
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(
        idx.resolve_reference_to_url("Writings", "main.md"),
        Some("/other/writings/".into()),
        "the page must win, not the folder"
    );
}

/// A bare leaf must not match a nested folder, on the editor as on the build
/// (`by_stem`'s lookup ignores path, so a leaf match would reach past a
/// folder's nesting). The full path still resolves, case-insensitively.
#[test]
fn a_bare_leaf_does_not_match_a_nested_folder_but_the_full_path_does() {
    let mut m = UrlMap::default();
    m.folder_indexes.insert("obsidian/notes".into(), "obsidian/notes".into());
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.resolve_reference_to_url("notes", "main.md"), None);
    assert_eq!(idx.resolve_reference_to_url("obsidian/notes", "main.md"), Some("/obsidian/notes/".into()));
    assert_eq!(idx.resolve_reference_to_url("Obsidian/NOTES", "main.md"), Some("/obsidian/notes/".into()));
}

/// The value is the URL a `url:` override produced, taken verbatim — not
/// re-derived from the directory's own on-disk name.
#[test]
fn folder_index_value_carries_the_override_not_the_directory_name() {
    let mut m = UrlMap::default();
    m.folder_indexes.insert("年鑑".into(), "annals".into());
    let idx = ArticleMapIndex::from_map(&m);
    assert_eq!(idx.resolve_reference_to_url("年鑑", "main.md"), Some("/annals/".into()));
}

/// A declared kind's namespace is not special here: the index reads
/// `generated` and `moved` as opaque strings, with no `authors`/`tags` branch
/// anywhere. Pinned so the next person adding a namespace can see that,
/// rather than inferring it from the absence of a branch.
#[test]
fn people_url_classifies_the_way_authors_url_does() {
    let mut m = UrlMap::default();
    m.articles.insert("ada-lin/".into(), article("ada-lin.md"));
    m.generated = vec!["authors/".into(), "authors/sam-okafor/".into(), "people/".into(), "people/sam-okafor/".into()];
    m.moved.insert("authors/ada-lin".into(), "ada-lin/".into());
    m.moved.insert("people/ada-lin".into(), "ada-lin/".into());
    let idx = ArticleMapIndex::from_map(&m);

    assert_eq!(idx.lookup_moved("/people/ada-lin/"), idx.lookup_moved("/authors/ada-lin/"));
    assert_eq!(idx.lookup_moved("/people/ada-lin/"), Some("/ada-lin/".into()));
    assert_eq!(idx.lookup_exact("/people/sam-okafor/"), idx.lookup_exact("/authors/sam-okafor/"));
    assert!(idx.lookup_exact("/people/sam-okafor/"));
    assert!(idx.lookup_exact("/people/"));
}
