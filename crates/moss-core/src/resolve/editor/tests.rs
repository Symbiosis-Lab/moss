use super::*;
use super::urls::{UrlMap, Article};

fn input(files: &[&str], from: &str, targets: &[(&str, bool)]) -> ResolveInput {
    ResolveInput {
        files: files.iter().map(|s| s.to_string()).collect(), directories: vec![],
        scope: EditorScope::Site, from_source: from.into(),
        targets: targets.iter().map(|(text, is_embed)| RefTarget { is_wiki: false, text: text.to_string(), is_embed: *is_embed }).collect(),
        url_index: None, root_name: "Site".into(), passthrough: vec![],
    }
}

#[test]
fn file_paths_and_provenance_are_host_independent() {
    let cases = [
        ("local.png", "News/post.md", "News/local.png", AssetProvenance::Literal),
        ("/assets/Summit.jpg", "News/post.md", "assets/Summit.jpg", AssetProvenance::Literal),
        ("Summit.jpg", "News/post.md", "assets/Summit.jpg", AssetProvenance::BareFuzzy),
        ("./assets/Summit.jpg", "News/post.md", "assets/Summit.jpg", AssetProvenance::SeparatorFallback),
        ("./assets/Fern.jpg", "team/Team.md", "assets/Fern.JPG", AssetProvenance::CaseMismatch),
    ];
    for (target, from, path, provenance) in cases {
        let out = resolve_references(&input(&["News/local.png", "assets/Summit.jpg", "assets/Fern.JPG"], from, &[(target, true)]));
        let asset = out[0].resolved.as_ref().unwrap();
        assert_eq!(asset.absolute_path, path, "{target}");
        assert_eq!(asset.request_url, format!("/{path}"));
        assert_eq!(asset.provenance, provenance, "{target}");
        assert_eq!((asset.width, asset.height, asset.size_bytes), (None, None, 0));
    }
}

#[test]
fn a_stale_folder_path_is_found_by_name_with_the_label_the_editor_ignores_and_a_missing_one_is_not_found() {
    let out = resolve_references(&input(&["圖片/頭像.png", "關於/index.md"], "關於/index.md", &[("舊資料夾/頭像.png", true), ("舊資料夾/不存在.png", true)]));
    let found = out[0].resolved.as_ref().unwrap();
    assert_eq!((found.absolute_path.as_str(), found.provenance), ("圖片/頭像.png", AssetProvenance::SeparatorFallback));
    assert_eq!(out[1].kind, ReferenceKind::NotFound);
    assert!(out[1].resolved.is_none());
}

#[test]
fn bare_case_mismatch_and_ambiguous_names() {
    let out = resolve_references(&input(&["assets/Fern.JPG", "a/photo.jpg", "b/photo.jpg"], "post.md", &[("fern.jpg", true), ("photo.jpg", true)]));
    assert_eq!(out[0].resolved.as_ref().unwrap().absolute_path, "assets/Fern.JPG");
    assert_eq!(out[1].kind, ReferenceKind::Ambiguous);
    assert_eq!(out[1].candidates, ["a/photo.jpg", "b/photo.jpg"]);
    assert!(out[1].resolved.is_none());
}

#[test]
fn a_whole_folder_listing_resolves_only_over_what_the_build_reads() {
    let listed = [
        "pics/photo.png", ".git/objects/photo.png", ".moss/build.nosync/staging/photo.png", "node_modules/x/photo.png",
        "other/.moss/config.toml", "other/photo.png", "AGENTS.md", "notes/.draft.md", "notes/keep.md",
    ];
    let targets = [("photo.png", true), ("AGENTS", false), (".draft", false), ("keep", false), (".git/", true), ("node_modules/", true), ("other/", true)];
    for scope in [EditorScope::Site, EditorScope::Folder] {
        let mut i = input(&listed, "index.md", &targets);
        i.scope = scope;
        i.directories = [".git", ".moss", "node_modules", "other", "pics", "notes"].map(String::from).to_vec();
        let out = resolve_references(&i);
        if scope == EditorScope::Site {
            let photo = out[0].resolved.as_ref().unwrap_or_else(|| panic!("{:?}", out[0]));
            assert_eq!((photo.absolute_path.as_str(), photo.provenance), ("pics/photo.png", AssetProvenance::BareFuzzy));
            assert!(out[0].candidates.is_empty());
            assert_eq!(out[3].resolved_path.as_deref(), Some("notes/keep.md"));
        }
        assert_eq!(out[1].resolved_path, None, "{scope:?}: a root agent file is not a page");
        assert_eq!(out[2].resolved_path, None, "{scope:?}: a dot-named page is the author's own draft");
        for r in &out[4..] {
            assert_eq!(r.kind, ReferenceKind::NotFound, "{scope:?}: {} is not part of the site", r.target);
        }
    }
    let i = input(&listed, "index.md", &[]);
    assert_eq!(resolve_asset(&i, "photo.png").map(|a| a.absolute_path), Some("pics/photo.png".into()));
}

