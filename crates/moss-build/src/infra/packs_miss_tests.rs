//! A pack that is not there no longer stops a build: the page renders without
//! that feature, the seal records the miss, and a publish is refused until a
//! build finds the pack. A damaged pack still stops the build.
//!
//! A pack is read once per process, so each test runs in a child of the test
//! binary with `MOSS_PACK_DIR` set; under test that folder is the only source.

use std::fs;
use std::path::Path;

use super::Pack;
use crate::build::BuildTrigger;

/// What a drawn equation carries; the source fallback is a `<code>` with no role.
const EQUATION: &str = r#"role="img" class="moss-math""#;
const DIAGRAM_PAGE: &str = "# Notes\n\n```mermaid\nflowchart TD\n  A --> B\n```\n";

fn build(root: &Path, trigger: BuildTrigger) -> Result<(), String> {
    let folder = root.to_string_lossy().into_owned();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(crate::build::run_pipeline(crate::build::PipelineConfig {
        root: crate::vault_root::VaultRoot::resolve(root),
        progress: crate::build::null_sink(),
        plugins: crate::build::PluginMode::Skip,
        watch: false,
        start_server: false,
        host: crate::cli::host::cli_host_ports(&crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(&folder))),
        trigger,
        reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }))
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Runs the test again as the one test of a child with the pack folder set;
/// the child's `MOSS_PACK_DIR` is what the test then reads.
fn in_child(name: &str, packs: &Path) {
    let name = format!("infra::packs::miss_tests::{name}");
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env("MOSS_PACK_DIR", packs)
        .output()
        .unwrap();
    assert!(child.status.success(), "{}{}", String::from_utf8_lossy(&child.stdout), String::from_utf8_lossy(&child.stderr));
}

fn install(packs: &Path, pack: Pack) {
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join(pack.source()), packs.join(pack.file_name())).unwrap();
}

fn install_inter(packs: &Path) {
    install(packs, Pack::InterRegular);
    install(packs, Pack::InterBold);
}

fn page(root: &Path) -> String {
    let paths = crate::moss_paths::MossPaths::new(root);
    let generation = paths.generation_dir(&paths.current_generation_id().expect("a promoted generation"));
    fs::read_to_string(generation.join("index.html")).unwrap()
}

fn site(page: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::write(root.join("index.md"), page).unwrap();
    (dir, root)
}

#[test]
fn a_missing_pack_renders_the_page_and_the_next_build_finds_it() {
    let Some(packs) = std::env::var_os("MOSS_PACK_DIR") else {
        return in_child("a_missing_pack_renders_the_page_and_the_next_build_finds_it", tempfile::tempdir().unwrap().path());
    };
    let packs = Path::new(&packs);
    let (_dir, root) = site(DIAGRAM_PAGE);
    let folder = root.to_string_lossy().into_owned();
    let records = crate::system::build_records::records();

    install_inter(packs);
    build(&root, BuildTrigger::Full).expect("a missing pack does not stop the build");
    let pele = Pack::Pele.file_name();
    assert!(page(&root).contains("moss-diagram-error"), "the diagram shows its source with the reason");
    assert_eq!(records.pack_misses(&folder), [pele.clone()]);
    let refusal = crate::deploy::publish_refusal(&folder).expect("a build with a miss is not published");
    assert_eq!(refusal.kind, crate::deploy::RefusalKind::PackMissing);
    assert!(refusal.text.contains(&pele) && refusal.text.contains("MOSS_PACK_DIR"), "{}", refusal.text);

    install(packs, Pack::Pele);
    build(&root, BuildTrigger::Unobserved).expect("the second build");
    assert!(records.pack_misses(&folder).is_empty(), "the pack arrived, so the seal is clean");
    assert!(!page(&root).contains("moss-diagram-error") && page(&root).contains("moss-diagram"), "the diagram is drawn");
    assert_eq!(crate::deploy::publish_refusal(&folder).map(|r| r.kind), None);
}

