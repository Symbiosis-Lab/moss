use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn moss_agents_init_creates_agents_md() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join(".moss")).expect("create .moss");

    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe)
        .current_dir(dir.path())
        .args(["agents", "init"])
        .output()
        .expect("run moss");

    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let agents_md = dir.path().join(".moss").join("AGENTS.md");
    assert!(agents_md.exists());
    let content = fs::read_to_string(&agents_md).expect("read");
    assert!(content.contains("managed by moss"));
    assert!(content.contains("your-notes"));
    // The managed block POINTS at moss's own guidance; it must never restate
    // it. `.moss/agents/SKILL.md` and `moss describe` are regenerated from the
    // running binary, so a copy frozen here would go stale on the next release
    // — which is exactly what happened to the "Decision order" section this
    // replaced.
    assert!(content.contains(".moss/agents/SKILL.md"));
    assert!(content.contains("moss describe --json"));
}

#[test]
fn moss_agents_init_preserves_user_notes_on_second_run() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join(".moss")).expect("create .moss");

    let exe = env!("CARGO_BIN_EXE_moss");
    Command::new(exe).current_dir(dir.path()).args(["agents", "init"]).output().expect("first");

    let agents_md = dir.path().join(".moss").join("AGENTS.md");
    let original = fs::read_to_string(&agents_md).expect("read");
    // Append inside the your-notes block rather than substituting a phrase from
    // it: the marker is the contract, the placeholder prose is not, and a test
    // anchored on the prose fails the next time the copy is edited.
    let edited = original.replace(
        "<!-- end your-notes -->",
        "This site is about CATS. The author loves cats.\n<!-- end your-notes -->",
    );
    assert_ne!(edited, original, "your-notes end marker must be present");
    fs::write(&agents_md, &edited).expect("write edited");

    Command::new(exe).current_dir(dir.path()).args(["agents", "init"]).output().expect("second");

    let after = fs::read_to_string(&agents_md).expect("read");
    assert!(after.contains("This site is about CATS"), "user notes must be preserved");
}

#[test]
fn moss_agents_init_fails_outside_moss_project() {
    let dir = tempdir().expect("tempdir");
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe).current_dir(dir.path()).args(["agents", "init"]).output().expect("run");
    assert!(!output.status.success());
}

#[test]
fn moss_agents_init_refuses_to_clobber_when_markers_missing() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join(".moss")).expect("create .moss");

    let agents_md = dir.path().join(".moss").join("AGENTS.md");
    fs::write(&agents_md, "# I deleted the markers and put important content here\n").expect("write");

    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe).current_dir(dir.path()).args(["agents", "init"]).output().expect("run");

    assert!(!output.status.success(), "init must fail when markers are missing");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("markers"), "stderr must mention markers: {}", stderr);

    let after = fs::read_to_string(&agents_md).expect("read");
    assert!(after.contains("I deleted the markers"), "user content must be preserved");
}