#[test]
fn a_map_cannot_open_a_file_that_is_not_in_the_site() {
    let mut i = input(&["notes/Page.md"], "index.md", &[("Page", false), ("Outside", false), ("Renamed", false)]);
    i.url_index = Some(UrlMap { articles: [
        ("page/".into(), Article { source_path: "notes/Page.md".into() }),
        ("outside/".into(), Article { source_path: "../Outside.md".into() }),
        ("renamed/".into(), Article { source_path: "notes/Renamed.md".into() }),
    ].into(), ..Default::default() });
    let out = resolve_references(&i);
    assert_eq!(out[0].resolved_path.as_deref(), Some("notes/Page.md"));
    for r in &out[1..] {
        assert!(r.url.is_some(), "the map knows the page: {r:?}");
        assert_eq!(r.resolved_path, None, "a path outside the listing is never opened: {r:?}");
    }
}

#[test]
fn links_without_builds_open_sources_and_keep_anchors() {
    let out = resolve_references(&input(&["notes/Page.md"], "index.md", &[("Page#heading", false), ("https://example.org/a#b", false)]));
    assert_eq!(out[0].kind, ReferenceKind::Link { anchor: Some("heading".into()) });
    assert_eq!(out[0].anchor.as_deref(), Some("heading"));
    assert_eq!(out[0].resolved_path.as_deref(), Some("notes/Page.md"));
    assert!(out[0].url.is_none());
    assert!(matches!(out[1].kind, ReferenceKind::External { .. }));
}

#[test]
fn links_with_builds_answer_the_deployed_url() {
    let mut i = input(&["notes/Page.md"], "index.md", &[("Page#heading", false)]);
    i.url_index = Some(UrlMap { articles: [("custom/".into(), Article { source_path: "notes/Page.md".into() })].into(), ..Default::default() });
    let out = resolve_references(&i);
    assert_eq!(out[0].url.as_deref(), Some("/custom/#heading"));
    assert_eq!(out[0].resolved_path.as_deref(), Some("notes/Page.md"));
    assert_eq!(out[0].anchor.as_deref(), Some("heading"));
}

#[test]
fn folder_home_priority_staleness_and_empty_directories() {
    for (files, expected) in [
        (vec!["notes/index.md", "notes/README.md"], Some("notes/index.md")),
        (vec!["notes/README.md", "notes/notes.md"], Some("notes/README.md")),
        (vec!["notes/notes.md"], Some("notes/notes.md")),
        (vec!["notes/article.md"], None),
        (vec![], None),
    ] {
        let mut i = input(&files, "index.md", &[("/notes/", true)]);
        i.directories.push("notes".into());
        i.url_index = Some(UrlMap { pages: [("notes/".into(), "notes/gone.md".into())].into(), ..Default::default() });
        let out = resolve_references(&i);
        assert_eq!(out[0].kind, ReferenceKind::FolderListing);
        assert_eq!(out[0].resolved_path.as_deref(), expected);
    }
}

#[test]
fn folder_overrides_static_indexes_and_passthrough() {
    let mut i = input(&["年鑑/年鑑.md", "app/Index.HTM", "app/sub/page.html"], "index.md", &[("/annals/", true), ("/app/", true), ("/app/sub/", true)]);
    i.url_index = Some(UrlMap { pages: [("annals/".into(), "年鑑/年鑑.md".into())].into(), ..Default::default() });
    let out = resolve_references(&i);
    assert_eq!(out[0].resolved_path.as_deref(), Some("年鑑/年鑑.md"));
    assert_eq!(out[1].kind, ReferenceKind::FolderIndexIframe);
    assert_eq!(out[1].resolved_path.as_deref(), Some("app/Index.HTM"));
    assert_eq!(out[2].kind, ReferenceKind::NotFound);
    i.passthrough.push("!app".into());
    assert_eq!(resolve_references(&i)[1].kind, ReferenceKind::FolderListing);
}

