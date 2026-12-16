//! Waiting for cloud-only files from a command with no waiting screen.
//!
//! The desktop app shows a waiting screen and keeps going while a provider
//! delivers. A command line has nowhere to show one, so it has to decide for
//! itself: keep waiting while files keep arriving, and stop with a diagnosis
//! when they do not. The rule is a *no-arrival window*, not a total deadline:
//! every file that lands restarts the clock, so a slow provider that is making
//! progress is never cut off, and one that has gone quiet is reported after
//! [`MATERIALIZE_DEADLINE`] instead of blocking until the OS gives up on each
//! file in turn.
//!
//! The loop takes its pool and its "still in the cloud" test as values, so it
//! can be driven against an injected materializer (see `Prefetcher::with_materializer`)
//! on a platform with no dataless files.
//!
//! Three callers use it: `moss build` (a gate before the build starts),
//! `moss fetch <folder>`, which downloads everything cloud-only in a folder
//! except what moss regenerates and writes nothing there, and the version
//! history, which downloads a file no build recorded before it reads it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{MATERIALIZE_DEADLINE, POLL_INTERVAL};
use crate::vault_root::resolve_input_in;
use crate::build::cloud_prefetch::Prefetcher;
use crate::build::cloud_provider::{self, CloudProvider};
use crate::build::icloud;

/// Reads handed to the pool per poll. The pool queues a few more than it runs
/// and drops the rest of what it is offered, so a long list goes in by turns.
const PER_POLL: usize = 6;

/// Given the moment the last poll ended, lets one poll pass and returns the moment it is then.
type Pause = Box<dyn Fn(&Prefetcher, Instant, Duration) -> Instant + Send + Sync>;

/// How long to wait, and on what.
pub struct Wait {
    pool: Prefetcher,
    in_cloud: Box<dyn Fn(&Path) -> bool + Send + Sync>,
    window: Duration,
    poll: Duration,
    pause: Pause,
}

impl Wait {
    /// The real pool and the real eviction test.
    pub fn production() -> Self {
        Self {
            pool: Prefetcher::new(),
            in_cloud: Box::new(icloud::is_still_in_the_cloud),
            window: MATERIALIZE_DEADLINE,
            poll: POLL_INTERVAL,
            pause: Box::new(|_, _, poll| {
                std::thread::sleep(poll);
                Instant::now()
            }),
        }
    }

