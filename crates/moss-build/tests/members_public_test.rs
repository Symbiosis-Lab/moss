//! Invented restricted content must never reach any served artifact.
use moss_build::moss_paths::MossPaths;
use std::fs;
use std::io::Read;
use moss_build::build::BuildTrigger;

#[path = "it/site.rs"]
mod site;

const SECRET: &str = "quartz-private-sentinel-837461";
const CONFIG: &str = "schema_version = 6\n[site]\nlang = 'en'\nurl = 'https://journal.example/'\nsearch = true\npublish_source = true\n[ai]\nllms_txt = true\n";

fn assert_public(site: &site::Site) {
    let mut count = 0;
    for entry in walkdir::WalkDir::new(site.output("")) {
        let entry = entry.unwrap();
        if !entry.file_type().is_file() || entry.path().starts_with(site.output("_gated")) { continue; }
        let bytes = fs::read(entry.path()).unwrap();
        assert!(!bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()),
            "private body leaked into {}", entry.path().display());
        count += 1;
    }
    // Search is generated asynchronously in production; exercise its real
    // indexer synchronously here and inspect decompressed fragment contents.
    let search = moss_build::build::feeds::search::build_search_index(&site.output("")).unwrap();
    assert!(search.pages > 0);
    let mut fragments = 0;
    for file in search.files.iter().filter(|f| f.rel_path.starts_with("fragment/")) {
        let mut decoded = String::new();
        flate2::read::GzDecoder::new(&file.bytes[..]).read_to_string(&mut decoded).unwrap();
        assert!(!decoded.contains(SECRET), "private search fragment: {}", file.rel_path);
        fragments += 1;
    }
    assert!(fragments > 0);
    assert!(count > 10, "must inspect a real site's served files");
    for name in ["index.html", "rss.xml", "_moss/previews.json", "llms.txt", "_moss/members.json"] {
        assert!(site.output(name).exists(), "missing {name}");
    }
}

#[test]
fn members_bodies_never_reach_public_outputs_or_transclusions() {
    let marked = format!("---\ntitle: A public title\ndate: 2026-01-01\ntags: [Journal]\nmembers: subscribers\n---\nVisible preview.\n<!--members-only-->\n{SECRET}\n");
    let no_marker = format!("---\ntitle: No preview\ndate: 2026-01-02\ndescription: A public description\nmembers: subscribers\n---\n{SECRET}\n");
    let paid = format!("members: paid\ntitle: Paid page\ndate: 2026-01-03\n---\nPaid public preview.\n<!--members-only-->\n{SECRET}\n");
    let invalid = format!("---\ntitle: Invalid declaration\nmembers: false\nweight: wrong\n---\n{SECRET}\n");
    let broken = format!("---\nmembers: [invalid\n---\n{SECRET}\n");
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Journal\n---\nWelcome.\n\n![[members]]\n\n![[no-preview]]\n\n![[paid]]\n\n![[invalid]]\n\n![[broken]]\n"),
        ("members.md", &marked), ("no-preview.md", &no_marker), ("paid.md", &paid),
        ("invalid.md", &invalid), ("broken.md", &broken),
        ("letters/index.md", "---\ntitle: Letters\n---\n"), ("letters/first.md", &marked.replace("A public title", "First letter")),
    ]);
    assert_public(&site);
    let listing = site.html("letters/index.html");
    assert!(listing.contains("Visible preview.") && !listing.contains("members-only"), "the card shows the opening words alone: {listing}");
    assert!(site.html("members/index.html").contains("Visible preview."));
    assert!(site.html("index.html").contains("Visible preview."), "public transclusion keeps the preview");
    assert!(site.html("paid/index.html").contains("Paid public preview."));
    assert!(site.html("no-preview/index.html").contains("A public description"));
    assert!(site.html("members/index.html").contains("class=\"moss-members\""));
    assert!(site.html("members/index.html").contains("moss-subscribe-form"));
    assert_eq!(site.html("_moss/members.json"), "{\"join\":\"open\"}");
    // A subscribers page has its whole version under the gated prefix, at the
    // same path; a paid page has none, since no host can check a paid reader.
    let whole = site.html("_gated/members/index.html");
    assert!(whole.contains(SECRET) && whole.contains("Visible preview."));
    assert!(!whole.contains("class=\"moss-members\""), "the whole version asks nobody to subscribe");
    assert!(site.html("_gated/no-preview/index.html").contains(SECRET));
    assert!(!site.output("_gated/paid").exists());
    let manifest = manifest_of(&site);
    let gated = moss_build::build::emit::members::gated_entries(&manifest, &gates_of(&site)).unwrap();
    assert_eq!(
        serde_json::to_value(gated.get("_gated/members/index.html")).unwrap(),
        serde_json::json!({ "access": "subscribers", "fallback": "projection" })
    );
    assert!(gated.keys().all(|path| manifest.contains_key(path.strip_prefix("_gated/").unwrap())), "every gated page has its public version");
    assert!(site.html("_moss/source/members.md").contains("Visible preview."));
    assert!(site.html("_moss/source/paid.md").contains("Paid public preview."));
    // The author's source retains the full body.
    assert!(fs::read_to_string(site.root.join("members.md")).unwrap().contains(SECRET));
}

#[test]
fn a_public_page_becomes_restricted_on_cached_rebuild_and_join_policy_changes() {
    let public = format!("---\ntitle: Changing page\ndate: 2026-01-01\n---\n{SECRET}\n");
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG), ("index.md", "---\ntitle: Home\n---\n![[changing]]\n"),
        ("changing.md", &public),
    ]);
    assert!(site.html("changing/index.html").contains(SECRET));
    // Warm the in-process parse cache, including the transclusion host.
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("changing.md")])).unwrap();
    site.write("changing.md", &public.replacen("date:", "members: paid\ndate:", 1));
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("changing.md")])).unwrap();
    assert_public(&site);
    site.write(".moss/config.toml", &format!("{CONFIG}\n[members]\njoin = 'invite'\n"));
    site.rebuild();
    assert_public(&site);
    assert_eq!(site.html("_moss/members.json"), "{\"join\":\"invite\"}");
    site.write(".moss/config.toml", CONFIG);
    site.rebuild();
    assert_eq!(site.html("_moss/members.json"), "{\"join\":\"open\"}");
}

#[test]
fn an_invalid_join_policy_does_not_fall_back_to_open() {
    let site = site::Site::new(&[("index.md", "Home")]);
    site.write(".moss/config.toml", &format!("{CONFIG}\n[members]\njoin = 'invte'\n"));
    let error = site::build_sync(&site.root.to_string_lossy(), BuildTrigger::Full).unwrap_err();
    assert!(error.contains("[members]"), "{error}");
}

#[test]
fn every_markdown_spelling_projects_archives_and_transclusions() {
    let names = ["secret.MD", "Secret.Markdown", "third.mDoWn", "fourth.MkD"];
    let source = format!("---\ntitle: Restricted source\ndate: 2026-01-01\nmembers: subscribers\n---\nVisible mixed-case preview.\n<!--members-only-->\n{SECRET}\n");
    let home = format!("---\ntitle: Home\n---\n{}", names.iter().map(|name| format!("![[{name}]]\n\n")).collect::<String>());
    let mut files = vec![(".moss/config.toml", CONFIG), ("index.md", home.as_str())];
    for name in names { files.push((name, source.as_str())); }
    let site = site::Site::new(&files);
    assert_public(&site);
    for name in names {
        let archive = site.html(&format!("_moss/source/{name}"));
        assert!(archive.contains("Visible mixed-case preview."), "{name}");
        assert_eq!(fs::read_to_string(site.root.join(name)).unwrap(), source);
    }
    assert!(site.html("index.html").matches("Visible mixed-case preview.").count() >= 4);
}

