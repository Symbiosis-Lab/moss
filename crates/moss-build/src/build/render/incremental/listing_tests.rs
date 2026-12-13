//! Listing-group tests.
//!
//! Three of the four correctness gates the listing-host skip requires live
//! here (the fourth, shadow verification, is an end-to-end switch), plus the
//! selector fixture. They are unit tests rather than end-to-end
//! builds because the claim under test is about the *digest* — whether a given
//! edit moves it — and a build can only observe the consequence one layer
//! later, where a dozen other gates could explain the same outcome.

use super::*;

fn project() -> ProjectStructure {
    ProjectStructure {
        passthrough_media: Vec::new(),
        root_path: "/tmp/moss-listing-tests".into(),
        markdown_files: vec![],
        html_files: vec![],
        image_files: vec![],
        video_files: vec![],
        notebook_files: vec![],
        other_files: vec![],
        total_files: 0,
        homepage_file: None,
        ffmpeg_bin_path: None,
        evicted_count: 0,
        evicted_paths: Vec::new(),
        has_content_folders: true,
        has_language_trees: false,
        passthrough_roots: std::collections::HashSet::new(),
        dirs: Vec::new(),
        ..Default::default()
    }
}

fn article(url: &str, body: &str) -> ParsedDocument {
    let stem = url.trim_end_matches("/index.html").rsplit('/').next().unwrap_or(url);
    ParsedDocument {
        url_path: url.to_string(),
        source_path: Some(format!("{}.md", url.trim_end_matches("/index.html"))),
        title: stem.to_string(),
        label: stem.to_string(),
        clean_stem: stem.to_string(),
        kind: PageKind::Article,
        content: body.to_string(),
        opening: crate::build::markdown::pipeline::card_opening(None, None, body, false),
        // A site in a language none of these trees is, so `en/` and `de/` are editions.
        edition: moss_core::home::Editions::new("zh-hans", [url]).of(url),
        ..Default::default()
    }
}

fn folder(url: &str) -> ParsedDocument {
    let mut d = article(url, "");
    d.kind = PageKind::Folder;
    d
}

/// `writings/` with two articles, a subfolder that has its own child, a draft,
/// an `also_in` outsider from `notes/`, an `en/` language tree, and the root
/// home. Every rule the old inlined selector copy reimplemented is reachable
/// from this one fixture.
fn vault() -> Vec<ParsedDocument> {
    let mut draft = article("writings/wip/index.html", "unfinished");
    draft.draft = Some(true);

    let mut outsider = article("notes/guest/index.html", "a guest post");
    outsider.also_in = Some(vec!["writings".to_string()]);

    vec![
        folder("index.html"),
        folder("writings/index.html"),
        article("writings/alpha/index.html", "First para of alpha.\n\nNinth para."),
        article("writings/beta/index.html", "Beta lede.\n\nBeta tail."),
        draft,
        folder("writings/deep/index.html"),
        article("writings/deep/nested/index.html", "a grandchild"),
        outsider,
        article("en/hello/index.html", "hello"),
    ]
}

const ALPHA: usize = 2;
const DRAFT: usize = 4;

fn members(docs: &[ParsedDocument], slug: &str, flatten: bool) -> Vec<String> {
    crate::build::folder_embed::select_children_by_slug(slug, flatten, false, false, "", docs, &project())
        .iter()
        .map(|d| d.url_path.clone())
        .collect()
}

// ---- One selector, no drift ------------------------------------

