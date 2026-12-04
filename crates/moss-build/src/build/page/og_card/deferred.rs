//! Sharing cards settle after preview HTML is available.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::mpsc::Sender;
use super::queue::{CardQueue, Claim};
use super::CardInputs;
use crate::build::background::BuildError;
use crate::build::coordinator::EmitMessage;
use crate::build::manifest::HashBucket;
use crate::build::io_utils::output_present;
use crate::build::served_path::ServedPath;
use crate::system::folder_session::{DerivedWorkGate, Encoder};

/// Owned inputs for a card the build draws after the page that names it.
#[derive(Debug, Clone)]
pub struct CardRequest {
    /// The page that names the card; empty until [`on_page`](Self::on_page).
    pub(super) page: String,
    pub(super) served_path: ServedPath,
    title: String,
    site_name: String,
    bg_color: String,
    fg_color: String,
    accent_color: String,
    lang: crate::i18n::Language,
    vertical: bool,
    plate: Option<super::CardPlate>,
    theme: Option<std::sync::Arc<super::theme::CardTheme>>,
}

impl CardRequest {
    pub(super) fn on_page(mut self, page: &ServedPath) -> Self {
        self.page = page.as_str().to_string();
        self
    }

    pub(super) fn new(inputs: &CardInputs, served_path: ServedPath) -> Self {
        Self {
            page: String::new(),
            served_path,
            title: inputs.title.into(),
            site_name: inputs.site_name.into(),
            bg_color: inputs.bg_color.into(),
            fg_color: inputs.fg_color.into(),
            accent_color: inputs.accent_color.into(),
            lang: inputs.lang,
            vertical: inputs.vertical,
            plate: inputs.plate.cloned(),
            theme: inputs.theme.clone(),
        }
    }

    fn inputs(&self) -> CardInputs<'_> {
        CardInputs {
            title: &self.title, site_name: &self.site_name,
            bg_color: &self.bg_color, fg_color: &self.fg_color,
            accent_color: &self.accent_color, lang: self.lang,
            vertical: self.vertical, plate: self.plate.as_ref(), theme: self.theme.clone(),
        }
    }
}

/// At most this many cards are drawn at once: each holds its pixels meanwhile,
/// so more would raise peak memory for little wall time.
const WORKERS: usize = 4;

/// Draws a build's cards behind its preview, on a worker of the build.
pub(crate) struct CardJob {
    pub(crate) requests: Vec<CardRequest>,
    pub(crate) queue: Arc<CardQueue>,
    pub(crate) gate: DerivedWorkGate,
    pub(crate) output: PathBuf,
}

impl CardJob {
    /// Keeping the sender until every card is sent makes each promised sharing
    /// image part of the existing seal.
    pub(crate) fn run(self, tx: Sender<EmitMessage>, cancelled: impl Fn() -> bool + Sync) -> Result<(), BuildError> {
        let _phase = crate::build::phase::PhaseTrace::start("render_sharing_cards");
        let workers = rayon::current_num_threads().min(WORKERS).min(self.requests.len());
        let left = Mutex::new(self.requests.iter().collect::<VecDeque<_>>());
        let left = || left.lock().unwrap_or_else(PoisonError::into_inner);
        let next = || left().pop_front();
        let drain = || {
            while let Some(request) = next() {
                match self.settle(request, &tx, &cancelled) {
                    Ok(Settled::Sent) => {}
                    Ok(Settled::Elsewhere) => {
                        left().push_back(request);
                        self.queue.wait_for_another_worker();
                    }
                    end => {
                        left().clear();
                        return end.map(drop);
                    }
                }
            }
            Ok(())
        };
        std::thread::scope(|scope| {
            let running: Vec<_> = (0..workers).map(|_| scope.spawn(drain)).collect();
            running.into_iter().try_for_each(|thread| {
                thread.join().unwrap_or_else(|_| Err(BuildError::Worker("a sharing card worker panicked".into())))
            })
        })?;
        if cancelled() {
            return Err(stopped());
        }
        Ok(())
    }

