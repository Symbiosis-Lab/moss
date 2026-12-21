//! A build error about a list file is in English whatever the app's language,
//! while the editor's notice about the same file follows the app. Its own
//! binary: it switches the process-wide app language.

use moss_build::config::lists::Lists;
use moss_build::i18n::{set_app_language, AppLanguage};
use moss_core::frontmatter::members::ListName;

#[test]
fn a_build_stopped_by_a_list_says_why_in_english_on_a_chinese_desktop() {
    let site = tempfile::tempdir().unwrap();
    let lists = site.path().join(".moss/lists");
    std::fs::create_dir_all(&lists).unwrap();
    std::fs::write(lists.join("readers.csv"), "name\nAda\n").unwrap();
    set_app_language(AppLanguage::ZhHans);

    let notices = format!("{:?}", Lists::load(site.path()).advisories());
    let error = Lists::load(site.path()).require([("page.md", ListName::parse("readers").unwrap())]).unwrap_err();

    assert!(notices.contains("首行没有 email 列"), "{notices}");
    assert!(error.contains("but its first row has no email column"), "{error}");
}
