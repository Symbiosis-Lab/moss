//! Real ffmpeg for the tests that encode: no ffmpeg is a named skip, and
//! ffmpeg that can't make a source is a failure (moss could not encode video
//! on that machine either).

use std::process::Command;

/// `"ffmpeg"` when it runs; otherwise the calling test is named as skipped and returns.
#[track_caller]
pub fn ffmpeg_or_skip() -> Option<String> {
    let runs = Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success());
    if !runs {
        crate::skipped::skipped("ffmpeg not on PATH");
    }
    runs.then(|| "ffmpeg".to_string())
}

/// Run an ffmpeg command that makes a test source; a failure panics with ffmpeg's own error.
pub fn make_source(cmd: &mut Command) {
    let out = cmd.output().unwrap_or_else(|e| panic!("could not run {cmd:?}: {e}"));
    assert!(out.status.success(), "{cmd:?} failed: {}", String::from_utf8_lossy(&out.stderr));
}