    fn settle(&self, request: &CardRequest, tx: &Sender<EmitMessage>, cancelled: &dyn Fn() -> bool) -> Result<Settled, BuildError> {
        let send = |message| tx.blocking_send(message).map_err(|_| BuildError::Worker("sharing card coordinator closed".into()));
        self.queue.wait_for_paint(cancelled);
        if cancelled() {
            return Err(stopped());
        }
        let on_stage = output_present(&request.served_path.to_disk(&self.output));
        let (hash, bucket) = match self.queue.claim(request, on_stage) {
            Claim::Taken => return Ok(Settled::Elsewhere),
            Claim::Dropped => {
                send(EmitMessage::Superseded)?;
                return Ok(Settled::Overtaken);
            }
            Claim::Drawn(hash) => (hash, HashBucket::ImageOutputs),
            Claim::Mine(drawing) => {
                // Not paced while the window is hidden: a publish waits for the cards
                // under way, and one begun at a lower class keeps it to its end.
                let _core = self.gate.take_cores(Encoder::Card, cancelled).ok_or_else(stopped)?;
                let card = super::render_card(&request.inputs(), &self.output)
                    .map_err(|error| BuildError::Worker(format!("sharing card failed: {error}")))?;
                let hash = crate::build::assets::paths::compute_binary_hash(&card.bytes);
                let bucket = card.bucket();
                // Any other card stays free to draw: the next worker may find its files.
                if bucket == HashBucket::ImageOutputs {
                    drawing.finish(&hash);
                }
                (hash, bucket)
            }
        };
        send(EmitMessage::File { rel_path: request.served_path.as_str().into(), hash, bucket, oid: None })?;
        Ok(Settled::Sent)
    }
}

enum Settled {
    Sent,
    Elsewhere,
    Overtaken,
}

fn stopped() -> BuildError {
    BuildError::Worker("sharing card rendering cancelled".into())
}

#[cfg(test)]
mod tests {
    use crate::moss_paths::MossPaths;
    use super::*;
    use std::collections::HashMap;
    use std::path::Path;
    use crate::build::background::BackgroundHandle;
    use crate::build::manifest::PendingManifest;
    use crate::types::content::SiteHashes;

