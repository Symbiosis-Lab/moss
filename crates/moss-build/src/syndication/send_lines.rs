//! What the log says about a send: fixed words and counts.

use super::job::CopyJob;
use super::send::Outcome;

/// What the log says about a job: its shape in counts, never its text.
pub(super) fn job_summary(job: &CopyJob) -> String {
    let Some(copy) = &job.copy else { return job.op.hook().to_string() };
    let cover = copy.article.as_ref().is_some_and(|a| a.cover.is_some());
    let form = serde_json::to_value(copy.form).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    format!("{} · {form} · {} parts · {} pictures · cover {}", job.op.hook(), copy.parts.len(), copy.pictures.len(), if cover { "yes" } else { "no" })
}

/// What the log says about an outcome: fixed words and a count. Its reason and
/// its addresses are the network's and the author's, and stay in the record.
pub(super) fn outcome_summary(outcome: &Outcome) -> String {
    const KEPT: [&str; 3] = ["outcome", "cause", "why"];
    let v = serde_json::to_value(outcome).unwrap_or_default();
    let mut said: Vec<String> = KEPT.iter().filter_map(|k| Some(format!("{k}={}", v[k].as_str()?))).collect();
    if let Some(missing) = v["missing"].as_array() {
        said.push(format!("missing={}", missing.len()));
    }
    said.join(" ")
}
