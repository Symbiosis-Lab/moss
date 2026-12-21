//! `[site] publish_source = true`: the site publishes a copy of its source under
//! `_moss/source/`, with a README that says what the files are.

use crate::site;

use std::fs;
use std::path::{Path, PathBuf};

use site::Site;

const FILES: &[(&str, &str)] = &[
    ("index.md", "---\ntitle: Garden Notes\n---\n\nWelcome.\n"),
    ("essays/slow-web.md", "---\ntitle: The Slow Web\nauthor: Ada Example\ndate: 2026-03-02\nmood: calm\n---\n\nText.\n"),
    ("data/plants.csv", "name,height\nfern,30\n"),
    ("data/.secret.csv", "hidden,1\n"),
    (".drafts/never.md", "---\ntitle: Never\n---\n\nNo.\n"),
    ("de/index.md", "---\ntitle: Gartennotizen\n---\n\nWillkommen.\n"),
];

fn html_pages(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "html") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}

fn files_under(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                out.push(path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    if dir.exists() {
        walk(dir, dir, &mut out);
    }
    out.sort();
    out
}

/// What the old edition line and citation wrote into a page.
const EDITION_MARKUP: &[&str] = &["moss-edition", "moss-cite", "dcterms.modified", "moss:edition", "data-edition"];

fn assert_no_edition(site: &Site) {
    let pages = html_pages(&site.output(""));
    assert!(pages.len() >= 4, "{pages:?}");
    for page in pages {
        let html = fs::read_to_string(&page).unwrap();
        for marker in EDITION_MARKUP {
            assert!(!html.contains(marker), "{marker} in {}", page.display());
        }
    }
}

/// Every file of a build with its bytes, by path.
fn bytes_by_path(site: &Site) -> Vec<(String, Vec<u8>)> {
    files_under(&site.output("_moss/source")).into_iter().map(|f| (f.clone(), fs::read(site.output(&format!("_moss/source/{f}"))).unwrap())).collect()
}

#[test]
fn a_site_without_the_option_publishes_no_source() {
    let site = Site::new(FILES);
    assert!(!site.output("_moss/source").exists(), "no source copy without the option");
}

#[test]
fn no_page_shows_an_edition_line_or_a_citation() {
    assert_no_edition(&Site::with_config("publish_source = true\nlicense = \"CC BY 4.0\"\n", FILES));
    assert_no_edition(&Site::with_config("archival = true\nauthor = \"Site Keeper\"\n", FILES));
}

#[test]
fn archival_alone_publishes_what_publish_source_does() {
    let new = Site::with_config("publish_source = true\nlicense = \"CC BY 4.0\"\n", FILES);
    let old = Site::with_config("archival = true\nlicense = \"CC BY 4.0\"\n", FILES);
    let published = bytes_by_path(&new);
    assert!(published.len() >= 5, "{:?}", published.iter().map(|(f, _)| f).collect::<Vec<_>>());
    assert_eq!(bytes_by_path(&old), published);
}

#[test]
fn publish_source_wins_over_archival_when_both_are_set() {
    let off = Site::with_config("publish_source = false\narchival = true\n", FILES);
    assert!(!off.output("_moss/source").exists());
    let on = Site::with_config("publish_source = true\narchival = false\n", FILES);
    assert!(on.output("_moss/source/README.md").exists());
}

#[test]
fn archival_gives_its_one_note() {
    let built = crate::site::LoggedSite::with_config("archival = true\n", FILES);
    let notes: Vec<_> = built.notes.iter().filter(|n| n.contains("archival")).collect();
    assert_eq!(notes.len(), 1, "{:?}", built.notes);
    assert!(notes[0].contains("renamed `publish_source`"), "{notes:?}");
    assert!(built.problems.is_empty(), "{:?}", built.problems);
}

/// 1x1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D,
    0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn a_closing_picture_measures_its_words_and_no_edition() {
    let site = Site::with_config(
        "",
        &[("index.md", "---\ntitle: Harbour\n---\n\nBody text.\n"), ("footer.md", ":::hero {image=day.png align=top}\n## The shelf is open.\n:::\n")],
    );
    fs::write(site.root.join("day.png"), PNG).unwrap();
    site.rebuild();
    let html = site.html("index.html");
    let from = html.find("<section class=\"moss-hero moss-hero-closing\"").expect("a closing picture");
    let tag = &html[from..from + html[from..].find('>').unwrap()];
    assert!(tag.contains("data-words"), "the picture is measured: {tag}");
    assert!(!tag.contains("data-edition"), "{tag}");
}

#[test]
fn the_source_copy_holds_the_authors_files_and_a_readme() {
    let site = Site::with_config("publish_source = true\nlicense = \"CC BY 4.0\"\n", FILES);
    let copied = files_under(&site.output("_moss/source"));
    assert!(copied.contains(&"README.md".to_string()), "{copied:?}");
    assert!(copied.contains(&"index.md".to_string()), "{copied:?}");
    assert!(copied.contains(&"essays/slow-web.md".to_string()), "{copied:?}");
    assert!(copied.contains(&"data/plants.csv".to_string()), "{copied:?}");
    assert!(copied.contains(&"de/index.md".to_string()), "{copied:?}");
    assert!(!copied.iter().any(|f| f.contains("secret") || f.contains("never")), "hidden files stay out: {copied:?}");
    assert!(!copied.iter().any(|f| f.starts_with(".moss") || f.contains("config.toml")), "{copied:?}");

    let original = fs::read_to_string(site.root.join("index.md")).unwrap();
    assert_eq!(fs::read_to_string(site.output("_moss/source/index.md")).unwrap(), original, "a file with nothing to take out is the author's");
    // `mood` is no field moss knows, so it is left out.
    let original = fs::read_to_string(site.root.join("essays/slow-web.md")).unwrap();
    assert_eq!(fs::read_to_string(site.output("_moss/source/essays/slow-web.md")).unwrap(), original.replace("mood: calm\n", ""));

    let readme = fs::read_to_string(site.output("_moss/source/README.md")).unwrap();
    for field in ["title", "author", "date"] {
        assert!(readme.contains(&format!("`{field}`")), "front-matter field {field}: {readme}");
    }
    assert!(!readme.contains("mood"), "{readme}");
    assert!(readme.contains("CC BY 4.0"), "licence: {readme}");
    assert!(readme.contains("essays/slow-web.md"), "{readme}");

}

#[test]
fn a_form_inbox_is_neither_published_nor_copied_into_the_source() {
    let mut files = FILES.to_vec();
    files.push(("Eingang/x.md", "---\ntitle: Anfrage\n---\n\nPrivate request.\n"));
    let site = Site::with_config("publish_source = true\n\n[forms.melden]\ninbox = \"Eingang\"\n", &files);
    let copied = files_under(&site.output("_moss/source"));
    assert!(copied.contains(&"index.md".to_string()), "{copied:?}");
    assert!(!copied.iter().any(|f| f.contains("Eingang")), "{copied:?}");
    assert!(!site.output("Eingang").exists() && !site.output("eingang").exists(), "no page for the inbox");
    assert!(!site.served().iter().any(|p| p.to_lowercase().contains("eingang")), "{:?}", site.served());
}

#[test]
fn the_readme_omits_the_licence_line_when_the_site_declares_none() {
    let site = Site::with_config("publish_source = true\n", FILES);
    let readme = fs::read_to_string(site.output("_moss/source/README.md")).unwrap();
    assert!(!readme.to_lowercase().contains("licence"), "{readme}");
}

#[test]
fn the_source_copy_holds_no_draft_and_no_letter() {
    let site = Site::with_config("publish_source = true\n", FILES);
    site.write("essays/entwu\u{308}rfe.md", "---\ntitle: Plan\ndraft: true\nwhisper: yes\n---\n\ngranite-sentinel\n");
    site.write("welcome-email.md", "---\nsubject: Hello\n---\n\nmarble-sentinel\n");
    site.write("de/welcome-email.md", "---\nsubject: Hallo\n---\n\nmarble-sentinel\n");
    // Published until now: turning a page into a draft takes its source away too.
    site.write("essays/slow-web.md", "---\ntitle: The Slow Web\ndraft: true\n---\n\ngranite-sentinel\n");
    site.rebuild();

    let source = site.output("_moss/source");
    assert_eq!(files_under(&source), ["README.md", "data/plants.csv", "de/index.md", "index.md"]);
    let readme = fs::read_to_string(source.join("README.md")).unwrap();
    for private in ["slow-web", "welcome-email", "whisper", "subject", "draft"] {
        assert!(!readme.contains(private), "{private}: {readme}");
    }
}

#[test]
fn the_source_copy_holds_no_private_comment_and_no_deleted_text() {
    let site = Site::with_config("publish_source = true\n", FILES);
    let before = "---\ntitle: The Slow Web\ndescription: \"%%kept%%\"\n---\n\nOpen %%granite-sentinel%% words{>>marble-sentinel<<}{--basalt-sentinel--}.\n\n%%\nquartz-sentinel\n%%\n\n`%%code%%`\n";
    site.write("essays/slow-web.md", before);
    site.rebuild();

    for file in files_under(&site.output("")) {
        let bytes = fs::read(site.output(&file)).unwrap();
        for word in ["granite", "marble", "basalt", "quartz"] {
            let word = format!("{word}-sentinel");
            assert!(!bytes.windows(word.len()).any(|w| w == word.as_bytes()), "{word} in {file}");
        }
    }
    let copy = fs::read_to_string(site.output("_moss/source/essays/slow-web.md")).unwrap();
    assert!(copy.starts_with("---\ntitle: The Slow Web\ndescription: \"%%kept%%\"\n---\n\nOpen  words.\n"), "{copy}");
    assert!(copy.contains("`%%code%%`"), "{copy}");
}

#[test]
fn the_source_copy_keeps_only_the_fields_a_page_shows() {
    let site = Site::with_config("publish_source = true\n\n[fields.price]\ntype = \"text\"\nplace = \"subtitle\"\n", FILES);
    site.write(
        "essays/slow-web.md",
        "---\ntitle: The Slow Web # working name\n# ask the editor first\nprice: Ten\nfee: opal-sentinel\nsyndicate:\n  - https://social.example/opal-sentinel\ntags:\n  - web # opal-sentinel\n  # opal-sentinel\n  - slow\n---\n\nText.\n",
    );
    site.write("essays/club.md", "---\ntitle: Club\nmembers: subscribers\n---\n\nOpen.\n\n<!--members-only-->\n\nClosed.\n");
    site.rebuild();

    let copy = fs::read_to_string(site.output("_moss/source/essays/slow-web.md")).unwrap();
    assert_eq!(copy, "---\ntitle: The Slow Web\nprice: Ten\ntags:\n  - web\n  - slow\n---\n\nText.\n");
    let club = fs::read_to_string(site.output("_moss/source/essays/club.md")).unwrap();
    assert!(club.starts_with("---\ntitle: Club\n---\n") && !club.contains("Closed"), "{club}");
    let readme = fs::read_to_string(site.output("_moss/source/README.md")).unwrap();
    assert!(readme.contains("`price`") && readme.contains("`tags`"), "{readme}");
    for field in ["fee", "syndicate", "members"] {
        assert!(!readme.contains(&format!("`{field}`")), "{field}: {readme}");
    }
}

#[test]
fn an_unlisted_page_is_copied_and_left_out_of_the_readme() {
    let site = Site::with_config("publish_source = true\n", FILES);
    site.write("essays/aside.md", "---\ntitle: Aside\nlisted: false\n---\n\nEmbedded elsewhere.\n");
    site.rebuild();

    assert!(site.output("_moss/source/essays/aside.md").is_file());
    let readme = fs::read_to_string(site.output("_moss/source/README.md")).unwrap();
    assert!(!readme.contains("essays/aside.md") && readme.contains("essays/slow-web.md"), "{readme}");
}

#[test]
fn a_page_meant_only_for_those_sent_it_has_no_source_and_no_readme_line() {
    let site = Site::with_config("publish_source = true\n\n[build]\nguest = [\"gifts\"]\n", FILES);
    site.write("essays/for-friends.md", "---\ntitle: For friends\nsearch_engines: false\n---\n\njade-sentinel\n");
    site.write("letters/index.md", "---\ntitle: Letters\nsearch_engines: false\n---\n\nonyx-sentinel\n");
    site.write("letters/one.md", "---\ntitle: One\ndate: 2026-01-05\n---\n\nonyx-sentinel\n");
    site.write("gifts/index.md", "---\ntitle: Gifts\n---\n\nLeave one.\n");
    site.write("gifts/lantern.md", "---\ntitle: Lantern\ndate: 2026-01-06\n---\n\npearl-sentinel\n");
    site.rebuild();

    let source = site.output("_moss/source");
    let copied = files_under(&source);
    assert!(copied.contains(&"index.md".to_string()), "{copied:?}");
    let readme = fs::read_to_string(source.join("README.md")).unwrap();
    for (path, word) in [("for-friends", "jade"), ("letters", "onyx"), ("gifts/lantern", "pearl")] {
        assert!(!copied.iter().any(|f| f.contains(path)), "{path}: {copied:?}");
        assert!(!readme.contains(path), "{path}: {readme}");
        let word = format!("{word}-sentinel");
        for file in &copied {
            assert!(!fs::read_to_string(source.join(file)).unwrap_or_default().contains(&word), "{word} in {file}");
        }
    }
}

#[test]
fn the_source_copy_holds_no_html_comment_and_keeps_code_as_written() {
    let site = Site::with_config("publish_source = true\n", FILES);
    site.write(
        "essays/slow-web.md",
        "---\ntitle: The Slow Web\n---\n\nOpen <!-- jade-sentinel --> words.\n\n<!--\nonyx-sentinel\n-->\n\n```html\n<!-- shown -->\n```\n\n`<!-- inline -->`\n",
    );
    site.rebuild();

    let copy = fs::read_to_string(site.output("_moss/source/essays/slow-web.md")).unwrap();
    assert!(!copy.contains("jade-sentinel") && !copy.contains("onyx-sentinel"), "{copy}");
    assert!(copy.contains("Open  words.") && copy.contains("```html\n<!-- shown -->\n```") && copy.contains("`<!-- inline -->`"), "{copy}");
}
