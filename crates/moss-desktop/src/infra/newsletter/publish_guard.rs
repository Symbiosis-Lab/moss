//! Publish-before-send guards: the email points at files hosted on the site,
//! and those files only exist online once the site has been published. Sending
//! first puts broken images in inboxes for good, because mail proxies cache the
//! miss.

use moss_build::moss_paths::MossPaths;

/// The generation the last deploy published, when it is still on disk.
///
/// What the published site serves is exactly this tree, so "is the file
/// online" is a local file check against it. A generation that has since
/// been GC'd reads as absent, which fails closed.
fn deployed_generation_dir(project_path: &str) -> Option<std::path::PathBuf> {
    crate::domain::config::get_domain_config(project_path)
        .ok()
        .and_then(|c| c.last_deployed_generation_id)
        .map(|g| MossPaths::from_project_str(project_path).generation_dir(&g))
        .filter(|d| d.is_dir())
}

/// Send guard for the post itself: the email links to its page, so the last
/// publish must serve it. Refuses a page that publish held back or did not
/// have; when nothing says what it published, the send goes on, as
/// [`verify_images_published`] does.
pub(crate) fn verify_page_published(project_path: &str, source_path: &str) -> Result<(), String> {
    use moss_build::build::manifest::{last_publish_state, PublishState};
    let folder = std::path::Path::new(project_path);
    let state = last_publish_state(folder, source_path);
    if matches!(state, PublishState::Served | PublishState::Unknown) {
        return Ok(());
    }
    log::warn!(target: "email", "publish-before-send: the last publish does not serve {source_path} ({state:?})");
    // The publish says only that the page is not served. Why is the file's to
    // say, and it may have changed since.
    use crate::build::cloud_readiness::{read_to_string_with_materialize_wait, INTERACTIVE_DEADLINE};
    let says_draft = read_to_string_with_materialize_wait(&folder.join(source_path), INTERACTIVE_DEADLINE).is_ok_and(|text| super::says_draft(&text));
    let fix = if says_draft { "Remove `draft: true` and publish the site" } else { "Publish the site" };
    Err(format!("The published site does not show this post. {fix}, then send the email."))
}

/// Send guard for the article's own images, the same shape as
/// [`verify_hosted_pictures_published`] with one difference: it only refuses on
/// evidence.
///
/// `unresolved` are image references that name no file in the vault; they are
/// refused first, because publishing cannot fix a misspelled name.
/// `image_paths` are the site files the email points images at
/// (`ArticleVault::image_paths`). Each must exist (non-empty) in the
/// generation the last deploy recorded: an image added since then 404s in
/// every inbox, and Gmail's proxy caches the miss. When no deployed
/// generation is recorded (a publish that did not record one, or a hosting
/// target that does not), there is nothing to check against, so the send
/// proceeds with a warning. Images on other hosts never reach either list.
pub(crate) fn verify_images_published(
    project_path: &str,
    image_paths: &[String],
    unresolved: &[String],
) -> Result<(), String> {
    if let Some(first) = unresolved.first() {
        return Err(format!("Image '{first}' isn't in your site folder; check its name."));
    }
    if image_paths.is_empty() {
        return Ok(());
    }
    let tracked = crate::domain::config::get_domain_config(project_path)
        .ok()
        .and_then(|c| c.last_deployed_generation_id);
    let Some(id) = tracked else {
        log::warn!(target: "email", "publish-before-send: no deployed generation recorded; not checking {} image(s)", image_paths.len());
        return Ok(());
    };
    let gen_dir = MossPaths::from_project_str(project_path).generation_dir(&id);
    let missing: Vec<&String> = image_paths
        .iter()
        .filter(|p| !std::fs::metadata(gen_dir.join(p.as_str())).map(|m| m.len() > 0).unwrap_or(false))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    log::warn!(target: "email", "publish-before-send: images not in the deployed generation: {missing:?}");
    Err(format!(
        "This email shows images the published site does not have yet ({}). \
         Publish the site first, then send the email.",
        missing.iter().take(3).map(|p| p.as_str()).collect::<Vec<_>>().join(", "),
    ))
}

