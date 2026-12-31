//! The font copy against a mock font host.

use super::*;
use crate::vault::import::scrape::fetch::{private_pair, test_server};

fn face(family: &str, source: &str) -> FontFace {
    FontFace { family: family.to_string(), descriptors: Vec::new(), source: source.to_string(), format: Some("woff2".to_string()) }
}

const FONT: &[u8] = b"wOF2 sixty-four bytes of a font file, padded out to the length....";

#[tokio::test]
async fn a_family_that_would_pass_the_byte_limit_is_not_copied_and_says_so() {
    let mut server = test_server().await;
    let _a = server.mock("GET", "/a.woff2").with_body(FONT).create_async().await;
    let _b = server.mock("GET", "/b.woff2").with_body(FONT).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let faces = [face("Field Sans", &format!("{}/a.woff2", server.url())), face("Field Serif", &format!("{}/b.woff2", server.url()))];
    let families = ["Field Sans".to_string(), "Field Serif".to_string()];
    let mut notes = Vec::new();

    let (css, copied) = copy_fonts(&faces, &families, tmp.path(), &Client::no_own_site(), &mut HostPacer::default(), FONT.len() + 10, &mut notes).await;

    assert_eq!(copied, vec!["Field Sans".to_string()]);
    assert!(css.contains("url(fonts/a.woff2)") && !css.contains("b.woff2"), "{css}");
    assert!(!tmp.path().join("fonts/b.woff2").exists());
    assert_eq!(notes, vec!["font Field Serif (0 KB) would pass the 0 MB of fonts one import copies; not copied".to_string()]);
}

#[tokio::test]
async fn a_font_file_the_folder_already_has_is_used_and_never_overwritten() {
    let mut server = test_server().await;
    let fetch = server.mock("GET", "/a.woff2").with_body(FONT).expect(0).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("fonts")).unwrap();
    std::fs::write(tmp.path().join("fonts/a.woff2"), b"mine").unwrap();
    let faces = [face("Field Sans", &format!("{}/a.woff2", server.url()))];

    let (css, copied) = copy_fonts(&faces, &["Field Sans".to_string()], tmp.path(), &Client::no_own_site(), &mut HostPacer::default(), MAX_FONT_BYTES, &mut Vec::new()).await;

    assert_eq!(std::fs::read(tmp.path().join("fonts/a.woff2")).unwrap(), b"mine");
    assert!(css.contains("url(fonts/a.woff2)") && copied == ["Field Sans"], "{css}");
    fetch.assert_async().await;
}

#[tokio::test]
async fn a_font_on_a_local_or_private_address_is_not_requested() {
    let tmp = tempfile::tempdir().unwrap();
    // A port of this machine no test registered.
    let faces = [face("Field Sans", "http://127.0.0.1:9/a.woff2"), face("Field Sans", "http://169.254.169.254/b.woff2"), face("Field Sans", "http://[fe80::1]/c.woff2")];
    let client = Client::no_own_site();

    let (css, copied) = copy_fonts(&faces, &["Field Sans".to_string()], tmp.path(), &client, &mut HostPacer::default(), MAX_FONT_BYTES, &mut Vec::new()).await;

    assert!(css.is_empty() && copied.is_empty());
    let refused: Vec<String> = faces.iter().map(|f| format!("Not fetched: {}", f.source)).collect();
    let mut sorted = refused.clone();
    sorted.sort();
    assert_eq!(client.refused_report(), sorted);
}

#[tokio::test]
async fn a_font_that_fails_or_is_no_font_is_reported() {
    let mut server = test_server().await;
    let _gone = server.mock("GET", "/gone.woff2").with_status(404).create_async().await;
    let _page = server.mock("GET", "/page.woff2").with_body("<html>not found</html>").create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let faces = [face("Field Sans", &format!("{}/gone.woff2", server.url())), face("Field Sans", &format!("{}/page.woff2", server.url()))];
    let mut notes = Vec::new();

    copy_fonts(&faces, &["Field Sans".to_string()], tmp.path(), &Client::no_own_site(), &mut HostPacer::default(), MAX_FONT_BYTES, &mut notes).await;

    assert!(notes[0].starts_with("font Field Sans at") && notes[0].contains("could not be fetched (404 "), "{notes:?}");
    assert!(notes[1].contains("is not a font file"), "{notes:?}");
}

#[tokio::test]
async fn a_stylesheet_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    let mut p = private_pair().await;
    let own = p.own.mock("GET", "/own.css").with_body("body { color: #111 }").expect(1).create_async().await;
    let other = p.other.mock("GET", "/other.css").with_body("body { color: #222 }").expect(0).create_async().await;
    let html = format!(
        "<link rel=\"stylesheet\" href=\"{}/own.css\"><link rel=\"stylesheet\" href=\"{}/other.css\">",
        p.own.url(), p.other.url()
    );

    let home = HomePage { url: format!("{}/", p.own.url()), html, is_start: true };
    let sheets = fetch_sheets(&home, &p.client, &mut HostPacer::default()).await.sheets;

    assert_eq!(sheets.iter().map(|s| s.css.as_str()).collect::<Vec<_>>(), ["body { color: #111 }"]);
    own.assert_async().await;
    other.assert_async().await;
    assert_eq!(p.client.refused_report(), [format!("Not fetched: {}/other.css", p.other.url())]);
}