/// A folder whose home sets `url:` is served at that address (a nested
/// folder keeps its parent path), and the build reads a folder reference of
/// either spelling, the source path or the published one, with or without
/// options, as an embed. A link reads the URL space, so it takes the
/// published address only.
#[test]
fn a_folder_with_a_url_override_resolves_by_source_path_or_address() {
    let files = ["index.md", "awards-src/film-src/film-src.md", "awards-src/film-src/a.md", "年鑑/年鑑.md", "年鑑/b.md"];
    let targets = [
        "/awards-src/film-src/", "/awards-src/film-src/|style:grid,covers:only,sort:date,limit:1,more:none",
        "/awards-src/film/", "/awards-src/film/|style:grid,limit:1", "/年鑑/", "/年鑑/|style:grid", "/annals/", "/missing-src/", "/missing-src/|style:grid",
    ];
    let film = Some("awards-src/film-src/film-src.md");
    let annals = Some("年鑑/年鑑.md");
    let homes = [film, film, film, film, annals, annals, annals];
    for is_embed in [true, false] {
        let targets: Vec<(&str, bool)> = targets.iter().map(|t| (*t, is_embed)).collect();
        let mut i = input(&files, "index.md", &targets);
        i.url_index = Some(UrlMap {
            pages: [("awards-src/film/".into(), "awards-src/film-src/film-src.md".into()), ("annals/".into(), "年鑑/年鑑.md".into())].into(),
            dir_overrides: [("awards-src/film-src".into(), "film".into()), ("年鑑".into(), "annals".into())].into(),
            ..Default::default()
        });
        let out = resolve_references(&i);
        let seen: Vec<_> = out.iter().map(|o| (o.target.as_str(), o.kind.clone(), o.resolved_path.as_deref())).collect();
        for (n, home) in homes.iter().enumerate() {
            let want = if is_embed { ReferenceKind::FolderListing } else { ReferenceKind::Link { anchor: None } };
            if is_embed || [2, 3, 6].contains(&n) {
                assert_eq!((&out[n].kind, out[n].resolved_path.as_deref()), (&want, *home), "embed={is_embed} {seen:?}");
            }
        }
        assert_eq!(out[7].kind, ReferenceKind::NotFound, "a folder that is not there keeps its mark (embed={is_embed})");
        assert_eq!(out[8].kind, ReferenceKind::NotFound);
    }
}

#[test]
fn loose_targets_do_not_expand_each_others_search_scope() {
    let mut i = input(&["beside.png", "img/shot.png", "img/deep/far.png", "notes/Page.md"], "note.md", &[("beside.png", true), ("img/shot.png", true), ("./img/deep/far.png", true), ("far.png", true), ("notes/Page", false), ("Page", false), ("/img/", true)]);
    i.scope = EditorScope::Folder;
    let out = resolve_references(&i);
    assert!(out[..3].iter().all(|o| o.resolved.is_some()));
    assert_eq!(out[3].kind, ReferenceKind::NotFound);
    assert_eq!(out[4].resolved_path.as_deref(), Some("notes/Page.md"));
    assert_eq!(out[5].kind, ReferenceKind::NotFound);
    assert_eq!(out[6].kind, ReferenceKind::NotFound);
}

#[test]
fn spelled_out_lookup_agrees_with_the_complete_snapshot() {
    let i = input(&["assets/x.png", "News/assets/x.png", "News/post.md", "Team/Photo.JPG", "a/b/c.png", "a/b/c.png.md", "zh-hans/p.md", "uk/z.png", "q.png.md"], "", &[]);
    let graph = files::graph(&i.files);
    for (target, from) in [("assets/x.png", "News/post.md"), ("/assets/x.png", "News/post.md"), ("../assets/x.png", "News/post.md"), ("team/photo.jpg", "post.md"), ("TEAM/Photo.JPG", "News/post.md"), ("a/b/c.png", "x/y.md"), ("uk/z.png", "zh-hans/p.md")] {
        assert_eq!(files::spelled_out_file(target, from, &i.files), Some(resolve_file_target(target, from, &graph)), "{target}");
    }
    for (target, from) in [("x.png", "Team/p.md"), ("shop/y.png", "post.md"), ("assets/x", "News/post.md"), ("q.png", "News/post.md"), ("assets/%78.png", "post.md")] {
        assert_eq!(files::spelled_out_file(target, from, &i.files), None, "{target}");
    }
}