/// The synthetic folder-index loop in `render/blocking.rs` used to carry an
/// inlined second copy of this filter, which is why "one selector, therefore
/// no drift" was false and why the digest could not honour a rule the renderer
/// honours. It now calls the selector; this fixture pins every rule the copy
/// had to reimplement.
#[test]
fn the_selector_is_the_single_source_of_truth_for_membership() {
    let docs = vault();

    assert_eq!(
        members(&docs, "writings", false),
        vec![
            "writings/alpha/index.html",
            "writings/beta/index.html",
            "writings/deep/index.html",
            // `also_in` — a page declaring membership in a folder it does not
            // live under. This is the case that breaks any prefix-only model.
            "notes/guest/index.html",
        ],
        "direct depth: direct children and `also_in` outsiders; never the \
         draft, never a grandchild, never the folder's own index"
    );

    assert_eq!(
        members(&docs, "writings", true),
        vec![
            "writings/alpha/index.html",
            "writings/beta/index.html",
            // Folders are not listable at depth `all`; their descendants are.
            "writings/deep/nested/index.html",
            "notes/guest/index.html",
        ],
        "children_depth: all flattens descendants and still excludes the draft"
    );

    // The language-tree filter fires only when the homepage asks for it.
    let multilingual = ProjectStructure { has_language_trees: true, ..project() };
    let scoped = crate::build::folder_embed::select_children_by_slug(
        "", true, true, false, "", &docs, &multilingual,
    );
    assert!(
        !scoped.iter().any(|d| d.url_path.starts_with("en/")),
        "scope_default_tree drops language subtrees on a multilingual site"
    );
    let unscoped = crate::build::folder_embed::select_children_by_slug(
        "", true, false, false, "", &docs, &multilingual,
    );
    assert!(
        unscoped.iter().any(|d| d.url_path.starts_with("en/")),
        "...and only then"
    );
}

/// A listing across editions shows a translated piece once, in the host's own
/// edition, so the same folder yields different members for hosts in different
/// editions: the reason `GroupKey` carries the host's edition.
#[test]
fn a_cross_edition_selection_keeps_the_hosts_own_twin() {
    let link = |to: &str| crate::i18n::link::TranslationLink {
        lang_tag: "en".into(),
        url_path: to.into(),
        display_name: "EN",
    };
    let mut root_song = article("song/index.html", "Song");
    let mut en_song = article("en/lied/index.html", "Lied");
    root_song.translations = vec![link("en/lied/index.html")];
    en_song.translations = vec![link("song/index.html")];
    let docs = vec![root_song, en_song, article("en/aufsatz/index.html", "Aufsatz")];
    let multilingual = ProjectStructure { has_language_trees: true, ..project() };
    let urls = |edition: &str| -> Vec<String> {
        crate::build::folder_embed::select_children_by_slug("", true, false, false, edition, &docs, &multilingual)
            .iter()
            .map(|d| d.url_path.clone())
            .collect()
    };
    assert_eq!(urls(""), vec!["song/index.html", "en/aufsatz/index.html"]);
    assert_eq!(urls("en"), vec!["en/lied/index.html", "en/aufsatz/index.html"]);
}

// ---- digest helpers ------------------------------------------------------

fn key(slug: &str) -> GroupKey {
    GroupKey {
        folder_slug: slug.to_string(),
        depth: Depth::Direct,
        scope_default_tree: false,
        exclude_nav: false,
        edition: String::new(),
    }
}

/// The key the root homepage actually reads: depth `all`, both homepage
/// filters on.
fn root_key() -> GroupKey {
    GroupKey {
        folder_slug: String::new(),
        depth: Depth::All,
        scope_default_tree: true,
        exclude_nav: true,
        edition: String::new(),
    }
}

fn digest(docs: &[ParsedDocument], key: &GroupKey) -> GroupDigest {
    ListingGroups::build(docs, &project(), &[])
        .digest(key)
        .cloned()
        .unwrap_or_else(|| panic!("group {} was not built", key.id()))
}

// ---- Gate 1: excerpt liveness (FM-1), both directions --------------------

#[test]
fn a_first_paragraph_edit_moves_the_contents_digest_and_a_later_one_does_not() {
    let before = digest(&vault(), &key("writings"));

    let mut late_edit = vault();
    late_edit[ALPHA].set_body("First para of alpha.\n\nA COMPLETELY DIFFERENT ninth para.");
    assert_eq!(
        digest(&late_edit, &key("writings")).contents,
        before.contents,
        "an edit below paragraph one cannot reach a card, so it must prune"
    );

    let mut lede_edit = vault();
    lede_edit[ALPHA].set_body("A rewritten lede.\n\nNinth para.");
    assert_ne!(
        digest(&lede_edit, &key("writings")).contents,
        before.contents,
        "the card excerpt IS the first paragraph — this must re-render the host"
    );
}

