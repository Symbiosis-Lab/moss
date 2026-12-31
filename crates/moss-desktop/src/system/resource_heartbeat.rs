//! A process-wide CPU/memory/rebuild-count log line, checked every 300s
//! regardless of cadence, so a Send Logs upload can settle what was consuming
//! the machine while moss sat in the background. An idle check (no rebuild,
//! under 1% CPU, footprint grown by less than 64 MB since the last line) is
//! skipped, except every sixth, so a quiet session still records its memory
//! every 30 minutes without a line every five. The first check always logs.
//!
//! **This measures the main process and its own children** (ffmpeg
//! encodes). WebKit's content processes for the preview and action-panel
//! webviews are XPC services, children of launchd rather than of moss, so
//! they are not visible here. A report that names "moss is using N% CPU"
//! from Activity Monitor while this heartbeat shows low usage is not a
//! contradiction to chase in this code; it means the content process is the
//! next place to look.
//!
//! It also reads what the machine is and what state it is in, for this line
//! and the support stream's perf records; macOS reads everything, other
//! platforms the portable subset.
//!
//! Unconditional of cadence on purpose: throttling this WITH the loops it
//! diagnoses would silently disable the exact report that most needs it — a
//! session stuck at high CPU while `Background`.
//!
//! `getrusage`/`proc_pid_rusage` need `libc`, which the workspace `Cargo.toml`
//! scopes to `cfg(unix)` — there is no Windows equivalent wired up here, so
//! [`spawn`] is a no-op on that platform rather than carrying a second,
//! untested implementation against a different API.

/// The heartbeat line's log target, which the support stream streams.
pub const TARGET: &str = "moss::system::resource_heartbeat";

use moss_build::build::record::TRIGGERS;

/// Besides a build by its moss trigger, what a heartbeat window can say ran:
/// picture work, or a child process. `ran=` lists triggers first, then these.
pub const RAN_ALSO: [&str; 2] = ["media", "child"];

/// Whether `word` is one `ran=` writes.
pub fn is_ran_word(word: &str) -> bool {
    TRIGGERS.contains(&word) || RAN_ALSO.contains(&word)
}

/// The keys a heartbeat line writes with a quantity value; the stream's
/// validator refuses any other.
pub const QUANTITY_KEYS: [&str; 11] = [
    "cpu", "rss", "footprint", "rebuilds_started", "media_done", "media_queued", "children", "ffmpeg", "child_cpu",
    "child_footprint", "load1",
];

/// Rebuilds that actually STARTED, by trigger in [`TRIGGERS`]' order: past
/// every admission gate (freeze, nobody looking, lock-busy, content-hash), so
/// a request merged into another or gated out never counts.
pub struct Builds([std::sync::atomic::AtomicU64; TRIGGERS.len()]);

impl Builds {
    const fn new() -> Self {
        Self([const { std::sync::atomic::AtomicU64::new(0) }; TRIGGERS.len()])
    }

    fn started(&self, trigger: &moss_build::build::BuildTrigger) {
        let word = moss_build::build::record::trigger_word(trigger);
        if let Some(i) = TRIGGERS.iter().position(|t| *t == word) {
            self.0[i].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    #[cfg(unix)]
    fn take(&self) -> [u64; TRIGGERS.len()] {
        std::array::from_fn(|i| self.0[i].swap(0, std::sync::atomic::Ordering::Relaxed))
    }
}

/// The app's count, which [`spawn`] reads each window.
static BUILDS: Builds = Builds::new();

/// Counts a rebuild into the current window; called immediately before the
/// real build call.
pub fn build_started(trigger: &moss_build::build::BuildTrigger) {
    BUILDS.started(trigger);
}

#[cfg(unix)]
use tauri::Manager;

#[cfg(unix)]
const HEARTBEAT_INTERVAL: std::time::Duration = std::time::Duration::from_secs(300);

/// Idle checks skipped in a row before one is logged anyway.
#[cfg(unix)]
const QUIET_CHECKS_BEFORE_LOGGING: u32 = 5;

/// Footprint growth since the last line that is worth a line on its own: a
/// leak shows up while CPU stays idle.
#[cfg(unix)]
const FOOTPRINT_GROWTH_BYTES: u64 = 64 * 1024 * 1024;

/// Whether a check is worth a line: something ran, memory grew, or it has
/// been quiet for [`QUIET_CHECKS_BEFORE_LOGGING`] checks.
#[cfg(unix)]
fn worth_logging(cpu_percent: f64, rebuilds: u64, footprint_growth: u64, quiet_checks: u32) -> bool {
    rebuilds > 0
        || cpu_percent >= 1.0
        || footprint_growth >= FOOTPRINT_GROWTH_BYTES
        || quiet_checks >= QUIET_CHECKS_BEFORE_LOGGING
}

/// Spawn the heartbeat task. Called once from the app's `.setup(...)`
/// closure, alongside the other setup-time spawns.
#[cfg(unix)]
pub fn spawn(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut heartbeat = Heartbeat::new(read_getrusage_self(), read_getrusage(libc::RUSAGE_CHILDREN));
        loop {
            tokio::time::sleep(HEARTBEAT_INTERVAL).await;
            let cadence = app
                .try_state::<crate::system::cadence::CadenceState>()
                .map(|s| s.current())
                .unwrap_or(moss_build::ops::watch::cadence::Cadence::Live);
            if let Some(line) = heartbeat.check(read_sample(cadence, &BUILDS)) {
                log::info!(target: TARGET, "{line}");
            }
        }
    });
}