#[test]
fn case_twins_are_testable_without_a_case_sensitive_disk() {
    for files in [vec!["a/photo.jpg", "a/Photo.jpg"], vec!["a/photo.jpg", "A/other.png"]] {
        let i = input(&files, "p.md", &[]);
        assert_eq!(files::spelled_out_file("a/photo.jpg", "p.md", &i.files), None);
    }
}

#[test]
fn a_directory_named_as_a_home_file_is_not_opened() {
    let i = input(&["notes/index.md/child.md", "notes/README.md"], "index.md", &[("/notes/", true)]);
    let out = resolve_references(&i);
    assert_eq!(out[0].kind, ReferenceKind::FolderListing);
    assert!(out[0].resolved_path.is_none());
}

#[test]
fn the_single_asset_lookup_opens_the_file_the_build_links_for_an_ambiguous_name() {
    let i = input(&["a/photo.jpg", "b/photo.jpg"], "post.md", &[("photo.jpg", true)]);
    assert_eq!(resolve_references(&i)[0].kind, ReferenceKind::Ambiguous, "the batch keeps the ambiguity for the lint");
    let built = files::graph(&i.files).resolve_path("photo.jpg", "post.md").expect("the build links one of them");
    let asset = resolve_asset(&i, "photo.jpg").expect("the single lookup opens a file");
    assert_eq!(asset.absolute_path, built);
    assert_eq!(asset.provenance, AssetProvenance::SeparatorFallback);
}

#[test]
fn a_wiki_note_shows_the_nearest_match_and_a_literal_path_only_its_own() {
    let files = ["a/group/Status.md", "b/group/Status.md", "c/group/Status.md", "d/group/Status.md",
        "a/pages/post.md", "a/group/Owner.md", "a/group/screen.png"];
    let from = "a/pages/post.md";
    let i = input(&files, from, &[]);
    for embed in [true, false] {
        let run = |text: &str| {
            let mut batch = i.clone();
            batch.targets = vec![RefTarget { text: text.into(), is_embed: embed, is_wiki: true }];
            resolve_references(&batch).remove(0)
        };
        // `other` holds no Status, so that link is answered by the name alone.
        for text in ["Status", "group/Status.md", "group/Status#News|label", "other/Status"] {
            let r = run(text);
            assert_eq!(r.candidates, files[..4]);
            assert_eq!(r.resolved_path.as_deref(), Some(files[0]));
        }
        for text in ["./Status.md", "../wrong/Status", "/group/Status", "../../../a/group/Status.md"] {
            assert_eq!(run(text).kind, ReferenceKind::NotFound, "{text}");
        }
        for text in ["../group/Status", "/a/group/Status.md", "a/group/Status"] {
            let r = run(&format!("{text}#News|label"));
            assert_eq!(r.resolved_path.as_deref(), Some(files[0]));
            assert_eq!(r.anchor.as_deref(), Some("news"));
        }
        assert_eq!(run("Owner").resolved_path.as_deref(), Some(files[5]));
    }
    let g = files::graph(&i.files);
    let render = |body: &str| crate::resolve::resolve_content(from, body, &g, &|file| Some(format!("READ {file}"))).content_markdown;
    assert!(!render("![[../wrong/Status.md]]").contains("READ"));
    for text in ["group/Status", "Status"] {
        assert!(render(&format!("![[{text}]]")).contains("READ a/group/Status.md"));
    }
    assert!(render("![[../group/Status.md]]").contains("READ a/group/Status.md"));
    assert!(render("![[/d/group/Status]]").contains("READ d/group/Status.md"));
}

#[test]
fn a_wiki_source_pins_its_own_url_and_heading_in_a_built_site() {
    let mut i = input(&["a/Page.md", "b/Page.md"], "index.md", &[("/a/Page.md#New Things", false)]);
    i.targets[0].is_wiki = true;
    i.url_index = Some(UrlMap { pages: [("first/".into(), "a/Page.md".into()), ("second/".into(), "b/Page.md".into())].into(), ..Default::default() });
    let hit = resolve_references(&i).remove(0);
    assert_eq!(hit.url.as_deref(), Some("/first/#new-things"));
    assert_eq!(hit.resolved_path.as_deref(), Some("a/Page.md"));
    assert_eq!(hit.anchor.as_deref(), Some("new-things"));
}

