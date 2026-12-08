//! Integration: the nav language switcher renders only on a site that really
//! publishes more than one language edition — driven through the REAL build
//! pipeline, asserting on emitted HTML.
//!
//! The unit tests under `build::render::lang_roots` and `i18n::site_languages`
//! pin the policy functions in isolation. Nothing bound the two *call sites*
//! (`render/html.rs` for authored pages, `render/blocking.rs` for synthesized
//! folder indexes): hard-coding their `multi` argument to `true` failed zero
//! tests, and no fixture is a monolingual site with a page whose language
//! differs from the root.
//!
//! The case: a site entirely Chinese with `site.lang = "en"`. A
//! document's `lang` is content-detected when frontmatter is silent, so its
//! articles resolve to `zh-hans` while its prose-less homepage falls through to
//! the config default and labels the site root "en". The switcher's
//! homepage-root fallback must not offer every article "EN → /" — the same
//! edition the reader is already in.

use std::fs;
use std::path::{Path, PathBuf};
use moss_build::moss_paths::MossPaths;

/// Cleanup guard: removes the test dir on drop — but LEAKS it when the test is
/// panicking, so a failing assertion leaves the built site on disk to inspect.
/// Every assertion here is about emitted HTML; deleting it on failure would
/// throw away the only evidence.
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("test failed — build kept at {}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A non-dot test dir under the repo's target/ (artifacts stay in-repo; a
/// leading-dot name like tempfile's `.tmp...` would be skipped by the scanner).
fn make_test_dir() -> (PathBuf, Cleanup) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-tmp")
        .join(format!("lang_switcher_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create test dir");
    (dir.clone(), Cleanup(dir))
}

/// Enough Chinese prose for `whatlang` to resolve the page to `zh-hans`.
const ZH_PROSE: &str = "这是一篇用简体中文写成的文章。文章讨论了文化与生态之间的关系，\
                        以及这种关系如何影响我们对世界的理解和思考方式。";

const EN_PROSE: &str = "This page is written in English. It discusses the relationship \
                        between culture and ecology, and how that relationship shapes the \
                        way we understand and think about the world around us.";

fn write(project: &Path, rel: &str, body: &str) {
    let path = project.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(&path, body).unwrap_or_else(|e| panic!("write {rel}: {e}"));
}

/// `.moss/config.toml` pinning the site language, so the root label is
/// deterministic and does not depend on content-majority detection.
fn write_config(project: &Path, site_lang: &str) {
    write(project, ".moss/config.toml", &format!("[site]\nlang = \"{site_lang}\"\n"));
}

/// Build, then return every emitted page as `(url_path, html)`.
fn build_pages(project: &Path) -> Vec<(String, String)> {
    let project_path = project.to_string_lossy().into_owned();
    let result = moss::build_sync(&project_path, false);
    assert!(result.is_ok(), "build failed: {result:?}");

    let out = MossPaths::new(&project).current_ptr();
    let mut pages: Vec<(String, String)> = walkdir::WalkDir::new(&out)
        .follow_links(true)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "html"))
        .map(|e| {
            // `/`-separated on every platform so the expected sets below hold.
            let rel = e.path().strip_prefix(&out).unwrap().to_string_lossy().replace('\\', "/");
            (rel, fs::read_to_string(e.path()).expect("read page"))
        })
        .collect();
    pages.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(!pages.is_empty(), "build emitted no HTML under {}", out.display());
    pages
}

/// The pages carrying a rendered switcher (`nav.rs` emits `.nav-lang-toggle`).
///
/// Where a test asserts an exact set, the URLs of *translated* pages come from
/// slug resolution (`resolve_duplicate_slugs_with_lang`), not from the switcher
/// — a change there fails these tests for an unrelated reason. The page set is
/// still the right assertion: it is what a reader sees.
fn pages_with_switcher(pages: &[(String, String)]) -> Vec<String> {
    pages
        .iter()
        .filter(|(_, html)| html.contains("nav-lang-toggle"))
        .map(|(url, _)| url.clone())
        .collect()
}