#[cfg(unix)]
fn read_sample(cadence: moss_build::ops::watch::cadence::Cadence, builds: &Builds) -> Sample {
    // SAFETY: getpid has no preconditions.
    let (footprint, resident) = read_proc_pid_rusage(unsafe { libc::getpid() }).unwrap_or((0, 0));
    Sample {
        rusage: read_getrusage_self(),
        children_rusage: read_getrusage(libc::RUSAGE_CHILDREN),
        media: moss_build::build::media::image::image_work(),
        tick: Tick {
            footprint_bytes: footprint,
            resident_bytes: resident,
            builds_started: builds.take(),
            media_done: 0,
            media_queued: 0,
            load1: load1(),
            cadence,
            children: read_children(),
            conditions: conditions(),
        },
    }
}

/// The first line this process's heartbeat would log at `cadence`, after
/// `started` were counted, on a count of its own so the app's builds in
/// other tests never reach it.
#[cfg(all(test, unix))]
pub(crate) fn first_line_for_test(
    cadence: moss_build::ops::watch::cadence::Cadence,
    started: &[moss_build::build::BuildTrigger],
) -> String {
    let builds = Builds::new();
    started.iter().for_each(|t| builds.started(t));
    let mut heartbeat = Heartbeat::new(read_getrusage_self(), read_getrusage(libc::RUSAGE_CHILDREN));
    heartbeat.check(read_sample(cadence, &builds)).expect("the first check logs")
}

/// The 1-minute load average ×10, so it is written as an integer.
#[cfg(unix)]
fn load1() -> u64 {
    let mut load = [0f64; 1];
    // SAFETY: the buffer holds the one sample asked for.
    let n = unsafe { libc::getloadavg(load.as_mut_ptr(), 1) };
    if n == 1 { (load[0] * 10.0).round().max(0.0) as u64 } else { 0 }
}

/// What one check reads.
#[cfg(unix)]
struct Sample {
    rusage: libc::rusage,
    /// Reaped children, which `tick.children` cannot see.
    children_rusage: libc::rusage,
    /// moss-build's totals of pictures queued and finished, which only grow.
    media: moss_build::build::media::image::ImageWork,
    tick: Tick,
}

/// The heartbeat's state between checks.
#[cfg(unix)]
struct Heartbeat {
    last: libc::rusage,
    last_children: libc::rusage,
    /// Pictures finished as of the previous check.
    last_media_finished: u64,
    quiet_checks: u32,
    logged_footprint: u64,
}

#[cfg(unix)]
impl Heartbeat {
    fn new(rusage: libc::rusage, children_rusage: libc::rusage) -> Self {
        // Starts "due", so the first check logs a baseline.
        Self {
            last: rusage,
            last_children: children_rusage,
            last_media_finished: 0,
            quiet_checks: QUIET_CHECKS_BEFORE_LOGGING,
            logged_footprint: 0,
        }
    }

