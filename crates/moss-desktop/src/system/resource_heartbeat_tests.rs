use super::*;
use moss_build::ops::watch::cadence::Cadence;

fn rusage_with_cpu(user_secs: i64, sys_secs: i64) -> libc::rusage {
    // SAFETY: rusage is plain integers, valid zeroed.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    usage.ru_utime.tv_sec = user_secs as _;
    usage.ru_stime.tv_sec = sys_secs as _;
    usage
}

fn tick(footprint_bytes: u64, resident_bytes: u64, rebuilds_started: u64, cadence: Cadence) -> Tick {
    Tick {
        footprint_bytes,
        resident_bytes,
        builds_started: std::array::from_fn(|i| if TRIGGERS[i] == "content" { rebuilds_started } else { 0 }),
        media_done: 0,
        media_queued: 0,
        load1: 0,
        cadence,
        children: Children::default(),
        conditions: Conditions {
            low_power: false,
            thermal: "nominal",
            memory: "normal",
        },
    }
}

#[test]
fn cpu_percent_reflects_the_measured_delta_over_the_interval() {
    let prev = rusage_with_cpu(0, 0);
    // 2s user + 1s sys = 3s of CPU time consumed over a 10s interval = 30%.
    let now = rusage_with_cpu(2, 1);
    let line = format_heartbeat_line(&prev, &now, std::time::Duration::from_secs(10), &tick(0, 0, 0, Cadence::Live));
    assert!(line.contains("cpu=3.0s"), "expected cpu=3.0s in: {line}");
    assert!(line.contains("30.0% of 10s"), "expected 30.0% of 10s in: {line}");
}

#[test]
fn zero_cpu_delta_over_the_interval_reports_zero_percent() {
    let prev = rusage_with_cpu(5, 5);
    let now = rusage_with_cpu(5, 5);
    let line =
        format_heartbeat_line(&prev, &now, std::time::Duration::from_secs(300), &tick(0, 0, 0, Cadence::Background));
    assert!(line.contains("cpu=0.0s"), "expected cpu=0.0s in: {line}");
    assert!(line.contains("0.0% of 300s"), "expected 0.0% of 300s in: {line}");
    assert!(line.contains("Background"), "the cadence at the tick must be in the line: {line}");
}

#[test]
fn footprint_and_resident_convert_bytes_to_megabytes() {
    let usage = rusage_with_cpu(0, 0);
    // 64 MiB and 128 MiB exactly.
    let t = tick(64 * 1024 * 1024, 128 * 1024 * 1024, 7, Cadence::Live);
    let line = format_heartbeat_line(&usage, &usage, std::time::Duration::from_secs(300), &t);
    assert!(line.contains("rss=128MB"), "expected rss=128MB in: {line}");
    assert!(line.contains("footprint=64MB"), "expected footprint=64MB in: {line}");
    assert!(line.contains("rebuilds_started=7"), "expected rebuilds_started=7 in: {line}");
}

/// Real syscall, macOS only. Ablation, checked during implementation:
/// swapping `libc::getpid()` for a pid that does not exist makes
/// `proc_pid_rusage` return a nonzero `rc` and this test panics on the
/// `.expect(...)`, confirming the wrapper's error path is live. Swapping
/// `RUSAGE_INFO_V2` for `RUSAGE_INFO_V1` instead
/// does NOT reproduce a failure here: `rusage_info_v1`/`_v0` share the exact
/// same layout prefix as `_v2` through `ri_phys_footprint`/`ri_resident_size`
/// (Apple versions this struct by appending fields, never reordering), so a
/// flavor downgrade still populates the two fields this code reads.
#[cfg(target_os = "macos")]
#[test]
fn proc_pid_rusage_v2_reports_a_nonzero_footprint_for_this_process() {
    let (footprint, resident) =
        // SAFETY: getpid has no preconditions.
        read_proc_pid_rusage(unsafe { libc::getpid() }).expect("RUSAGE_INFO_V2 read should succeed for the current process");
    assert!(footprint > 0, "a running process should report nonzero phys_footprint");
    assert!(resident > 0, "a running process should report nonzero resident_size");
}

#[test]
fn an_idle_check_is_skipped_until_the_sixth() {
    const MB: u64 = 1024 * 1024;
    assert!(!worth_logging(0.4, 0, 10 * MB, 0), "idle: no line");
    assert!(!worth_logging(0.4, 0, 0, 4));
    assert!(worth_logging(0.4, 0, 0, QUIET_CHECKS_BEFORE_LOGGING), "every sixth check logs anyway");
    assert!(worth_logging(0.0, 1, 0, 0), "a rebuild is worth a line");
    assert!(worth_logging(1.0, 0, 0, 0), "1% CPU is worth a line");
    assert!(worth_logging(0.0, 0, 64 * MB, 0), "memory growing while idle is worth a line");
}

#[test]
fn the_line_carries_children_and_the_machine_state() {
    let usage = rusage_with_cpu(0, 0);
    let mut t = tick(0, 0, 0, Cadence::Live);
    t.children = Children { count: 2, ffmpeg: 1, footprint_bytes: 80 * 1024 * 1024, finished_cpu_secs: 12.25 };
    t.conditions.thermal = "serious";
    t.conditions.memory = "warn";
    let line = format_heartbeat_line(&usage, &usage, std::time::Duration::from_secs(300), &t);
    assert!(
        line.ends_with(
            "rebuilds_started=0 media_done=0 media_queued=0 children=2 ffmpeg=1 child_cpu=12.2s child_footprint=80MB ran=child load1=0 thermal=serious memory=warn"
        ),
        "{line}"
    );
}