#[test]
fn unlisting_the_only_folder_inside_a_card_moves_the_contents_digest() {
    let docs = vec![
        folder("index.html"),
        folder("writings/index.html"),
        article("writings/alpha/index.html", "Alpha."),
        folder("writings/deep/index.html"),
        folder("writings/deep/inner/index.html"),
    ];
    let before = digest(&docs, &key("writings"));
    let mut unlisted = docs.clone();
    unlisted[4].listed = Some(false);
    assert_ne!(
        digest(&unlisted, &key("writings")).contents,
        before.contents,
        "the deep card stops leading the pages, so the listing reorders"
    );
}

#[test]
fn a_child_with_a_frontmatter_description_prunes_on_every_body_edit() {
    let mut described = vault();
    described[ALPHA].description = Some("Fixed blurb.".into());
    let body = described[ALPHA].content.clone();
    described[ALPHA].set_body(&body);
    let before = digest(&described, &key("writings"));

    described[ALPHA].set_body("Every single word of this body is new.");
    assert_eq!(
        digest(&described, &key("writings")).contents,
        before.contents,
        "resolve_page_description short-circuits on frontmatter, so the body is \
         invisible to the card"
    );
}

#[test]
fn a_child_embedding_other_pages_leaves_the_digest_unchanged() {
    let mut embedding = vault();
    let before = digest(&embedding, &key("writings"));
    embedding[ALPHA].embedded_listing_urls.insert("writings/beta/index.html".into());
    assert_eq!(
        digest(&embedding, &key("writings")).contents,
        before.contents,
        "the embedded set is body-derived and the host's note reads it, not the card"
    );
}

#[test]
fn a_child_text_count_change_leaves_the_digest_unchanged() {
    let mut counted = vault();
    let before = digest(&counted, &key("writings"));
    counted[ALPHA].article_text_count += 1;
    assert_eq!(
        digest(&counted, &key("writings")).contents,
        before.contents,
        "the count is shown in the page's own header, never on a card"
    );
}

#[test]
fn a_child_markdown_copy_change_leaves_the_digest_unchanged() {
    let copy = |text: &str| serde_json::from_value(serde_json::json!({ "text": text, "places": [], "titled": false, "when": null })).unwrap();
    let mut copied = vault();
    copied[ALPHA].markdown_copy = Some(copy("one body"));
    let before = digest(&copied, &key("writings"));
    copied[ALPHA].markdown_copy = Some(copy("another body"));
    assert_eq!(
        digest(&copied, &key("writings")).contents,
        before.contents,
        "the copy is the page's own body, never shown on a card"
    );
}

// ---- Gate 2: the card-only-projection trap (§4a-ii) ----------------------

#[test]
fn scoped_listing_digest_tracks_local_pins_and_sequence_threshold() {
    let mut docs = vault();
    for doc in &mut docs {
        doc.date = Some("2025-01-01".into());
    }
    let group = key("writings");
    let before = digest(&docs, &group);

    docs[7].order = Some(-1); // The guest is an also_in member, not a sibling.
    let guest = digest(&docs, &group);
    assert_eq!(guest.plan, before.plan, "foreign order cannot change inferred presentation");
    assert_ne!(guest.contents, before.contents, "explicit sort: order can still read the guest's order");

    docs[ALPHA].order = Some(3);
    let pinned = digest(&docs, &group);
    assert_ne!(pinned.plan, guest.plan, "one of three pages pins a row within the chronology");
    docs[3].order = Some(2);
    let sequence = digest(&docs, &group);
    assert_ne!(sequence.plan, pinned.plan, "two of three pages suppress dates without changing the tail axis");
}