    /// The line for this check, if it is worth one. CPU, the main process's
    /// and its children's, counts from the previous check, logged or not.
    fn check(&mut self, mut s: Sample) -> Option<String> {
        let child_cpu = (cpu_seconds(&s.children_rusage) - cpu_seconds(&self.last_children)).max(0.0);
        let busy = cpu_percent(&self.last, &s.rusage, HEARTBEAT_INTERVAL)
            + child_cpu / HEARTBEAT_INTERVAL.as_secs_f64() * 100.0;
        let growth = s.tick.footprint_bytes.saturating_sub(self.logged_footprint);
        s.tick.media_done = s.media.finished.saturating_sub(self.last_media_finished);
        s.tick.media_queued = s.media.queued.saturating_sub(s.media.finished);
        let line = worth_logging(busy, s.tick.builds_started.iter().sum(), growth, self.quiet_checks).then(|| {
            s.tick.children.finished_cpu_secs = child_cpu;
            format_heartbeat_line(&self.last, &s.rusage, HEARTBEAT_INTERVAL, &s.tick)
        });
        if line.is_some() {
            self.quiet_checks = 0;
            self.logged_footprint = s.tick.footprint_bytes;
        } else {
            self.quiet_checks += 1;
        }
        self.last = s.rusage;
        self.last_children = s.children_rusage;
        self.last_media_finished = s.media.finished;
        line
    }
}

#[cfg(not(unix))]
pub fn spawn(_app: tauri::AppHandle) {}

#[cfg(unix)]
fn read_getrusage_self() -> libc::rusage {
    read_getrusage(libc::RUSAGE_SELF)
}

#[cfg(unix)]
fn read_getrusage(who: libc::c_int) -> libc::rusage {
    // SAFETY: rusage is plain integers, valid zeroed; getrusage fills it.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a valid, writable rusage.
    unsafe { libc::getrusage(who, &mut usage) };
    usage
}

/// `(phys_footprint, resident_size)` in bytes, via `proc_pid_rusage`
/// `RUSAGE_INFO_V2` — macOS-only (the syscall does not exist elsewhere).
#[cfg(target_os = "macos")]
fn read_proc_pid_rusage(pid: libc::pid_t) -> Option<(u64, u64)> {
    // SAFETY: rusage_info_v2 is plain integers, valid zeroed.
    let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is the struct the V2 flavor writes.
    let rc = unsafe {
        libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, &mut info as *mut _ as *mut libc::rusage_info_t)
    };
    (rc == 0).then_some((info.ri_phys_footprint, info.ri_resident_size))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_proc_pid_rusage(_pid: libc::pid_t) -> Option<(u64, u64)> {
    None
}

/// moss's own child processes at the tick. Their CPU is counted once they
/// exit and are reaped (`RUSAGE_CHILDREN`), so a running encode adds its CPU
/// to the line after it finishes and never twice.
#[cfg(unix)]
#[derive(Debug, Default, Clone, PartialEq)]
struct Children {
    count: usize,
    ffmpeg: usize,
    footprint_bytes: u64,
    /// CPU of children reaped since the previous check.
    finished_cpu_secs: f64,
}

