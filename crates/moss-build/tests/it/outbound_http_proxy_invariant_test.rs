//! Every outbound ureq request goes through `system::proxy`: a bare
//! `ureq::get`/`ureq::post` uses ureq's default agent, which connects directly
//! and times out behind a proxy the browser uses, and a hand-built
//! `ureq::Proxy` is a second copy of the owner's parsing and fallback.

use std::fs;
use std::path::{Path, PathBuf};

use crate::rust_scan::{cfg_test_lines, walk_rust_files};
use crate::scanned_roots_nonempty::scanned_roots_nonempty;

const SOURCE_ROOTS: &[&str] = &["src"];

/// The owner. Anywhere else a bare request needs `// allow:ureq-bare <reason>`
/// on the line above it.
const EXEMPT: &[&str] = &["src/system/proxy.rs"];

const BARE: &[&str] = &["ureq::get(", "ureq::post(", "ureq::put(", "ureq::delete(", "ureq::head(", "ureq::request(", "ureq::Proxy::new", "ureq::agent(", "ureq::Agent::", "ureq::AgentBuilder::"];

#[test]
fn outbound_requests_go_through_the_proxy_owner() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut scanned = 0;
    let mut found = Vec::new();
    for root in SOURCE_ROOTS {
        walk_rust_files(&crate_root.join(root), &mut |path: &Path| {
            let rel = path.strip_prefix(&crate_root).unwrap().to_string_lossy().replace('\\', "/");
            if rel.ends_with("_tests.rs") || EXEMPT.contains(&rel.as_str()) {
                return;
            }
            scanned += 1;
            let text = fs::read_to_string(path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            let in_test = cfg_test_lines(&lines);
            for (i, line) in lines.iter().enumerate() {
                let allowed = i > 0 && lines[i - 1].contains("allow:ureq-bare");
                if !in_test[i] && !allowed && !line.trim_start().starts_with("//") && BARE.iter().any(|p| line.contains(p)) {
                    found.push(format!("{rel}:{}: {}", i + 1, line.trim()));
                }
            }
        });
    }
    scanned_roots_nonempty(&crate_root, SOURCE_ROOTS, scanned);
    assert!(
        found.is_empty(),
        "build the request with system::proxy::get or system::proxy::builder instead:\n{}",
        found.join("\n")
    );
}