/// The style half of the plan is body-derived: `listing_config` calls
/// `resolve_page_description` to decide whether a listing is "rich". So the
/// plan moves on a body edit even where the resolved excerpt is not what the
/// chosen style renders.
#[test]
fn richness_is_a_plan_input_not_only_a_card_input() {
    let mut bare = vault();
    for d in bare.iter_mut() {
        d.set_body("");
        d.date = Some("2025-01-01".into());
    }
    let before = digest(&bare, &key("writings"));

    bare[ALPHA].set_body("Now there is a lede.");
    assert_ne!(
        digest(&bare, &key("writings")).plan,
        before.plan,
        "a listing that gains an excerpt switches auto style list -> summary"
    );
}

// ---- Gate 3: membership liveness ----------------------------------------

#[test]
fn add_delete_rename_and_undraft_all_move_the_membership_digest() {
    let base = digest(&vault(), &key("writings"));

    let mut added = vault();
    added.push(article("writings/gamma/index.html", "new"));
    assert_ne!(digest(&added, &key("writings")).membership, base.membership, "add");

    let mut deleted = vault();
    deleted.remove(ALPHA);
    assert_ne!(digest(&deleted, &key("writings")).membership, base.membership, "delete");

    let mut renamed = vault();
    renamed[ALPHA] = article("writings/alpha-renamed/index.html", "First para of alpha.");
    assert_ne!(digest(&renamed, &key("writings")).membership, base.membership, "rename");

    let mut undrafted = vault();
    undrafted[DRAFT].draft = Some(false);
    assert_ne!(digest(&undrafted, &key("writings")).membership, base.membership, "un-draft");
}

/// The root home lists the whole default tree (`children_depth: all`), so a
/// file added anywhere under it moves the ROOT group too — §4d's "the root
/// renders when a folder's contribution moves", reached without any
/// structural-change fallback.
#[test]
fn a_new_article_moves_the_root_groups_membership_as_well_as_its_folders() {
    let before = digest(&vault(), &root_key());
    let mut added = vault();
    added.push(article("writings/gamma/index.html", "new"));
    assert_ne!(digest(&added, &root_key()).membership, before.membership);
}

/// `children_listed: here` is a fact on the folder's home document, read by the
/// selector, so flipping it moves the digest of every group above the folder and
/// leaves the folder's own group alone.
#[test]
fn children_listed_here_moves_the_groups_above_the_folder_only() {
    let before_root = digest(&vault(), &root_key());
    let before_own = digest(&vault(), &key("writings"));
    let mut docs = vault();
    docs[1].children_listed = Some("here".to_string());
    assert_ne!(digest(&docs, &root_key()).membership, before_root.membership);
    assert_eq!(digest(&docs, &key("writings")).membership, before_own.membership);
    assert!(!members(&docs, "", true).iter().any(|u| u.starts_with("writings/")));
    assert!(members(&docs, "writings", true).iter().any(|u| u == "writings/deep/nested/index.html"));
}

/// A folder card shows "N articles" and the folder's latest child date — both
/// corpus-derived. So a file added two levels down moves the *contents* of a
/// group whose *membership* did not move at all. Nothing in the subfolder's
/// own document changed; a projection that hashed only `ParsedDocument` fields
/// would miss this entirely.
#[test]
fn a_new_grandchild_moves_contents_through_the_subfolder_card_alone() {
    let before = digest(&vault(), &key("writings"));

    let mut added = vault();
    added.push(article("writings/deep/second/index.html", "another"));
    let after = digest(&added, &key("writings"));

    assert_eq!(
        before.membership, after.membership,
        "writings/'s own direct members did not change"
    );
    assert_ne!(
        before.contents, after.contents,
        "writings/deep's card count moved, and that card is part of the contents"
    );
}

// ---- FM-3: a non-deterministic Debug is silent in the expensive direction -

#[test]
fn digests_are_stable_across_two_identical_builds() {
    let docs = vault();
    let a = ListingGroups::build(&docs, &project(), &[]);
    let b = ListingGroups::build(&docs, &project(), &[]);
    assert!(a.len() > 1, "the fixture must produce more than one group");
    for k in [root_key(), key("writings"), key("deep")] {
        assert_eq!(a.digest(&k), b.digest(&k), "{}", k.id());
    }
}