/// Real syscalls, macOS only: a child this test spawns is counted.
#[cfg(target_os = "macos")]
#[test]
fn a_running_child_is_counted() {
    let mut child = std::process::Command::new("/bin/sleep").arg("5").spawn().unwrap();
    let children = read_children();
    child.kill().ok();
    child.wait().ok();
    assert!(children.count >= 1 && children.footprint_bytes > 0, "{children:?}");
}

#[test]
fn child_cpu_alone_is_worth_a_line_and_covers_one_check() {
    let zero = rusage_with_cpu(0, 0);
    let mut heartbeat = Heartbeat::new(zero, zero);
    let check = |heartbeat: &mut Heartbeat, child_secs| {
        heartbeat.check(Sample { rusage: zero, children_rusage: rusage_with_cpu(child_secs, 0), media: Default::default(), tick: tick(0, 0, 0, Cadence::Background) })
    };
    assert!(check(&mut heartbeat, 0).is_some(), "the first check logs a baseline");
    let line = check(&mut heartbeat, 6).expect("6s of child CPU in 300s is 2%");
    assert!(line.contains(" cpu=0.0s ") && line.contains(" child_cpu=6.0s "), "{line}");
    assert!(check(&mut heartbeat, 7).is_none(), "1s of child CPU is idle");
    let line = check(&mut heartbeat, 13).expect("6s more");
    assert!(line.contains(" child_cpu=6.0s "), "the skipped check's second is not counted again: {line}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_reports_its_hardware_and_state() {
    let m = machine();
    assert!(m.model != "unknown" && m.cores_p > 0 && m.ram_mb > 1024, "{m:?}");
    let c = conditions();
    assert!(c.thermal != "unknown" && c.memory != "unknown", "{c:?}");
    assert!(["ac", "battery", "ups", "unknown"].contains(&power_source()));
}

#[test]
fn the_line_says_what_picture_work_the_window_held() {
    let zero = rusage_with_cpu(0, 0);
    let mut heartbeat = Heartbeat::new(zero, zero);
    let check = |heartbeat: &mut Heartbeat, queued, finished| {
        let media = moss_build::build::media::image::ImageWork { queued, finished };
        heartbeat.check(Sample { rusage: zero, children_rusage: zero, media, tick: tick(0, 0, 0, Cadence::Background) }).expect("logs")
    };
    let line = check(&mut heartbeat, 902, 600);
    assert!(line.contains(" media_done=600 media_queued=302 "), "{line}");
    for _ in 0..QUIET_CHECKS_BEFORE_LOGGING {
        heartbeat.check(Sample { rusage: zero, children_rusage: zero, media: moss_build::build::media::image::ImageWork { queued: 902, finished: 902 }, tick: tick(0, 0, 0, Cadence::Background) });
    }
    let line = check(&mut heartbeat, 902, 902);
    assert!(line.contains(" media_done=0 media_queued=0 "), "each window counts its own pictures once: {line}");
}

#[test]
fn the_line_names_what_ran_from_a_closed_set() {
    let usage = rusage_with_cpu(0, 0);
    let line = |t: &Tick| format_heartbeat_line(&usage, &usage, std::time::Duration::from_secs(300), t);
    let mut t = tick(0, 0, 0, Cadence::Background);
    t.load1 = 23;
    assert!(line(&t).contains(" ran=none load1=23 "), "{}", line(&t));
    t.builds_started = std::array::from_fn(|i| match TRIGGERS[i] { "full" | "videos-settled" => 1, "content" => 4, _ => 0 });
    t.media_queued = 3;
    assert!(line(&t).contains(" rebuilds_started=6 ") && line(&t).contains(" ran=full+content+videos-settled+media "), "{}", line(&t));
}

#[test]
fn a_started_build_reaches_the_next_line_by_its_trigger() {
    use moss_build::build::BuildTrigger;
    let line = first_line_for_test(Cadence::Live, &[BuildTrigger::ContentOnly(vec![]), BuildTrigger::ImagesSettled { edited: false }]);
    assert!(line.contains(" rebuilds_started=2 ") && line.contains(" ran=content+images-settled"), "{line}");
}

#[test]
fn each_window_counts_its_own_builds() {
    let builds = Builds::new();
    builds.started(&moss_build::build::BuildTrigger::Full);
    assert_eq!(builds.take().iter().sum::<u64>(), 1);
    assert_eq!(builds.take().iter().sum::<u64>(), 0, "a window's take leaves the next one empty");
}

#[test]
fn every_key_the_line_writes_is_one_the_stream_accepts() {
    let usage = rusage_with_cpu(0, 0);
    let line = format_heartbeat_line(&usage, &usage, std::time::Duration::from_secs(300), &tick(0, 0, 0, Cadence::Live));
    let keys: Vec<&str> = line.split(' ').filter_map(|t| t.split_once('=')).map(|(k, _)| k).collect();
    let quantity: Vec<&str> = keys.iter().copied().filter(|k| !["cadence", "ran", "thermal", "memory"].contains(k)).collect();
    assert_eq!(quantity, QUANTITY_KEYS, "the line's quantity keys, in order, are the validator's list");
}