#[cfg(target_os = "macos")]
fn read_children() -> Children {
    let mut pids = [0 as libc::pid_t; 64];
    let size = std::mem::size_of_val(&pids) as libc::c_int;
    // SAFETY: `size` is the buffer's size in bytes; the call writes at most that.
    let n = unsafe { libc::proc_listchildpids(libc::getpid(), pids.as_mut_ptr().cast(), size) };
    let mut children = Children::default();
    for &pid in &pids[..n.clamp(0, pids.len() as libc::c_int) as usize] {
        let Some((footprint, _)) = read_proc_pid_rusage(pid) else { continue };
        let mut name = [0u8; 64];
        // SAFETY: the buffer's size is passed; the call writes at most that.
        let len = unsafe { libc::proc_name(pid, name.as_mut_ptr().cast(), name.len() as u32) };
        children.count += 1;
        children.footprint_bytes += footprint;
        children.ffmpeg += usize::from(name[..len.max(0) as usize].starts_with(b"ffmpeg"));
    }
    children
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_children() -> Children {
    Children::default()
}

/// Everything a heartbeat line reports besides the main process's CPU.
#[cfg(unix)]
struct Tick {
    footprint_bytes: u64,
    resident_bytes: u64,
    /// Rebuilds started in the window, by trigger in [`TRIGGERS`]' order.
    builds_started: [u64; TRIGGERS.len()],
    /// Pictures finished since the previous check, and those still in
    /// flight: a window with neither and no rebuild had nothing to do.
    media_done: u64,
    media_queued: u64,
    /// The 1-minute load average ×10: whether the machine, not moss, was busy.
    load1: u64,
    cadence: moss_build::ops::watch::cadence::Cadence,
    children: Children,
    conditions: Conditions,
}

#[cfg(unix)]
impl Tick {
    /// The words for what the window held, joined by `+`, or `none`.
    fn ran(&self) -> String {
        let c = &self.children;
        let also = [self.media_done + self.media_queued > 0, c.count > 0 || c.finished_cpu_secs > 0.0];
        let held = self.builds_started.iter().map(|&n| n > 0).chain(also);
        let words: Vec<&str> = TRIGGERS.iter().chain(&RAN_ALSO).zip(held).filter_map(|(w, h)| h.then_some(*w)).collect();
        if words.is_empty() { "none".into() } else { words.join("+") }
    }
}

#[cfg(unix)]
fn cpu_seconds(u: &libc::rusage) -> f64 {
    (u.ru_utime.tv_sec as f64 + u.ru_utime.tv_usec as f64 / 1_000_000.0)
        + (u.ru_stime.tv_sec as f64 + u.ru_stime.tv_usec as f64 / 1_000_000.0)
}

/// One INFO line: CPU seconds consumed and percentage of the interval,
/// resident/footprint in MB (0 where [`read_proc_pid_rusage`] has no
/// platform implementation), the cadence at the moment of the tick, the
/// rebuild count, the children, what ran, and the machine's load, thermal and
/// memory state.
#[cfg(unix)]
fn format_heartbeat_line(prev: &libc::rusage, now: &libc::rusage, interval: std::time::Duration, tick: &Tick) -> String {
    const MB: u64 = 1024 * 1024;
    let cpu_delta = (cpu_seconds(now) - cpu_seconds(prev)).max(0.0);
    let c = &tick.children;
    format!(
        "Resource heartbeat: cadence={:?} cpu={:.1}s ({:.1}% of {:.0}s) rss={}MB footprint={}MB rebuilds_started={} \
         media_done={} media_queued={} children={} ffmpeg={} child_cpu={:.1}s child_footprint={}MB ran={} load1={} \
         thermal={} memory={}",
        tick.cadence,
        cpu_delta,
        cpu_percent(prev, now, interval),
        interval.as_secs_f64(),
        tick.resident_bytes / MB,
        tick.footprint_bytes / MB,
        tick.builds_started.iter().sum::<u64>(),
        tick.media_done,
        tick.media_queued,
        c.count,
        c.ffmpeg,
        c.finished_cpu_secs,
        c.footprint_bytes / MB,
        tick.ran(),
        tick.load1,
        tick.conditions.thermal,
        tick.conditions.memory,
    )
}

/// Main-process CPU over `interval` as a percentage of one core.
#[cfg(unix)]
fn cpu_percent(prev: &libc::rusage, now: &libc::rusage, interval: std::time::Duration) -> f64 {
    let secs = interval.as_secs_f64();
    if secs > 0.0 { (cpu_seconds(now) - cpu_seconds(prev)).max(0.0) / secs * 100.0 } else { 0.0 }
}

/// What the machine is: fixed for the life of the process.
#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    pub model: String,
    /// Performance and efficiency cores; an Intel Mac has only the first.
    pub cores_p: u32,
    pub cores_e: u32,
    pub ram_mb: u64,
    pub os_version: String,
}

/// What state the machine is in now; each field can change at any moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conditions {
    pub low_power: bool,
    pub thermal: &'static str,
    pub memory: &'static str,
}

/// What `perf.session` reports besides the machine's state. Names nothing in
/// the folder: no path, no folder name.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub machine: Machine,
    pub power: &'static str,
    pub disk_free_mb: u64,
    pub provider: &'static str,
}

pub fn session(folder: &std::path::Path) -> Session {
    Session {
        machine: machine(),
        power: power_source(),
        disk_free_mb: fs2::available_space(folder).map_or(0, |b| b / (1024 * 1024)),
        provider: moss_build::build::cloud_readiness::provider::detect_from_path(folder).map_or("none", |p| p.id()),
    }
}