/// End to end: one edition, `site.lang` disagreeing with the
/// content, a homepage with nothing to detect from. No page may offer a switch.
///
/// This is what binds `render/html.rs`'s call site — it fails if `multi` is
/// hard-coded true there.
#[test]
fn monolingual_site_renders_no_language_switcher() {
    let (project, _cleanup) = make_test_dir();
    // Frontmatter only: no prose to detect from, so the homepage falls through
    // to `site.lang` and labels the root "en" on an all-Chinese site.
    write(&project, "index.md", "---\ntitle: 首页\n---\n");
    write(&project, "文稿/华夏文化.md", &format!("---\ntitle: 华夏文化\n---\n\n{ZH_PROSE}\n"));
    write(&project, "文稿/学术话语.md", &format!("---\ntitle: 学术话语\n---\n\n{ZH_PROSE}\n"));
    write_config(&project, "en");

    let pages = build_pages(&project);
    let with = pages_with_switcher(&pages);
    assert!(with.is_empty(), "monolingual site must render no switcher, got {with:?}");
}

/// Flipping `site.lang` moves which pages disagree with it; it must not move
/// the bug. Symmetry check — before the gate, this shape put the toggle on the
/// site's one English page instead.
#[test]
fn monolingual_site_stays_switcherless_with_the_other_site_lang() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", "---\ntitle: 首页\n---\n");
    write(&project, "文稿/华夏文化.md", &format!("---\ntitle: 华夏文化\n---\n\n{ZH_PROSE}\n"));
    write(&project, "essays/on-ecology.md", &format!("---\ntitle: On Ecology\n---\n\n{EN_PROSE}\n"));
    write_config(&project, "zh-hans");

    let pages = build_pages(&project);
    let with = pages_with_switcher(&pages);
    assert!(with.is_empty(), "flipping site.lang must not relocate the bug, got {with:?}");
}

/// `build_translation_links` groups by stem / `translationKey` with no language
/// comparison, so a `foo.md` / `foo.zh-hans.md` pair written in the SAME
/// language cross-links. That is a variant of one page, not a second edition —
/// counting it re-enabled the root fallback for every unrelated page on the
/// monolingual site above.
#[test]
fn same_language_translation_pair_does_not_resurrect_the_switcher() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", "---\ntitle: 首页\n---\n");
    write(&project, "文稿/华夏文化.md", &format!("---\ntitle: 华夏文化\n---\n\n{ZH_PROSE}\n"));
    // Both Chinese: the bare page declares it, since on a site declaring `en`
    // its prose alone would not.
    write(&project, "介绍.md", &format!("---\ntitle: 介绍\nlang: zh-hans\n---\n\n{ZH_PROSE}\n"));
    write(&project, "介绍.zh-hans.md", &format!("---\ntitle: 介绍\n---\n\n{ZH_PROSE}\n"));
    write_config(&project, "en");

    let pages = build_pages(&project);
    let with = pages_with_switcher(&pages);
    assert!(with.is_empty(), "a same-language pair is not an edition, got {with:?}");
}

/// Drafts stay in the document set. Two unpublished pages must not flip the
/// gate for the whole site — a reader cannot switch to an edition that is not
/// published.
///
/// The drafts keep the links to *each other*: those are authored translations
/// (step 1), which the gate never touches. What must not happen is the rest of
/// the site inheriting the homepage-root fallback off the back of them.
#[test]
fn draft_translation_pair_does_not_resurrect_the_switcher() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", "---\ntitle: 首页\n---\n");
    write(&project, "文稿/华夏文化.md", &format!("---\ntitle: 华夏文化\n---\n\n{ZH_PROSE}\n"));
    write(&project, "about.md", &format!("---\ntitle: About\ndraft: true\n---\n\n{EN_PROSE}\n"));
    write(&project, "about.zh-hans.md", &format!("---\ntitle: 关于\ndraft: true\n---\n\n{ZH_PROSE}\n"));
    write_config(&project, "en");

    let pages = build_pages(&project);
    let with = pages_with_switcher(&pages);
    assert_eq!(
        with,
        vec!["about/index.html".to_string(), "zh-hans/about/index.html".to_string()],
        "only the two drafts may link to each other; no public page gets the root fallback"
    );
}

