//! A page links and embeds symlinks that point into another folder whose name has a
//! space (`Press Kit`): the folder is published once, and each link resolves to it.

#![cfg(unix)]

use crate::site;

use std::fs;

#[test]
fn a_linked_image_and_file_in_a_spaced_folder_publish_once_and_resolve() {
    let root = std::env::temp_dir().join(format!("moss_press_kit_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(root.join(".moss")).unwrap();
    fs::write(root.join(".moss/config.toml"), "schema_version = 6\n\n[site]\nlang = \"en\"\n").unwrap();
    fs::write(root.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(root.join("Press Kit")).unwrap();
    fs::write(root.join("Press Kit/brief.pdf"), b"%PDF-1.4 brief\n").unwrap();
    fs::write(root.join("Press Kit/logo.jpg"), include_bytes!("../fixtures/images/cmyk-untagged.jpg")).unwrap();
    fs::create_dir_all(root.join("獎項")).unwrap();
    fs::write(root.join("獎項/index.md"), "---\ntitle: Awards\nurl: awards\n---\n\nAwards.\n").unwrap();
    fs::write(root.join("獎項/cover.jpg"), include_bytes!("../fixtures/images/cmyk-untagged.jpg")).unwrap();
    fs::create_dir_all(root.join("Team")).unwrap();
    std::os::unix::fs::symlink("../獎項/cover.jpg", root.join("Team/cover.jpg")).unwrap();
    std::os::unix::fs::symlink("../Press Kit/logo.jpg", root.join("Team/logo.jpg")).unwrap();
    std::os::unix::fs::symlink("../Press Kit", root.join("Team/kit")).unwrap();
    std::os::unix::fs::symlink("../Press Kit/brief.pdf", root.join("Team/brief.pdf")).unwrap();
    fs::write(root.join("Team/index.md"), "---\ntitle: Team\n---\n\n![Logo](logo.jpg)\n\n[Brief](brief.pdf)\n\n![Dir](kit/logo.jpg)\n\n[Dir brief](kit/brief.pdf)\n").unwrap();

    let built = site::build_logged(&root.to_string_lossy(), moss_build::build::BuildTrigger::Full).expect("builds");
    let out = moss_build::moss_paths::MossPaths::new(&root).staging_dir();
    let mut dirs: Vec<String> = fs::read_dir(&out)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    dirs.sort();
    let page = fs::read_to_string(out.join("team/index.html")).expect("team page");
    let listing = format!("dirs={dirs:?}\nlogged={:?}\npage={page}", built.logged);

    assert!(!dirs.iter().any(|d| d.contains(' ')), "one slugged folder, no spaced twin: {listing}");
    assert!(out.join("press-kit/brief.pdf").is_file(), "file under press-kit: {listing}");
    for linked in ["team/logo.jpg", "team/brief.pdf", "team/kit/logo.jpg", "team/kit/brief.pdf", "team/cover.jpg"] {
        assert!(out.join(linked).is_file(), "{linked} must resolve to the published file, not a spelling of the source folder: {listing}");
    }
    assert!(!built.logged.iter().any(|l| l.contains("Unresolved link target")), "{listing}");
    let _ = fs::remove_dir_all(&root);
}