// ---- FM-4: the globals bypass -------------------------------------------

fn day() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap()
}

#[test]
fn the_two_project_flags_that_feed_the_selector_are_listing_globals() {
    let empty = std::collections::HashMap::new();
    let base = listing_globals(&project(), &empty, crate::i18n::Language::En, None, false, day());
    let langs = listing_globals(
        &ProjectStructure { has_language_trees: true, ..project() },
        &empty,
        crate::i18n::Language::En,
        None,
        false,
        day(),
    );
    let folders = listing_globals(
        &ProjectStructure { has_content_folders: false, ..project() },
        &empty,
        crate::i18n::Language::En,
        None,
        false,
        day(),
    );
    assert_ne!(base, langs, "has_language_trees changes membership with no document changing");
    assert_ne!(base, folders, "has_content_folders feeds the exclude_nav filter");
}

// ---- The demoted predicate ----------------------------------------------

#[test]
fn hosts_are_mapped_to_the_groups_they_actually_read() {
    let docs = vault();

    let writings = docs.iter().find(|d| d.url_path == "writings/index.html").unwrap();
    let keys = groups_read_by(writings, &docs).expect("a folder index is a modelled shape");
    assert_eq!(keys, vec![key("writings")]);

    let home = docs.iter().find(|d| d.url_path == "index.html").unwrap();
    let keys = groups_read_by(home, &docs).expect("the root home is a modelled shape");
    assert_eq!(keys, vec![root_key()], "the homepage defaults depth to all and filters its own tree");

    assert!(!hosts_listing(&article("writings/alpha/index.html", "")), "a plain article hosts nothing");
}

/// A plain page whose `children:` names a folder ends in that folder's
/// listing, so it reads that group; as an unmodelled shape it re-rendered on
/// every build that changed nothing.
#[test]
fn a_page_naming_a_folder_in_children_reads_that_folders_group() {
    let mut archive = article("archive/index.html", "every post");
    archive.children_source = Some("[[writings]]".into());
    let mut docs = vault();
    docs.push(archive.clone());

    assert!(hosts_listing(&archive));
    assert_eq!(groups_read_by(&archive, &docs), Some(vec![key("writings")]));
}

/// A language home lists its own tree like the root home does (depth `all`,
/// both homepage filters), unless it asks for `direct`; the root home's key is
/// unchanged beside it.
#[test]
fn a_language_home_reads_its_own_folder_not_the_root_tree() {
    let mut docs = vault();
    docs.push(folder("en/index.html"));

    let en_home = docs.iter().find(|d| d.url_path == "en/index.html").unwrap();
    let keys = groups_read_by(en_home, &docs).expect("a language home is a modelled shape");
    assert_eq!(
        keys,
        vec![GroupKey { folder_slug: "en".into(), depth: Depth::All, scope_default_tree: true, exclude_nav: true, edition: "en".into() }]
    );

    let mut direct = en_home.clone();
    direct.children_depth = Some("direct".into());
    assert_eq!(groups_read_by(&direct, &docs).unwrap(), vec![GroupKey { edition: "en".into(), ..key("en") }]);

    let home = docs.iter().find(|d| d.url_path == "index.html").unwrap();
    assert_eq!(groups_read_by(home, &docs).unwrap(), vec![root_key()]);
}

