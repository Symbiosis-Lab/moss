use super::*;
use crate::build::ship::next_promotion_epoch;

/// A vault under target/test-tmp with `generations/<gen>/<page>/index.html`
/// for every `(gen, page)`, and staging created empty.
fn vault(gens: &[(&str, &str)]) -> (tempfile::TempDir, MossPaths) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::TempDir::new_in(&base).unwrap();
    let mp = MossPaths::new(tmp.path());
    for (gen, page) in gens {
        let dir = mp.generation_dir(gen).join(page);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), format!("<html>{gen} {page}</html>")).unwrap();
        mp.finish_test_generation(gen);
    }
    std::fs::create_dir_all(mp.staging_dir()).unwrap();
    (tmp, mp)
}

fn stage_page(mp: &MossPaths, page: &str) {
    let dir = mp.staging_dir().join(page);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), format!("<html>staged {page}</html>")).unwrap();
}

async fn serve(cell: &ServedCell, port: u16) -> (u16, Option<u16>, tokio::sync::oneshot::Sender<()>) {
    crate::ops::serve::start_server(crate::ops::serve::ServeConfig::new(cell.clone(), port))
        .await
        .expect("server starts")
}

fn status(port: u16, path: &str) -> u16 {
    let url = format!("http://localhost:{port}/{path}");
    match ureq::get(&url).timeout(std::time::Duration::from_secs(5)).call() {
        Ok(r) => r.status(),
        Err(ureq::Error::Status(code, _)) => code,
        Err(e) => panic!("transport error fetching {path}: {e}"),
    }
}

fn empty_cell() -> ServedCell {
    Served::test_cell(PathBuf::new())
}

#[test]
fn incomplete_rebuild_uses_immutable_current_then_ready_stage() {
    let (_tmp, mp) = vault(&[("complete", "article")]);
    mp.set_current_ptr("complete").unwrap();
    stage_page(&mp, "article");
    let cell = empty_cell();
    let _record = adopt_server(&mp, &cell);
    show_render(&mp, true);
    assert_eq!(read(&cell).dir, mp.staging_dir());
    assert!(park_for_rebuild(&mp, false, Default::default()).is_none());

    protect_current_before_rebuild(&mp);
    std::fs::write(mp.staging_dir().join("article/index.html"), "<html>partial</html>").unwrap();
    assert_eq!(read(&cell).dir, mp.current_ptr());
    assert_eq!(std::fs::read_to_string(read(&cell).dir.join("article/index.html")).unwrap(), "<html>complete article</html>");

    // Admitting another folder must not evict this active build's record.
    let unrelated = tempfile::tempdir().unwrap();
    let _ = lock_for(&MossPaths::new(unrelated.path()));
    show_render(&mp, true);
    assert_eq!(read(&cell).dir, mp.staging_dir());
}

#[test]
fn late_ready_render_is_revealed_once_and_stale_tails_cannot_switch_stage() {
    let (_tmp, mp) = vault(&[]);
    let cell = empty_cell();
    let _record = adopt_server(&mp, &cell);
    let first = show_render(&mp, false).0;
    let unrelated = tempfile::tempdir().unwrap();
    let _ = lock_for(&MossPaths::new(unrelated.path()));
    assert!(first.reveal_if_latest());
    assert_eq!(read(&cell).dir, mp.staging_dir());
    assert!(!first.reveal_if_latest(), "the same tail must not reannounce its render");

    let newer = show_render(&mp, false).0;
    assert!(!first.reveal_if_latest(), "an older tail must not reveal staging over a newer render");
    assert!(newer.reveal_if_latest());
}