#[test]
fn wiki_notes_preserve_case_twins_and_invalidate_a_formerly_unique_name() {
    use crate::content_graph::{recorded, ContentGraph};
    use crate::resolve::fuzzy_path::{resolve_wikilink, ResolvedRef};
    let first = ContentGraph::from_paths(&["docs/Note.md"]);
    let twins = ContentGraph::from_paths(&["docs/Note.md", "docs/note.md"]);
    let (_, reads) = recorded(|| resolve_wikilink("Note", &first, "index.md"));
    assert!(reads.iter().any(|r| r.resolved_path() == Some("docs/Note.md")));
    assert!(reads.iter().any(|r| !r.holds(&twins)));
    assert_eq!(resolve_wikilink("Note", &twins, "index.md"), ResolvedRef::Found("docs/Note.md".into()));
    assert_eq!(resolve_wikilink("/docs/note.md", &twins, "index.md"), ResolvedRef::Found("docs/note.md".into()));
}

#[test]
fn wiki_notes_keep_outer_space_matching_with_and_without_the_folder() {
    let files = ["a/Deep Time .md", "b/Deep Time.md", "a/Deep Time.markdown"];
    let mut i = input(&files, "index.md", &[("a/Deep Time.md", false), ("a/Deep Time", true), ("c/Deep Time", false), ("Deep Time", false)]);
    for target in &mut i.targets { target.is_wiki = true; }
    let out = resolve_references(&i);
    assert_eq!(out[0].resolved_path.as_deref(), Some(files[0]));
    assert_eq!(out[1].resolved_path.as_deref(), Some(files[2]));
    assert_eq!(out[1].candidates, [files[2], files[0]]);
    // No folder c: the link shows what the bare name shows, and names every page.
    assert!(out[2].resolved_path.is_some());
    assert_eq!(out[2].resolved_path, out[3].resolved_path);
    let mut named = out[2].candidates.clone();
    named.sort();
    assert_eq!(named, [files[0], files[2], files[1]]);
    i.files.pop();
    let out = resolve_references(&i);
    assert_eq!(out[1].resolved_path.as_deref(), Some(files[0]));
}

#[test]
fn a_shared_note_name_warns_only_when_the_page_does_not_settle_it() {
    use crate::content_graph::ContentGraph;
    use crate::resolve::fuzzy_path::{resolve_wikilink_warned, ResolvedRef};
    let ask = |files: &[&str], reference: &str, from: &str| {
        let (found, warning) = resolve_wikilink_warned(reference, &ContentGraph::from_paths(files), from);
        (match found { ResolvedRef::Found(path) => Some(path), ResolvedRef::Unresolved => None }, warning)
    };
    // One file per language: each page shows its own, with nothing to say.
    let langs = ["index.md", "work/x.md", "zh-hans/index.md", "zh-hans/work/x.md"];
    assert_eq!(ask(&langs, "x", "index.md"), (Some("work/x.md".into()), None));
    assert_eq!(ask(&langs, "x", "zh-hans/index.md"), (Some("zh-hans/work/x.md".into()), None));
    // Beside the page is settled too; two elsewhere are not.
    let two = ["a/p.md", "a/x.md", "b/x.md", "c/p.md"];
    assert_eq!(ask(&two, "x", "a/p.md"), (Some("a/x.md".into()), None));
    let (found, warning) = ask(&two, "x", "c/p.md");
    assert_eq!(found.as_deref(), Some("a/x.md"));
    let warning = warning.unwrap();
    assert!(warning.contains("not b/x.md") && warning.contains("[[/a/x.md]]"), "{warning}");
    // A file beside the page that is not the written path does not hide the ones that are.
    let (found, warning) = ask(&["x/a/plan.md", "y/a/plan.md", "z/p.md", "z/plan.md"], "a/plan", "z/p.md");
    assert_eq!(found.as_deref(), Some("x/a/plan.md"));
    assert!(warning.unwrap().contains("not y/a/plan.md"));
    // A bare name means a note before a folder's own page.
    assert_eq!(ask(&["a/p.md", "a/plan/index.md", "b/plan.md"], "plan", "a/p.md").0.as_deref(), Some("b/plan.md"));
}