#[tokio::test]
async fn a_font_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    let mut p = private_pair().await;
    let own = p.own.mock("GET", "/a.woff2").with_body(FONT).expect(1).create_async().await;
    let other = p.other.mock("GET", "/b.woff2").with_body(FONT).expect(0).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let faces = [face("Field Sans", &format!("{}/a.woff2", p.own.url())), face("Field Serif", &format!("{}/b.woff2", p.other.url()))];
    let families = ["Field Sans".to_string(), "Field Serif".to_string()];

    let (_, copied) = copy_fonts(&faces, &families, tmp.path(), &p.client, &mut HostPacer::default(), MAX_FONT_BYTES, &mut Vec::new()).await;

    assert_eq!(copied, ["Field Sans"]);
    own.assert_async().await;
    other.assert_async().await;
    assert_eq!(p.client.refused_report(), [format!("Not fetched: {}/b.woff2", p.other.url())]);
}

#[tokio::test]
async fn reimport_keeps_an_edited_title_without_token_overrides() {
    let root = tempfile::tempdir().unwrap();
    let home = super::super::HomePage { url: "https://example.org/".into(), html: String::new(), is_start: true };
    let facts = style::StyleFacts {
        title: [style::Title { align: Some("center"), ..Default::default() }; 2],
        ..Default::default()
    };
    let capture = Capture {
        out_dir: root.path(), client: &Client::no_own_site(), home: &home, sheets: &HomeSheets::default(), keep_title: false,
        assets: None, listed: None, post: None, written: &HashMap::new(), menu: &[],
        newsletter: false,
    };
    let mut summary = ChromeSummary::default();
    apply(&capture, &mut HostPacer::default(), &mut summary, &facts).await.unwrap();
    let path = root.path().join(".moss/theme/style.css");
    let css = fs::read_to_string(&path).unwrap();
    assert!(css.contains("text-align: center") && !css.contains("--moss-"), "{css}");
    let edited = css.replace("text-align: center", "text-align: right");
    fs::write(&path, &edited).unwrap();
    apply(&capture, &mut HostPacer::default(), &mut summary, &facts).await.unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), edited);
    assert_eq!(summary.theme, ChromePart::LeftUnchanged);
}

#[tokio::test]
async fn stylesheet_changes_during_font_download_survive() {
    let original = Some("p { color: red; }");
    let edited = Some("p { color: green; }");
    for (before, after) in [(original, edited), (None, edited), (original, None)] {
        let root = tempfile::tempdir().unwrap();
        let theme = root.path().join(".moss/theme");
        fs::create_dir_all(&theme).unwrap();
        let path = theme.join("style.css");
        if let Some(css) = before { fs::write(&path, css).unwrap(); }
        let mut server = test_server().await;
        let font = server.mock("GET", "/a.woff2").with_body_from_request(move |_| {
            match after {
                Some(css) => fs::write(&path, css).unwrap(),
                None => fs::remove_file(&path).unwrap(),
            }
            FONT.to_vec()
        }).expect(1).create_async().await;
        let facts = style::StyleFacts {
            body_family: Some(style::Family { name: "Field Sans".into(), generic: Some("sans-serif".into()) }),
            font_faces: vec![face("Field Sans", &format!("{}/a.woff2", server.url()))],
            ..Default::default()
        };
        let home = super::super::HomePage { url: server.url(), html: String::new(), is_start: true };
        let capture = Capture {
            out_dir: root.path(), client: &Client::no_own_site(), home: &home, sheets: &HomeSheets::default(), keep_title: false,
            assets: None, listed: None, post: None, written: &HashMap::new(), menu: &[],
            newsletter: false,
        };
        let mut summary = ChromeSummary::default();
        apply(&capture, &mut HostPacer::default(), &mut summary, &facts).await.unwrap();

        font.assert_async().await;
        assert_eq!(summary.theme, ChromePart::LeftUnchanged);
        assert_eq!(fs::read_to_string(theme.join("style.css")).ok().as_deref(), after);
        assert!(!root.path().join(".moss/config.toml").exists());
    }
}

#[tokio::test]
async fn an_unreadable_stylesheet_is_never_treated_as_absent() {
    let root = tempfile::tempdir().unwrap();
    let theme = root.path().join(".moss/theme");
    fs::create_dir_all(&theme).unwrap();
    let path = theme.join("style.css");
    fs::write(&path, [0xff]).unwrap();
    let home = super::super::HomePage { url: "https://example.org/".into(), html: String::new(), is_start: true };
    let capture = Capture {
        out_dir: root.path(), client: &Client::no_own_site(), home: &home, sheets: &HomeSheets::default(), keep_title: false,
        assets: None, listed: None, post: None, written: &HashMap::new(), menu: &[],
        newsletter: false,
    };
    let facts = style::StyleFacts { base_size_px: Some(19.0), ..Default::default() };
    assert!(apply(&capture, &mut HostPacer::default(), &mut ChromeSummary::default(), &facts).await.is_err());
    assert_eq!(fs::read(&path).unwrap(), [0xff]);
}