    fn inputs() -> CardInputs<'static> {
        CardInputs {
            title: "Empty garden", site_name: "Garden", bg_color: "#faf8f5",
            fg_color: "#1a1816", accent_color: "#d97706",
            lang: crate::i18n::Language::En, vertical: false, plate: None, theme: None,
        }
    }

    fn job(requests: Vec<CardRequest>, output: &Path) -> CardJob {
        let queue = Arc::new(CardQueue::default());
        let requests = queue.plan(None, &Default::default(), requests);
        CardJob { requests, queue, gate: crate::system::derive::test_support::own_gate(), output: output.to_path_buf() }
    }

    fn planned(root: &Path) -> (ServedPath, Vec<CardRequest>) {
        let previous = HashMap::new();
        let covers = crate::build::page::cover::FilenameCovers::default();
        let mut sink = super::super::OgSink::for_build(true, &previous, &covers, Some(Default::default()));
        let path = sink.render(&inputs(), root).unwrap().clone();
        let (cards, requests) = sink.into_parts();
        assert!(cards.is_empty(), "foreground must not render PNG bytes");
        assert!(!path.to_disk(root).exists(), "foreground must not write a PNG");
        (path, requests)
    }

    #[test]
    fn deferred_empty_and_authored_home_plan_cards_before_preview() {
        for authored in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            if authored {
                std::fs::write(dir.path().join("index.md"), "# Garden").unwrap();
                std::fs::write(dir.path().join("leaf.md"), "# A new leaf").unwrap();
            }
            let output = MossPaths::new(dir.path()).build_dir().join("site");
            std::fs::create_dir_all(&output).unwrap();
            let project = crate::build::scan_folder(dir.path().to_str().unwrap()).unwrap();
            let mut pending = PendingManifest::for_build(SiteHashes::default(),
                crate::build::cloud_ledger::InputEvidence::new(dir.path()));
            let (_, background, _, _) = crate::build::render::generate_blocking_content_for_build(
                &crate::vault::paths::VaultRoot::resolve(dir.path()), &project, &output,
                None, None, false, crate::build::render::SiteConfig::default(),
                &mut pending, false, true, crate::build::inputs::build_instant(),
            ).unwrap();
            assert_eq!(background.og_requests.len(), if authored { 2 } else { 1 });
            let pages = pending.take_unwritten_pages();
            for request in background.og_requests {
                assert!(!request.served_path.to_disk(&output).exists());
                assert!(pages.values().any(|html| html.contains(request.served_path.as_str())));
            }
        }
    }

    #[tokio::test]
    async fn deferred_card_seals_with_synchronous_bytes() {
        let deferred = tempfile::tempdir().unwrap();
        let synchronous = tempfile::tempdir().unwrap();
        let (path, requests) = planned(deferred.path());
        let output = deferred.path().to_path_buf();
        let handle = BackgroundHandle::spawn_with_pending(
            PendingManifest::new(SiteHashes::default()),
            move |tx, workers| {
                workers.spawn(async move {
                    tokio::task::spawn_blocking(move || job(requests, &output).run(tx, || false))
                        .await.map_err(BuildError::from)?
                });
            },
        );
        let (sealed, _) = handle.await_completion().await.unwrap();
        let expected = super::super::render_card(&inputs(), synchronous.path()).unwrap();
        assert_eq!(expected.served_path, path);
        let actual = std::fs::read(path.to_disk(deferred.path())).unwrap();
        assert_eq!(actual, std::fs::read(path.to_disk(synchronous.path())).unwrap());
        assert!(sealed.image_outputs().contains(path.as_str()));
        assert_eq!(sealed.files()[path.as_str()], crate::types::content::file_entry(
            &crate::build::assets::paths::compute_binary_hash(&actual)));
    }

    #[tokio::test]
    async fn cancellation_during_last_card_withholds_seal() {
        let dir = tempfile::tempdir().unwrap();
        let (path, requests) = planned(dir.path());
        let card = path.to_disk(dir.path());
        let output = dir.path().to_path_buf();
        let handle = BackgroundHandle::spawn_with_pending(
            PendingManifest::new(SiteHashes::default()), move |tx, workers| {
                workers.spawn(async move {
                    tokio::task::spawn_blocking(move || job(requests, &output).run(tx, || card.exists()))
                        .await.map_err(BuildError::from)?
                });
            },
        );
        assert!(matches!(handle.await_completion().await, Err(BuildError::Worker(_))));
        assert!(path.to_disk(dir.path()).exists(), "atomic write completes before cancellation is observed");
    }

    async fn settle_failure(cancelled: bool) {
        let dir = tempfile::tempdir().unwrap();
        let (path, requests) = planned(dir.path());
        // A file at the output directory forces card writing to fail.
        let output = dir.path().join("blocked");
        std::fs::write(&output, b"not a directory").unwrap();
        let handle = BackgroundHandle::spawn_with_pending(
            PendingManifest::new(SiteHashes::default()), move |tx, workers| {
                workers.spawn(async move {
                    tokio::task::spawn_blocking(move || job(requests, &output).run(tx, || cancelled))
                        .await.map_err(BuildError::from)?
                });
            },
        );
        let result = handle.await_completion().await;
        assert!(matches!(result, Err(BuildError::Worker(_))), "failure must not return a sealed manifest");
        assert!(!path.to_disk(dir.path()).exists());
    }

    #[tokio::test]
    async fn rendering_failure_withholds_seal() { settle_failure(false).await; }

    #[tokio::test]
    async fn cancellation_withholds_seal() { settle_failure(true).await; }

    /// The build that carries the page draws the card its unsealed render drew without the picture.
    #[test]
    fn a_card_drawn_without_its_picture_is_drawn_again_for_the_build_that_carries_its_page() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("plate.png");
        image::RgbImage::from_pixel(300, 600, image::Rgb([20, 90, 200])).save(&source).unwrap();
        let digest = super::super::source_digest(&source).unwrap();
        let plate = super::super::CardPlate { source: source.clone(), relative_path: "plate.png".into(), width: 300, height: 600, digest };
        let inputs = CardInputs { plate: Some(&plate), ..inputs() };
        let request = CardRequest::new(&inputs, super::super::card_identity(&inputs).unwrap().0);
        let page = request.page.clone();

        let queue = Arc::new(CardQueue::default());
        let draw = |carried: &[String], own| {
            let requests = queue.plan(None, &carried.iter().cloned().collect(), own);
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            CardJob { requests, queue: queue.clone(), gate: crate::system::derive::test_support::own_gate(), output: dir.path().join("site") }
                .run(tx, || false)
                .unwrap();
            match rx.blocking_recv() {
                Some(EmitMessage::File { hash, bucket, .. }) => (hash, bucket == HashBucket::ImageOutputs),
                other => panic!("one card is sent: {other:?}"),
            }
        };
        let away = dir.path().join("away.png");
        std::fs::rename(&source, &away).unwrap();
        let (words_only, settled) = draw(&[], vec![request]);
        assert!(!settled);
        std::fs::rename(&away, &source).unwrap();
        let (whole, settled) = draw(&[page], Vec::new());
        assert!(settled, "the picture is back");
        assert_ne!(whole, words_only);
    }

    /// Whether a card is on the stage while a build still holds the queue. The
    /// hold is dropped after five stop checks, so a worker that waits ends, and on
    /// another thread, since the worker checks with the queue locked.
    fn drawn_while_held(dir: &Path) -> (bool, bool) {
        let (path, requests) = planned(dir);
        let job = job(requests, dir);
        let hold = Mutex::new((0, Some(job.queue.hold()), false));
        let card = path.to_disk(dir);
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        job.run(tx, || {
            let mut hold = hold.lock().unwrap();
            hold.0 += 1;
            hold.2 |= hold.1.is_some() && card.exists();
            if hold.0 == 5 {
                let painting = hold.1.take();
                std::thread::spawn(move || drop(painting));
            }
            false
        })
        .unwrap();
        let drawn_early = hold.lock().unwrap().2;
        (drawn_early, card.exists())
    }

    #[test]
    fn a_card_waits_for_the_build_on_its_way_to_the_preview_and_is_drawn_after_it() {
        let _lock = crate::deploy::freeze::single_flight_tests::TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(drawn_while_held(dir.path()), (false, true));
    }

    /// The worker asks whether to stop as it takes its core, so it is seen at the class it draws at.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_hidden_window_does_not_lower_the_class_a_card_is_drawn_at() {
        let _lock = crate::deploy::freeze::single_flight_tests::TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let (path, requests) = planned(dir.path());
        let (_hidden, cadence) = tokio::sync::watch::channel(crate::ops::watch::cadence::Cadence::Background);
        let gate = DerivedWorkGate::following(cadence).drawing_from(crate::system::folder_session::CorePool::own());
        assert!(gate.is_closed(), "premise: nobody is looking");
        let lowered = std::sync::atomic::AtomicBool::new(false);
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        CardJob { gate, ..job(requests, dir.path()) }
            .run(tx, || {
                let class = crate::infra::qos::current().0 as u32;
                lowered.fetch_or(class == libc::qos_class_t::QOS_CLASS_BACKGROUND as u32, std::sync::atomic::Ordering::SeqCst);
                false
            })
            .unwrap();
        assert!(path.to_disk(dir.path()).exists());
        assert!(!lowered.into_inner());
    }

    #[tokio::test]
    async fn a_publish_does_not_wait_for_the_preview() {
        let _lock = crate::deploy::freeze::single_flight_tests::TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let progress = crate::deploy::progress::silent();
        let drawn = crate::deploy::freeze::with_publish_guard(&progress, async {
            Ok::<_, String>(drawn_while_held(dir.path()))
        });
        assert_eq!(drawn.await.unwrap(), (true, true));
    }
}