/// An older render's tail must not replace the baseline of a newer render the
/// preview shows; a newer render that was withheld leaves this one on screen.
#[test]
fn only_the_shown_render_runs_while_shown() {
    let (_tmp, mp) = vault(&[]);
    let older = show_render(&mp, true).0;
    let withheld = show_render(&mp, false).0;
    let ran = |render: &Render| { let mut ran = false; render.while_shown(|| ran = true); ran };
    assert!(ran(&older), "a withheld newer render took the screen from the shown one");
    assert!(!ran(&withheld), "a withheld render was treated as shown");

    let newer = show_render(&mp, true).0;
    assert!(!ran(&older), "an older tail ran over a newer shown render");
    assert!(ran(&newer));
}

#[test]
fn late_ready_tail_cannot_repoint_shared_cell_after_another_folder_adopts_it() {
    let (_tmp_a, mp_a) = vault(&[]);
    let (_tmp_b, mp_b) = vault(&[]);
    let _record_a = lock_for(&mp_a);
    let _record_b = lock_for(&mp_b);
    let cell = empty_cell();

    let _ = adopt_server(&mp_a, &cell);
    let render_a = show_render(&mp_a, false).0;
    assert_eq!(read(&cell).dir, mp_a.initial_serve_dir());

    let _ = adopt_server(&mp_b, &cell);
    let served_b = read(&cell).dir;
    assert!(served_b.starts_with(&mp_b.build_dir()));
    assert!(!render_a.reveal_if_latest());
    assert_eq!(read(&cell).dir, served_b, "a stale folder tail must leave the new folder's shared cell untouched");
}

/// A withheld render leaves the preview where the park put it, and the next
/// build may not sweep while the withheld build's workers still write staging.
///
/// Render 1 is shown and promoted; build 2 parks on `current` and renders a
/// page only it has, but could not read its sources. Showing it anyway would
/// flip the outcome. Build 3 then starts while build 2's background workers are
/// still running, and a sweep then would unlink what they are writing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_withheld_render_is_never_shown_and_its_workers_block_the_next_sweep() {
    let (_tmp, mp) = vault(&[("g1", "in-g1")]);
    let cell = empty_cell();
    let _record = adopt_server(&mp, &cell);
    let r1 = show_render(&mp, true).0;
    assert!(promote(&mp, next_promotion_epoch(), Some(&r1), "g1", true).unwrap());

    let build2 = cache_write_lease(&mp);
    assert!(park_for_rebuild(&mp, true, Default::default()).is_some(), "render 1 is on current, so build 2 may sweep");
    assert_eq!(read(&cell).dir, mp.current_ptr());
    stage_page(&mp, "only-in-render-2");
    let (_, announced) = show_render(&mp, false);

    assert_eq!(read(&cell).dir, mp.current_ptr(), "a withheld render must not be shown");
    assert_eq!(snapshot(&mp).0, Some(r1.seq()));
    assert_eq!(announced, Some(mp.current_ptr()), "and the served tree announced is current");
    let (port, _, stop) = serve(&cell, 63100).await;
    assert_eq!(status(port, "only-in-render-2/"), 404);
    assert_eq!(status(port, "in-g1/"), 200);
    let _ = stop.send(());

    let build3 = cache_write_lease(&mp);
    assert!(park_for_rebuild(&mp, true, Default::default()).is_none(), "build 2's workers are still writing staging");
    assert_eq!(read(&cell).dir, mp.current_ptr());
    drop(build2);
    assert!(park_for_rebuild(&mp, true, Default::default()).is_some(), "and once they have joined, build 3 may sweep");
    drop(build3);
}