#[test]
fn a_path_from_a_vault_above_the_site_drops_only_folders_the_site_lacks() {
    use crate::content_graph::{recorded, ContentGraph};
    use crate::resolve::fuzzy_path::{resolve_wikilink, resolve_wikilink_warned, ResolvedRef};
    let site = ContentGraph::from_paths(&["index.md", "work/x.md", "zh-hans/index.md"]);
    let (found, warning) = resolve_wikilink_warned("vault/work/x", &site, "index.md");
    assert_eq!(found, ResolvedRef::Found("work/x.md".into()));
    assert!(warning.unwrap().contains("no folder vault"));
    for broken in ["/vault/work/x", "./vault/work/x", "../vault/x", "vault/work/y"] {
        assert_eq!(resolve_wikilink(broken, &site, "index.md"), ResolvedRef::Unresolved, "{broken}");
    }
    let (_, reads) = recorded(|| resolve_wikilink("vault/work/x", &site, "index.md"));
    let grown = ContentGraph::from_paths(&["index.md", "vault/other.md", "work/x.md", "zh-hans/index.md"]);
    assert!(reads.iter().any(|r| !r.holds(&grown)), "a new top folder asks again");
    let (found, reads) = recorded(|| resolve_wikilink("vault/work/x", &grown, "index.md"));
    assert_eq!(found, ResolvedRef::Found("work/x.md".into()));
    assert!(reads.iter().any(|r| !r.holds(&site)), "a top folder that goes away asks again");
}

#[test]
fn a_path_whose_folder_is_out_of_date_shows_the_nearest_note_of_that_name() {
    use crate::content_graph::{recorded, ContentGraph};
    use crate::resolve::fuzzy_path::{resolve_wikilink, resolve_wikilink_warned, ResolvedRef};
    let files = ["index.md", "About.md", "New/Moved.md", "Old/Stay.md", "notes/p.md",
        "work/plan.md", "zh-hans/work/plan.md", "zh-hant/work/plan.md"];
    let site = ContentGraph::from_paths(&files);
    for (written, shown) in [("Old/Moved", "New/Moved.md"), ("Old/Moved.md", "New/Moved.md"),
        ("Vault/Moved", "New/Moved.md"), ("Vault/About", "About.md")] {
        let (found, warning) = resolve_wikilink_warned(written, &site, "notes/p.md");
        assert_eq!(found, ResolvedRef::Found(shown.into()), "{written}");
        assert!(warning.unwrap().contains(&format!("[[/{shown}]]")), "{written}");
        for is_embed in [false, true] {
            let mut i = input(&files, "notes/p.md", &[(written, is_embed)]);
            i.targets[0].is_wiki = true;
            let out = resolve_references(&i);
            assert_eq!(out[0].resolved_path.as_deref(), Some(shown), "{written}");
            assert_eq!(out[0].candidates, [shown], "{written}");
        }
    }
    // Several have the name: the one the bare name shows, and the others are named.
    for (from, shown) in [("notes/p.md", "work/plan.md"), ("zh-hans/p.md", "zh-hans/work/plan.md"), ("zh-hant/work/p.md", "zh-hant/work/plan.md")] {
        let (found, warning) = resolve_wikilink_warned("Old/plan", &site, from);
        assert_eq!(found, ResolvedRef::Found(shown.into()), "{from}");
        assert_eq!(found, resolve_wikilink("plan", &site, from), "{from}");
        let warning = warning.unwrap();
        assert!(files[5..].iter().all(|file| warning.contains(file)), "{warning}");
        for is_embed in [false, true] {
            let mut i = input(&files, from, &[("Old/plan", is_embed)]);
            i.targets[0].is_wiki = true;
            let out = resolve_references(&i);
            assert_eq!(out[0].resolved_path.as_deref(), Some(shown), "{from}");
            assert_eq!((out[0].candidates[0].as_str(), out[0].candidates.len()), (shown, 3), "{from}");
        }
    }
    for blank in ["Old/Nobody", "/Old/Moved", "./Old/Moved", "../Old/Moved"] {
        assert_eq!(resolve_wikilink_warned(blank, &site, "notes/p.md"), (ResolvedRef::Unresolved, None), "{blank}");
    }
    let (_, reads) = recorded(|| resolve_wikilink("Old/Moved", &site, "notes/p.md"));
    let twin = ContentGraph::from_paths(&["New/Moved.md", "Other/Moved.md", "Old/Stay.md", "notes/p.md"]);
    assert!(reads.iter().any(|r| !r.holds(&twin)), "a second note of that name asks again");
}
