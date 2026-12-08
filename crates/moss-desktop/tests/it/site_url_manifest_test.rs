//! Wiring test for the deploy URL guard: a build must RECORD the site URL
//! it resolved into `.moss/hashes.json`. The set/get mechanism is covered
//! in build/manifest.rs unit tests; this test catches the pipeline
//! call-site (`pending.set_site_url` in generate_blocking_content) being
//! dropped — mechanism tests alone pass on a reverted wiring line.

#[test]
fn build_records_resolved_site_url_in_hashes_json() {
    let temp = std::env::temp_dir().join(format!("moss_site_url_wiring_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp).expect("temp dir");
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp.clone());

    std::fs::write(temp.join("index.md"), "# Hello\n\nA page.\n").expect("write page");
    // Deployment state present at build time → the mosspub URL must be baked
    // AND recorded.
    let moss_dir = temp.join(".moss");
    std::fs::create_dir_all(&moss_dir).expect(".moss dir");
    std::fs::write(
        moss_dir.join("state.toml"),
        "[deployment]\nsite_id = \"wiring-test\"\n",
    )
    .expect("state.toml");

    let expected_url = moss_build::build::site_url::resolve_for_project(&temp.to_string_lossy(), None)
        .expect("resolve deployed site URL");
    moss::build_sync(&temp.to_string_lossy(), false).expect("build");

    let hashes = std::fs::read_to_string(moss_build::moss_paths::MossPaths::new(&temp).hashes())
        .expect("hashes.json");
    let parsed: serde_json::Value = serde_json::from_str(&hashes).expect("parse hashes.json");
    assert_eq!(
        parsed["site_url"].as_str(),
        Some(expected_url.as_str()),
        "build must record the URL it resolved — the deploy guard compares against it"
    );
}