/// Render numbers are compared only when this process minted both.
///
/// (a) A cold start adopts `current`, and a park there permits without moving.
/// (b) A cell already on staging when this record was made — a dead process's
///     staging, a `current` repaired after adoption — shows a render nobody
///     here numbered, so the park must neither permit nor move: `current` may
///     be older than what is on screen.
/// (c) 404c's double cold start: a second adoption a second after the first
///     render leaves the cell on that render, and the second build, finding
///     nothing promoted yet, does not park.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn render_numbers_from_before_this_record_are_never_compared() {
    // (a)
    let (_tmp, mp) = vault(&[("g1", "old")]);
    mp.set_current_ptr("g1").unwrap();
    stage_page(&mp, "fresh");
    let cell = empty_cell();
    let _record = adopt_server(&mp, &cell);
    assert_eq!(read(&cell).dir, mp.current_ptr());
    assert_eq!(snapshot(&mp).0, None);
    assert!(park_for_rebuild(&mp, false, Default::default()).is_some());
    assert_eq!(read(&cell).dir, mp.current_ptr());

    // (b)
    let (_tmp_b, mp_b) = vault(&[("g1", "old")]);
    mp_b.set_current_ptr("g1").unwrap();
    stage_page(&mp_b, "fresh");
    let cell_b: ServedCell = crate::moss_paths::Served::test_cell(mp_b.staging_dir());
    let _record_b = adopt_server(&mp_b, &cell_b);
    assert!(park_for_rebuild(&mp_b, false, Default::default()).is_none(), "an unnumbered render on staging is no licence");
    assert_eq!(read(&cell_b).dir, mp_b.staging_dir());
    let (port, _, stop) = serve(&cell_b, 63200).await;
    assert_eq!(status(port, "fresh/"), 200);
    let _ = stop.send(());

    // (c)
    let (_tmp_c, mp_c) = vault(&[("g1", "old")]);
    mp_c.set_current_ptr("g1").unwrap();
    let cell_c = empty_cell();
    let _record_c = adopt_server(&mp_c, &cell_c);
    show_render(&mp_c, true);
    let _ = adopt_server(&mp_c, &cell_c);
    assert_eq!(read(&cell_c).dir, mp_c.staging_dir(), "the second build must not pull the preview off render 1");
    assert!(park_for_rebuild(&mp_c, false, Default::default()).is_none());
    assert_eq!(read(&cell_c).dir, mp_c.staging_dir());
}

/// Another folder's first lookup between a build's adoption and its render
/// must not take the cell from the record the render points.
#[test]
fn the_adopted_record_keeps_the_cell_through_a_folder_switch() {
    let (_tmp, mp) = vault(&[("g1", "old")]);
    mp.set_current_ptr("g1").unwrap();
    let cell = empty_cell();
    let _record = adopt_server(&mp, &cell);
    assert_eq!(read(&cell).dir, mp.current_ptr());

    let unrelated = tempfile::tempdir().unwrap();
    let _ = lock_for(&MossPaths::new(unrelated.path()));
    let _permit = park_for_rebuild(&mp, false, Default::default());
    show_render(&mp, true);
    assert_eq!(read(&cell).dir, mp.staging_dir(), "the preview shows this render");
}

/// A record something still holds survives a folder switch; an idle one is
/// dropped, and the folder comes back with nothing to compare.
#[test]
fn a_folder_switch_evicts_only_idle_records() {
    let (_a_tmp, a) = vault(&[]);
    let (_b_tmp, b) = vault(&[]);
    let (_c_tmp, c) = vault(&[]);

    let lease = cache_write_lease(&a);
    let first = show_render(&a, false).0.seq();
    lock_for(&b);
    let second = show_render(&a, false).0.seq();
    assert_eq!(second, first + 1, "a leased record must survive a switch to another folder");
    assert_eq!(snapshot(&a).2, 1);

    drop(lease);
    lock_for(&c);
    assert_eq!(show_render(&a, false).0.seq(), 1, "an idle record is evicted, so the folder starts over");
    assert_eq!(snapshot(&a), (None, None, 0));
}

/// A seal stuck in `await_completion` holds its lease for as long as it is
/// stuck (925 s in one field log). Nothing a later build does may wait on it.
#[test]
fn a_stuck_seal_blocks_no_later_build() {
    let (_tmp, mp) = vault(&[]);
    let _record = lock_for(&mp);
    let stuck = cache_write_lease(&mp);
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let root = mp.project_root().to_path_buf();
    std::thread::spawn(move || {
        let mp = MossPaths::new(&root);
        let lease = cache_write_lease(&mp);
        let permit = park_for_rebuild(&mp, true, Default::default());
        let _ = done_tx.send(permit.is_none());
        drop(lease);
    });
    let refused = done_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .expect("a lease and a park must return while another build's lease is open");
    assert!(refused, "and the park must refuse a sweep");
    drop(stuck);
}

