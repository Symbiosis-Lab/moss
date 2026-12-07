//! The records the support log stream writes itself, formatted from typed
//! fields: codes, counts, timings and listed names, never free text. The
//! perf readings come from `crate::system::resource_heartbeat`.

use crate::system::resource_heartbeat::{Conditions, Session};

/// The `perf.session` record: the machine, the moss build, the machine's
/// state, and the folder's free disk and cloud provider.
pub fn format_session(s: &Session, c: &Conditions, moss_version: &str) -> String {
    let m = &s.machine;
    format!(
        "perf.session model={} cores_p={} cores_e={} ram_mb={} os={} os_version={} moss={} profile={} \
         power={} lpm={} thermal={} memory={} disk_free_mb={} provider={}",
        m.model,
        m.cores_p,
        m.cores_e,
        m.ram_mb,
        std::env::consts::OS,
        m.os_version,
        moss_version,
        moss_build::system::build_profile(),
        s.power,
        c.low_power,
        c.thermal,
        c.memory,
        s.disk_free_mb,
        s.provider,
    )
}

/// The `perf.pressure` line for `now`, when the thermal state, low power
/// mode or memory pressure differs from `last`; `last` becomes `now`. The
/// first reading only sets the baseline, which `perf.session` already carries.
pub fn pressure_change(last: &mut Option<Conditions>, now: Conditions) -> Option<String> {
    let before = last.replace(now)?;
    let changed: Vec<&str> = [
        ("thermal", before.thermal != now.thermal),
        ("lpm", before.low_power != now.low_power),
        ("memory", before.memory != now.memory),
    ]
    .into_iter()
    .filter_map(|(key, differs)| differs.then_some(key))
    .collect();
    if changed.is_empty() {
        return None;
    }
    Some(format!(
        "perf.pressure changed={} thermal={} lpm={} memory={}",
        changed.join(","),
        now.thermal,
        now.low_power,
        now.memory
    ))
}

/// A plugin hook the person started from Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hook {
    Login,
    Logout,
    Process,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Cancelled,
    Failed,
}

/// Why, as far as moss can tell without reading the error's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    None,
    /// A `login` from before `LoginResult`: it did not fail, and said nothing more.
    Legacy,
    /// moss could not run the hook.
    Dispatch,
    /// The plugin said it failed.
    Plugin,
    /// A step of signing out failed.
    Steps,
    /// The hook ended in an error moss cannot attribute.
    Unknown,
}

/// The `plugin.action` record.
pub fn format_action(plugin: &str, hook: Hook, outcome: Outcome, kind: Kind, took: std::time::Duration) -> String {
    let plugin = moss_build::plugins::registry::listed_name(plugin);
    let hook = match hook {
        Hook::Login => "login",
        Hook::Logout => "logout",
        Hook::Process => "process",
    };
    let outcome = match outcome {
        Outcome::Ok => "ok",
        Outcome::Cancelled => "cancelled",
        Outcome::Failed => "failed",
    };
    let kind = match kind {
        Kind::None => "none",
        Kind::Legacy => "legacy",
        Kind::Dispatch => "dispatch",
        Kind::Plugin => "plugin",
        Kind::Steps => "steps",
        Kind::Unknown => "unknown",
    };
    format!("plugin.action plugin={plugin} hook={hook} outcome={outcome} kind={kind} dur={}", duration_range(took))
}

/// A record `stream::record` accepts: built only by the formatters below,
/// so no caller can hand the stream free text.
pub struct Line(String);

impl Line {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A code or a key: anything else could be someone's text.
fn code_word(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// A unit enum's serde name, or a tagged one's code fields in `keys`.
fn codes(value: &impl serde::Serialize, keys: &[&str]) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(code)) if code_word(&code) => code,
        Ok(serde_json::Value::Object(fields)) => keys
            .iter()
            .filter_map(|k| fields.get(*k).and_then(|v| v.as_str()).filter(|v| code_word(v)).map(|v| format!("{k}={v}")))
            .collect::<Vec<_>>()
            .join(" "),
        _ => "unknown".into(),
    }
}

/// A publish's stage, streamed once each time it changes.
pub fn format_publish_stage(stage: &moss_build::deploy::progress::DeployStage, total: u32) -> Line {
    Line(format!("publish.stage stage={} total={total}", codes(stage, &[])))
}

/// A send of a post's copies starting: one channel's copy, or the post's.
pub fn format_send_start(only_channel: Option<&str>, check_pages: bool) -> Line {
    let channel = only_channel.map_or("all", moss_build::plugins::registry::listed_name);
    Line(format!("syndication.send start channel={channel} check_pages={check_pages}"))
}