    /// Time is counted, not read off the clock: a poll is over once the pool has
    /// answered every read it holds, so a machine that gives the pool's threads
    /// no time cannot run the window out.
    #[cfg(test)]
    pub(crate) fn with(
        pool: Prefetcher,
        in_cloud: impl Fn(&Path) -> bool + Send + Sync + 'static,
        window: Duration,
        poll: Duration,
    ) -> Self {
        let pause = Box::new(|pool: &Prefetcher, now, poll| {
            loop {
                let held = pool.snapshot();
                if held.waiting + held.in_flight == 0 {
                    return now + poll;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        Self { pool, in_cloud: Box::new(in_cloud), window, poll, pause }
    }
}

/// Cloud-only files the provider is not delivering.
#[derive(Debug)]
pub struct Stall {
    pub provider: Option<CloudProvider>,
    pub total: usize,
    pub remaining: Vec<PathBuf>,
    /// Reads the provider refused outright, among `remaining`.
    pub refused: usize,
    pub window: Duration,
}

impl Stall {
    /// What happened and what to do, for a person or an agent reading stderr.
    /// `retry` says what to do once the provider is back, as a phrase
    /// ("run `moss build` again").
    pub fn message(&self, folder: &Path, retry: &str) -> String {
        let who = self.provider.and_then(CloudProvider::display_name).unwrap_or("The cloud provider");
        let mut names: Vec<String> = self
            .remaining
            .iter()
            .take(3)
            .map(|p| p.strip_prefix(folder).unwrap_or(p).display().to_string())
            .collect();
        if self.remaining.len() > names.len() {
            names.push(format!("and {} more", self.remaining.len() - names.len()));
        }
        let mut text = format!(
            "{who} is not delivering {} of {} cloud-only files: none arrived in the last {}s.\nStill in the cloud: {}.\n",
            self.remaining.len(),
            self.total,
            self.window.as_secs(),
            names.join(", ")
        );
        if self.refused > 0 {
            text.push_str(&format!("The provider refused {} of the downloads.\n", self.refused));
        }
        text.push_str(&format!("{}, then {retry}.", open_hint(self.provider)));
        text
    }
}

fn open_hint(provider: Option<CloudProvider>) -> String {
    match provider {
        Some(CloudProvider::ICloud) => "Check that iCloud Drive is signed in and online so these files can download".into(),
        Some(p) => match p.display_name() {
            Some(name) => format!("Open {name} so these files can download"),
            None => generic_hint(),
        },
        None => generic_hint(),
    }
}

fn generic_hint() -> String {
    "Open the app that syncs this folder so these files can download".into()
}

/// How a wait ended.
#[derive(Debug)]
pub enum Outcome {
    /// Every file is on disk.
    Local { arrived: usize },
    Stalled(Stall),
}

/// Ask for every file in `files` that is still in the cloud, and wait until all
/// are local or `wait.window` passes with none arriving. `on_progress` is
/// called with (still in the cloud, total) at the start and after each change.
///
/// A quiet window, not the readers' stuck verdict the preview's screen shows:
/// the screen advises a person while moss keeps trying, but a `moss build`
/// must end on its own, so it ends when nothing has arrived for a while.
pub fn await_local(
    folder: &Path,
    files: Vec<PathBuf>,
    wait: &Wait,
    on_progress: &mut dyn FnMut(usize, usize),
) -> Outcome {
    let total = files.len();
    let mut pending: Vec<PathBuf> = files.into_iter().filter(|p| (wait.in_cloud)(p)).collect();
    pending.sort();
    let started = pending.len();
    if started == 0 {
        return Outcome::Local { arrived: 0 };
    }
    on_progress(started, total);
    // The pool's blocking reads deliver about eight files at a time; the system's
    // request lets the provider fetch them all at once, so it goes first and
    // the reads only chase what it has not delivered by the next poll.
    pending.iter().for_each(|p| super::ask_system_for(p));
    let mut now = Instant::now();
    let mut last_arrival = now;
    let mut cursor = 0;
    loop {
        now = (wait.pause)(&wait.pool, now, wait.poll);
        let before = pending.len();
        pending.retain(|p| (wait.in_cloud)(p));
        if pending.is_empty() {
            return Outcome::Local { arrived: started };
        }
        if pending.len() < before {
            last_arrival = now;
            cursor = 0;
            on_progress(pending.len(), total);
        } else if now.duration_since(last_arrival) >= wait.window {
            let set: std::collections::HashSet<PathBuf> = pending.iter().cloned().collect();
            let refused = wait.pool.failure_paths_for(folder, &set).len();
            return Outcome::Stalled(Stall {
                provider: cloud_provider::detect_from_path(folder),
                total,
                remaining: pending,
                refused,
                window: wait.window,
            });
        }
        for offset in 0..PER_POLL.min(pending.len()) {
            wait.pool.read(&pending[(cursor + offset) % pending.len()]);
        }
        cursor = (cursor + PER_POLL) % pending.len();
    }
}

/// [`await_local`] for a command: progress and the diagnosis go through `say`,
/// and `Err` carries the diagnosis for the caller to exit on.
pub fn bring_local(
    folder: &Path,
    files: Vec<PathBuf>,
    wait: &Wait,
    retry: &str,
    say: &mut dyn FnMut(&str),
) -> Result<usize, String> {
    let provider = cloud_provider::detect_from_path(folder).and_then(CloudProvider::display_name);
    let mut announced = false;
    let outcome = await_local(folder, files, wait, &mut |remaining, total| {
        if !announced {
            announced = true;
            say(&format!(
                "{remaining} of {total} files are in {}, not on this device; asking for them",
                provider.unwrap_or("the cloud")
            ));
        } else {
            say(&format!("{} of {total} downloaded", total - remaining));
        }
    });
    match outcome {
        Outcome::Local { arrived } => Ok(arrived),
        Outcome::Stalled(stall) => Err(stall.message(folder, retry)),
    }
}

/// The gate `moss build` runs before building: every source file the sweep
/// would ask the provider for is on disk, or the build does not start.
///
/// A folder that cannot be listed is left to the build, which reports it with
/// the rest of its own errors.
pub fn require_sources_local(
    folder: &Path,
    wait: &dyn Fn() -> Wait,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let walked = match crate::ops::watch::sweep::walk::walk_with_error(folder, None, None) {
        Ok(walked) => walked,
        Err(error) => {
            log::debug!("cloud: could not list {} before the build: {error}", folder.display());
            return Ok(());
        }
    };
    if walked.dataless.is_empty() {
        return Ok(());
    }
    bring_local(folder, walked.dataless, &wait(), "run `moss build` again", say)?;
    // No provider lets moss keep a folder's files on disk; the person can.
    say(&format!("Make {} available offline", folder.display()));
    Ok(())
}

/// Usage line for `moss fetch`.
const USAGE: &str = "Usage: moss fetch <folder>";

/// Entry point for `moss fetch`. Returns an exit code (0 = every file is local).
pub fn run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}\n\nDownloads every file in <folder> that is still only in the cloud, so the folder can be copied, except moss's own cache (.moss/cache), which a build downloads again: leave it out of a copy. Writes nothing. Exits 1 if the provider stops delivering, naming it and what to do.");
        return 0;
    }
    let [target] = args else {
        eprintln!("{USAGE}");
        return 1;
    };
    // Reads on this process's own threads must fail rather than block; only
    // the pool's readers wait for the provider.
    crate::platform::set_dataless_fail_fast();
    let cwd = std::env::current_dir().unwrap_or_default();
    let folder = resolve_input_in(Path::new(target), &cwd);
    fetch_folder(&folder, &Wait::production, &mut |l| eprintln!("{l}"), &mut |l| println!("{l}"))
}

/// `moss fetch` for one folder, testable apart from the process. Progress and
/// errors go to `say`, the result line to `out`; returns the exit code.
pub fn fetch_folder(
    folder: &Path,
    wait: &dyn Fn() -> Wait,
    say: &mut dyn FnMut(&str),
    out: &mut dyn FnMut(&str),
) -> i32 {
    if !folder.is_dir() {
        say(&format!("Error: not a folder: {}", folder.display()));
        return 1;
    }
    let listing = cloud_only_files(folder);
    let total = listing.files.len();
    if total > 0 {
        if let Err(message) = bring_local(folder, listing.files, &wait(), "run `moss fetch` again", say) {
            say(&message);
            return 1;
        }
    }
    if !listing.unlisted.is_empty() {
        let names: Vec<String> = listing.unlisted.iter().take(3).map(|p| p.strip_prefix(folder).unwrap_or(p).display().to_string()).collect();
        say(&format!(
            "{} folders could not be listed, so the files in them were not fetched: {}. Make sure the app that syncs this folder is running, then run `moss fetch` again.",
            listing.unlisted.len(),
            names.join(", ")
        ));
        return 1;
    }
    out(&match total {
        0 => format!("Nothing to fetch: every file in {} but moss's cache is already on this device.", folder.display()),
        n => format!("Fetched {n} files: every file in {} but moss's cache is now on this device.", folder.display()),
    });
    0
}

struct Listing {
    files: Vec<PathBuf>,
    /// Directories that would not enumerate. A dataless directory counts as
    /// unfetched, never as empty.
    unlisted: Vec<PathBuf>,
}

/// Every cloud-only regular file under `folder`, by `lstat` alone, dot folders
/// included, except every path moss's path table marks regenerable: a build
/// makes it again, or waits for a blob itself.
fn cloud_only_files(folder: &Path) -> Listing {
    let regenerated: Vec<PathBuf> = crate::moss_paths::MOSS_PATH_RULES
        .iter()
        .filter(|r| r.cloud.is_regenerable())
        .map(|r| folder.join(r.rel.trim_end_matches('/')))
        .collect();
    let mut listing = Listing { files: Vec::new(), unlisted: Vec::new() };
    for entry in walkdir::WalkDir::new(folder).sort_by(crate::build::scan::path_collision::nfc_name_order).into_iter().filter_entry(|e| !regenerated.iter().any(|p| e.path() == p)) {
        match entry {
            Ok(entry) if entry.file_type().is_file() => {
                let stub_target = icloud::icloud_stub_target(entry.path());
                if stub_target.is_some() || icloud::is_evicted(entry.path()) {
                    listing.files.push(stub_target.unwrap_or_else(|| entry.path().to_path_buf()));
                }
            }
            Ok(_) => {}
            Err(error) => listing.unlisted.push(error.path().unwrap_or(folder).to_path_buf()),
        }
    }
    listing
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