/// A running cache GC is the one thing a lease waits for, and only for the
/// length of the walk: a writer that started mid-sweep would store blobs the
/// sweep has already judged unreferenced.
#[test]
fn a_lease_waits_out_a_running_cache_gc_and_only_that() {
    let (_tmp, mp) = vault(&[]);
    let _record = lock_for(&mp);
    let token = try_begin_cache_gc(&mp).expect("nothing is writing");
    assert!(try_begin_cache_gc(&mp).is_err(), "one sweep at a time");
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let root = mp.project_root().to_path_buf();
    std::thread::spawn(move || {
        let lease = cache_write_lease(&MossPaths::new(&root));
        let _ = done_tx.send(());
        drop(lease);
    });
    assert!(
        done_rx.recv_timeout(std::time::Duration::from_millis(200)).is_err(),
        "a lease must not start while a sweep is walking the store"
    );
    drop(token);
    done_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .expect("and must start as soon as the sweep ends");
}

/// Seal tails finish in worker-completion order, so build N's can land after
/// build N+1's. The epoch refuses it, a retried tail is refused the same way,
/// and one folder's epochs never refuse another's.
#[test]
fn promotion_refuses_older_and_repeated_epochs_per_folder() {
    let (_tmp, mp) = vault(&[("genN", "a"), ("genN1", "a")]);
    let _record = lock_for(&mp);
    let epoch_n = next_promotion_epoch();
    let epoch_n1 = next_promotion_epoch();

    assert!(promote(&mp, epoch_n1, None, "genN1", true).unwrap());
    assert!(!promote(&mp, epoch_n, None, "genN", true).unwrap(), "a tail from an older build must not promote");
    assert!(!promote(&mp, epoch_n1, None, "genN1", true).unwrap(), "nor a repeat of the epoch on current");
    assert_eq!(mp.current_generation_id().unwrap(), "genN1");

    let (_other_tmp, other) = vault(&[("g", "a")]);
    let _other_record = lock_for(&other);
    assert!(promote(&other, epoch_n, None, "g", true).unwrap(), "another folder's newer epoch refuses nothing here");
}

#[test]
fn only_a_generation_neither_copied_nor_already_served_skips_the_repoint() {
    assert!(!repoint_needed(false, || true));
    assert!(repoint_needed(false, || false));
    assert!(repoint_needed(true, || true), "a re-copy must reach Windows' copied `current`");
    assert!(repoint_needed(true, || false));
}

/// Folders built before `current` became a relative link still carry an
/// absolute one. Re-promoting what they already serve must not see a mismatch
/// and rewrite the pointer on every build.
#[cfg(unix)]
#[test]
fn serves_accepts_the_relative_link_and_the_absolute_one_older_folders_carry() {
    let (_tmp, mp) = vault(&[("g1", "a"), ("g2", "a")]);
    mp.set_current_ptr("g1").unwrap();
    assert!(serves(&mp, "g1"), "the relative link the build writes now");
    assert!(!serves(&mp, "g2"), "the marker names g1, so g2 is not served");

    // What an older moss left: an absolute link to the same generation.
    std::fs::remove_file(mp.current_ptr()).unwrap();
    std::os::unix::fs::symlink(mp.generation_dir("g1"), mp.current_ptr()).unwrap();
    assert!(serves(&mp, "g1"), "an old absolute link to the generation still counts");

    // A link to a different generation is not served, in either form.
    std::fs::remove_file(mp.current_ptr()).unwrap();
    std::os::unix::fs::symlink("generations/g2", mp.current_ptr()).unwrap();
    assert!(!serves(&mp, "g1"), "marker says g1 but the link says g2");
}

