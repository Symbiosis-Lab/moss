use super::*;
use crate::vault::paths::VaultRoot;
use std::path::{Path, PathBuf};

/// Repo-local test-tmp root per the cross-cutting dispatch policy.
/// `CARGO_MANIFEST_DIR` resolves to `crates/moss-desktop/`; tests land in
/// `crates/moss-desktop/target/test-tmp/onboarding/...` which Cargo gitignores
/// via `target/`.
fn repo_test_tmp_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("target").join("test-tmp").join("onboarding");
    std::fs::create_dir_all(&root).expect("create repo-local test tmp root");
    root
}

fn fresh_folder(label: &str) -> PathBuf {
    // Use a per-test subdir so parallel cargo test runs don't collide.
    let dir = repo_test_tmp_root().join(format!(
        "{}-{}",
        label,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create per-test folder");
    dir
}

/// Make `folder` a moss vault root the way the open path does: give it a
/// `.moss/` directory. The guard keys on exactly this (`owns_moss`).
fn vaultify(folder: &Path) {
    std::fs::create_dir_all(folder.join(".moss")).expect("create .moss");
}

/// `folder.file_name()` is `None` for a `.` path, so the `"index"` fallback fired
/// and onboarding wrote `index.md` into a folder whose home should have been the
/// self-named `潮汐.md`. The fallback is kept ONLY for the pathological `/` root;
/// a dot-path must reach the real folder name.
#[test]
fn start_writing_creates_the_self_named_home_for_a_dot_path_folder() {
    let base = fresh_folder("start-writing-dot-path");
    let folder = base.join("潮汐");
    std::fs::create_dir_all(&folder).expect("create subfolder");
    vaultify(&folder);

    // The CLI/GUI shape: the user is standing IN the folder and says ".".
    let root = VaultRoot::resolve_in(Path::new("."), &folder);
    let path = start_writing_in(&root).expect("start_writing");

    assert!(
        path.ends_with("潮汐/潮汐.md"),
        "a `.` folder must still create the self-named home, got: {}",
        path.display()
    );
    assert!(!folder.join("index.md").exists(), "must not fall back to index.md");
}

#[test]
fn start_writing_creates_self_named_home_with_marker() {
    // Unicode folder name to verify non-ASCII stems work.
    let base = fresh_folder("start-writing-unicode");
    let folder = base.join("游记");
    std::fs::create_dir_all(&folder).expect("create subfolder");
    vaultify(&folder);
    let path = start_writing_in(&VaultRoot::resolve(&folder)).expect("start_writing");
    assert!(
        path.ends_with("游记/游记.md"),
        "expected path ending 游记/游记.md, got: {}",
        path.display()
    );
    assert!(path.exists(), "file must be created");
    let contents = std::fs::read_to_string(&path).expect("read file");
    assert!(
        contents.contains("home: true"),
        "file must contain 'home: true', got: {contents:?}"
    );
    assert!(
        !folder.join("index.md").exists(),
        "must NOT create index.md"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// The self-named home already existing is NOT an error and NOT a clobber:
/// the file is returned untouched so the flow opens it (a double-click or a re-entry must land on the same file).
#[test]
fn start_writing_is_idempotent_when_self_named_already_exists() {
    let base = fresh_folder("start-writing-idempotent");
    let folder = base.join("my-blog");
    std::fs::create_dir_all(&folder).expect("create subfolder");
    vaultify(&folder);
    std::fs::write(folder.join("my-blog.md"), "# Existing\n").expect("seed existing");
    let path = start_writing_in(&VaultRoot::resolve(&folder)).expect("start_writing");
    assert!(
        path.ends_with("my-blog/my-blog.md"),
        "got: {}",
        path.display()
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        "# Existing\n",
        "idempotent: existing content preserved",
    );
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn start_writing_fails_when_folder_does_not_exist() {
    let folder = repo_test_tmp_root().join("does-not-exist-12345");
    let _ = std::fs::remove_dir_all(&folder);
    let err = start_writing_in(&VaultRoot::resolve(&folder)).unwrap_err();
    assert!(err.contains("does not exist"), "got {err}");
}

/// The command handed an arbitrary
/// folder (a Google Drive root, a random directory) that moss never opened.
/// No `.moss/` → refuse, and leave the folder byte-for-byte alone.
#[test]
fn start_writing_refuses_a_folder_that_is_not_a_moss_vault() {
    let base = fresh_folder("start-writing-not-a-vault");
    let folder = base.join("random-folder");
    std::fs::create_dir_all(&folder).expect("create subfolder");
    // NOT vaultified — no .moss/ here.
    let err = start_writing_in(&VaultRoot::resolve(&folder)).unwrap_err();
    assert!(err.contains("not a moss site"), "got {err}");
    assert!(
        !folder.join("random-folder.md").exists(),
        "refusal must write nothing"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// A vault root with a moss site nested below it is the other
/// half of two stacked roots. Scaffolding a `home: true` around a nested site
/// belongs to the nested-site guard's question, never to a silent write.
#[test]
fn start_writing_refuses_when_a_moss_site_is_nested_below() {
    let base = fresh_folder("start-writing-nested-below");
    let folder = base.join("outer");
    std::fs::create_dir_all(&folder).expect("create subfolder");
    vaultify(&folder);
    let inner = folder.join("blog");
    std::fs::create_dir_all(&inner).expect("create nested site");
    vaultify(&inner);
    let err = start_writing_in(&VaultRoot::resolve(&folder)).unwrap_err();
    assert!(err.contains("blog"), "refusal must name the nested site, got {err}");
    assert!(
        !folder.join("outer.md").exists(),
        "refusal must write nothing"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// A starter is someone's published site: the folder it goes into takes its
/// pages and settings, never its site.
#[test]
fn a_starter_brings_no_site_of_its_own() {
    use std::io::Write;
    let folder = fresh_folder("starter-site");
    let zip = folder.with_extension("zip");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
    for (name, data) in [
        ("site/index.md", "# Home\n"),
        ("site/.moss/config.toml", "[site]\ntitle = \"Tide\"\n\n[deploy.moss]\nsite = \"tide-weekly\"\n"),
        ("site/.moss/state.toml", "[deployment]\nsite_id = \"tide-weekly\"\n"),
    ] {
        w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(data.as_bytes()).unwrap();
    }
    w.finish().unwrap();

    place_site(&zip, &folder, 100, 1 << 20).unwrap();
    let config = std::fs::read_to_string(folder.join(".moss/config.toml")).unwrap();
    assert!(config.contains("Tide") && !config.contains("tide-weekly"), "{config}");
    let state = std::fs::read_to_string(folder.join(".moss/state.toml")).unwrap();
    assert!(!state.contains("tide-weekly"), "{state}");
    let view = moss_build::build::site_config::get_domain_config(&folder.to_string_lossy()).unwrap();
    assert_eq!(view.site_id, None);
}