/// How a send ended: `busy` when another send held the folder's turn.
pub fn format_send_end(outcome: &'static str, copies: usize, took: std::time::Duration) -> Line {
    Line(format!("syndication.send end outcome={outcome} copies={copies} ms={}", took.as_millis()))
}

/// A channel's `publish_copy` starting (`outcome=sending`) or ending.
pub fn format_copy(sent: &moss_build::syndication::send::Sent) -> Line {
    let channel = moss_build::plugins::registry::listed_name(&sent.channel);
    Line(format!("syndication.copy channel={channel} {}", codes(&sent.outcome, &["outcome", "why", "cause"])))
}

/// A range, not a count: a sign-in's time is mostly the person's own pace on
/// the provider's page, which the stream must not record. The minute edge is
/// the login watchdog's.
fn duration_range(took: std::time::Duration) -> &'static str {
    match took.as_secs() {
        0 => "<1s",
        1..=9 => "<10s",
        10..=59 => "<1m",
        _ => "1m+",
    }
}

/// The outcome of a `login` run, never its message.
pub fn login_outcome(signed: &Result<moss_build::plugins::manager::accounts::SignedIn, String>) -> (Outcome, Kind) {
    use moss_build::plugins::manager::accounts::LoginOutcome;
    match signed {
        Err(_) => (Outcome::Failed, Kind::Dispatch),
        Ok(s) => match s.outcome {
            LoginOutcome::Completed(_) => (Outcome::Ok, Kind::None),
            LoginOutcome::Unsaid => (Outcome::Ok, Kind::Legacy),
            LoginOutcome::Cancelled => (Outcome::Cancelled, Kind::None),
            LoginOutcome::Failed { .. } => (Outcome::Failed, Kind::Plugin),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_names_only_a_plugin_moss_lists() {
        let took = std::time::Duration::from_millis(1234);
        let shipped = crate::plugins::bundled_embed::seed().names[0];
        assert_eq!(
            format_action(shipped, Hook::Login, Outcome::Failed, Kind::Plugin, took),
            format!("plugin.action plugin={shipped} hook=login outcome=failed kind=plugin dur=<10s")
        );
        for name in ["my-private-blog", "Matters", "../x", ""] {
            let line = format_action(name, Hook::Process, Outcome::Ok, Kind::None, took);
            assert!(line.starts_with("plugin.action plugin=other hook=process "), "{line}");
        }
    }

    #[test]
    fn a_stage_streams_as_its_code() {
        use moss_build::deploy::progress::DeployStage;
        assert_eq!(format_publish_stage(&DeployStage::Uploading, 40).0, "publish.stage stage=uploading total=40");
    }

    #[test]
    fn a_copy_streams_its_listed_channel_and_codes_never_its_reason() {
        use moss_build::syndication::record::Cause;
        use moss_build::syndication::send::{HeldWhy, Outcome as Copy, Sent};
        let shipped = crate::plugins::bundled_embed::seed().names[0];
        let sent = |channel: &str, outcome| Sent { source_path: "posts/tide.md".into(), channel: channel.into(), outcome, write_back: None };
        let held = sent(shipped, Copy::Held { why: HeldWhy::SignedOut, reason: "mira@example.org".into() });
        assert_eq!(format_copy(&held).0, format!("syndication.copy channel={shipped} outcome=held why=signed_out"));
        let refused = sent("my-private-blog", Copy::Refused { cause: Cause::Auth, reason: "token for mira".into() });
        assert_eq!(format_copy(&refused).0, "syndication.copy channel=other outcome=refused cause=auth");
        let handed = sent(shipped, Copy::HandedOff { text: "the whole post".into(), open_url: None, missing: vec!["Mira Vale".into()], scheduled: true, unread: true });
        assert_eq!(format_copy(&handed).0, format!("syndication.copy channel={shipped} outcome=handed_off"));
        assert_eq!(format_send_start(Some(shipped), true).0, format!("syndication.send start channel={shipped} check_pages=true"));
        assert_eq!(format_send_start(Some("Mira's"), false).0, "syndication.send start channel=other check_pages=false");
        let free_text = serde_json::json!({"outcome": "held", "why": "Mira wrote this", "cause": "auth"});
        assert_eq!(codes(&free_text, &["outcome", "why", "cause"]), "outcome=held cause=auth", "a keyed field holding text is dropped");
        assert_eq!(codes(&"Mira wrote this", &[]), "unknown");
    }

    #[test]
    fn a_duration_is_streamed_as_one_of_four_ranges() {
        let ms = std::time::Duration::from_millis;
        for (took, want) in [(0, "<1s"), (999, "<1s"), (1000, "<10s"), (9999, "<10s"), (10_000, "<1m"), (59_999, "<1m"), (60_000, "1m+"), (3_600_000, "1m+")] {
            assert_eq!(duration_range(ms(took)), want, "{took} ms");
        }
    }

    #[test]
    fn a_login_outcome_keeps_no_text() {
        use moss_build::plugins::manager::accounts::{LoginOutcome, SignedIn};
        let failed = Ok(SignedIn { outcome: LoginOutcome::Failed { message: "secret".into() }, newly_bound: false });
        assert_eq!(login_outcome(&failed), (Outcome::Failed, Kind::Plugin));
        let cancelled = Ok(SignedIn { outcome: LoginOutcome::Cancelled, newly_bound: false });
        assert_eq!(login_outcome(&cancelled), (Outcome::Cancelled, Kind::None));
        assert_eq!(login_outcome(&Err("secret".into())), (Outcome::Failed, Kind::Dispatch));
        let unsaid = Ok(SignedIn { outcome: LoginOutcome::Unsaid, newly_bound: true });
        assert_eq!(login_outcome(&unsaid), (Outcome::Ok, Kind::Legacy));
        let account = serde_json::from_value(serde_json::json!({ "id": "someone@example.org", "name": "Someone" })).unwrap();
        let completed = Ok(SignedIn { outcome: LoginOutcome::Completed(account), newly_bound: true });
        assert_eq!(login_outcome(&completed), (Outcome::Ok, Kind::None));
    }

    #[test]
    fn the_session_line_carries_every_key_and_nothing_a_scrub_would_change() {
        let folder = tempfile::tempdir().unwrap();
        let line = format_session(&crate::system::resource_heartbeat::session(folder.path()), &crate::system::resource_heartbeat::conditions(), "0.15.21");
        for key in [
            "model", "cores_p", "cores_e", "ram_mb", "os", "os_version", "moss", "profile", "power", "lpm", "thermal",
            "memory", "disk_free_mb", "provider",
        ] {
            assert_eq!(line.matches(&format!(" {key}=")).count(), 1, "{key} in {line}");
        }
        assert!(line.starts_with("perf.session "), "{line}");
        assert!(!line.contains('/'), "{line}");
        assert!(line.split_whitespace().all(|kv| kv.contains('=') || kv == "perf.session"), "{line}");
        assert_eq!(crate::scrub::scrub_paths(&crate::scrub::scrub_pii(&line)), line);
        let digit_run = line.split(|c: char| !c.is_ascii_digit()).map(str::len).max().unwrap_or(0);
        assert!(digit_run < 13, "{line}");
    }

    #[test]
    fn pressure_is_reported_on_change_only() {
        let calm = Conditions { low_power: false, thermal: "nominal", memory: "normal" };
        let mut last = None;
        assert_eq!(pressure_change(&mut last, calm), None, "the first reading is the baseline");
        assert_eq!(pressure_change(&mut last, calm), None);
        let hot = Conditions { thermal: "serious", ..calm };
        assert_eq!(
            pressure_change(&mut last, hot).as_deref(),
            Some("perf.pressure changed=thermal thermal=serious lpm=false memory=normal")
        );
        assert_eq!(pressure_change(&mut last, hot), None, "still hot is no news");
        let squeezed = Conditions { low_power: true, memory: "warn", ..hot };
        assert_eq!(
            pressure_change(&mut last, squeezed).as_deref(),
            Some("perf.pressure changed=lpm,memory thermal=serious lpm=true memory=warn")
        );
        assert!(pressure_change(&mut last, calm).unwrap().starts_with("perf.pressure changed=thermal,lpm,memory "));
    }

    #[test]
    fn the_provider_is_an_id_and_never_the_folder() {
        let machine = crate::system::resource_heartbeat::Machine {
            model: "Mac14,2".into(),
            cores_p: 4,
            cores_e: 4,
            ram_mb: 16384,
            os_version: "26.1.0".into(),
        };
        let s = Session { machine, power: "ac", disk_free_mb: 51200, provider: "google_drive" };
        let c = Conditions { low_power: false, thermal: "nominal", memory: "normal" };
        let line = format_session(&s, &c, "0.15.21");
        assert!(line.contains(" provider=google_drive"), "{line}");
        assert!(line.contains(" model=Mac14,2 cores_p=4 cores_e=4 ram_mb=16384 "), "{line}");
    }
}