#[cfg(target_os = "macos")]
pub fn machine() -> Machine {
    let logical = sysctl_int(c"hw.logicalcpu").unwrap_or(0) as u32;
    Machine {
        model: sysctl_string(c"hw.model").unwrap_or_else(|| "unknown".into()),
        cores_p: sysctl_int(c"hw.perflevel0.logicalcpu").map_or(logical, |n| n as u32),
        cores_e: sysctl_int(c"hw.perflevel1.logicalcpu").unwrap_or(0) as u32,
        ram_mb: crate::platform::physical_memory_mb(),
        os_version: crate::platform::os_version(),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn machine() -> Machine {
    Machine {
        model: "unknown".into(),
        cores_p: std::thread::available_parallelism().map_or(0, |n| n.get() as u32),
        cores_e: 0,
        ram_mb: 0,
        os_version: "unknown".into(),
    }
}

#[cfg(target_os = "macos")]
pub fn conditions() -> Conditions {
    // `kern.memorystatus_vm_pressure_level`: the level the kernel's
    // memory-pressure dispatch sources fire on.
    let memory = match sysctl_int(c"kern.memorystatus_vm_pressure_level") {
        Some(1) => "normal",
        Some(2) => "warn",
        Some(4) => "critical",
        _ => "unknown",
    };
    Conditions { low_power: crate::platform::low_power_mode(), thermal: crate::platform::thermal_state(), memory }
}

#[cfg(not(target_os = "macos"))]
pub fn conditions() -> Conditions {
    Conditions { low_power: false, thermal: "unknown", memory: "unknown" }
}

#[cfg(not(target_os = "macos"))]
fn power_source() -> &'static str {
    "unknown"
}

#[cfg(target_os = "macos")]
fn sysctl_string(name: &std::ffi::CStr) -> Option<String> {
    let mut buf = [0u8; 256];
    let mut len = buf.len();
    // SAFETY: `name` is NUL-terminated and `len` is `buf`'s size, which the
    // kernel never writes past.
    let rc = unsafe {
        libc::sysctlbyname(name.as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0)
    };
    if rc != 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&buf[..len]).ok()?;
    Some(text.to_string_lossy().into_owned())
}

/// An integer sysctl, 4 or 8 bytes wide.
#[cfg(target_os = "macos")]
fn sysctl_int(name: &std::ffi::CStr) -> Option<u64> {
    let mut buf = [0u8; 8];
    let mut len = buf.len();
    // SAFETY: as in `sysctl_string`.
    let rc = unsafe {
        libc::sysctlbyname(name.as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0)
    };
    match (rc, len) {
        (0, 4) => Some(u32::from_ne_bytes(buf[..4].try_into().ok()?) as u64),
        (0, 8) => Some(u64::from_ne_bytes(buf)),
        _ => None,
    }
}

/// `ac`, `battery` or `ups`, from IOKit's power-source snapshot.
#[cfg(target_os = "macos")]
fn power_source() -> &'static str {
    use std::ffi::{c_char, c_void};
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> *const c_void;
        fn IOPSGetProvidingPowerSourceType(snapshot: *const c_void) -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringGetCString(s: *const c_void, buf: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(cf: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    let mut buf = [0 as c_char; 32];
    // SAFETY: the snapshot is owned (Copy rule) and released once; the type
    // string belongs to it (Get rule) and is read before the release, into a
    // buffer whose size is passed.
    let ok = unsafe {
        let snapshot = IOPSCopyPowerSourcesInfo();
        if snapshot.is_null() {
            return "unknown";
        }
        let kind = IOPSGetProvidingPowerSourceType(snapshot);
        let ok = !kind.is_null() && CFStringGetCString(kind, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0;
        CFRelease(snapshot);
        ok
    };
    if !ok {
        return "unknown";
    }
    // SAFETY: CFStringGetCString succeeded, so `buf` holds a NUL-terminated string.
    match unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_bytes() {
        b"AC Power" => "ac",
        b"Battery Power" => "battery",
        b"UPS Power" => "ups",
        _ => "unknown",
    }
}

#[cfg(test)]
#[cfg(unix)]
#[path = "resource_heartbeat_tests.rs"]
mod tests;