#[test]
fn uncertain_members_frontmatter_exposes_no_metadata_or_preview() {
    let heads = [
        "--- \nmembers: paid\n",
        "members\n---\n",
        "'members' : paid\n---\n",
        "members:paid\n---\n",
        "MEMBERS: public\n---\n",
        "\u{feff}--- \r\nmembers: paid\r\n",
        "  ---\n 'members' : public\nbroken: [\n---\n",
        "---\nmembers paid\n---\n",
        "---\ntitle: Public title\nmembers: null\n---\n",
        "---\ntitle: Public title\nmembers: 'unknown'\n---\n",
        "---\n'members': public\nbroken: [\n---\n",
    ];
    let sources: Vec<_> = heads.iter().enumerate().map(|(i, head)| {
        (format!("uncertain-{i}.MD"), format!("{head}{SECRET} preview\n<!--members-only-->\n{SECRET}"))
    }).collect();
    let home = sources.iter().map(|(path, _)| format!("![[{path}]]\n\n")).collect::<String>();
    let mut files = vec![(".moss/config.toml", CONFIG), ("index.md", home.as_str())];
    files.extend(sources.iter().map(|(path, source)| (path.as_str(), source.as_str())));
    let site = site::Site::new(&files);
    assert_public(&site);
    for (path, source) in &sources {
        assert_eq!(fs::read_to_string(site.root.join(path)).unwrap(), *source);
        let archived = site.html(&format!("_moss/source/{path}"));
        assert!(archived.contains("<!--members-only-->") && !archived.contains("members:"), "{path}");
        let url = path.to_lowercase().replace(".md", "/index.html");
        assert!(!site.output(&format!("_gated/{url}")).exists());
    }
}

#[test]
fn inherited_members_access_precedes_every_public_derivation_and_cached_rebuild() {
    let root_public = "---\ntitle: Home\ncascade: {members: public}\n---\nWelcome to the public journal.\n\n![[library/article.MD]]\n\n![[library/deeper/paid.mkd]]\n";
    let root_private = root_public.replace("members: public", "members: subscribers");
    let article = format!("---\ntitle: Article\ndate: 2026-02-01\n---\nVisible inherited preview.\n<!--members-only-->\n{SECRET}\n");
    let paid = format!("---\ntitle: Paid\nmembers: paid\n---\n{SECRET}\n");
    let secret_language = format!("这是一个中文故事，讲述春天的山川河流和人们的生活。{} {SECRET}", "我们每天都在这里写文章，分享自己的想法和经历。".repeat(30));
    let config = CONFIG.replace("lang = 'en'\n", "");
    let site = site::Site::new(&[
        (".moss/config.toml", &config), ("index.md", root_public),
        ("library/article.MD", &article), ("library/language.markdown", &secret_language),
        ("library/free.md", "---\nmembers: public\n---\nAlways public body."),
        ("library/deeper/index.md", "---\ncascade: {members: public}\n---\nDeeper visible preview.\n<!--members-only-->\nprivate descendant parent"),
        ("library/deeper/free.md", "Public through nearest ancestor."),
        ("library/deeper/paid.mkd", &paid),
    ]);
    assert!(site.html("library/article/index.html").contains(SECRET));
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("index.md")])).unwrap();
    site.write("index.md", &root_private);
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("index.md")])).unwrap();
    assert_public(&site);
    assert!(site.html("index.html").contains("Visible inherited preview."));
    assert!(site.html("library/free/index.html").contains("Always public body."));
    assert!(site.html("library/deeper/free/index.html").contains("Public through nearest ancestor."));
    assert!(!site.html("library/deeper/index.html").contains("private descendant parent"));
    assert!(site.html("library/article/index.html").contains("lang=\"en\""));
    assert!(site.html("_moss/source/library/article.MD").contains("Visible inherited preview."));
    assert_eq!(fs::read_to_string(site.root.join("library/article.MD")).unwrap(), article);
    site.write("index.md", root_public);
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("index.md")])).unwrap();
    assert!(site.html("library/article/index.html").contains(SECRET));
    site.write("index.md", &root_private.replace("members: subscribers", "members: paid"));
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("index.md")])).unwrap();
    assert_public(&site);
    assert!(site.html("library/article/index.html").contains("Paid members only."));
}

#[test]
fn malformed_ancestor_members_never_expose_descendant_bodies() {
    let article = format!("---\ntitle: Inherited article\ndate: 2026-02-01\n---\nVisible inherited preview.\n<!--members-only-->\n{SECRET}\n");
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Home\n---\nWelcome."),
        ("library/index.md", "---\nbroken: [\ncascade: {members: subscribers}\n---\nLibrary"),
        ("library/article.md", &article),
        ("library/free.md", "---\ntitle: Free article\ndate: 2026-02-02\nmembers: public\n---\nPublic override preview.\n<!--members-only-->\nExplicit public body."),
    ]);
    assert!(!site.html("llms.txt").contains(SECRET), "private body leaked into llms.txt");
    for path in ["library/article/index.html", "rss.xml", "_moss/source/library/article.md"] {
        let output = site.html(path);
        assert!(!output.contains(SECRET), "private body leaked into {path}");
        assert!(!output.contains("Visible inherited preview."), "an ambiguous cascade keeps no preview in {path}");
    }
    for path in ["library/free/index.html", "rss.xml", "_moss/source/library/free.md"] {
        assert!(site.html(path).contains("Explicit public body."), "missing public override in {path}");
    }
    assert_public(&site);
    assert_eq!(fs::read_to_string(site.root.join("library/article.md")).unwrap(), article);
}

#[test]
fn read_first_access_preserves_legacy_audiences_and_withholds_ambiguous_artifacts() {
    let post = |fields: &str| format!("---\n{fields}\n---\nAn authored preview.\n<!--members-only-->\n{SECRET}");
    let matched = post("access: subscribers\nmembers: subscribers");
    let alias_only = post("access: subscribers");
    let paid = post("access: subscribers");
    let cannot_open = post("access: public");
    let denied = post(&format!("access: subscribers\nmembers: paid\ntitle: {SECRET}"));
    let denied_by_home = post(&format!("title: {SECRET}\nurl: authored-denied-route\nexternal_url: https://journal.example/{SECRET}"));
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "Home.\n\n![[paid/notes/post]]\n\n![[denied]]"),
        ("matched.md", &matched), ("new.md", &alias_only), ("denied.md", &denied),
        ("paid/index.md", "---\ncascade: {members: paid}\n---\nPublic declaration home."),
        ("paid/notes/index.md", "---\ncascade: {access: subscribers}\n---\nNotes."),
        ("paid/notes/post.md", &paid),
        ("paid/notes/data.csv", "record\nAn example paid row\n"),
        ("paid/ambiguous/index.md", "---\ncascade: {members: paid, access: subscribers}\n---\nAmbiguous."),
        ("paid/ambiguous/data.csv", "record\nAn example ambiguous row\n"),
        ("paid/ambiguous/report.md", &denied_by_home),
        ("sub/index.md", "---\ncascade: {members: subscribers}\n---\nSubscriptions."),
        ("sub/post.md", &cannot_open),
        ("sub/free.md", "---\nmembers: public\naccess: public\n---\nEveryone reads this."),
    ]);
    assert_public(&site);
    for path in ["matched/index.html", "new/index.html", "sub/post/index.html"] {
        assert!(site.html(&format!("_gated/{path}")).contains(SECRET), "{path}");
    }
    for path in ["denied/index.html", "paid/notes/post/index.html"] {
        assert!(!site.output(&format!("_gated/{path}")).exists());
    }
    assert!(!site.html("denied/index.html").contains("An authored preview."));
    assert!(!site.html("paid/ambiguous/report/index.html").contains("An authored preview."));
    assert!(!site.output("paid/ambiguous/authored-denied-route").exists());
    assert!(site.html("paid/notes/post/index.html").contains("Paid members only."));
    assert!(site.html("paid/index.html").contains("Public declaration home."));
    assert!(site.html("sub/free/index.html").contains("Everyone reads this."));
    for path in ["paid/notes/data.csv", "paid/ambiguous/data.csv"] {
        for root in ["", "_gated/", "_moss/source/"] {
            assert!(!site.output(&format!("{root}{path}")).exists(), "{root}{path}");
        }
    }
    for (path, original) in [("matched.md", &matched), ("new.md", &alias_only), ("denied.md", &denied), ("paid/notes/post.md", &paid), ("sub/post.md", &cannot_open)] {
        assert_eq!(&fs::read_to_string(site.root.join(path)).unwrap(), original);
    }

    site.write("matched.md", &denied);
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("matched.md")])).unwrap();
    assert_public(&site);
    assert!(!site.output("_gated/matched/index.html").exists());
    let archived = site.html("_moss/source/matched.md");
    assert!(archived.contains("<!--members-only-->") && !archived.contains("members:"));
}

