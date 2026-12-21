//! Integration: a project with `[channels.email]` enabled but no seta
//! site_id (and no provider wiring) must build successfully AND emit the
//! pending subscribe form into the footer of every page.
//!
//! Pins the mode-independent-footer design in place: the writer
//! who hasn't published yet sees the real footer in preview (pending form,
//! action="#"), never a silent dropout. The deploy-time wiring guard — not
//! the build — is what keeps pending wiring off published sites.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use moss_build::moss_paths::MossPaths;

/// Cleanup guard: removes a directory on drop. Mirrors `cli_tests::Cleanup`.
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn moss_command(binary: &PathBuf) -> Command {
    let id = crate::socket_id::next();
    let socket = format!(
        "/tmp/moss-mcp-test-email-no-auth-{}-{}.sock",
        std::process::id(),
        id
    );
    let mut cmd = Command::new(binary);
    cmd.env("MOSS_MCP_SOCKET", &socket);
    cmd
}

/// The moss binary this test was compiled alongside.
///
/// `CARGO_BIN_EXE_moss` is resolved by cargo at compile time and the binary is
/// built before integration tests run, so it always exists — which is the
/// point. The previous form walked `current_exe()` and skipped when the guess
/// missed, so the proof could decline to run exactly when it was needed.
fn get_binary_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_moss"))
}

#[test]
fn build_succeeds_when_email_channel_on_but_no_seta_auth() {
    let binary = get_binary_path();

    // Use a non-hidden directory name. `tempfile::TempDir` prefixes its
    // path with `.tmp` and moss's scanner excludes leading-dot folders, so
    // it would treat the entire site as a hidden directory and skip
    // generating `.moss/build.nosync/staging/index.html`. Mirrors the convention in
    // `cli_tests::create_test_site` (uuid-named dir under `std::env::temp_dir`).
    let project = std::env::temp_dir().join(format!(
        "moss_email_no_seta_auth_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&project).expect("create project dir");
    let _cleanup = Cleanup(project.clone());

    // Minimal site fixture: one markdown page is enough for the build to run
    // through `generate_native_slots`.
    fs::write(
        project.join("index.md"),
        "---\ntitle: Test Site\n---\n\nHello.\n",
    )
    .expect("write index.md");

    // `[channels.email]` enabled, but no `api_key`, no `[deploy] site_id`.
    // This is precisely the pre-state the policy bug flagged.
    fs::create_dir_all(project.join(".moss")).expect("create .moss dir");
    fs::write(
        project.join(".moss/config.toml"),
        "[channels.email]\nenabled = true\n",
    )
    .expect("write config.toml");

    let output = moss_command(&binary)
        .args(["build", project.to_str().unwrap(), "--no-plugins"])
        .output()
        .expect("failed to spawn moss build");

    // Build MUST succeed — the policy bug fix is "warn, don't fail".
    assert!(
        output.status.success(),
        "build failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    // The site must actually be generated, and the footer must carry the
    // pending subscribe form — faithful preview before first publish means
    // the form is baked into the static HTML, not dropped with a warning.
    let index_html = fs::read_to_string(MossPaths::new(&project).staging_dir().join("index.html"))
        .expect("built site must contain index.html");
    // Boundary-safe tail slice for the failure message — a byte offset 2000
    // from the end can land mid-UTF-8-sequence and panic the panic.
    let mut tail_start = index_html.len().saturating_sub(2000);
    while !index_html.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    assert!(
        index_html.contains("data-moss-pending=\"true\"")
            && index_html.contains("class=\"moss-subscribe-form\""),
        "pending subscribe form must be baked into the built footer: ...{}",
        &index_html[tail_start..]
    );

    // The stylesheet the page links must carry the rule that hides a pending
    // form from readers on published pages (body without data-moss-preview).
    // That rule is the whole defense, so follow the href: it proves the URL the
    // page publishes resolves to bytes that carry it.
    let href = index_html
        .find("/_moss/style.")
        .map(|i| {
            let rest = &index_html[i..];
            &rest[..rest.find('"').expect("href is quoted")]
        })
        .expect("built page must link the site stylesheet");
    let site_css = fs::read_to_string(MossPaths::new(&project).staging_dir().join(href.trim_start_matches('/')))
        .unwrap_or_else(|e| panic!("page links {href} but the file is unreadable: {e}"));
    assert!(
        site_css.contains("body:not([data-moss-preview]) [data-moss-pending]"),
        "the linked site stylesheet must carry the pending-form defense rule"
    );
}