/// An indexless language tree has a generated front door represented in the
/// canonical document tree. Both editions can link to their counterpart root,
/// including the generated index rendered by `render/blocking.rs`.
#[test]
fn lang_tree_without_an_authored_index_keeps_its_switcher() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", &format!("---\ntitle: Home\n---\n\n{EN_PROSE}\n"));
    write(&project, "about.md", &format!("---\ntitle: About\n---\n\n{EN_PROSE}\n"));
    // No zh-hans/index.md anywhere.
    write(&project, "zh-hans/关于.md", &format!("---\ntitle: 关于\n---\n\n{ZH_PROSE}\n"));
    write(&project, "zh-hans/新闻.md", &format!("---\ntitle: 新闻\n---\n\n{ZH_PROSE}\n"));
    write_config(&project, "en");

    let pages = build_pages(&project);
    // Exact set: both editions can reach the represented counterpart root.
    assert_eq!(
        pages_with_switcher(&pages),
        vec![
            "about/index.html".to_string(),
            "index.html".to_string(),
            "zh-hans/index.html".to_string(),
            "zh-hans/关于/index.html".to_string(),
            "zh-hans/新闻/index.html".to_string(),
        ],
        "both editions link through the indexless tree's generated front door"
    );
}

/// A top-level folder whose name merely *looks* like a language code is not an
/// edition. `lang_tree_prefix` recognizes ~51 codes but `Language::from_code`
/// resolves 6, so for `it/` the folder-inheritance step never fires and these
/// pages are Chinese by content detection — a coincidence, not an Italian
/// edition. Counting it returned the original "EN → /" toggle to every page,
/// including `文学/` which has nothing to do with the folder.
/// A folder named after a language code IS an edition, whatever its prose says,
/// because the folder rung already declares it: this page has emitted
/// `<html lang="it">` since the folder rung landed. The switcher used to disagree, because it was
/// keyed on the interface enum, which resolves `it` to English and so saw one
/// language; the page told crawlers Italian while offering no way into or out
/// of the Italian edition. Both now read the same declared tag.
///
/// A folder that is NOT a language code (`文学/`) is still not an edition — that
/// is `lang_tree_prefix`'s allowlist, and it is what keeps an ordinary
/// monolingual site switcherless.
#[test]
fn a_folder_named_after_a_language_code_is_the_edition_its_pages_declare() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", "---\ntitle: 首页\n---\n");
    write(&project, "it/技术.md", &format!("---\ntitle: 技术\n---\n\n{ZH_PROSE}\n"));
    write(&project, "文学/文化.md", &format!("---\ntitle: 文化\n---\n\n{ZH_PROSE}\n"));
    write_config(&project, "en");

    let pages = build_pages(&project);
    let page = |url: &str| {
        pages.iter().find(|(u, _)| u == url).map(|(_, h)| h.as_str())
            .unwrap_or_else(|| panic!("no page at {url}"))
    };
    let it = page("it/技术/index.html");
    assert!(it.contains(r#"lang="it""#), "the folder rung declares Italian");
    assert!(it.contains("nav-lang-toggle"), "so the switcher must offer the way out");
    assert!(
        it.contains(r#"<span class="nav-lang-current">Italiano</span>"#),
        "labeled by endonym, not the enum's EN"
    );

    // The other folder is not a language code, so it stays inside the site's
    // own edition and its switcher offers only the real `it/` one.
    assert!(page("文学/文化/index.html").contains(r#"lang="en""#));
}

/// Positive control: an authored translation pair in two different languages
/// publishes a second edition, and the root fallback reaches it from pages that
/// have no translation of their own. Guards against a gate that is simply
/// always off.
#[test]
fn authored_translation_pair_keeps_the_switcher() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", &format!("---\ntitle: Home\n---\n\n{EN_PROSE}\n"));
    write(&project, "about.md", &format!("---\ntitle: About\nlang: en\n---\n\n{EN_PROSE}\n"));
    write(&project, "about.zh-hans.md", &format!("---\ntitle: 关于\nlang: zh-hans\n---\n\n{ZH_PROSE}\n"));
    write_config(&project, "en");

    let pages = build_pages(&project);
    let with = pages_with_switcher(&pages);
    assert!(!with.is_empty(), "an authored translation pair must render a switcher");
}

/// The other half of that fix. The switcher's SET was keyed on the
/// three-variant interface enum while hreflang was already keyed on the
/// declared tag, so a site publishing `en` + `fr` + `de` collapsed to one
/// "language", `site_publishes_multiple_languages` said no, and no switcher
/// rendered at all — on a site whose own `<link rel=alternate>` block
/// advertised all three editions.
///
/// Labels come from the endonym table (`moss_core::home::endonym`), not from
/// the enum's short chips: a reader looking for the French edition is looking
/// for "Français". The languages moss does translate its interface into
/// (English, German, both Chinese scripts) keep their short chips: `EN`, `DE`.
#[test]
fn a_site_in_languages_moss_ships_no_interface_for_still_gets_a_switcher() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", &format!("---\ntitle: Home\n---\n\n{EN_PROSE}\n"));
    write(
        &project,
        "fr/index.md",
        "---\ntitle: Accueil\n---\n\nCette page est écrite en français et parle de culture.\n",
    );
    write(
        &project,
        "de/index.md",
        "---\ntitle: Startseite\n---\n\nDiese Seite ist auf Deutsch geschrieben und handelt von Kultur.\n",
    );
    write_config(&project, "en");

    let pages = build_pages(&project);
    let home = pages
        .iter()
        .find(|(u, _)| u == "index.html")
        .map(|(_, h)| h.as_str())
        .expect("a homepage");

    assert!(home.contains("nav-lang-toggle"), "three editions must render a switcher");
    for tag in ["fr", "de"] {
        assert!(
            home.contains(&format!(r#"hreflang="{tag}""#)),
            "the switcher must link the {tag} edition"
        );
    }
    assert!(home.contains("Français"), "the fr chip must read Français, not a code");
    assert!(!home.contains("Deutsch"), "the de chip is a translated edition's short chip");
    assert!(home.contains(">DE<"), "the de chip must read DE");
    assert!(
        home.contains(r#"<span class="nav-lang-current">EN</span>"#),
        "the current chip still uses the short label for a language moss does translate"
    );
}

// ---------------------------------------------------------------------------
// `<html lang>` describes the content, not the chrome
// ---------------------------------------------------------------------------

/// The `lang` attribute of every emitted page, as `(url, lang)`.
fn page_langs(pages: &[(String, String)]) -> Vec<(String, String)> {
    pages
        .iter()
        .filter_map(|(url, html)| {
            let at = html.find("<html")?;
            let tag = &html[at..at + html[at..].find('>')?];
            let key = tag.find("lang=\"")? + "lang=\"".len();
            let rest = &tag[key..];
            Some((url.clone(), rest[..rest.find('"')?].to_string()))
        })
        .collect()
}

/// The bug: moss recognizes ~50 language codes as trees but has interface
/// strings for three, and both questions were answered by the same value. A
/// `ja/` tree therefore resolved to the site default and every page in it was
/// served as `lang="zh-Hant"` — a false claim about the content, which screen
/// readers and crawlers act on.
///
/// The fix is a split, so this asserts the split holds in both directions: the
/// Japanese page declares Japanese, and the pages in the three real editions
/// still get their canonical tag rather than a raw folder name (`zh-tw/` must
/// stay `zh-Hant`, not become `zh-TW`).
#[test]
fn a_language_tree_without_interface_strings_still_declares_its_own_language() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", &format!("---\ntitle: 首頁\n---\n\n{ZH_PROSE}\n"));
    write(&project, "en/index.md", &format!("---\ntitle: Home\n---\n\n{EN_PROSE}\n"));
    write(
        &project,
        "ja/index.md",
        "---\ntitle: ホーム\n---\n\n日本語で書かれた記事です。文化と生態の関係について論じています。\n",
    );
    // A `zh-tw/` tree: recognized by BOTH allowlists. The wide one would emit
    // its folder name verbatim, so this is what pins the narrow one as the
    // authority wherever a `Language` variant exists.
    write(&project, "zh-tw/index.md", "---\ntitle: 首頁\nlang: zh-hant\n---\n\n繁體中文的內容。\n");
    write_config(&project, "zh-hant");

    let langs = page_langs(&build_pages(&project));
    let lang_of = |url: &str| {
        langs
            .iter()
            .find(|(u, _)| u == url)
            .map(|(_, l)| l.as_str())
            .unwrap_or_else(|| panic!("no page at {url} in {langs:?}"))
    };

    assert_eq!(lang_of("ja/index.html"), "ja", "a ja/ page must not claim to be Chinese");
    assert_eq!(lang_of("en/index.html"), "en");
    assert_eq!(
        lang_of("zh-tw/index.html"),
        "zh-Hant",
        "a language with a Language variant keeps its canonical tag, not the raw folder name"
    );
    // The root's prose is Simplified, but the declared `site.lang` holds on
    // every page. Asserted only to pin the canonical *form*.
    assert_eq!(lang_of("index.html"), "zh-Hant");
}

/// A synthesized folder index speaks the language its folder was INFERRED
/// to have, in every string — not just the `<html lang>` and the listing.
///
/// The folder's language is content-inferred (English prose in a folder
/// with no language in its path, on a site that declares none and reads as
/// Chinese), which is the one input
/// where the two derivations the render loop used to hold disagreed: the
/// document's `lang` came from the path alone (⇒ the site language) and
/// drove the shell's UI strings, while the listing and H1 read the
/// folder-aware language — so the toggle said 切換主題 over an English index.
/// The synthetic document is built once with the
/// folder-aware language and the loop reads everything off it.
#[test]
fn synthesized_folder_index_chrome_speaks_the_inferred_folder_language() {
    let (project, _cleanup) = make_test_dir();
    // Only a site that declares no language has its folders inferred; the long
    // Chinese home makes the site itself Chinese.
    write(&project, "index.md", &format!("---\ntitle: 首页\n---\n\n{}\n", ZH_PROSE.repeat(10)));
    // No `essays/index.md` — synthesized. Nothing in the path says English.
    write(&project, "essays/one.md", &format!("---\ntitle: One\n---\n\n{EN_PROSE}\n"));
    write(&project, "essays/two.md", &format!("---\ntitle: Two\n---\n\n{EN_PROSE}\n"));
    write(&project, ".moss/config.toml", "[site]\n");

    let pages = build_pages(&project);
    let (_, essays) = pages
        .iter()
        .find(|(url, _)| url == "essays/index.html")
        .expect("essays/index.html is synthesized");
    assert!(
        essays.contains(r#"aria-label="Toggle theme""#) && !essays.contains("切换主题"),
        "the synthesized index's chrome must speak the folder's inferred language (English), not the site's"
    );
}

/// Binds the *second* call site. Synthesized folder indexes are rendered by
/// `render/blocking.rs`, not `render/html.rs`, and that one additionally used
/// `Language::code()` — the internal lowercase routing key — so it emitted
/// `lang="zh-hant"` where every authored page emitted `zh-Hant`.
///
/// This file exists because binding only one of two call sites is how the
/// switcher bug shipped; the same shape applies here.
#[test]
fn synthesized_folder_indexes_use_the_same_lang_as_authored_pages() {
    let (project, _cleanup) = make_test_dir();
    write(&project, "index.md", &format!("---\ntitle: 首頁\n---\n\n{ZH_PROSE}\n"));
    // No `ja/記事/index.md` — the folder index under it is synthesized.
    write(
        &project,
        "ja/記事/初日.md",
        "---\ntitle: 初日\n---\n\n日本語で書かれた記事です。文化と生態の関係について論じています。\n",
    );
    write_config(&project, "zh-hant");

    let langs = page_langs(&build_pages(&project));
    for (url, lang) in &langs {
        if url.starts_with("ja/") {
            assert_eq!(lang, "ja", "{url} is inside the ja/ tree but declares {lang}");
        }
        assert!(
            lang != "zh-hant",
            "{url} emitted the internal lowercase routing key instead of the canonical tag"
        );
    }
}
