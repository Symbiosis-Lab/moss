//! A request form's entries are filed as pages in its inbox folder, which is
//! never published; moving one into the site publishes it.

use crate::site::Site;

const PAGE: &str = "---\norganisation: \"Jugendhaus Nord\"\nquelle: \"example.org/a\"\nentry: 7\n---\n\nBeratung fuer alle.\n";

fn address_of(site: &Site) -> Option<String> {
    site.served().into_iter().find(|a| a.contains("jugendhaus"))
}

#[test]
fn an_inbox_page_is_published_once_it_is_moved_into_the_site() {
    let site = Site::with_config(
        "\n[forms.melden]\ninbox = \"Inbox\"\n",
        &[("index.md", "---\ntitle: Melden\n---\n\nHome.\n"), ("Melder/index.md", "---\ntitle: Melder\n---\n\nAll.\n"), ("Inbox/2023-11-14-jugendhaus-nord.md", PAGE)],
    );
    assert_eq!(address_of(&site), None, "the inbox is never published");
    assert!(!site.served().iter().any(|a| a.to_lowercase().contains("inbox")));

    std::fs::rename(site.root.join("Inbox/2023-11-14-jugendhaus-nord.md"), site.root.join("Melder/jugendhaus-nord.md")).unwrap();
    site.rebuild();
    let address = address_of(&site).expect("the moved page is published");
    assert!(address.starts_with("melder/") || address.starts_with("/melder/"), "{address}");
}

/// Nothing in the built site names a page of an inbox the disk capitalises
/// differently from the config.
#[test]
fn an_inbox_capitalised_differently_on_disk_reaches_no_built_file() {
    let site = Site::with_config(
        "\n[forms.melden]\ninbox = \"Inbox\"\n",
        &[("index.md", "---\ntitle: Melden\n---\n\nHome.\n"), ("inbox/2023-11-14-jugendhaus-nord.md", PAGE)],
    );
    let output = site.output("");
    let files = || walkdir::WalkDir::new(&output).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()).map(|e| e.into_path());
    assert!(files().any(|f| f.ends_with("index.html")));
    let named: Vec<_> = files()
        .filter(|f| {
            let address = f.strip_prefix(&output).unwrap().to_string_lossy().to_lowercase();
            address.contains("inbox") || String::from_utf8_lossy(&std::fs::read(f).unwrap()).to_lowercase().contains("jugendhaus")
        })
        .collect();
    assert!(named.is_empty(), "{named:?}");
}

#[test]
fn moving_a_filed_page_cannot_publish_a_private_answer_even_in_source_exports() {
    use moss_build::vault::read_back::{pull, request_forms, Part, Sources};
    use std::fs;

    let site = Site::unbuilt("en", r#"
publish_source = true
[forms.suggest]
inbox = "Inbox"
publish_fields = ["details", "topics"]
title = "contact"
key = ["contact"]
"#, &[("index.md", r#"---
title: Suggest
---

:::form {#suggest next=/thanks/}
- Contact
- New question
- Updated description {name=details type=textarea}
- Topics {type=checkbox}
  - Arts
  - Science
:::
"#)]);
    let record = serde_json::json!({
        "seq": 7, "receivedAt": 1700000000, "form": "suggest",
        "fields": [
            {"name":"contact","type":"text"}, {"name":"new_question","type":"text"},
            {"name":"details","label":"Old description","type":"textarea"},
            {"name":"topics","type":"checkbox"},
            {"name":"topics_other","type":"text","other_of":"topics"}
        ],
        "answers": {
            "contact":"privatetitle4821", "new_question":"privatequestion8271",
            "details":"SharedAnswer7432\nSecond line\n![[secret]]\nSee ![pic](https://tracker.example/x.png)\n[click](javascript:alert(1))",
            "topics":["Arts","Science"], "topics_other":"privateother3951"
        }
    });
    site.write(".moss/data/forms/filed", "0");
    site.write(".moss/data/forms/entries.jsonl", &format!("{record}\n"));
    // Both streams are current. Exercise the same local filing retry as a pull with no new records.
    let seta = moss_build::seta::client::MossSetaClient::with_url("http://127.0.0.1:1");
    let sources = Sources { seta: &seta, commerce: None, site_id: "example",
        newest: Some([("forms".into(), 7), ("newsletter".into(), 0)].into()) };
    let retry = || {
        let result = tokio::runtime::Runtime::new().unwrap().block_on(pull(&sources, &site.root, &[Part::Forms]));
        assert_eq!(result[0].1.as_ref().unwrap(), &0);
    };
    // The archive alone may hold them: not the pages, their names, the caches or the published copy.
    let assert_private = |dir: &std::path::Path| for entry in walkdir::WalkDir::new(dir).follow_links(true) {
        let entry = entry.unwrap();
        if entry.path().ends_with(".moss/data/forms/entries.jsonl") { continue; }
        let bytes = if entry.file_type().is_file() { fs::read(entry.path()).unwrap() } else { Vec::new() };
        for secret in ["privatetitle4821", "privatequestion8271", "privateother3951"] {
            assert!(!entry.path().to_string_lossy().contains(secret), "{secret} names {}", entry.path().display());
            assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()), "{secret} is in {}", entry.path().display());
        }
    };
    retry();
    assert_private(&site.root);
    let archive = request_forms(&site.root).unwrap();
    assert_eq!(archive[0].entries[0].answers["contact"], ["privatetitle4821"]);
    let filed = site.root.join("Inbox/2023-11-14-entry-7.md");
    let page = fs::read_to_string(&filed).unwrap();
    assert!(page.contains("SharedAnswer7432\nSecond line") && page.contains(r#"topics: ["Arts","Science"]"#), "{page}");
    assert!(!page.contains("private") && !page.contains("![[") && !page.contains("](javascript:"));
    fs::rename(&filed, site.root.join("shared.md")).unwrap();
    retry();
    assert!(!filed.exists());
    site.rebuild();
    let paths = moss_build::moss_paths::MossPaths::new(&site.root);
    let public = paths.generation_dir(&paths.current_generation_id().unwrap());
    let html = fs::read_to_string(public.join("shared/index.html")).unwrap();
    assert!(html.contains("SharedAnswer7432") && html.contains("[[secret]]") && html.contains("[pic]("), "{html}");
    assert!(!html.contains(r#"src="https://tracker.example"#) && !html.contains(r#"href="javascript:"#), "{html}");
    assert!(public.join("_moss/source").is_dir());
    assert_private(&public);
    assert_private(&site.root);
}
