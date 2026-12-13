//! Parity test: `BuildFolderIndex` (the content graph) vs `EditorFolderIndex`
//! (the last build's `ArticleMap` + a vault walk).
//!
//! ## The invariant
//!
//! On a FRESH article map the two agree exactly: `dir_has_markdown_index` and
//! `dir_has_static_index` are equal over the whole query space. Where they
//! cannot agree the editor is deliberately GREENER, never redder: an editor that is
//! redder than the build puts a "not found" underline under working, published
//! content.
//!
//! Two divergences survive and are asserted explicitly below rather than
//! papered over:
//!
//! * `is_dir` on a folder whose URL is an override (`選集` → `collections`): the
//!   editor sees the real directory, the build only knows the URL. Both still
//!   classify `![[/選集]]` as not-found, by different routes.
//! * An ARTICLE's pretty URL (`writings/post/`): the build's document set puts
//!   it at `writings/post/index.html`, so the build calls it a folder listing
//!   and then renders an empty one. The editor seeds its URL half from
//!   `ArticleMap::pages` only, so it declines. Classifying every article URL as
//!   a folder card would be a worse lie than declining.
//!
//! ## Running
//! ```bash
//! cd crates/moss-desktop && cargo test --test reference_parity
//! ```

use moss::build::folder_index::BuildFolderIndex;
use moss::build::scan::article_map::{build_article_map, ArticleMap};
use moss::editor::resolve::asset_resolver::project_graph;
use moss::editor::resolve::folder_index::EditorFolderIndex;
use moss::editor::resolve::url_index::reference_map;
use moss_core::resolve::editor::urls::ArticleMapIndex;
use moss::build::types::ParsedDocument;
use moss::types::content::FileInfo;
use moss_core::content_graph::ContentGraphBuilder;
use moss_core::resolve::folder_class::FolderIndex;
use moss_core::PageKind;
use std::collections::HashMap;
use std::path::Path;

// ─── helpers ────────────────────────────────────────────────────────────────

fn tmp_dir() -> tempfile::TempDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).expect("create target/test-tmp base dir");
    tempfile::TempDir::new_in(&base).expect("create TempDir under target/test-tmp")
}

/// `ParsedDocument` has a `pub(crate)` field, so integration tests cannot use
/// `..Default::default()` — assign fields instead.
fn make_doc(url_path: &str, kind: PageKind, source_path: Option<&str>) -> ParsedDocument {
    let mut p = ParsedDocument::default();
    p.url_path = url_path.to_string();
    p.kind = kind;
    p.source_path = source_path.map(str::to_string);
    p
}

fn make_file(path: &str) -> FileInfo {
    FileInfo {
        path: path.to_string(),
        file_type: path.rsplit('.').next().unwrap_or("").to_lowercase(),
        size: 0,
        modified: None,
    }
}