/// Builds run side by side in the desktop app; a miss belongs to the build that met it.
#[test]
fn a_miss_is_sealed_with_its_own_build_only() {
    let Some(packs) = std::env::var_os("MOSS_PACK_DIR") else {
        return in_child("a_miss_is_sealed_with_its_own_build_only", tempfile::tempdir().unwrap().path());
    };
    install_inter(Path::new(&packs));
    let (_a, with_diagram) = site(DIAGRAM_PAGE);
    let (_b, plain) = site("# Plain\n");
    for n in 0..30 {
        fs::write(plain.join(format!("page-{n}.md")), format!("# Page {n}\n\nWords.\n")).unwrap();
    }
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        for root in [&with_diagram, &plain] {
            let barrier = &barrier;
            s.spawn(move || {
                barrier.wait();
                build(root, BuildTrigger::Full).unwrap();
            });
        }
    });
    let records = crate::system::build_records::records();
    assert_eq!(records.pack_misses(&with_diagram.to_string_lossy()), [Pack::Pele.file_name()]);
    assert!(records.pack_misses(&plain.to_string_lossy()).is_empty());
}

#[test]
fn a_damaged_pack_still_stops_the_build() {
    let Some(packs) = std::env::var_os("MOSS_PACK_DIR") else {
        let packs = tempfile::tempdir().unwrap();
        fs::write(packs.path().join(Pack::Pele.file_name()), b"not the pack").unwrap();
        return in_child("a_damaged_pack_still_stops_the_build", packs.path());
    };
    install_inter(Path::new(&packs));
    let (_dir, root) = site(DIAGRAM_PAGE);
    let error = build(&root, BuildTrigger::Full).expect_err("a damaged pack stops the build");
    assert!(error.contains("damaged"), "{error}");
}

/// Only a page with an equation reads the fonts pack; the miss is the proof of the read.
#[test]
fn only_a_page_with_math_asks_for_the_katex_fonts() {
    let Some(packs) = std::env::var_os("MOSS_PACK_DIR") else {
        return in_child("only_a_page_with_math_asks_for_the_katex_fonts", tempfile::tempdir().unwrap().path());
    };
    let packs = Path::new(&packs);
    install_inter(packs);
    let records = crate::system::build_records::records();
    let fonts = Pack::KatexFonts.file_name();

    let (_a, plain) = site("# Plain\n\nNo equations, only a price of $5 and $10.\n");
    build(&plain, BuildTrigger::Full).unwrap();
    assert!(records.pack_misses(&plain.to_string_lossy()).is_empty(), "a build without math never reads the fonts");

    let (_b, math) = site("# Math\n\n$x^2 + \\frac{a}{b}$\n");
    build(&math, BuildTrigger::Full).expect("a missing fonts pack does not stop the build");
    assert_eq!(records.pack_misses(&math.to_string_lossy()), [fonts]);
    assert!(!page(&math).contains(EQUATION), "the equation stays source without the fonts");

    install(packs, Pack::KatexFonts);
    build(&math, BuildTrigger::Unobserved).unwrap();
    assert!(records.pack_misses(&math.to_string_lossy()).is_empty());
    assert!(page(&math).contains(EQUATION), "the equation is drawn");
}

#[test]
fn a_damaged_katex_pack_stops_only_a_site_with_math() {
    let Some(packs) = std::env::var_os("MOSS_PACK_DIR") else {
        let packs = tempfile::tempdir().unwrap();
        fs::write(packs.path().join(Pack::KatexFonts.file_name()), b"not the pack").unwrap();
        return in_child("a_damaged_katex_pack_stops_only_a_site_with_math", packs.path());
    };
    install_inter(Path::new(&packs));
    let (_a, plain) = site("# Plain\n\nOnly a price of $5 and $10.\n");
    build(&plain, BuildTrigger::Full).expect("a site with no equation builds");
    let (_b, math) = site("# Math\n\n$x^2$\n");
    let error = build(&math, BuildTrigger::Full).expect_err("a damaged pack stops the build");
    assert!(error.contains("equations need") && error.contains("damaged"), "{error}");
}