#[test]
fn the_members_notice_speaks_the_site_language() {
    let config = CONFIG.replace("lang = 'en'", "lang = 'de'");
    let site = site::Site::new(&[
        (".moss/config.toml", &config),
        ("index.md", "---\ntitle: Start\n---\nWillkommen."),
        ("artikel.md", &format!("---\ntitle: Artikel\nmembers: paid\n---\nVorschau.\n<!--members-only-->\n{SECRET}\n")),
    ]);
    let html = site.html("artikel/index.html");
    assert!(html.contains("Nur für zahlende Mitglieder."));
    assert!(!html.contains("Paid members only."));
    assert!(html.contains("<p id=\"moss-members-lead-"));
    assert_public(&site);
}

/// A reader already on the list signs in through the same box a stranger
/// subscribes in, so it says both, and the script asks the site's host first.
#[test]
fn the_box_on_a_subscribers_page_says_it_signs_in_too() {
    for (lang, line, button) in [
        ("en", "Subscribers only. Enter your email to sign in or subscribe.", "Continue"),
        ("de", "Nur für Abonnenten. Geben Sie Ihre E-Mail ein, um sich anzumelden oder zu abonnieren.", "Weiter"),
        ("zh-hans", "仅供订阅者阅读。输入邮箱即可登录或订阅。", "继续"),
        ("zh-hant", "僅供訂閱者閱讀。輸入電子郵件即可登入或訂閱。", "繼續"),
    ] {
        let config = CONFIG.replace("lang = 'en'", &format!("lang = '{lang}'"));
        let site = site::Site::new(&[
            (".moss/config.toml", &config),
            ("index.md", "---\ntitle: Start\n---\n:::subscribe\n:::\n"),
            ("letter.md", &format!("---\ntitle: Letter\nmembers: subscribers\n---\nPreview.\n<!--members-only-->\n{SECRET}\n")),
            ("own.md", ":::subscribe {members=\"subscribers\" button=\"Join us\"}\n:::\n"),
            ("asks.md", ":::subscribe {members=\"subscribers\"}\n- Your town\n:::\n"),
        ]);
        let asks = site.html("asks/index.html");
        assert!(asks.contains("moss-subscribe moss-form"), "{lang}: {asks}");
        assert!(asks.contains(r#"data-door="members""#), "{lang}");
        assert!(asks.contains(&format!(r#"<span class="moss-btn__label">{button}</span>"#)), "{lang}: {asks}");
        let gated = site.html("letter/index.html");
        assert!(gated.contains(&format!(">{line}</p>")), "{lang}: {gated}");
        assert!(gated.contains(r#"data-door="members""#), "{lang}");
        assert!(gated.contains(r#"data-button-override="true""#), "{lang}");
        assert!(gated.contains(&format!(r#"<span class="moss-btn__label">{button}</span>"#)), "{lang}: {gated}");
        let own = site.html("own/index.html");
        assert!(own.contains(r#"<span class="moss-btn__label">Join us</span>"#), "{lang}: {own}");
        let ordinary = site.html("index.html");
        assert!(!ordinary.contains("data-door") && !ordinary.contains("data-button-override"), "{lang}");
        assert!(!ordinary.contains(&format!(r#"<span class="moss-btn__label">{button}</span>"#)), "{lang}");
    }
}

/// Subscribing cannot open a paid page, so its notice offers no subscribe form.
#[test]
fn a_paid_page_says_who_it_is_for_and_offers_no_subscribe_form() {
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Start\n---\nWelcome."),
        ("ledger.md", &format!("---\ntitle: Ledger\nmembers: paid\n---\nPreview.\n<!--members-only-->\n{SECRET}\n")),
        ("written.md", ":::subscribe {members=\"paid\"}\n:::\n"),
    ]);
    for page in ["ledger/index.html", "written/index.html"] {
        let html = site.html(page);
        assert!(html.contains("Paid members only."), "{page}");
        assert!(!html.contains("moss-subscribe-form"), "{page} offers a form that opens nothing");
    }
    assert_public(&site);
}

/// Each members notice names its own field, so ids stay unique on a page
/// that shows several: a stream listing, or a page writing the notice twice.
#[test]
fn members_notices_keep_unique_ids_where_a_page_shows_several() {
    let post = |title: &str| format!("---\ntitle: {title}\ndate: 2026-03-01\nmembers: subscribers\n---\nPreview of {title}.\n<!--members-only-->\n{SECRET}\n");
    let twice = ":::subscribe {members=\"subscribers\"}\n:::\n\nBetween.\n\n:::subscribe {members=\"subscribers\"}\n:::\n";
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Journal\n---\n![[posts/|style:stream]]\n"),
        ("posts/first.md", &post("First")), ("posts/second.md", &post("Second")),
        ("twice.md", twice),
    ]);
    let html = site.html("index.html");
    assert!(html.contains("Preview of First.") && html.contains("Preview of Second."), "the stream shows both posts");
    for (page, count) in [(html, 2), (site.html("twice/index.html"), 2)] {
        let ids: Vec<&str> = page.split("<p id=\"").skip(1).filter_map(|rest| rest.split('"').next())
            .filter(|id| id.contains("moss-members-lead")).collect();
        assert_eq!(ids.len(), count, "{ids:?}");
        assert_ne!(ids[0], ids[1]);
        for id in ids {
            assert!(page.contains(&format!("aria-labelledby=\"{id} {id}-field\"")), "{id} names a field");
        }
    }
    assert_public(&site);
}

/// Two subscribe blocks that ask the same questions (one at the top, one at
/// the foot) keep their own element ids, through the language section re-render.
#[test]
fn identical_question_forms_keep_their_own_ids() {
    let form = ":::subscribe\n- Your name\n- Where\n  - [ ] A friend\n  - [ ] Other\n    - Where else\n:::\n";
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Journal\n---\nWelcome."),
        ("join.md", &format!("---\ntitle: Join\n---\n{form}\nBetween.\n\n{form}")),
        ("zh-hans/index.md", "---\ntitle: 日志\n---\n欢迎。"),
    ]);
    let html = site.html("join/index.html");
    let values = |attr: &str| -> Vec<String> {
        html.split(&format!(" {attr}=\"")).skip(1).filter_map(|rest| rest.split('"').next()).map(str::to_string).collect()
    };
    let ids = values("id");
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(ids.len(), unique.len(), "{ids:?}");
    let labels = values("for");
    assert!(labels.iter().filter(|f| f.contains("moss-subscribe")).count() >= 8, "{labels:?}");
    for target in labels {
        assert!(ids.contains(&target), "label for {target} names no element");
    }
}

/// A site with language sections re-renders each inline form with its
/// section's scope; the members notice above the form survives that.
#[test]
fn the_members_notice_survives_the_language_section_scope() {
    let post = format!("---\ntitle: Post\nmembers: subscribers\n---\nPreview.\n<!--members-only-->\n{SECRET}\n");
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Journal\n---\nWelcome."),
        ("post.md", &post),
        ("zh-hans/index.md", "---\ntitle: 日志\n---\n欢迎。"),
        ("zh-hans/post.md", &post.replace("Preview.", "预览。")),
    ]);
    for path in ["post/index.html", "zh-hans/post/index.html"] {
        let html = site.html(path);
        let id = html.split("<p id=\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("");
        assert!(id.starts_with("moss-members-lead-"), "{path} keeps its notice");
        assert!(html.contains(&format!("aria-labelledby=\"{id} {id}-field\"")), "{path} names its field");
        assert!(html.contains("name=\"scope\" value=\""), "{path}");
    }
    assert_public(&site);
}

/// The publish door gives a generation that restricted a page the floor an
/// import gives one: a moss without members then refuses the site instead of
/// publishing its members pages whole.
#[test]
fn publishing_a_members_generation_sets_the_folder_floor() {
    use moss_build::vault::config::MEMBERS_MOSS;
    // A moss below a folder's floor refuses to write its config.
    moss_build::system::seed_app_version(MEMBERS_MOSS);
    for config in [Some("schema_version = 6\n\n[site]\nlang = 'en'\n"), None, Some("[site]\nlang = 'en'\n")] {
        let site = site::Site::new(&[("index.md", "Home")]);
        let path = site.root.join(".moss/config.toml");
        match config {
            Some(text) => fs::write(&path, text).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
        moss_build::build::site_config::publish_door(&site.root, true).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(moss_build::config::ConfigFile::parse(&text).unwrap().min_moss_version(), Some(MEMBERS_MOSS), "{text}");
        // An unversioned file keeps its number until a migration saves it in the current shape.
        if config.is_none_or(|text| text.starts_with("schema_version")) {
            let raw: toml::Table = toml::from_str(&text).unwrap();
            assert_eq!(raw["schema_version"].as_integer(), Some(7), "the stamp a moss from before the floor refuses: {text}");
        }
    }
}

const ROW: &str = "harbour-row-sentinel-552901";
const PAID_ROW: &str = "ledger-row-sentinel-118734";

/// Every file a visitor can fetch without the gate: the whole output outside
/// the gated prefix, the published source copy included.
fn public_bytes(site: &site::Site) -> Vec<(String, Vec<u8>)> {
    let root = site.output("");
    walkdir::WalkDir::new(&root).into_iter().map(Result::unwrap).filter(|e| e.file_type().is_file())
        .map(|e| (e.path().strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"), fs::read(e.path()).unwrap()))
        .filter(|(rel, _)| !rel.starts_with("_gated/"))
        .collect()
}

fn assert_absent(site: &site::Site, secret: &str) {
    let files = public_bytes(site);
    assert!(files.len() > 10, "must inspect a real site's served files");
    for (rel, bytes) in &files {
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()), "{secret} leaked into {rel}");
    }
    let search = moss_build::build::feeds::search::build_search_index(&site.output("")).unwrap();
    for file in search.files.iter().filter(|f| f.rel_path.starts_with("fragment/")) {
        let mut decoded = String::new();
        flate2::read::GzDecoder::new(&file.bytes[..]).read_to_string(&mut decoded).unwrap();
        assert!(!decoded.contains(secret), "{secret} in search fragment {}", file.rel_path);
    }
}

fn manifest_of(site: &site::Site) -> std::collections::HashMap<String, String> {
    let hashes = fs::read_to_string(MossPaths::new(&site.root).hashes()).unwrap();
    let hashes: serde_json::Value = serde_json::from_str(&hashes).unwrap();
    hashes["files"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect()
}

fn gates_of(site: &site::Site) -> moss_build::build::emit::members::Gates {
    let mp = MossPaths::new(&site.root);
    moss_build::build::manifest::gates(&mp.generations_dir(), &mp.current_generation_id().unwrap()).unwrap()
}

const MAP_SITE: &[(&str, &str)] = &[
    (".moss/config.toml", CONFIG),
    ("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n"),
    ("maps/index.md", "---\ntitle: Map\n---\nLevels by region.\n\n![[regions.csv]]\n"),
    ("maps/regions.csv", "name,level\nNorth quay,2\n"),
    ("maps/incidents/index.md", "---\npartial: true\ncascade: { members: subscribers }\n---\n"),
    ("maps/incidents/incidents.csv", "place,date,what\nNorth quay,2026-01-04,harbour-row-sentinel-552901\n"),
    ("maps/incidents/by-region.json", "{\"north-quay\":[\"harbour-row-sentinel-552901\"]}"),
    ("maps/incidents/report.md", "---\ntitle: Report\ndate: 2026-01-05\n---\nWhat happened, row by row.\n\n![[incidents.csv]]\n"),
    ("ledger/index.md", "---\ntitle: Ledger\ncascade: { members: paid }\n---\nLedger.\n"),
    ("ledger/ledger.csv", "entry\nledger-row-sentinel-118734\n"),
];

#[test]
fn a_data_file_under_a_members_cascade_is_published_only_under_the_gated_prefix() {
    let site = site::Site::new(MAP_SITE);
    for name in ["incidents.csv", "by-region.json"] {
        let gated = site.html(&format!("_gated/maps/incidents/{name}"));
        assert!(gated.contains(ROW), "the gated copy holds the file whole");
        assert!(!site.output(&format!("maps/incidents/{name}")).exists(), "no public copy of {name}");
    }
    assert!(site.html("maps/regions.csv").contains("North quay"), "a file outside the cascade is public");
    // A page under the same cascade may embed the gated file: the table is in
    // its members-only version and nowhere else.
    let report = site.html("_gated/maps/incidents/report/index.html");
    assert!(report.contains(ROW) && report.contains("<table"), "the gated page draws the gated table");
    assert!(!site.html("maps/incidents/report/index.html").contains("row by row"));
    assert!(site.html("maps/index.html").contains("North quay"), "a public file still embeds as a table");
    assert_absent(&site, ROW);

    // No host can check a paid reader yet, so a paid file is in no output at all.
    assert_absent(&site, PAID_ROW);
    assert!(!site.output("_gated/ledger").exists());
    assert!(!site.output("ledger/ledger.csv").exists());

    let manifest = manifest_of(&site);
    assert!(!manifest.contains_key("maps/incidents/incidents.csv"));
    let gated = moss_build::build::emit::members::gated_entries(&manifest, &gates_of(&site)).unwrap();
    assert_eq!(
        serde_json::to_value(&gated).unwrap(),
        serde_json::json!({
            "_gated/maps/incidents/by-region.json": { "access": "subscribers", "fallback": "unauthorized" },
            "_gated/maps/incidents/incidents.csv": { "access": "subscribers", "fallback": "unauthorized" },
            "_gated/maps/incidents/report/index.html": { "access": "subscribers", "fallback": "projection" },
        })
    );

    // Renaming the file keeps it gated: the folder is the marker.
    fs::rename(site.root.join("maps/incidents/incidents.csv"), site.root.join("maps/incidents/renamed.csv")).unwrap();
    site.rebuild();
    assert!(site.html("_gated/maps/incidents/renamed.csv").contains(ROW));
    assert!(!site.output("_gated/maps/incidents/incidents.csv").exists());
    assert_absent(&site, ROW);
}

/// A page that names its own readers, in a folder that names none: the files
/// it links only below the marker are for the same readers.
#[test]
fn a_file_linked_only_below_the_marker_is_published_only_under_the_gated_prefix() {
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n"),
        ("posts/alpha.md", "---\ntitle: Alpha\ndate: 2026-01-05\nmembers: subscribers\n---\nOpen part.\n\n<!--members-only-->\n\n[The plan](secret-plan.pdf) and [the table](secret-table.csv).\n"),
        ("posts/secret-plan.pdf", "%PDF-1.4 harbour-row-sentinel-552901"),
        ("posts/secret-table.csv", "place,what\nNorth quay,harbour-row-sentinel-552901\n"),
    ]);
    for name in ["secret-plan.pdf", "secret-table.csv"] {
        assert!(!site.output(&format!("posts/{name}")).exists(), "{name} has a public copy");
        assert!(site.html(&format!("_gated/posts/{name}")).contains(ROW), "the gated copy holds {name} whole");
        assert_absent(&site, name);
    }
    assert_absent(&site, ROW);
    let gated = moss_build::build::emit::members::gated_entries(&manifest_of(&site), &gates_of(&site)).unwrap();
    let gated = serde_json::to_value(&gated).unwrap();
    for name in ["secret-plan.pdf", "secret-table.csv"] {
        assert_eq!(gated[format!("_gated/posts/{name}")], serde_json::json!({ "access": "subscribers", "fallback": "unauthorized" }));
    }
}

/// A site of one public page and one page for `readers`, whose part below the
/// marker is `below`; every file in `data` sits in `posts/` beside them.
fn page_rule_site(readers: &str, below: &str, extra: &[(&str, &str)], data: &[&str]) -> site::Site {
    let alpha = format!("---\ntitle: Alpha\ndate: 2026-01-05\nmembers: {readers}\n---\nOpen part.\n\n<!--members-only-->\n\n{below}\n");
    let paths: Vec<String> = data.iter().map(|name| format!("posts/{name}")).collect();
    let mut files = vec![(".moss/config.toml", CONFIG), ("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n"), ("posts/alpha.md", &alpha)];
    files.extend(paths.iter().map(|path| (path.as_str(), "place,what\nNorth quay,harbour-row-sentinel-552901\n")));
    files.extend(extra);
    site::Site::new(&files)
}

fn is_closed(site: &site::Site, name: &str) -> bool {
    let (open, gated) = (site.output(&format!("posts/{name}")).exists(), site.output(&format!("_gated/posts/{name}")).exists());
    assert!(!(open && gated), "{name} is both public and gated");
    !open
}

#[test]
fn a_file_below_the_marker_is_private_however_the_page_names_it() {
    let site = page_rule_site("subscribers", "[[wiki.pdf]]\n\n<a href=\"raw.pdf\">Raw</a>\n\n![[shown.pdf]]\n\n![[table.csv]]", &[], &["wiki.pdf", "raw.pdf", "shown.pdf", "table.csv", "unlinked.pdf"]);
    for name in ["wiki.pdf", "raw.pdf", "shown.pdf", "table.csv"] { assert!(is_closed(&site, name), "{name} is public"); }
    assert!(!is_closed(&site, "unlinked.pdf"), "a file no page names is public, as before");
}

#[test]
fn a_file_below_the_marker_is_private_when_raw_html_a_script_or_a_full_address_names_it() {
    let below = "<p><a href=unquoted.pdf>Plan</a></p>\n\n<object data=\"object.pdf\"></object>\n\n<script>fetch('script.csv')</script>\n\n<template><a href=\"template.pdf\">Later</a></template>\n\n[Full](https://journal.example/posts/full.pdf) [Www](https://www.journal.example/posts/www.pdf) [Theirs](https://other.example/posts/theirs.pdf)";
    let data = ["unquoted.pdf", "object.pdf", "script.csv", "template.pdf", "full.pdf", "www.pdf", "theirs.pdf"];
    let site = page_rule_site("subscribers", below, &[], &data);
    let open: Vec<&str> = data.into_iter().filter(|name| !is_closed(&site, name)).collect();
    assert_eq!(open, ["theirs.pdf"], "only another site's file of the same name is left alone");
}

#[test]
fn a_file_a_public_page_names_in_any_attribute_stays_public() {
    let beta = "---\ntitle: Beta\n---\n<object data=\"object.pdf\"></object>\n\n<p><a href=unquoted.pdf>Plan</a></p>\n\n<div data-src=\"table.csv\"></div>\n";
    let data = ["object.pdf", "unquoted.pdf", "table.csv"];
    let site = page_rule_site("subscribers", "[a](object.pdf) [b](unquoted.pdf) [c](table.csv)", &[("posts/beta.md", beta)], &data);
    let closed: Vec<&str> = data.into_iter().filter(|name| is_closed(&site, name)).collect();
    assert!(closed.is_empty(), "the public page would show a refusal for {closed:?}");
}

#[test]
fn an_html_page_below_the_marker_is_named_and_still_served() {
    let old = "<!doctype html><title>Old</title>Old";
    let site = page_rule_site("subscribers", "[a](old.html) [b](/walk/) [c](shared.html)", &[
        ("posts/old.html", old), ("walk/index.html", old), ("posts/shared.html", old),
        ("posts/beta.md", "---\ntitle: Beta\n---\n[The same](shared.html)\n"),
    ], &[]);
    let notes = site.rebuild_logged().notes;
    assert_eq!(lines_about(&notes, "posts/alpha.md"), ["posts/alpha.md is for members, but anyone can open these files: posts/old.html, walk/index.html. An HTML page is public unless its folder is for members."], "{notes:?}");
    for page in ["posts/old.html", "walk/index.html", "posts/shared.html"] { assert!(site.output(page).exists(), "{page} is not served"); }
}

#[test]
fn a_file_anything_public_uses_too_stays_public() {
    let site = page_rule_site(
        "subscribers",
        "[a](linked.pdf) [b](matter.pdf) [c](themed.pdf) [d](static.pdf) [e](plan.pdf) [f](drafted.pdf) ![[drawn.csv]]",
        &[
            ("posts/beta.md", "---\ntitle: Beta\nhandout: matter.pdf\n---\n[The same](linked.pdf)\n\n![[drawn.csv]]\n"),
            ("posts/gamma.md", "---\ntitle: Gamma\ndraft: true\n---\n[Soon](drafted.pdf)\n"),
            (".moss/theme/extra.js", "fetch('/posts/themed.pdf'); fetch('/posts/floorplan.pdf');"),
            ("static/page.html", "<!doctype html><title>Old</title><a href='../posts/static.pdf'>Old</a>"),
        ],
        &["linked.pdf", "matter.pdf", "themed.pdf", "static.pdf", "plan.pdf", "drafted.pdf", "drawn.csv"],
    );
    for name in ["linked.pdf", "matter.pdf", "themed.pdf", "static.pdf", "drawn.csv"] { assert!(!is_closed(&site, name), "{name} is closed"); }
    assert!(is_closed(&site, "plan.pdf"), "`floorplan.pdf` does not name `plan.pdf`");
    assert!(is_closed(&site, "drafted.pdf"), "a draft is not published, so it opens nothing");
}

#[test]
fn a_file_two_pages_with_different_readers_use_is_not_published() {
    let paid = ("posts/paid.md", "---\ntitle: Paid\nmembers: paid\n---\nOpen.\n\n<!--members-only-->\n\n[It](both.pdf)\n");
    let same = ("posts/same.md", "---\ntitle: Same\nmembers: subscribers\n---\nOpen.\n\n<!--members-only-->\n\n[It](shared.pdf)\n");
    let site = page_rule_site("subscribers", "[a](both.pdf) [b](shared.pdf)", &[paid, same], &["both.pdf", "shared.pdf"]);
    assert!(is_closed(&site, "both.pdf") && !site.output("_gated/posts/both.pdf").exists(), "no reader of one page gets the other's file");
    assert!(site.output("_gated/posts/shared.pdf").exists(), "two pages for the same readers share a file");
}

/// A paid page is replayed from the page cache, so what it uses is kept there.
#[test]
fn a_file_of_a_paid_page_stays_unpublished_on_an_unread_page() {
    let site = page_rule_site("paid", "[a](paid.pdf)", &[], &["paid.pdf"]);
    for _ in 0..2 {
        assert!(is_closed(&site, "paid.pdf"));
        assert!(!site.output("_gated/posts/paid.pdf").exists());
        site.write("index.md", &format!("---\ntitle: Harbour watch\n---\nWelcome {}.\n", uuid::Uuid::new_v4()));
        site.rebuild();
    }
    assert_absent(&site, ROW);
}

#[test]
fn a_file_moves_both_ways_as_a_public_link_to_it_comes_and_goes() {
    let site = page_rule_site("subscribers", "[a](moving.pdf)", &[], &["moving.pdf"]);
    assert!(is_closed(&site, "moving.pdf"));
    site.write("index.md", "---\ntitle: Harbour watch\n---\n[It](posts/moving.pdf)\n");
    site.rebuild();
    assert!(!is_closed(&site, "moving.pdf"), "a public link opens it");
    site.write("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n");
    site.rebuild();
    assert!(is_closed(&site, "moving.pdf"), "no public copy outlives the link");
}

#[test]
fn the_published_source_neither_copies_nor_lists_a_closed_file() {
    let site = page_rule_site("subscribers", "[a](hidden.csv) [b](shown.csv)", &[("posts/beta.md", "---\ntitle: Beta\n---\n[It](shown.csv)\n")], &["hidden.csv", "shown.csv"]);
    let readme = site.html("_moss/source/README.md");
    assert!(site.output("_moss/source/posts/shown.csv").exists() && readme.contains("shown.csv"), "a public file is in the source: {readme}");
    assert!(!site.output("_moss/source/posts/hidden.csv").exists(), "a closed file is copied");
    assert!(!readme.contains("hidden.csv"), "a closed file is listed: {readme}");
}

fn lines_about<'a>(notes: &'a [String], name: &str) -> Vec<&'a str> {
    notes.iter().map(String::as_str).filter(|line| line.contains(name)).collect()
}

/// Mark the current build as the one the live site serves.
fn publish(site: &site::Site) {
    let current = MossPaths::new(&site.root).current_generation_id().unwrap();
    site.write(".moss/state.toml", &format!("schema_version = 1\n[deployment]\nsite_id = \"harbour\"\n[deployment.targets.\"moss:harbour\"]\nlast_deployed_generation_id = \"{current}\"\n"));
}

#[test]
fn a_build_names_the_files_of_a_members_page_that_stay_open_and_says_why() {
    let beta = ("posts/beta.md", "---\ntitle: Beta\n---\n[The same](linked.pdf)\n");
    let site = page_rule_site("subscribers", "[a](linked.pdf) [b](plan.pdf) ![The harbour](harbour.jpg) [c](talk.mp4) [d](talk.mp3)", &[beta], &["linked.pdf", "plan.pdf", "harbour.jpg", "talk.mp4", "talk.mp3"]);
    let line = "posts/alpha.md is for members, but anyone can open these files: posts/harbour.jpg, posts/linked.pdf (also used by posts/beta.md), posts/talk.mp3, posts/talk.mp4. Pictures, video and audio are always public.";
    let notes = site.rebuild_logged().notes;
    assert_eq!(lines_about(&notes, "posts/alpha.md"), [line], "{notes:?}");
    assert!(is_closed(&site, "plan.pdf"));
}

#[test]
fn a_file_left_out_for_its_different_readers_is_named_with_both_pages() {
    let paid = ("posts/paid.md", "---\ntitle: Paid\nmembers: paid\n---\nOpen.\n\n<!--members-only-->\n\n[It](both.pdf)\n");
    let site = page_rule_site("subscribers", "[a](both.pdf)", &[paid], &["both.pdf"]);
    site.write("index.md", "---\ntitle: Harbour watch\n---\nHello.\n");
    let notes = site.rebuild_logged().notes;
    assert_eq!(lines_about(&notes, "both.pdf"), ["posts/both.pdf is used by two pages with different readers, posts/alpha.md and posts/paid.md, so it is not published. Keep one copy for each page.", "Dead links: 1 root-relative reference(s) this build wrote no page or asset for ('/posts/both.pdf' in '_gated/posts/alpha/index.html')"]);
}

#[test]
fn a_file_that_closes_is_named_until_a_publish_has_closed_it() {
    let site = page_rule_site("subscribers", "[a](plan.pdf)", &[("posts/beta.md", "---\ntitle: Beta\n---\n[It](plan.pdf)\n")], &["plan.pdf"]);
    publish(&site);
    site.write("posts/beta.md", "---\ntitle: Beta\n---\nGone.\n");
    let line = ["posts/plan.pdf was open to everyone. Now only the readers of posts/alpha.md can open it."];
    assert_eq!(lines_about(&site.rebuild_logged().notes, "plan.pdf"), line);
    site.write("index.md", "---\ntitle: Harbour watch\n---\nHello.\n");
    assert_eq!(lines_about(&site.rebuild_logged().notes, "plan.pdf"), line, "a build in between does not hide it");
    publish(&site);
    assert_eq!(lines_about(&site.rebuild_logged().notes, "plan.pdf"), [""; 0], "the live copy is closed by now");
}

/// What a page in the cloud uses is not known, so its files are not decided.
/// Only a Mac leaves a `.name.icloud` file in a page's place.
#[cfg(target_os = "macos")]
#[test]
fn a_members_page_still_in_the_cloud_stops_the_publish() {
    let site = page_rule_site("subscribers", "[a](plan.pdf)", &[], &["plan.pdf"]);
    let folder = site.root.to_string_lossy().to_string();
    assert!(moss_build::deploy::refuse_publish(&folder).is_ok());
    fs::remove_file(site.root.join("posts/alpha.md")).unwrap();
    site.write("posts/.alpha.md.icloud", "");
    let _ = site::build_sync(&folder, BuildTrigger::Full);
    assert!(moss_build::deploy::refuse_publish(&folder).is_err(), "published while the page that closes plan.pdf is unread");
}

#[test]
fn the_manifest_records_the_bytes_written_for_each_gated_file() {
    let mut files = MAP_SITE.to_vec();
    files.push(("about.md", "---\ntitle: About\n---\nWho we are.\n"));
    let site = site::Site::new(&files);
    assert_gated_manifest_matches_generation(&site, "cold");
    // A carried page is not rendered, so its gated version must be rendered on
    // its own. The first unobserved build after a full one renders in full;
    // the second ends at its entry, leaving the sealed generation as it was.
    unobserved_build(&site);
    assert_eq!(count(&unobserved_build(&site), "unchanged_at_entry"), 1, "the unchanged build ended at its entry");
    assert_gated_manifest_matches_generation(&site, "unchanged");
    site.write("about.md", "---\ntitle: About\n---\nWho we are, and since when.\n");
    assert!(count(&unobserved_build(&site), "pages_carried") > 0, "the edited build carried no page");
    assert_gated_manifest_matches_generation(&site, "public edit");
}

const TIDE: &str = "tide-private-sentinel-430918";

/// A cascade added to or removed from a warm site moves a page it never
/// touched into or out of `_gated/`, and the manifest follows.
#[test]
fn a_cascade_toggled_on_a_warm_site_moves_its_pages_into_and_out_of_gated() {
    let tide = format!("---\ntitle: Tide\ndate: 2026-01-06\n---\nTables for the week.\n<!--members-only-->\n{TIDE}\n");
    let mut files = MAP_SITE.to_vec();
    files.push(("notes/index.md", "---\ntitle: Notes\n---\nNotes.\n"));
    files.push(("notes/tide.md", &tide));
    let site = site::Site::new(&files);
    unobserved_build(&site);
    assert_eq!(count(&unobserved_build(&site), "unchanged_at_entry"), 1, "the site is warm");
    assert!(site.html("notes/tide/index.html").contains(TIDE), "a public page shows its whole body");

    site.write("notes/index.md", "---\ntitle: Notes\ncascade: { members: subscribers }\n---\nNotes.\n");
    assert_eq!(count(&unobserved_build(&site), "pages_carried"), 0, "a cascade edit renders every page; if it now carries pages, prove here that a carried page's public version loses its members-only text and its _gated/ entry is written");
    assert!(!site.html("notes/tide/index.html").contains(TIDE), "the cascaded page's public version holds its members-only text");
    assert!(site.html("_gated/notes/tide/index.html").contains(TIDE), "the gated version holds the whole body");
    assert!(manifest_of(&site).contains_key("_gated/notes/tide/index.html"), "the gated page is in the manifest");
    assert_gated_manifest_matches_generation(&site, "cascade added");

    site.write("notes/index.md", "---\ntitle: Notes\n---\nNotes.\n");
    assert_eq!(count(&unobserved_build(&site), "pages_carried"), 0, "a cascade edit renders every page; if it now carries pages, prove here that a carried page's _gated/ entry is removed and its public version is whole again");
    assert!(!manifest_of(&site).contains_key("_gated/notes/tide/index.html"), "the gated entry outlived its cascade");
    assert!(!site.output("_gated/notes/tide/index.html").exists(), "the gated file outlived its cascade");
    assert!(site.html("notes/tide/index.html").contains(TIDE), "the page is public again");
    assert_gated_manifest_matches_generation(&site, "cascade removed");
}

/// Build as `moss build` does, proving from the last seal; returns the
/// build's profile record.
fn unobserved_build(site: &site::Site) -> serde_json::Value {
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::Unobserved).unwrap();
    let profile = fs::read_to_string(MossPaths::new(&site.root).profile()).unwrap();
    serde_json::from_str(profile.lines().last().unwrap()).unwrap()
}

fn count(record: &serde_json::Value, name: &str) -> u64 {
    record["counts"][name].as_u64().unwrap_or(0)
}

fn assert_gated_manifest_matches_generation(site: &site::Site, build_kind: &str) {
    let manifest = manifest_of(site);
    // The bytes a deploy uploads: the sealed generation, not the preview stage.
    let build = MossPaths::new(&site.root).build_dir();
    let generation = build.join("generations").join(fs::read_to_string(build.join("current.generation")).unwrap().trim());
    let gated: Vec<_> = manifest.iter().filter(|(path, _)| path.starts_with("_gated/")).collect();
    for name in ["_gated/maps/incidents/report/index.html", "_gated/maps/incidents/by-region.json"] {
        assert!(gated.iter().any(|(path, _)| *path == name), "{build_kind} build: {name} is in the manifest");
    }
    for (path, entry) in gated {
        let written = moss_build::build::assets::paths::compute_binary_hash(&fs::read(generation.join(path)).unwrap());
        assert_eq!(entry.rsplit(':').next(), Some(written.as_str()), "{build_kind} build: {path}: the manifest names other bytes than the file holds");
    }
}

#[test]
fn a_public_page_that_embeds_a_gated_file_stops_the_build() {
    let mut files = MAP_SITE.to_vec();
    files.push(("maps/leak.md", "---\ntitle: Leak\n---\n![[incidents/incidents.csv]]\n"));
    let root = std::env::temp_dir().join(format!("moss_gated_embed_{}", uuid::Uuid::new_v4()));
    for (rel, body) in &files {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    // The public part of a members page is as public as any page.
    files.push(("maps/incidents/teaser.md", "---\ntitle: Teaser\n---\n![[incidents.csv]]\n<!--members-only-->\nThe rest.\n"));
    // And a subscribers page cannot show a paid file.
    files.push(("maps/incidents/crossed.md", "---\ntitle: Crossed\n---\n![[ledger/ledger.csv]]\n"));
    for (rel, body) in &files {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let error = site::build_sync(&root.to_string_lossy(), BuildTrigger::Full).unwrap_err();
    assert!(error.contains("maps/leak.md embeds incidents/incidents.csv"), "{error}");
    assert!(error.contains("maps/incidents/teaser.md embeds incidents.csv"), "{error}");
    assert!(error.contains("maps/incidents/crossed.md embeds ledger/ledger.csv"), "{error}");
    assert!(!error.contains("report.md"), "a page under the cascade may embed its file: {error}");
    let staged = MossPaths::new(&root).staging_dir();
    if staged.exists() {
        for entry in walkdir::WalkDir::new(&staged).into_iter().map(Result::unwrap).filter(|e| e.file_type().is_file()) {
            let rel = entry.path().strip_prefix(&staged).unwrap().to_string_lossy().replace('\\', "/");
            let bytes = fs::read(entry.path()).unwrap();
            assert!(rel.starts_with("_gated/") || !bytes.windows(ROW.len()).any(|w| w == ROW.as_bytes()), "{ROW} leaked into {rel}");
        }
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_members_cascade_on_a_page_that_is_not_a_folder_home_is_reported() {
    let site = site::LoggedSite::new(&[
        ("index.md", "---\ntitle: Home\n---\nHome.\n"),
        ("maps/index.md", "---\ntitle: Map\n---\nMap.\n"),
        ("maps/detail.md", "---\ntitle: Detail\ncascade: { members: subscribers }\n---\nDetail.\n"),
    ]);
    assert!(site.problems.iter().any(|line| line.contains("[maps/detail.md]") && line.contains("has no effect")), "{:?}", site.logged);
}

const PARA: &str = "lantern-paragraph-sentinel-770412";

fn field_notes(below_the_line: &str) -> String {
    format!("---\ntitle: Field notes\ndate: 2026-02-01\nmembers: subscribers\n---\nPublic preview.\n<!--members-only-->\n{below_the_line}")
}

/// What a members page holds below its line changes no file anyone can
/// fetch: the build of the whole page and the build of its public part alone
/// write the same public files, whatever the private part draws.
#[test]
fn the_private_part_of_a_members_page_changes_no_public_file() {
    let below = format!(
        "{PARA}\n\n![[shot.png]]\n\n$$e^{{i\\pi}}+1=0$$\n\n```mermaid\ngraph TD; A-->B;\n```\n\n\
         [An outside page](https://outside.example/lantern-private-link)\n\n![[notes/]]\n"
    );
    let site = site::Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Journal\n---\nWelcome.\n"),
        ("post.md", &field_notes("")),
        ("drafted.md", &format!("---\ntitle: Drafted\ndraft: true\nmembers: subscribers\n---\nPreview.\n<!--members-only-->\n{PARA}\n")),
        ("notes/index.md", "---\ntitle: Notes\n---\nNotes.\n"),
        ("notes/first.md", "---\ntitle: First note\ndate: 2026-01-10\n---\nFirst.\n"),
    ]);
    image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([200, (x % 200) as u8, (y % 200) as u8])).save(site.root.join("shot.png")).unwrap();
    site.rebuild();
    // A picture stays public under any cascade, and so do its renditions,
    // which the build makes once a page shows it.
    let public_files = |site: &site::Site| -> std::collections::BTreeMap<String, Vec<u8>> {
        public_bytes(site).into_iter().filter(|(path, _)| !path.starts_with("shot.")).collect()
    };
    let public_part_only = public_files(&site);

    site.write("post.md", &field_notes(&below));
    site.rebuild();
    let whole = public_files(&site);
    assert_eq!(whole.keys().collect::<Vec<_>>(), public_part_only.keys().collect::<Vec<_>>(), "the private part added or removed a public file");
    for (path, bytes) in &whole {
        assert!(bytes == &public_part_only[path], "the private part changed {path}");
    }
    assert_absent(&site, PARA);
    assert_absent(&site, "lantern-private-link");

    // The whole version draws what the private part asks for, and every
    // picture it names is in the output.
    let gated = site.html("_gated/post/index.html");
    assert!(gated.contains(PARA) && gated.contains("First note"), "the private part's listing is drawn");
    let named = gated.split("src=\"").skip(1).filter_map(|rest| rest.split('"').next())
        .chain(gated.split("srcset=\"").skip(1).filter_map(|rest| rest.split('"').next()).flat_map(|set| set.split(',')).filter_map(|one| one.split_whitespace().next()));
    let mut pictures = 0;
    for url in named.filter(|url| url.contains("shot")) {
        let path = url.strip_prefix('/').map_or_else(|| format!("post/{url}"), str::to_string);
        let path: Vec<&str> = path.split('/').fold(Vec::new(), |mut parts, part| { if part == ".." { parts.pop(); } else if part != "." { parts.push(part); } parts });
        assert!(site.output(&path.join("/")).exists(), "the whole version names {url}, which is not in the output");
        pictures += 1;
    }
    assert!(pictures > 0, "the whole version shows its picture");

    // A draft is published nowhere, so it has no members-only version either.
    assert!(!site.output("_gated/drafted").exists());
}

const SCRIPT: &str = "window.regions = {\"north-quay\": 2};\n";
const NOTICE: &str = "maps/incidents/detail.js is in a members folder and is published to everyone. Put members-only data in a CSV or JSON file.";

fn script_site(cascade: &str) -> site::LoggedSite {
    site::LoggedSite::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n"),
        ("maps/incidents/index.md", &format!("---\npartial: true\ncascade: {{ members: {cascade} }}\n---\n")),
        ("maps/incidents/detail.js", SCRIPT),
        ("maps/incidents/map.css", "body { color: teal; }\n"),
        ("maps/regions.js", SCRIPT),
    ])
}

/// The published script, read from the sealed generation a deploy uploads, with its manifest entry.
fn sealed_script(site: &site::Site) -> (String, Option<String>) {
    let build = MossPaths::new(&site.root).build_dir();
    let generation = build.join("generations").join(fs::read_to_string(build.join("current.generation")).unwrap().trim());
    let bytes = fs::read_to_string(generation.join("maps/incidents/detail.js")).unwrap();
    (bytes, manifest_of(site).get("maps/incidents/detail.js").cloned())
}

#[test]
fn a_script_a_members_folder_publishes_to_everyone_is_named_and_published_unchanged() {
    let members = script_site("subscribers");
    let problems = &members.problems;
    let public = script_site("public");
    let (bytes, entry) = sealed_script(&members);
    assert_eq!(bytes, SCRIPT, "published at its own address, whole");
    assert!(entry.is_some(), "in the manifest a deploy uploads");
    assert_eq!((bytes, entry), sealed_script(&public), "the notice changes nothing published");
    assert!(!members.output("_gated/maps/incidents/detail.js").exists());

    assert_eq!(members.notes.iter().filter(|line| line.as_str() == NOTICE).count(), 1, "{:?}", members.notes);
    assert_eq!(assert_named_are_published(&members, &members.notes), ["maps/incidents/detail.js"]);
    assert!(!problems.iter().any(|line| line.contains("detail.js")), "a notice, not a problem: {problems:?}");
    assert!(!members.notes.iter().any(|line| line.contains("map.css") || line.contains("maps/regions.js")), "{:?}", members.notes);
    assert!(!public.notes.iter().any(|line| line.contains("published to everyone")), "{:?}", public.notes);

    assert_eq!(members.rebuild_logged().notes.iter().filter(|line| line.as_str() == NOTICE).count(), 1, "a warm rebuild names it again");
}

/// The paths the notes name, each of which must be in the manifest a deploy uploads.
fn assert_named_are_published(site: &site::Site, notes: &[String]) -> Vec<String> {
    let named: Vec<String> = notes.iter().filter_map(|line| line.strip_suffix(" is in a members folder and is published to everyone. Put members-only data in a CSV or JSON file.")).map(str::to_string).collect();
    let manifest = manifest_of(site);
    for path in &named {
        assert!(manifest.contains_key(path), "{path} is named but not published");
    }
    named
}

/// What is not served is not named: a root `script.js` (the theme's script
/// lives in `.moss/theme/`), and scripts in folders a build leaves out.
#[test]
fn a_script_that_is_not_served_is_not_named() {
    let site = site::LoggedSite::new(&[
        ("index.md", "---\ntitle: Harbour watch\ncascade: { members: subscribers }\n---\nWelcome.\n"),
        ("script.js", SCRIPT),
        ("node_modules/charts/index.js", SCRIPT),
        ("_moss/extra.js", SCRIPT),
        ("maps/detail.js", SCRIPT),
    ]);
    assert_eq!(assert_named_are_published(&site, &site.notes), ["maps/detail.js"], "{:?}", site.notes);
    assert!(!site.output("script.js").exists());
}

/// A network's copy is made from the article map, so a members page goes out as its public part alone.
#[test]
fn a_copy_of_a_members_page_holds_nothing_from_below_the_line() {
    use moss_build::syndication::{channel::ChannelSpec, shape::{shape_with, ShapeOptions}};
    let page = format!("---\ntitle: Tide tables\ndate: 2026-01-01\nmembers: subscribers\nsyndicate: [bluesky]\n---\nVisible preview.\n<!--members-only-->\n{SECRET}\n\n![{SECRET}](/{SECRET}.jpg)\n");
    let no_line = format!("---\ntitle: Moon tables\ndate: 2026-01-02\nmembers: subscribers\nsyndicate: [bluesky]\n---\n{SECRET}\n");
    let site = site::Site::new(&[(".moss/config.toml", CONFIG), ("index.md", "# Journal\n"), ("tides.md", &page), ("moon.md", &no_line)]);
    for gated in ["_gated/tides/index.html", "_gated/moon/index.html"] {
        assert!(site.html(gated).contains(SECRET), "{gated} is the members' version");
    }
    let map = moss_build::build::scan::article_map::ArticleMap::load(&site.root.join(".moss")).unwrap();
    let [tides, moon] = ["tides.md", "moon.md"].map(|source| map.articles.values().find(|a| a.source_path == source).expect(source));
    assert_eq!(tides.syndicate.as_deref(), Some(&["bluesky".to_string()][..]));
    let tides_body = map.body_of(tides).unwrap();
    assert!(tides_body.content.contains("Visible preview.") && tides_body.html_content.as_ref().unwrap().contains("Visible preview."));
    // Not in the map, and not in the shards that hold the bodies either.
    let store = moss_build::build::cache::ObjectStore::new(moss_build::moss_paths::MossPaths::new(&site.root).cache_local_objects());
    for oid in &map.body_shards {
        let shard = std::fs::read_to_string(store.get_path(oid).expect("a shard")).unwrap();
        assert!(!shard.contains(SECRET), "shard {oid}");
    }
    for post in [tides, moon] {
        let body = map.body_of(post).unwrap();
        let written = format!("{}{}{:?}", serde_json::to_string(post).unwrap(), body.content, body.html_content);
        assert!(!written.contains(SECRET), "{written}");
        for (form, max) in [("short", 3000), ("thread", 3000), ("long", 3000), ("teaser", 300)] {
            let spec: ChannelSpec = serde_json::from_value(serde_json::json!({ "forms": [form], "max_chars": max, "images": { "max": 4, "alt": true } })).unwrap();
            let Ok(copy) = shape_with(&body.of(post), &spec, "https://journal.example", &ShapeOptions::default()) else {
                assert_eq!(form, "thread", "only a thread can be refused for a page of one part");
                continue;
            };
            let sent = format!("{copy:?}");
            assert!(!sent.contains(SECRET), "{form}: {sent}");
        }
    }
}

/// A folder for subscribers with one file of every kind the scan sorts apart.
/// Closed files hold [`ROW`], so a copy of one anywhere else shows.
#[test]
fn every_kind_of_file_in_a_members_folder_is_closed_with_a_gate_or_open_by_its_kind() {
    let closed = ["old.html", "older.htm", "app/index.html", "app/data.json", "rows.csv", "plan.pdf", "notes.unknown", "raw.md"];
    let open = ["map.svg", "app/run.js", "app/look.css", "face.woff2", "bell.mp3"];
    let config = format!("{CONFIG}[build]\npassthrough = [\"club/raw.md\"]\n");
    let secret = format!("<!doctype html><title>Old</title><p>{ROW}</p>");
    let paths: Vec<String> = closed.iter().chain(&open).map(|name| format!("club/{name}")).collect();
    let mut files = vec![
        (".moss/config.toml", config.as_str()),
        ("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n"),
        ("club/index.md", "---\ntitle: Club\nmembers: subscribers\ncascade:\n  members: subscribers\n---\nHello.\n"),
    ];
    files.extend(paths.iter().enumerate().map(|(i, path)| (path.as_str(), if i < closed.len() { secret.as_str() } else { "<svg xmlns=\"http://www.w3.org/2000/svg\"/>" })));
    let site = site::Site::new(&files);

    let manifest = manifest_of(&site);
    let gated = moss_build::build::emit::members::gated_entries(&manifest, &gates_of(&site)).expect("every closed file has a gate");
    let gated = serde_json::to_value(&gated).unwrap();
    for name in closed {
        assert!(!site.output(&format!("club/{name}")).exists(), "{name} has a public copy");
        assert_eq!(gated[format!("_gated/club/{name}")], serde_json::json!({ "access": "subscribers", "fallback": "unauthorized" }), "{name}");
    }
    for name in open {
        assert!(manifest.contains_key(&format!("club/{name}")), "{name} is open by its kind");
        assert!(!manifest.contains_key(&format!("_gated/club/{name}")), "{name}");
    }
    assert_absent(&site, ROW);
    let sitemap = site.html("sitemap.xml");
    assert!(sitemap.contains("/club/"), "{sitemap}");
    for name in ["old.html", "older.htm", "club/app"] { assert!(!sitemap.contains(name), "the sitemap sends everyone to {name}: {sitemap}"); }
}

/// A site that serves `club/raw.md` as it is, from a folder for subscribers.
fn raw_markdown_site(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut files = vec![
        (".moss/config.toml".to_string(), format!("{CONFIG}[build]\npassthrough = [\"club/raw.md\"]\n")),
        ("club/index.md".into(), "---\npartial: true\ncascade: { members: subscribers }\n---\n".into()),
        ("club/raw.md".into(), format!("# Rows\n\n{ROW}\n")),
    ];
    files.extend(extra.iter().map(|(path, body)| (path.to_string(), body.to_string())));
    files
}

fn new_site(files: &[(String, String)]) -> site::Site {
    site::Site::new(&files.iter().map(|(path, body)| (path.as_str(), body.as_str())).collect::<Vec<_>>())
}

#[test]
fn passthrough_markdown_takes_the_access_of_its_folder() {
    let site = new_site(&raw_markdown_site(&[("index.md", "---\ntitle: Harbour watch\n---\n[Rows](club/raw.md)\n")]));
    assert!(!site.output("club/raw.md").exists(), "a public copy");
    assert_eq!(gates_of(&site)["_gated/club/raw.md"], "subscribers");
    assert_absent(&site, ROW);
}

#[test]
fn raw_markdown_closed_by_its_folder_is_not_called_open() {
    let site = new_site(&raw_markdown_site(&[
        ("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n"),
        ("posts/alpha.md", "---\ntitle: Alpha\nmembers: subscribers\n---\nOpen part.\n\n<!--members-only-->\n\n[Rows](/club/raw.md)\n"),
    ]));
    let notes = site.rebuild_logged().notes;
    assert!(lines_about(&notes, "club/raw.md").is_empty(), "{notes:?}");
    assert_eq!(gates_of(&site)["_gated/club/raw.md"], "subscribers");
}

#[test]
fn a_public_page_that_embeds_closed_raw_markdown_never_shows_its_text() {
    let site = new_site(&raw_markdown_site(&[("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n\n![[club/raw.md]]\n")]));
    assert_absent(&site, ROW);
}