/// Editing a post under `en/` must dirty the language home's group and not the
/// root home's, and editing a root post the reverse.
#[test]
fn a_post_edit_dirties_only_the_home_of_its_own_language() {
    let mut docs = vault();
    docs.push(folder("en/index.html"));
    let digest_of = |docs: &[ParsedDocument], host: &str| {
        let host = docs.iter().find(|d| d.url_path == host).unwrap();
        let mut p = project();
        p.has_language_trees = true;
        let groups = ListingGroups::build(docs, &p, &[]);
        groups_read_by(host, docs)
            .unwrap()
            .iter()
            .map(|k| groups.digest(k).cloned().unwrap_or_else(|| panic!("group {} was not built", k.id())))
            .collect::<Vec<_>>()
    };
    let (en_before, root_before) = (digest_of(&docs, "en/index.html"), digest_of(&docs, "index.html"));

    let mut en_edited = docs.clone();
    en_edited.iter_mut().find(|d| d.url_path == "en/hello/index.html").unwrap().set_body("changed lede");
    assert_ne!(digest_of(&en_edited, "en/index.html"), en_before, "en edit must dirty the en home");
    assert_eq!(digest_of(&en_edited, "index.html"), root_before, "en edit must not dirty the root home");

    let mut root_edited = docs.clone();
    root_edited.iter_mut().find(|d| d.url_path == "writings/alpha/index.html").unwrap().set_body("changed lede");
    assert_ne!(digest_of(&root_edited, "index.html"), root_before, "root edit must dirty the root home");
    assert_eq!(digest_of(&root_edited, "en/index.html"), en_before, "root edit must not dirty the en home");
}

/// An unrecognised host shape re-renders. Over-approximation is the only safe
/// default (rustc keeps `eval_always` for the same reason), and it is what
/// every host shape did before this model.
#[test]
fn an_unmodelled_host_shape_yields_no_groups_and_therefore_renders() {
    let mut override_home = article("en/mountain-home/index.html", "a language home override");
    override_home.is_home_override = true;
    assert!(hosts_listing(&override_home));
    assert!(
        groups_read_by(&override_home, &[override_home.clone()]).is_none(),
        "a home-override page whose url is not a folder index is not modelled"
    );

    let mut dangling = article("page/index.html", "");
    dangling.children_source = Some("[[NoSuchFolder]]".into());
    dangling.children_in = Some("sidebar".into());
    assert!(hosts_listing(&dangling));
    assert!(
        groups_read_by(&dangling, &[dangling.clone()]).is_none(),
        "an unresolvable sidebar target must render, never silently prune"
    );
}

// ---- Term claim pages (design: 2026-09-01-tags-and-authors-design.md) ----

#[test]
fn a_term_claim_page_hosts_the_terms_group_and_its_membership_moves_with_authorship() {
    let mut claim = article("about/jo/index.html", "bio");
    claim.term_listing = Some("authors/林小滿".to_string());
    assert!(hosts_listing(&claim));

    let mut docs = vault();
    let mut credited = article("writings/credited/index.html", "x");
    credited.also_in = Some(vec!["authors/林小滿".to_string()]);
    docs.push(credited);
    docs.push(claim.clone());

    let keys = groups_read_by(&claim, &docs).expect("term hosts are a modelled shape");
    assert!(keys.iter().any(|k| k.folder_slug == "authors/林小滿"));

    // Crediting one more article moves the group's membership digest — the
    // signal that re-renders the claim page.
    let before = digest(&docs, &key("authors/林小滿"));
    let mut more = docs.clone();
    let mut another = article("writings/another/index.html", "y");
    another.also_in = Some(vec!["authors/林小滿".to_string()]);
    more.push(another);
    assert_ne!(digest(&more, &key("authors/林小滿")).membership, before.membership);
}

/// A folder index that claims a term ends in the term's listing in place of
/// its own folder's, so a page added to its folder does not re-render it.
#[test]
fn a_folder_index_claiming_a_term_reads_only_the_terms_group() {
    let mut docs = vault();
    let writings = docs.iter_mut().find(|d| d.url_path == "writings/index.html").unwrap();
    writings.term_listing = Some("authors/林小滿".to_string());
    let writings = writings.clone();
    assert_eq!(groups_read_by(&writings, &docs), Some(vec![key("authors/林小滿")]));
}

// ---- series-chain steps as listing-group readers ---------------------------

fn series_vault() -> Vec<ParsedDocument> {
    let mut parent = folder("series/index.html");
    parent.series = Some(crate::build::types::SeriesField::Flag(true));
    let part1 = article("series/part-1/index.html", "one");
    let part2 = article("series/part-2/index.html", "two");
    vec![parent, part1, part2]
}

