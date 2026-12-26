// CRITICAL: every type that crosses the Tauri command boundary (return
// value, argument, or transitively referenced) MUST derive specta::Type.
// Without it, `cargo run --bin generate-bindings` fails or emits broken
// TS. Convention is enforced everywhere else in moss — see e.g.
// domain/config.rs.
//
// Wire-format note: the server's `/subscribers` and `/sent` endpoints use
// INCONSISTENT casing for the date field — `subscribedAt` (camelCase) for
// subscribers, `sent_at` (snake_case) for sends. The Rust field names below
// stay snake_case (idiomatic); `#[serde(rename = ...)]` bridges to whatever
// shape the server emits. Both date fields are kept as `String` rather than
// `DateTime<Utc>` so we can accept the date-only `YYYY-MM-DD` form that
// the server returns from `subscribedAt` without forcing RFC3339 parsing.
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Subscriber {
    pub email: String,
    pub scope: String,
    pub status: SubscriberStatus,
    #[serde(rename = "subscribedAt")]
    pub subscribed_at: String,
    /// True for subscribers migrated from the pre-scope schema (CSV row was
    /// `email,subscribed_at` only). Resolver falls through these rows to every
    /// scope-tagged send so existing readers don't go silent during the
    /// migration window. Default false for newly-collected subscribers.
    #[serde(default, rename = "legacyPreScope")]
    pub legacy_pre_scope: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SubscriberStatus {
    Pending, Confirmed, Unverified, Bounced, Complained, Unsubscribed,
    /// Local Ghost readers. Neither state belongs to the sendable audience.
    Queued, Uncertain,
    /// The newsletter service has withheld delivery.
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum OutboxOp {
    Add { id: String, ts: i64, email: String, scope: String },
    Remove { id: String, ts: i64, email: String },
    SetScope { id: String, ts: i64, email: String, scope: String },
    Import { id: String, ts: i64, rows: Vec<ImportRow>, mode: ImportMode },
}

impl OutboxOp {
    pub fn id(&self) -> &str {
        match self {
            Self::Add { id, .. } | Self::Remove { id, .. }
            | Self::SetScope { id, .. } | Self::Import { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ImportRow { pub email: String, pub scope: String }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode { Trusted }

// v1 wire shape for article sends to the server. The server's
// `normalizeArticleSend()` accepts this layout. The deprecated `description`
// field is retained — and only retained — for the rollout window so a moss
// client running ahead of an older server deploy still carries a preheader.
// Remove `description` and its `#[allow(deprecated)]` callers once all
// production server deploys read `preview`. See the per-field doc-comments
// for the v2-vs-deprecated split.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ArticleSend {
    pub site_id: String,
    pub article_id: String,
    pub send_id: String,
    pub title: String,
    /// Subject line — from the composer (seeded from the page title). Always populated.
    pub subject: String,
    /// Inbox preheader — from the composer (seeded from the page description). May be empty.
    pub preview: String,
    /// From-name for the send envelope. v1: caller passes the root
    /// `site_name`; per-scope resolution (multi-lang sites) lands with
    /// Not set until the build's page set is in scope here.
    pub from_name: String,
    pub body_html: String,
    /// Plain-text multipart fallback. Captured from the second return of
    /// `render_email_html`.
    pub body_text: String,
    /// URL the recipient can click to read the article on the web. Always
    /// populated; a "Read on the web" link is prepended to body_html /
    /// body_text at send time.
    pub read_on_web_url: String,
    /// Renamed from `article_lang`. Top-level folder for v1 (en/zh/...);
    /// section folder for v2. Empty string for single-language sites.
    pub article_scope: String,
    /// DEPRECATED — preserved only for the moss-on-old-server rollout window.
    /// `preview` is the authoritative preheader source. The server prefers
    /// `preview` when non-empty and falls back to `description` only when
    /// `preview` is empty. Drop this field in the next minor release once
    /// all production server deploys have read-`preview` support.
    #[deprecated(note = "Use `preview` instead; this field exists only for the moss-on-old-seta rollout window. Remove in the next minor release once seta is stable in production.")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub audience: Audience,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum Audience {
    All,
    Scope(String),
    Test(String),
    /// A send to `base` minus `addresses`. `base` is `All` or `Scope`; the
    /// server rejects any other base.
    Except(Exclusion),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Exclusion {
    pub base: Box<Audience>,
    pub addresses: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SyncResult {
    pub applied: Vec<String>,
    pub rejected: Vec<RejectedOp>,
    pub partial: Vec<PartialResult>,
    pub state: Vec<Subscriber>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RejectedOp { pub id: String, pub reason: String }

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct PartialResult {
    pub op_id: String,
    pub rows_applied: u32,
    pub rows_remaining: u32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SendResult {
    pub recipient_count: u32,
    pub send_id: String,
    pub deduped: bool,
    /// Addresses the server actually left out (those that were in the base audience).
    #[serde(default)]
    pub left_out: Vec<String>,
    /// Base audience size before subtraction; absent from older servers.
    #[serde(default)]
    pub audience_size: Option<u32>,
    /// `Sending` when the server answered before the send finished; then
    /// `recipient_count` is the readers mailed so far. Absent from servers
    /// that finish every send inside the request.
    #[serde(default)]
    pub state: Option<SendState>,
    /// Days until the last reader has it, today included; the server's estimate while `Sending`.
    #[serde(default)]
    pub days_left: Option<u32>,
    /// Why the server holds a `Failed` send for review; sending the post again does not resume it.
    #[serde(default)]
    pub held_reason: Option<String>,
}

/// What the server expects of a send that has not been made.
#[derive(Debug, Deserialize)]
pub struct SendEstimate {
    /// Days until the last reader has it, today included.
    pub days: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SendState {
    /// Going out, or waiting to retry after the mail provider refused for now.
    Sending,
    Sent,
    /// The provider kept refusing, and sending the post again resumes it; or held, see `held_reason`.
    Failed,
    #[serde(other)]
    Unknown,
}

/// One send's state, from `GET /api/sites/{site}/email/sends/{send_id}`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SendProgress {
    pub send_id: String,
    pub state: SendState,
    /// Readers mailed so far, or in all once `Sent`.
    pub recipient_count: u32,
    #[serde(default)]
    pub audience_size: Option<u32>,
    /// Attempts the provider refused; above zero while `Sending` means waiting to retry.
    #[serde(default)]
    pub attempts: u32,
    /// As in `SendResult`.
    #[serde(default)]
    pub days_left: Option<u32>,
    /// As in `SendResult`.
    #[serde(default)]
    pub held_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SentRecord {
    pub send_id: String,
    pub article_id: String,
    pub audience: Audience,
    // A record without `status` predates the field and was a finished send.
    #[serde(default = "default_sent_status_confirmed")]
    pub status: SentStatus,
    pub recipient_count: Option<u32>,
    // String (not DateTime<Utc>) for parity with Subscriber.subscribed_at
    // and to accept whatever shape the server returns without parser fragility.
    pub sent_at: String,
    #[serde(default)]
    pub left_out: Vec<String>,
    #[serde(default)]
    pub audience_size: Option<u32>,
}

fn default_sent_status_confirmed() -> SentStatus {
    SentStatus::Confirmed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SentStatus {
    InFlight,
    Confirmed,
    /// A status this build does not know (a newer server's). Never re-sent.
    #[serde(other)]
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sent_list_with_an_unknown_status_still_parses() {
        let json = r#"[
            {"send_id":"a","article_id":"x","audience":{"type":"all"},"status":"confirmed","recipient_count":3,"sent_at":"2026-11-02"},
            {"send_id":"b","article_id":"y","audience":{"type":"all"},"status":"scheduled","recipient_count":null,"sent_at":"2026-11-03"}
        ]"#;
        let sends: Vec<SentRecord> = serde_json::from_str(json).unwrap();
        assert_eq!(sends[0].status, SentStatus::Confirmed);
        assert_eq!(sends[1].status, SentStatus::Unknown);
    }

    #[test]
    fn a_send_still_going_out_says_so_and_older_answers_do_not() {
        let r: SendResult = serde_json::from_str(r#"{"recipient_count":100,"send_id":"s","deduped":false,"state":"sending","audience_size":120}"#).unwrap();
        assert_eq!(r.state, Some(SendState::Sending));
        let r: SendResult = serde_json::from_str(r#"{"recipient_count":3,"send_id":"s","deduped":false}"#).unwrap();
        assert_eq!(r.state, None);
        let r: SendResult = serde_json::from_str(r#"{"recipient_count":3,"send_id":"s","deduped":false,"state":"scheduled"}"#).unwrap();
        assert_eq!(r.state, Some(SendState::Unknown));
    }

    #[test]
    fn outbox_op_serde_roundtrip() {
        let op = OutboxOp::Add {
            id: "abc-123".into(), ts: 1716_000_000_000,
            email: "a@x.com".into(), scope: "en".into(),
        };
        let json = serde_json::to_string(&op).unwrap();
        let back: OutboxOp = serde_json::from_str(&json).unwrap();
        assert_eq!(op, back);
    }

    #[test]
    fn audience_serde() {
        let a = Audience::Scope("zh-hans".into());
        let json = serde_json::to_string(&a).unwrap();
        assert!(json.contains(r#""type":"scope""#));
        assert!(json.contains(r#""value":"zh-hans""#));
    }

    #[test]
    fn except_audience_wire_shape() {
        let aud = Audience::Except(Exclusion {
            base: Box::new(Audience::Scope("en".into())),
            addresses: vec!["a@x.com".into(), "b@y.org".into()],
        });
        let json = serde_json::to_value(&aud).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"type":"except","value":{"base":{"type":"scope","value":"en"},"addresses":["a@x.com","b@y.org"]}})
        );
        assert_eq!(serde_json::from_value::<Audience>(json).unwrap(), aud);
    }

    #[test]
    fn send_result_and_sent_record_accept_responses_without_left_out() {
        let r: SendResult = serde_json::from_str(r#"{"recipient_count":3,"send_id":"s","deduped":false}"#).unwrap();
        assert!(r.left_out.is_empty() && r.audience_size.is_none());
        let r: SendResult = serde_json::from_str(r#"{"recipient_count":3,"send_id":"s","deduped":false,"left_out":["a@x.com"],"audience_size":4}"#).unwrap();
        assert_eq!((r.left_out, r.audience_size), (vec!["a@x.com".to_string()], Some(4)));
        let json = r#"{"send_id":"id","article_id":"a.md","audience":{"type":"all"},"recipient_count":7,"sent_at":"t","left_out":["b@y.org"],"audience_size":8}"#;
        let r: SentRecord = serde_json::from_str(json).unwrap();
        assert_eq!((r.left_out, r.audience_size), (vec!["b@y.org".to_string()], Some(8)));
    }

    #[test]
    fn subscriber_deserializes_camelcase() {
        // The server's /subscribers endpoint emits `subscribedAt` (camelCase).
        // The Rust field is `subscribed_at` with #[serde(rename)]. The scope
        // field replaces the old `lang` field.
        let json = r#"{"email":"a@x.com","scope":"en","status":"confirmed","subscribedAt":"2026-04-01","legacyPreScope":false}"#;
        let s: Subscriber = serde_json::from_str(json).expect("deserialize");
        assert_eq!(s.scope, "en");
        assert_eq!(s.subscribed_at, "2026-04-01");
        assert!(!s.legacy_pre_scope);
        // Roundtrip: serialization must emit camelCase too.
        let back = serde_json::to_string(&s).expect("serialize");
        assert!(back.contains("\"scope\":\"en\""));
        assert!(back.contains("\"subscribedAt\":\"2026-04-01\""), "got {}", back);
        assert!(back.contains("\"legacyPreScope\":false"));
    }

    #[test]
    fn sent_record_status_defaults_to_confirmed() {
        // The server's /sent endpoint did not always include `status`. Pre-existing
        // wire payloads must still deserialize, defaulting to Confirmed.
        let json = r#"{"send_id":"id","article_id":"a.md","audience":{"type":"all"},"recipient_count":7,"sent_at":"2026-05-21T00:00:00Z"}"#;
        let r: SentRecord = serde_json::from_str(json).expect("deserialize");
        assert_eq!(r.status, SentStatus::Confirmed);
    }

    #[test]
    fn article_send_v1_wire_shape() {
        // ArticleSend grew subject/preview/from_name/body_text/
        // read_on_web_url; article_lang renamed to article_scope. The server's
        // normalizeArticleSend() accepts this shape.
        // Suppress deprecation warning on `description`: the field exists
        // only for the moss-on-old-server rollout window and is intentionally
        // exercised here so we don't drop it before server deploys are stable.
        #[allow(deprecated)]
        let send = ArticleSend {
            site_id: "site".into(),
            article_id: "a.md".into(),
            send_id: "id-1".into(),
            title: "Hello".into(),
            subject: "Hello — newsletter".into(),
            preview: "First peek".into(),
            from_name: "Chao Xi".into(),
            body_html: "<p>hi</p>".into(),
            body_text: "hi".into(),
            read_on_web_url: "https://example.com/a".into(),
            article_scope: "en".into(),
            description: Some("First peek".into()),
            audience: Audience::Scope("en".into()),
        };
        let json = serde_json::to_string(&send).expect("serialize");
        // New field names present.
        assert!(json.contains(r#""subject":"Hello — newsletter""#), "got {}", json);
        assert!(json.contains(r#""preview":"First peek""#), "got {}", json);
        assert!(json.contains(r#""from_name":"Chao Xi""#), "got {}", json);
        assert!(json.contains(r#""body_text":"hi""#), "got {}", json);
        assert!(json.contains(r#""read_on_web_url":"https://example.com/a""#), "got {}", json);
        assert!(json.contains(r#""article_scope":"en""#), "got {}", json);
        // article_lang is gone (renamed).
        assert!(!json.contains("\"article_lang\""), "article_lang must be removed; got {}", json);
        // Round-trip.
        let back: ArticleSend = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.subject, "Hello — newsletter");
        assert_eq!(back.preview, "First peek");
        assert_eq!(back.from_name, "Chao Xi");
        assert_eq!(back.body_text, "hi");
        assert_eq!(back.read_on_web_url, "https://example.com/a");
        assert_eq!(back.article_scope, "en");
    }

    #[test]
    fn article_send_description_skipped_when_none() {
        // The deprecated `description` field carries an explicit
        // skip_serializing_if so moss-on-new-server sends omit it.
        #[allow(deprecated)]
        let send = ArticleSend {
            site_id: "site".into(),
            article_id: "a.md".into(),
            send_id: "id-1".into(),
            title: "Hello".into(),
            subject: "Hello".into(),
            preview: String::new(),
            from_name: "Chao Xi".into(),
            body_html: String::new(),
            body_text: String::new(),
            read_on_web_url: "https://example.com/a".into(),
            article_scope: String::new(),
            description: None,
            audience: Audience::All,
        };
        let json = serde_json::to_string(&send).expect("serialize");
        assert!(!json.contains("\"description\""), "description must be skipped when None; got {}", json);
    }
}

/// A question as the subscribe form published it (`subscribe.fields`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FormQuestion {
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
    /// On a choice's "Other" box: the question it belongs to.
    #[serde(default)]
    pub other_of: Option<String>,
}

/// What became of a response's answers on the way to the newsletter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ResponseDelivery {
    Sent,
    Sending,
    Failed,
    Replaced,
    Unconfirmed,
}

/// One subscribe form (one edition's block) and its responses so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FormSummary {
    pub scope: String,
    pub pages: Vec<String>,
    pub responses: u32,
    pub not_sent: u32,
    pub questions: Option<Vec<FormQuestion>>,
    pub sent_to: Option<FormDestination>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FormDestination {
    pub provider: String,
    pub list: String,
}

/// One response. Each answer is a list: one choice per item, a text answer as
/// a list of one, an unanswered question as an empty list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FormResponse {
    pub id: String,
    /// Unix seconds.
    pub at: u32,
    pub page: Option<String>,
    #[serde(deserialize_with = "answer_lists")]
    pub answers: std::collections::BTreeMap<String, Vec<String>>,
    pub questions: Option<Vec<FormQuestion>>,
    pub delivery: Option<ResponseDelivery>,
    pub revision: Option<u32>,
    pub subscriber: Option<String>,
}

fn answer_lists<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<std::collections::BTreeMap<String, Vec<String>>, D::Error> {
    use serde_json::Value;
    let raw: std::collections::BTreeMap<String, Value> = Deserialize::deserialize(d)?;
    Ok(raw
        .into_iter()
        .map(|(k, v)| {
            let list = match v {
                Value::String(s) if s.is_empty() => vec![],
                Value::String(s) => vec![s],
                Value::Array(items) => items
                    .into_iter()
                    .filter_map(|i| i.as_str().map(str::to_owned))
                    .collect(),
                Value::Null => vec![],
                other => vec![other.to_string()],
            };
            (k, list)
        })
        .collect())
}