#[test]
fn without_a_permit_only_a_page_whose_source_is_gone_from_disk_is_licensed() {
    let (tmp, _) = vault(&[]);
    let root = tmp.path();
    std::fs::write(root.join("kept.md"), "# Kept").unwrap();
    // What an evicted file leaves on a system that keeps a stub beside it.
    std::fs::write(root.join(".cloud.md.icloud"), "").unwrap();
    // A folder that cannot be searched; root can still search it and finds the file.
    std::fs::create_dir(root.join("locked")).unwrap();
    std::fs::write(root.join("locked/page.md"), "# Page").unwrap();
    let lock = |mode| {
        #[cfg(unix)]
        std::fs::set_permissions(root.join("locked"), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
    };
    lock(0o000);
    let stale = || {
        vec![
            ("gone/index.html".to_string(), Some("gone.md".to_string())),
            ("kept/index.html".to_string(), Some("kept.md".to_string())),
            ("locked/page/index.html".to_string(), Some("locked/page.md".to_string())),
            ("cloud/index.html".to_string(), Some("cloud.md".to_string())),
            ("tags/index.html".to_string(), None),
        ]
    };
    let licensed = |permit: Option<&SweepPermit>, shown| StaleHtml::licence(permit, shown, root, stale()).keys().to_vec();

    let (shown, held, permitted) = (licensed(None, true), licensed(None, false), licensed(Some(&permit_for_test()), false));
    lock(0o755);

    let gone_only = if cfg!(target_os = "macos") { vec!["gone/index.html"] } else { vec!["gone/index.html", "cloud/index.html"] };
    assert_eq!(shown, gone_only, "a present, offline or sourceless page keeps its HTML");
    assert_eq!(held, Vec::<String>::new(), "a render that will not be shown removes nothing");
    assert_eq!(permitted.len(), 5, "a permit licenses every stale key");
}

#[test]
fn a_render_check_outlives_another_folders_first_lookup() {
    let (_tmp, mp) = vault(&[]);
    let (render, _) = show_render(&mp, false);
    let unrelated = tempfile::tempdir().unwrap();
    let _ = lock_for(&MossPaths::new(unrelated.path()));
    assert!(render.is_latest(), "no other render was admitted, whatever other folders did");
    show_render(&mp, false);
    assert!(!render.is_latest(), "a newer render supersedes it");
}

#[test]
fn a_build_keeps_a_cell_on_its_own_folder_and_takes_one_from_another() {
    let (_tmp_a, mp_a) = vault(&[("g1", "a")]);
    mp_a.set_current_ptr("g1").unwrap();
    let (_tmp_b, mp_b) = vault(&[("g1", "b")]);
    mp_b.set_current_ptr("g1").unwrap();
    let cell = Served::of(&mp_a, mp_a.staging_dir()).into_cell();
    let _a = adopt_server(&mp_a, &cell);
    assert_eq!(read(&cell), Served::of(&mp_a, mp_a.staging_dir()), "its own folder's cell is left where it is");
    let _b = adopt_server(&mp_b, &cell);
    assert_eq!(read(&cell), Served::of(&mp_b, mp_b.current_ptr()), "another folder's cell is pointed here");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_the_matching_visible_route_recovers_after_a_late_reveal() {
    use crate::build::watch::changed_after_show;
    let (_tmp, mp) = vault(&[("old", "article")]);
    mp.set_current_ptr("old").unwrap();
    stage_page(&mp, "article");
    let cell = empty_cell();
    let _record = adopt_server(&mp, &cell);
    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.insert("article/index.html".into(), "100644:unchanged".into());
    let (port, _, stop) = serve(&cell, 63513).await;
    let route = "/article/";
    show_render(&mp, true);
    protect_current_before_rebuild(&mp);
    assert_eq!(status(port, "article/?__moss_shell=1"), 200);
    let superseded = show_render(&mp, false).0;
    let ready = show_render(&mp, false).0;
    assert!(!superseded.reveal_if_latest());
    assert_eq!(superseded.restored_output(route, &hashes), None);
    assert_eq!(ready.restored_output(route, &hashes), None);
    assert!(ready.reveal_if_latest());
    let repairs = ready.restored_output(route, &hashes).into_iter().collect();
    assert_eq!(changed_after_show(&hashes, &hashes, |_| true, repairs), ["article/index.html"]);
    assert_eq!(ready.restored_output(route, &hashes), None);

    protect_current_before_rebuild(&mp);
    assert_eq!(status(port, "article/?__moss_shell=1"), 200);
    let other_page = show_render(&mp, true).0;
    assert_eq!(other_page.restored_output("/other/", &hashes), None);
    assert_eq!(other_page.restored_output(route, &hashes), None);

    protect_current_before_rebuild(&mp);
    assert_eq!(status(port, "article/?__moss_shell=1"), 200);
    let _ = stop.send(());
    let late = show_render(&mp, false).0;
    let (_other, next) = vault(&[]);
    let _next = adopt_server(&next, &cell);
    protect_current_before_rebuild(&mp);
    assert!(!late.reveal_if_latest());
    assert_eq!(read(&cell).folder, Served::folder_of(&next));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_frame_read_during_repeated_fallbacks_means_no_extra_paint() {
    let (_tmp, mp) = vault(&[("old", "article")]);
    mp.set_current_ptr("old").unwrap();
    let cell = empty_cell();
    let _record = adopt_server(&mp, &cell);
    let (port, _, stop) = serve(&cell, 63511).await;
    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.insert("article/index.html".into(), "100644:updated".into());
    stage_page(&mp, "article");
    show_render(&mp, true);
    for pass in 0..4 {
        protect_current_before_rebuild(&mp);
        if pass == 3 {
            assert_eq!(status(port, "article/"), 200);
            assert_eq!(status(port, "missing/?__moss_shell=1"), 404);
            assert_eq!(ureq::head(&format!("http://localhost:{port}/article/?__moss_shell=1")).call().unwrap().status(), 200);
            assert_eq!(ureq::AgentBuilder::new().redirects(0).build().get(&format!("http://localhost:{port}/article?__moss_shell=1")).call().unwrap().status(), 307);
        }
        let next = show_render(&mp, true).0;
        assert_eq!(next.restored_output("/article/", &hashes), None);
    }
    let _ = stop.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cold_frame_read_before_adoption_refreshes_only_different_html() {
    use crate::build::assets::paths::compute_binary_hash;
    let (_tmp, mp) = vault(&[("old", "article")]);
    mp.set_current_ptr("old").unwrap();
    let cell = Served::of(&mp, mp.current_ptr()).into_cell();
    let mut config = crate::ops::serve::ServeConfig::new(cell.clone(), 63512);
    config.asset_registry = Some(Arc::new(crate::types::assets::AssetRegistry::new()));
    let (port, _, stop) = crate::ops::serve::start_server(config).await.unwrap();
    let key = "article/index.html";
    let original = r#"<html><body><img style="background-image:url(data:image/png;base64,YQ==)">before</body></html>"#;
    std::fs::write(mp.generation_dir("old").join(key), original).unwrap();
    let get = || ureq::get(&format!("http://localhost:{port}/article/?__moss_shell=1")).call().unwrap().into_string().unwrap();
    let html = get();
    assert!(html.contains("before") && !html.contains("YQ=="));
    let _record = adopt_server(&mp, &cell);
    stage_page(&mp, "article");
    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.insert(key.to_owned(), "100644:updated".into());
    assert_eq!(show_render(&mp, true).0.restored_output("/article/", &hashes).as_deref(), Some(key));
    protect_current_before_rebuild(&mp);
    get();
    hashes.insert(key.to_owned(), crate::types::content::file_entry(&compute_binary_hash(original.as_bytes())));
    assert_eq!(show_render(&mp, true).0.restored_output("/article/", &hashes), None);
    let _ = stop.send(());
}
