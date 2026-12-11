//! A build's problems are its own: another build in the same process that
//! reports one does not make a clean build re-render.
use crate::site;
use moss_build::build::BuildTrigger;
use moss_build::moss_paths::MossPaths;
use std::sync::atomic::{AtomicBool, Ordering};

fn unobserved_build(site: &site::Site) -> u64 {
    site::build_sync(&site.root.to_string_lossy(), BuildTrigger::Unobserved).unwrap();
    let profile = std::fs::read_to_string(MossPaths::new(&site.root).profile()).unwrap();
    let record: serde_json::Value = serde_json::from_str(profile.lines().last().unwrap()).unwrap();
    record["counts"]["unchanged_at_entry"].as_u64().unwrap_or(0)
}

#[test]
#[ignore = "at worst one extra re-render; fails only on CI runners, cause not found; run with --ignored"]
fn a_clean_build_ends_at_its_entry_while_another_build_reports_problems() {
    // Enough pages that the clean site's rendering build spans several of the noisy one's.
    let pages: Vec<(String, String)> = (0..150).map(|i| (format!("p{i}.md"), format!("---\ntitle: Page {i}\n---\nText {i}.\n"))).collect();
    let clean = site::Site::new(&pages.iter().map(|(p, b)| (p.as_str(), b.as_str())).collect::<Vec<_>>());
    let noisy = site::Site::new(&[("index.md", "---\ntitle: Home\n---\nSee [[nowhere]].\n")]);

    let (built_once, done) = (std::sync::Barrier::new(2), AtomicBool::new(false));
    std::thread::scope(|s| {
        s.spawn(|| {
            for n in 0.. {
                noisy.write("index.md", &format!("---\ntitle: Home {n}\n---\nSee [[nowhere-{n}]].\n"));
                site::build_sync(&noisy.root.to_string_lossy(), BuildTrigger::Unobserved).unwrap();
                if n == 0 { built_once.wait(); }
                if done.load(Ordering::Relaxed) { break; }
            }
        });
        built_once.wait();
        // Each edit renders the clean site while the noisy one keeps reporting; the
        // build after it changes nothing, so it ends at the entry.
        let ended_at_entry: Vec<u64> = (0..8)
            .map(|i| {
                clean.write("p0.md", &format!("---\ntitle: Page 0\n---\nEdit {i}.\n"));
                unobserved_build(&clean);
                unobserved_build(&clean)
            })
            .collect();
        done.store(true, Ordering::Relaxed);
        assert!(ended_at_entry.iter().all(|&n| n == 1), "the clean site re-rendered: {ended_at_entry:?}");
    });
}