#[test]
fn a_series_step_reads_its_parents_folder_listing_key() {
    let docs = series_vault();
    let part1 = docs.iter().find(|d| d.url_path == "series/part-1/index.html").unwrap();
    assert!(is_series_member(part1, &docs));

    let keys = groups_read_by(part1, &docs).expect("a series step is a modelled shape");
    assert!(
        keys.iter().any(|k| k.folder_slug == "series" && k.depth == Depth::Direct),
        "expected the parent's own direct-children key, got {keys:?}"
    );
}

#[test]
fn a_step_that_opted_out_is_not_a_series_member() {
    let mut docs = series_vault();
    let idx = docs.iter().position(|d| d.url_path == "series/part-1/index.html").unwrap();
    docs[idx].series = Some(crate::build::types::SeriesField::Flag(false));
    assert!(!is_series_member(&docs[idx].clone(), &docs));
}

#[test]
fn an_ordered_folder_that_leaves_series_unset_has_no_series_members() {
    let mut docs = series_vault();
    let parent_idx = docs.iter().position(|d| d.url_path == "series/index.html").unwrap();
    docs[parent_idx].series = None;
    docs[parent_idx].direct_children_sort = Some(moss_core::sort::ResolvedSort::with_list(moss_core::sort::SortAxis::Order, vec!["part-1".to_string()]));
    let part1 = docs.iter().find(|d| d.url_path == "series/part-1/index.html").unwrap().clone();
    assert!(!is_series_member(&part1, &docs), "ordering a folder does not make it a series");
}

#[test]
fn no_step_is_a_series_member_when_the_parents_chrome_is_off() {
    let mut docs = series_vault();
    let parent_idx = docs.iter().position(|d| d.url_path == "series/index.html").unwrap();
    docs[parent_idx].series = Some(crate::build::types::SeriesField::Flag(false));
    let part1 = docs.iter().find(|d| d.url_path == "series/part-1/index.html").unwrap().clone();
    assert!(!is_series_member(&part1, &docs));
}

#[test]
fn a_root_level_document_is_never_a_series_member() {
    let docs = vault();
    let about = article("about/index.html", "x");
    // Only one path segment above it — `is_series_member` requires a real
    // parent folder two levels up, the same shape `render/html.rs`'s own
    // series-nav block checks before it looks anything up.
    assert!(!is_series_member(&about, &docs));
}

/// A German and a root page both name the same person: each term page is its
/// own group, and an edit to one page moves only its own edition's digest.
#[test]
fn an_edit_moves_only_the_term_group_of_its_own_edition() {
    let mut docs = vec![
        article("en-post/index.html", "Root lede."),
        article("de/de-post/index.html", "German lede."),
        folder("authors/ada/index.html"),
        folder("de/authors/ada/index.html"),
    ];
    docs[0].author = vec!["Ada".into()];
    docs[1].author = vec!["Ada".into()];
    let kinds = vec![crate::build::terms::TermKind { sort: Vec::new(), roles: Default::default(), values: Default::default(), lang: String::new(),
        cards: false,
        key: "authors".into(),
        fields: vec!["author".into()],
        title: "Authors".into(),
        titles: Vec::new(), counts: Vec::new(), is_place: false,
        parents: Default::default(),
        explorer: None,
        line: None, slugs: Default::default(),
    }];
    crate::build::terms::derive_terms(&mut docs, kinds);
    let (en, de) = (key("authors/ada"), GroupKey { edition: "de".into(), ..key("de/authors/ada") });
    let (en_before, de_before) = (digest(&docs, &en), digest(&docs, &de));

    let mut german_edited = docs.clone();
    german_edited[1].set_body("A rewritten German lede.");
    assert_eq!(digest(&german_edited, &en), en_before, "the root term page is untouched");
    assert_ne!(digest(&german_edited, &de), de_before, "the German term page lists the edited page");

    let mut root_edited = docs.clone();
    root_edited[0].set_body("A rewritten root lede.");
    assert_ne!(digest(&root_edited, &en), en_before);
    assert_eq!(digest(&root_edited, &de), de_before);
}