fn write(root: &Path, rel: &str, body: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

/// One fixture, both indexes derived from it, so the build-side and
/// editor-side inputs cannot drift apart.
struct Fixture {
    tmp: tempfile::TempDir,
    docs: Vec<ParsedDocument>,
    html_files: Vec<FileInfo>,
    map: ArticleMap,
}

fn fixture() -> Fixture {
    let tmp = tmp_dir();
    let root = tmp.path();
    // A folder with an explicit markdown index.
    write(root, "news/index.md", b"# News");
    // A content folder served under a `url:` override (`選集` → `collections`).
    write(root, "選集/選集.md", b"# Collections");
    // A folder with children and NO index file: the build synthesizes one.
    write(root, "writings/post.md", b"# Post");
    // A pre-built app: passthrough subtree, iframe, never a listing.
    write(root, "Resources/app/index.html", b"<html></html>");
    // A language tree: structural, never synthesized.
    write(root, "zh-hans/note.md", b"# Note");

    let source_backed = vec![
        make_doc("news/index.html", PageKind::Folder, Some("news/index.md")),
        make_doc("collections/index.html", PageKind::Folder, Some("選集/選集.md")),
        make_doc("writings/post/index.html", PageKind::Article, Some("writings/post.md")),
        make_doc("zh-hans/note/index.html", PageKind::Article, Some("zh-hans/note.md")),
    ];

    let mut dir_overrides = HashMap::new();
    dir_overrides.insert("選集".to_string(), "collections".to_string());
    let (map, _) = build_article_map(&source_backed, &[], &dir_overrides, &[], &[], &Default::default(), &Default::default());

    // What `build/render/blocking.rs` actually pushes for an index-less
    // directory: `PageKind::Folder` with NO source path. `build_article_map`
    // drops these from `pages` (every `pages` consumer joins to a source
    // file) and records their URLs in `generated` instead; the folder-EMBED
    // path below still reconstructs them from the directory set.
    let mut docs = source_backed;
    docs.push(make_doc("writings/index.html", PageKind::Folder, None));
    docs.push(make_doc("resources/index.html", PageKind::Folder, None));

    Fixture {
        tmp,
        docs,
        html_files: vec![make_file("Resources/app/index.html")],
        map,
    }
}

// ─── Main parity test ───────────────────────────────────────────────────────

#[test]
fn build_and_editor_folder_index_agree() {
    let f = fixture();
    let build_idx = BuildFolderIndex {
        docs: &f.docs,
        html_files: &f.html_files,
        dir_overrides: &Default::default(),
    };
    let editor_idx = EditorFolderIndex::new(f.tmp.path(), &f.map);

    // `Resources/app` is queried in MIXED CASE on purpose: it is the one
    // property the deleted `markdown_index_predicate_mirrors_branch_1` covered
    // (the query is slugified before it meets the URL space).
    let queries = [
        "news",
        "collections",
        "選集",
        "writings",
        "Resources",
        "Resources/app",
        "zh-hans",
        "",
        // An extension-bearing absolute embed: `classify_reference` runs the
        // folder predicates over these too.
        "assets/photo.png",
    ];

    for q in queries {
        assert_eq!(
            editor_idx.dir_has_markdown_index(q),
            build_idx.dir_has_markdown_index(q),
            "dir_has_markdown_index({q:?}) diverged"
        );
        assert_eq!(
            editor_idx.dir_has_static_index(q),
            build_idx.dir_has_static_index(q),
            "dir_has_static_index({q:?}) diverged"
        );
        if q != "選集" {
            assert_eq!(
                editor_idx.is_dir(q),
                build_idx.is_dir(q),
                "is_dir({q:?}) diverged"
            );
        }
    }

    // ── The bare-folder reference ────────────────────────────────────────────
    assert!(build_idx.dir_has_markdown_index("collections"));
    assert!(
        editor_idx.dir_has_markdown_index("collections"),
        "`![[/collections/]]` renders in the build; it must not be red in the editor"
    );
    // …and the SOURCE directory must not ALSO go green, or the editor would
    // promise a listing the build never emits.
    assert!(!editor_idx.dir_has_markdown_index("選集"));

    // ── The larger half: an index-less folder with children ─────────────────
    assert!(build_idx.dir_has_markdown_index("writings"));
    assert!(editor_idx.dir_has_markdown_index("writings"));

    // ── Passthrough: iframe, not listing ────────────────────────────────────
    assert_eq!(
        editor_idx.dir_has_static_index("Resources/app").as_deref(),
        Some("index.html")
    );
    assert!(!editor_idx.dir_has_markdown_index("Resources/app"));

    // ── Enumerated divergence 1: is_dir on an override source directory ─────
    assert!(editor_idx.is_dir("選集"), "the editor sees the real directory");
    assert!(!build_idx.is_dir("選集"), "the build only knows the URL");

    // ── Enumerated divergence 2: an article's pretty URL ────────────────────
    // The build's document set puts an article at `<url>/index.html`, so its
    // folder predicate says yes — and then renders an empty listing. The
    // editor's URL half is `ArticleMap::pages` (folder-index docs) only.
    assert!(build_idx.dir_has_markdown_index("writings/post"));
    assert!(!editor_idx.dir_has_markdown_index("writings/post"));
}

/// End-to-end: the same reference, through the real
/// classifier with the real editor indexes.
#[test]
fn folder_embed_with_url_override_classifies_as_a_listing() {
    use moss_core::resolve::reference::{classify_reference, ReferenceContext, ReferenceKind};

    let f = fixture();
    let root = f.tmp.path();
    let assets = project_graph(root);
    let folders = EditorFolderIndex::new(root, &f.map);
    let urls = ArticleMapIndex::from_map(&reference_map(&f.map));

    let r = classify_reference(
        "/collections/|style:grid,sort:weight",
        "潮汐.md",
        true,
        &ReferenceContext {
            assets: &assets,
            folders: &folders,
            urls: &urls,
        },
    );
    assert_eq!(r.kind, ReferenceKind::FolderListing, "{r:?}");
    // `Sizing::parse` needs a numeric prefix; `style:grid,sort:weight` is not
    // a size, so the pothole must not be read as one.
    assert!(r.size.is_none(), "{r:?}");
}

/// Without a build there is no URL space to consult: the filesystem half alone
/// answers, and it is honest about which half it is.
#[test]
fn never_built_falls_back_to_the_filesystem_half() {
    let f = fixture();
    let idx = EditorFolderIndex::new(f.tmp.path(), &ArticleMap::default());

    assert!(!idx.dir_has_markdown_index("collections"), "no URL space exists yet");
    assert!(idx.dir_has_markdown_index("選集"), "but the source folder is real");
    assert!(idx.dir_has_markdown_index("writings"));
    assert!(!idx.dir_has_markdown_index(""), "no root home file in the fixture");
}

/// The editor's classification of an embed names the file the BUILD links,
/// on a real site read by the build's own scan: duplicate names (nearest copy
/// wins, a tie is `Ambiguous` carrying the build's pick), a percent-encoded
/// name, and a file inside a nested site, which neither may link.
#[test]
fn editor_names_the_file_the_build_links() {
    use moss::build::scan::scan::{build_content_graph, scan_folder};
    use moss::editor::resolve::reference_resolver::{resolve_references_batch, RefTarget};
    use moss_core::resolve::reference::ReferenceKind;

    let root = tmp_dir();
    let p = std::fs::canonicalize(root.path()).unwrap();
    for f in [
        "a/b/page.md", "a/c/d/page.md", "a/x/page.md",
        "a/b/dup.jpg", "a/c/dup.jpg",
        "a/b/my photo.jpg",
        "shop/.moss/config.toml", "shop/only-here.jpg",
    ] {
        write(&p, f, b"x");
    }
    let graph = build_content_graph(&scan_folder(&p.to_string_lossy()).expect("scan"));

    let build_links = |target: &str, page: &str| -> Option<String> {
        let mut doc = moss_core::ast::parse(&format!("![]({target})\n"));
        let snap = moss_core::asset_snapshot::AssetSnapshot::new();
        let d = moss_core::ast::dispatch_wikilink_embeds(&mut doc, &snap, &graph, page);
        let u = moss_core::ast::resolve_urls(&mut doc, &graph, page);
        d.outgoing_links
            .iter()
            .chain(u.outgoing.iter())
            .map(|o| o.target_path.clone())
            .find(|t| graph.contains_path(t))
    };
    let editor = |target: &str, page: &str| {
        let out = resolve_references_batch(
            &[RefTarget { text: target.to_string(), is_embed: true }],
            page,
            &p,
            moss_build::editor::resolve::asset_resolver::EditorScope::Site,
        );
        let e = out.into_iter().next().unwrap();
        let file = e.resolved.as_ref().map(|a| {
            std::path::Path::new(&a.absolute_path)
                .strip_prefix(&p)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        });
        (e.kind, file.or(e.resolved_path))
    };

    // (target, page, the file both must name; None = neither links anything)
    let rows: &[(&str, &str, Option<&str>)] = &[
        ("dup.jpg", "a/c/d/page.md", Some("a/c/dup.jpg")),
        ("../../b/dup.jpg", "a/c/d/page.md", Some("a/b/dup.jpg")),
        ("my%20photo.jpg", "a/b/page.md", Some("a/b/my photo.jpg")),
        ("../b/my%20photo.jpg", "a/x/page.md", Some("a/b/my photo.jpg")),
        ("only-here.jpg", "a/b/page.md", None),
        ("shop/only-here.jpg", "a/b/page.md", None),
    ];
    for (target, page, want) in rows {
        let want = want.map(str::to_string);
        let (kind, ed) = editor(target, page);
        assert_eq!(build_links(target, page), want, "build, `{target}` from `{page}`");
        match &want {
            Some(_) => assert_eq!(ed, want, "editor, `{target}` from `{page}` ({kind:?})"),
            None => assert_eq!(kind, ReferenceKind::NotFound, "editor, `{target}` from `{page}`: {ed:?}"),
        }
    }

    // A true tie: the editor says Ambiguous, and the classifier's pick over
    // the editor's own file set is the file the build links, not merely one
    // of the candidates.
    let (kind, _) = editor("dup.jpg", "a/x/page.md");
    assert_eq!(kind, ReferenceKind::Ambiguous);
    let map = ArticleMap::default();
    let r = moss_core::resolve::reference::classify_reference(
        "dup.jpg",
        "a/x/page.md",
        true,
        &moss_core::resolve::reference::ReferenceContext {
            assets: &project_graph(&p),
            folders: &EditorFolderIndex::new(&p, &map),
            urls: &ArticleMapIndex::from_map(&reference_map(&map)),
        },
    );
    assert_eq!(r.kind, ReferenceKind::Ambiguous);
    let pick = build_links("dup.jpg", "a/x/page.md");
    assert!(pick.is_some());
    assert_eq!(r.target_path, pick, "{r:?}");
}

/// The editor's drop, paste and Media inserts write `![](dest)` with `dest`
/// from `asset_ref_for_path` (the engine's `asset_ref_in`). On a real site,
/// with a same-named decoy nearer the page, each `dest` is the encoded path
/// from the page, and the build links it to the file that was inserted.
#[test]
fn inserted_standard_embeds_link_the_inserted_file() {
    use moss::build::scan::scan::{build_content_graph, scan_folder};
    use moss_build::editor::completions::asset_ref_in;
    use moss_build::editor::resolve::asset_resolver::EditorScope;

    let root = tmp_dir();
    let p = std::fs::canonicalize(root.path()).unwrap();
    for f in [
        "posts/hello.md",
        "posts/photo.jpg",
        "assets/photo.jpg",
        "posts/my photo.jpg",
        "posts/照片 一.png",
        "assets/图片/照片 1.png",
        "media/clip.mp4",
        "posts/media/clip.mp4",
        "notes/essay.md",
        "data/table.csv",
        "posts/lab.ipynb",
        "journal/2025/entry.md",
    ] {
        write(&p, f, b"x");
    }
    let graph = build_content_graph(&scan_folder(&p.to_string_lossy()).expect("scan"));
    let page = "posts/hello.md";

    // (file inserted, expected destination)
    let rows: &[(&str, &str)] = &[
        ("posts/photo.jpg", "photo.jpg"),
        ("assets/photo.jpg", "../assets/photo.jpg"),
        ("posts/my photo.jpg", "my%20photo.jpg"),
        ("posts/照片 一.png", "照片%20一.png"),
        ("assets/图片/照片 1.png", "../assets/图片/照片%201.png"),
        ("media/clip.mp4", "../media/clip.mp4"),
    ];
    for (file, want) in rows {
        let abs = p.join(file).to_string_lossy().to_string();
        let dest = asset_ref_in(&p, &abs, page, EditorScope::Site).expect("asset ref").row.insert;
        assert_eq!(dest, *want, "destination for {file}");

        let mut doc = moss_core::ast::parse(&format!("![]({dest})\n"));
        let snap = moss_core::asset_snapshot::AssetSnapshot::new();
        let d = moss_core::ast::dispatch_wikilink_embeds(&mut doc, &snap, &graph, page);
        let u = moss_core::ast::resolve_urls(&mut doc, &graph, page);
        let linked = d
            .outgoing_links
            .iter()
            .chain(u.outgoing.iter())
            .map(|o| o.target_path.clone())
            .find(|t| graph.contains_path(t));
        assert_eq!(linked.as_deref(), Some(*file), "the build links `![]({dest})` to {file}");
    }

    // Pages, tables, notebooks and folders are written the same way: a
    // page-relative destination, and a folder's ends in a slash.
    let transcluded: &[(&str, &str)] = &[
        ("notes/essay.md", "../notes/essay.md"),
        ("data/table.csv", "../data/table.csv"),
        ("posts/lab.ipynb", "lab.ipynb"),
        ("journal", "../journal/"),
        ("journal/2025", "../journal/2025/"),
    ];
    for (path, want) in transcluded {
        let abs = p.join(path).to_string_lossy().to_string();
        assert_eq!(asset_ref_in(&p, &abs, page, EditorScope::Site).expect("asset ref").row.insert, *want, "destination for {path}");
    }
}

/// Transclusion parity: a bare `![[note]]` embed must resolve to the
/// SAME source file in the editor as the build, and the editor must classify it
/// as a Transclusion — not "not found".
#[test]
fn editor_build_transclusion_parity() {
    use moss_core::resolve::fuzzy_path::{resolve_reference, ResolvedRef};
    use moss_core::resolve::reference::{classify_reference, ReferenceContext, ReferenceKind};

    let root = tmp_dir();
    let p = root.path();
    let files = ["support-band.md", "zh-hans/support-band.md", "index.md", "zh-hans/index.md"];
    for f in files {
        let fp = p.join(f);
        std::fs::create_dir_all(fp.parent().unwrap()).unwrap();
        std::fs::write(&fp, b"# x").unwrap();
    }
    // Canonicalize so the editor FS indexes strip_prefix correctly (macOS /tmp).
    let canonical = std::fs::canonicalize(p).unwrap();

    let mut gb = ContentGraphBuilder::default();
    for f in files {
        gb.add_file(f, f);
    }
    let graph = gb.build();

    let map = ArticleMap::default();
    let fs_assets = project_graph(&canonical);
    let fs_folders = EditorFolderIndex::new(&canonical, &map);
    let urls = ArticleMapIndex::from_map(&reference_map(&map));

    // (reference, from_source, expected SOURCE file) — root source resolves the
    // root note; a zh-hans source resolves the sibling (lang-scoped).
    let cases: &[(&str, &str, &str)] = &[
        ("support-band", "index.md", "support-band.md"),
        ("support-band", "zh-hans/index.md", "zh-hans/support-band.md"),
    ];
    for (reference, from, expected) in cases {
        // BUILD: resolves to `expected` (a `.md` note → Transclusion in the build).
        assert_eq!(
            resolve_reference(reference, &graph, from),
            ResolvedRef::Found(expected.to_string()),
            "build resolve_reference for `{reference}` from `{from}`"
        );
        // EDITOR: same source file, classified Transclusion.
        let r = classify_reference(
            reference,
            from,
            true,
            &ReferenceContext { assets: &fs_assets, folders: &fs_folders, urls: &urls },
        );
        assert_eq!(r.kind, ReferenceKind::Transclusion,
            "editor classify for `{reference}` from `{from}`: {r:?}");
        assert_eq!(r.target_path.as_deref(), Some(*expected),
            "editor target_path for `{reference}` from `{from}` must equal the build's source file");
    }
}

// ════════════════════════════════════════════════════════════════════════════
// Link classification parity (merged from tests/link_classify_parity.rs).
//
// Same concern family — editor-vs-build reference classification — and the
// same imports, so it lives in the same binary rather than costing a second
// full link of the moss rlib.
//
// Safety property: the editor MUST NEVER classify as `Resolved` a link whose
// build-deployed URL does not exist or differs from what the link points at.
// Headline regression (research page fix): `/Research/#theme-1` →
// `Mismatch { canonical: "/research/" }`, not `Resolved`.
// ════════════════════════════════════════════════════════════════════════════

use moss::build::scan::article_map::ArticleInfo;
use moss_core::resolve::link_class::{classify_link, LinkClass};


fn make_article(source_path: &str, url_path: &str) -> ArticleInfo {
    ArticleInfo {
        source_path: source_path.into(),
        title: String::new(),
        body: None,
        frontmatter: HashMap::new(),
        url_path: url_path.into(),
        date: None,
        tags: vec![],
        uid: None,
        syndicate: None,
        untitled: false,
        hidden_from_search_engines: false,
    }
}

/// Upper-case the first path segment (e.g. `research/` → `Research/`).
/// Returns `None` when the result is identical to the input (no-op perturb).
fn perturb_first_segment(key: &str) -> Option<String> {
    // key is WITHOUT leading slash, WITH trailing slash (e.g. "research/" or "news/2025-01-foo/")
    let key = key.trim_matches('/');
    if key.is_empty() {
        return None;
    }
    let first_slash = key.find('/');
    let (seg, rest) = match first_slash {
        Some(i) => (&key[..i], &key[i..]),
        None => (key, ""),
    };
    let upper = {
        let mut s = seg.to_string();
        if let Some(c) = s.get_mut(..1) {
            c.make_ascii_uppercase();
        }
        s
    };
    if upper == seg {
        return None; // already uppercase or non-ASCII leading char — skip
    }
    Some(format!("/{}{}/", upper, rest.trim_matches('/')).replace("//", "/"))
}

// ─── synthetic-map core ─────────────────────────────────────────────────────

fn build_synthetic_map() -> ArticleMap {
    let mut m = ArticleMap::new();
    // directory-style article
    m.articles.insert(
        "research/".into(),
        make_article("Research.md", "research/"),
    );
    // nested article
    m.articles.insert(
        "news/2025-01-foo/".into(),
        make_article("News/2025-01-foo.md", "news/2025-01-foo/"),
    );
    // folder index (pages map)
    m.pages.insert("news/".into(), "News/News.md".into());
    // home (pages map, empty key)
    m.pages.insert("".into(), "main.md".into());
    // synthesized: an index-less folder, a generated term page, a namespace root
    m.generated = vec!["writings/".into(), "authors/juniper/".into(), "authors/".into()];
    m
}

/// Term links classify the way the build deploys them, through the real
/// `build_article_map` over documents the build's own `derive_terms` has
/// processed: an unclaimed term's generated URL resolves, a claimed term's
/// generated URL is `Moved` to the claim page, the namespace root resolves,
/// and the moved URL's canonical is a real source-backed page (so cmd-click
/// has a file to open).
#[test]
fn term_links_classify_as_the_build_deploys() {
    let mut story = make_doc("posts/story/index.html", PageKind::Article, Some("posts/story.md"));
    story.author = vec!["沈潮汐".into(), "Juniper".into()];
    let mut claim = make_doc("about/shen/index.html", PageKind::Article, Some("about/shen.md"));
    claim.title = "沈潮汐".into();
    claim.author_page = Some(moss_core::terms::TermClaim::UseTitle);
    let mut docs = vec![story, claim];
    // The two built-in kinds, as a site that declares nothing gets them —
    // what the old `derive_terms(&mut docs, true, true)` meant.
    let kinds = moss::build::terms::BUILTIN_DEFAULT_FIELDS
        .iter()
        .map(|(ns, field)| moss::build::terms::TermKind {
            key: (*ns).to_string(),
            fields: vec![(*field).to_string()],
            title: (*ns).to_string(),
            titles: vec![],
            counts: Vec::new(),
            sort: Vec::new(),
            is_place: false,
            parents: Default::default(),
            explorer: None,
            line: None,
            slugs: Default::default(),
            cards: false,
            roles: Default::default(), values: Default::default(), lang: String::new(),
        })
        .collect();
    let terms = moss::build::terms::derive_terms(&mut docs, kinds);
    // What the auto-index loop emits for this vault: the root and the one
    // unclaimed term; the claimed term gets no generated page.
    let generated = vec!["authors/".to_string(), "authors/juniper/".to_string()];
    let (map, _) = build_article_map(&docs, &[], &HashMap::new(), &[], &generated, &terms, &Default::default());
    let idx = ArticleMapIndex::from_map(&reference_map(&map));

    assert_eq!(
        classify_link("/authors/juniper/", "index.md", &idx),
        LinkClass::Resolved { url: "/authors/juniper/".into() }
    );
    assert_eq!(
        classify_link("/authors/", "index.md", &idx),
        LinkClass::Resolved { url: "/authors/".into() }
    );
    assert_eq!(
        classify_link("/authors/沈潮汐/", "index.md", &idx),
        LinkClass::Moved { canonical: "/about/shen/".into() }
    );
    assert_eq!(
        moss::editor::resolve::links::source_path_for_url(&map, "/about/shen/").as_deref(),
        Some("about/shen.md"),
        "the moved canonical must be a page the editor can open"
    );
    // The record itself, as the chip commands read it.
    assert_eq!(map.terms["authors/沈潮汐"].claimed_by.as_deref(), Some("about/shen/"));
    assert_eq!(map.terms["authors/juniper"].claimed_by, None);
    assert_eq!(map.terms["authors/juniper"].display, "Juniper");
}

/// Run the three-part property loop over every key in `articles ∪ pages`.
/// Returns the number of (key × check) assertions performed.
fn run_property_loop(m: &ArticleMap) -> usize {
    let idx = ArticleMapIndex::from_map(&reference_map(m));
    let mut assertion_count = 0usize;

    let all_keys: Vec<&str> = m
        .articles
        .keys()
        .chain(m.pages.keys())
        .chain(m.generated.iter())
        .map(String::as_str)
        .collect();

    for key in &all_keys {
        // ── (a) Exact canonical MUST resolve ───────────────────────────────
        // Skip home (empty key "/" is unusual; not a link target in practice)
        if !key.is_empty() {
            let target = format!("/{}/", key).replace("//", "/");
            let class = classify_link(&target, "main.md", &idx);
            assert_eq!(
                class,
                LinkClass::Resolved { url: target.clone() },
                "EXACT canonical must be Resolved; target={target:?}, key={key:?}"
            );
            assertion_count += 1;
        }

        // ── (b) Case-perturbed MUST NOT be Resolved (no false green) ───────
        if let Some(perturbed) = perturb_first_segment(key) {
            let class = classify_link(&perturbed, "main.md", &idx);
            assert_ne!(
                std::mem::discriminant(&class),
                std::mem::discriminant(&LinkClass::Resolved { url: String::new() }),
                "Case-perturbed path MUST NOT be Resolved (no-false-green); \
                 perturbed={perturbed:?}, key={key:?}, got={class:?}"
            );
            // It should specifically be Mismatch, and the canonical must
            // (case-insensitively) equal the original key's URL.
            if let LinkClass::Mismatch { canonical } = &class {
                let canonical_norm = canonical.trim_matches('/').to_lowercase();
                let key_norm = key.trim_matches('/').to_lowercase();
                assert_eq!(
                    canonical_norm, key_norm,
                    "Mismatch canonical should point back at the original key; \
                     canonical={canonical:?}, key={key:?}"
                );
                assertion_count += 1;
            } else {
                // Accepted: could be Broken if the normalized lookup returns None
                // (e.g. ambiguous bucket). The key invariant is NOT Resolved.
                assertion_count += 1;
            }
        }
    }

    // ── (c) Definitely nonexistent MUST NOT be Resolved ────────────────────
    let nonexistent = "/definitely-not-a-page-xyz/";
    let class = classify_link(nonexistent, "main.md", &idx);
    assert_ne!(
        std::mem::discriminant(&class),
        std::mem::discriminant(&LinkClass::Resolved { url: String::new() }),
        "Nonexistent path MUST NOT be Resolved; got={class:?}"
    );
    assertion_count += 1;

    assertion_count
}

// ─── Main synthetic-map test ─────────────────────────────────────────────────

#[test]
fn no_false_green_synthetic_map() {
    let m = build_synthetic_map();
    let idx = ArticleMapIndex::from_map(&reference_map(&m));

    let assertion_count = run_property_loop(&m);
    assert!(
        assertion_count >= 5,
        "Expected at least 5 assertions; got {assertion_count} — test may be trivially empty"
    );

    // ── Headline regression (research page fix): /Research/#theme-1 → Mismatch ───
    let class = classify_link("/Research/#theme-1", "main.md", &idx);
    assert_eq!(
        class,
        LinkClass::Mismatch { canonical: "/research/".into() },
        "Headline regression: /Research/#theme-1 must be Mismatch, not Resolved"
    );

    // Sanity: exact exact-match still works
    assert_eq!(
        classify_link("/research/", "main.md", &idx),
        LinkClass::Resolved { url: "/research/".into() }
    );
    assert_eq!(
        classify_link("/news/2025-01-foo/", "main.md", &idx),
        LinkClass::Resolved { url: "/news/2025-01-foo/".into() }
    );
    assert_eq!(
        classify_link("/news/", "main.md", &idx),
        LinkClass::Resolved { url: "/news/".into() }
    );
}

// ─── Opportunistic: real fixture article-map.json files ─────────────────────
//
// Walk tests/fixtures/ (relative to CARGO_MANIFEST_DIR) for any
// `article-map.json` that deserializes into ArticleMap. Run the same
// per-key property loop on each. Missing dirs are no-ops.

#[test]
fn no_false_green_real_fixture_maps() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // crates/moss-desktop/tests/fixtures  AND  <repo-root>/tests/fixtures
    let fixture_roots = [
        manifest_dir.join("tests").join("fixtures"),
        manifest_dir.parent().and_then(std::path::Path::parent).map(|p| p.join("apps/desktop/tests").join("fixtures")).unwrap_or_default(),
    ];

    let mut maps_found = 0usize;
    let mut total_assertions = 0usize;

    for root in &fixture_roots {
        if !root.exists() {
            continue;
        }
        // Recursive walk looking for article-map.json
        let entries = walkdir_article_maps(root);
        for path in entries {
            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let m: ArticleMap = match serde_json::from_str(&content) {
                Ok(m) => m,
                Err(_) => continue,
            };
            // Must have at least one key to be worth testing
            if m.articles.is_empty() && m.pages.is_empty() {
                continue;
            }
            maps_found += 1;
            let n = run_property_loop(&m);
            total_assertions += n;
        }
    }

    // If no maps found, that's fine — synthetic core already ran.
    // If maps were found, assert they weren't trivially empty.
    if maps_found > 0 {
        assert!(
            total_assertions > 0,
            "Found {maps_found} fixture map(s) but ran 0 assertions — unexpected"
        );
    }
    // Print a note (visible with --nocapture)
    eprintln!(
        "[link_classify_parity] fixture maps found: {maps_found}, assertions: {total_assertions}"
    );
}

/// Walk `dir` recursively, collecting paths named `article-map.json`.
fn walkdir_article_maps(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut result = Vec::new();
    if let Ok(read) = std::fs::read_dir(dir) {
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                result.extend(walkdir_article_maps(&path));
            } else if path.file_name().and_then(|n| n.to_str()) == Some("article-map.json") {
                result.push(path);
            }
        }
    }
    result
}