/// Publish-before-send guard.
///
/// Typeset-eligible math and drawn diagrams in the email body are delivered
/// as `<img>` elements pointing at `site_url/_moss/math/<hash>.png` and
/// `site_url/_moss/diagrams/<hash>.png` — bytes that only exist online once
/// the site has been published. Sending first would put broken
/// equation images in inboxes *forever*: Gmail's image proxy caches the 404.
///
/// The check is local and exact: every referenced content hash must exist
/// (non-empty) inside the generation recorded by the last deploy
/// (`state.toml` → `last_deployed_generation_id`). A deployed generation
/// that has since been GC'd locally fails closed — republishing is cheap and
/// re-uploads the PNGs; a broken inbox cannot be fixed at all.
///
/// Bodies with neither (and math under `[site].math = false`) skip the check.
pub(crate) fn verify_hosted_pictures_published(
    project_path: &str,
    body_markdown: &str,
    math: bool,
) -> Result<(), String> {
    let math_hashes = if math { crate::build::emit::math_png::typeset_math_hashes(body_markdown) } else { Vec::new() };
    let pictures: Vec<String> = math_hashes
        .iter()
        .map(|h| format!("{}{h}.png", crate::build::served_path::MATH_PNG_PREFIX))
        .chain(
            crate::build::emit::diagram_png::diagram_png_hashes(body_markdown)
                .iter()
                .map(|h| format!("{}{h}.png", crate::build::served_path::DIAGRAM_PNG_PREFIX)),
        )
        .collect();
    if pictures.is_empty() {
        return Ok(());
    }

    const PUBLISH_FIRST: &str = "This email contains math or diagrams that are delivered as images \
         hosted on your site, and the published site does not include them yet. \
         Publish the site first, then send the email.";

    let Some(gen_dir) = deployed_generation_dir(project_path) else {
        return Err(PUBLISH_FIRST.to_string());
    };
    for picture in &pictures {
        let present = std::fs::metadata(gen_dir.join(picture)).map(|m| m.len() > 0).unwrap_or(false);
        if !present {
            log::warn!(target: "email", "publish-before-send: missing {picture} in {}", gen_dir.display());
            return Err(PUBLISH_FIRST.to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;


    /// Scaffold a project whose last deploy is recorded and whose deployed
    /// generation optionally contains the math PNG for `$E=mc^2$`.
    fn project_with_deployed_gen(with_png: bool) -> (tempfile::TempDir, String) {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path().to_path_buf();
        let moss = root.join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        // The pointer lives in the active target's record; site_id alone
        // selects moss hosting, so `moss:site-1` is the slot the flat view reads.
        std::fs::write(
            moss.join("state.toml"),
            "[deployment]\nsite_id = \"site-1\"\n\
             [deployment.targets.\"moss:site-1\"]\n\
             last_deployed_generation_id = \"gen-test\"\n",
        )
        .unwrap();
        let math_dir = MossPaths::new(&root).generation_dir("gen-test").join("_moss").join("math");
        std::fs::create_dir_all(&math_dir).unwrap();
        if with_png {
            let hash = crate::build::emit::math_png::content_hash("E=mc^2", false);
            std::fs::write(math_dir.join(format!("{hash}.png")), b"png bytes").unwrap();
        }
        (tmp, root.to_str().unwrap().to_string())
    }

    #[test]
    fn math_free_body_needs_no_publish() {
        // No .moss at all — a math-free body must not even consult deploy state.
        assert!(verify_hosted_pictures_published("/nonexistent", "plain prose", true).is_ok());
        // And [site].math = false skips the check even with `$…$` present.
        assert!(verify_hosted_pictures_published("/nonexistent", "price $5-$10", false).is_ok());
    }

    #[test]
    fn unpublished_math_refuses_with_a_publish_first_error() {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let p = tmp.path().to_str().unwrap();
        // No deploy record at all → fail closed, clearly.
        let err = verify_hosted_pictures_published(p, "Energy $E=mc^2$.", true).unwrap_err();
        assert!(
            err.contains("Publish the site first"),
            "error must steer to publishing: {err}"
        );
    }

    #[test]
    fn deployed_generation_with_the_png_passes() {
        let (_tmp, p) = project_with_deployed_gen(true);
        verify_hosted_pictures_published(&p, "Energy $E=mc^2$.", true)
            .expect("all referenced PNGs exist in the deployed generation");
    }

    /// Mutation witness for the per-hash existence check: the deploy record
    /// exists, the generation dir exists, but the referenced PNG does NOT.
    /// Weakening the guard to only check the deploy record (or the dir)
    /// turns this red-path green — this test pins the byte-level check.
    #[test]
    fn deployed_generation_missing_the_png_refuses() {
        let (_tmp, p) = project_with_deployed_gen(false);
        let err = verify_hosted_pictures_published(&p, "Energy $E=mc^2$.", true).unwrap_err();
        assert!(err.contains("Publish the site first"), "got: {err}");
    }

    #[test]
    fn a_diagram_needs_its_picture_published() {
        const BODY: &str = "```mermaid\nflowchart LR\n  A --> B\n```\n";
        let (tmp, p) = project_with_deployed_gen(false);
        let err = verify_hosted_pictures_published(&p, BODY, true).unwrap_err();
        assert!(err.contains("Publish the site first"), "got: {err}");

        let hash = &crate::build::emit::diagram_png::diagram_png_hashes(BODY)[0];
        let png = MossPaths::new(tmp.path()).generation_dir("gen-test").join("_moss/diagrams").join(format!("{hash}.png"));
        std::fs::create_dir_all(png.parent().unwrap()).unwrap();
        std::fs::write(&png, b"png bytes").unwrap();
        verify_hosted_pictures_published(&p, BODY, true).expect("the published picture is enough");
        // A diagram that does not draw is sent as code and needs nothing.
        assert!(verify_hosted_pictures_published(&p, "```mermaid\nflowchart TD\n  A -->\n```\n", true).is_ok());
    }

    #[test]
    fn refused_math_references_no_png_and_needs_no_publish() {
        // CJK math ships as <code> source, not an <img> — no PNG to verify.
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let p = tmp.path().to_str().unwrap();
        assert!(verify_hosted_pictures_published(p, "一个$5，两个$10。", true).is_ok());
    }


    fn deployed_with(files: &[&str]) -> (tempfile::TempDir, String) {
        let (tmp, root) = project_with_deployed_gen(false);
        let gen_dir = MossPaths::new(tmp.path()).generation_dir("gen-test");
        for f in files {
            let p = gen_dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"bytes").unwrap();
        }
        (tmp, root)
    }

    fn paths(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn unpublished_image_refuses_with_a_publish_first_error() {
        let (_tmp, root) = deployed_with(&[]);
        let err = verify_images_published(&root, &paths(&["assets/photo.jpg"]), &[]).unwrap_err();
        assert!(err.contains("assets/photo.jpg") && err.contains("Publish the site first"), "{err}");
    }

    #[test]
    fn a_misspelled_image_is_refused_as_a_name_problem_before_any_publish_advice() {
        let (_tmp, root) = deployed_with(&[]);
        let err = verify_images_published(&root, &paths(&["assets/photo.jpg"]), &paths(&["gone.jpg"])).unwrap_err();
        assert_eq!(err, "Image 'gone.jpg' isn't in your site folder; check its name.");
    }

    /// No recorded deployed generation means there is nothing to check
    /// against, so images do not block the send (the math guard stays strict).
    #[test]
    fn images_are_not_refused_when_no_deployed_generation_is_tracked() {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path().to_str().unwrap();
        verify_images_published(root, &paths(&["assets/photo.jpg"]), &[]).unwrap();
    }

    #[test]
    fn published_images_pass_and_an_imageless_email_needs_no_deploy_state() {
        let (_tmp, root) = deployed_with(&["assets/photo.jpg"]);
        verify_images_published(&root, &paths(&["assets/photo.jpg"]), &[]).unwrap();
        verify_images_published("/nonexistent", &[], &[]).unwrap();
    }
    /// Hosting that takes any deploy whole at its open, under an id of its own
    /// as it gives one beside a draft, and knows nothing else.
    fn hosting() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let (mut request, mut chunk) = (Vec::new(), [0u8; 8192]);
                let whole = |request: &[u8]| {
                    let text = String::from_utf8_lossy(request).to_lowercase();
                    let Some(head) = request.windows(4).position(|w| w == b"\r\n\r\n") else { return false };
                    let length = text.split("content-length: ").nth(1).and_then(|l| l.split("\r\n").next()).map_or(0, |l| l.parse().unwrap());
                    request.len() >= head + 4 + length
                };
                while !whole(&request) {
                    match stream.read(&mut chunk) {
                        Ok(n) if n > 0 => request.extend_from_slice(&chunk[..n]),
                        _ => break,
                    }
                }
                let (status, body) = match request.starts_with(b"POST /api/sites/site-1/deploys ") {
                    true => (200, r#"{"deploy":"as-sent","state":"live","needed":[],"live_generation":"as-sent","files_updated":1,"files_removed":0}"#),
                    false => (404, r#"{"error":"Not found"}"#),
                };
                let _ = write!(stream, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        url
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_pictures_of_a_site_published_beside_a_draft_are_found() {
        use moss_build::deploy::{push::run_hosted_deploy, PushResult};
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".moss")).unwrap();
        for (name, text) in [
            (".moss/state.toml", "[deployment]\nsite_id = \"site-1\"\n"),
            ("index.md", "---\ntitle: Home\n---\n\n![A tide pool](pool.svg)\n"),
            ("wip.md", "---\ntitle: Wip\ndraft: true\n---\n\nNot yet.\n"),
            ("pool.svg", r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><path d="M0 0h9v9z"/></svg>"#),
        ] {
            std::fs::write(root.join(name), text).unwrap();
        }
        moss_build::identity::Identity::generate().unwrap().save(root).unwrap();

        let before = std::env::var("MOSS_SETA_URL").ok();
        std::env::set_var("MOSS_SETA_URL", hosting());
        let published = run_hosted_deploy(
            root,
            &moss_build::cli::host::cli_host_ports,
            moss_build::build::PluginMode::Skip,
            None,
            Default::default(),
            &moss_build::deploy::progress::silent(),
        )
        .await;
        match before {
            Some(url) => std::env::set_var("MOSS_SETA_URL", url),
            None => std::env::remove_var("MOSS_SETA_URL"),
        }

        assert!(matches!(&published, Ok(PushResult::Success { generation_id, .. }) if generation_id == "as-sent"), "{published:?}");
        verify_images_published(root.to_str().unwrap(), &paths(&["pool.svg"]), &[]).unwrap();
        verify_page_published(root.to_str().unwrap(), "index.md").unwrap();
        assert!(verify_page_published(root.to_str().unwrap(), "wip.md").is_err());
    }
}
