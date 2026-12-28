//! Single-site email requests use the shared signed seta transport.

use crate::domain::seta::client::{MossSetaClient, SetaError, BATCH_CONFLICT};
use crate::email::types::*;
use crate::identity::Identity;
use serde::{Deserialize, Serialize};

/// Email channel client for a single site.
///
/// Construct once per (site, identity) pair; cheap to clone via the inner
/// `MossSetaClient`.
pub struct EmailClient {
    site_id: String,
    inner: MossSetaClient,
    pinned_origin: bool,
}

#[derive(Serialize)]
struct BatchReq<'a> {
    ops: &'a [OutboxOp],
}

#[derive(Deserialize)]
struct ListSubscribersResp {
    subscribers: Vec<Subscriber>,
}

#[derive(Deserialize)]
struct FormsResp {
    forms: Vec<FormSummary>,
}

#[derive(Deserialize)]
struct FormResponsesResp {
    responses: Vec<FormResponse>,
}

#[derive(Deserialize)]
struct RetryResp {
    outcome: String,
}

#[derive(Serialize)]
struct Empty {}

#[derive(Deserialize)]
struct SentListResp {
    sends: Vec<SentRecord>,
}

pub(crate) const IMPORT_STATEMENT: &str = "These people agreed to get letters from me.";
const IMPORT_ERROR: &str = "Could not verify the subscriber import response.";
const IMPORT_LIMIT: usize = 10_000;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Default)]
pub(crate) struct ImportAudience {
    #[serde(default)]
    pub audience_id: String,
    #[serde(default)]
    pub audience_revision: String,
}

impl ImportAudience {
    fn valid(&self) -> bool {
        [&self.audience_id, &self.audience_revision].iter().all(|s|
            s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')))
    }
}

#[derive(Deserialize, Clone)]
pub(crate) struct ImportCapability {
    pub version: usize,
    pub site_id: String,
    pub incarnation: String,
    #[serde(flatten)]
    pub audience: ImportAudience,
    pub owner_email: String,
    pub scopes: Vec<String>,
    pub statement: String,
    pub max_rows: usize,
    pub ready: bool,

}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum ImportAuthority {
    Migration { intent: String, handoff_id: String, intent_at: String },
    Manual { statement: String, statement_at: String },
}

impl ImportAuthority {
    fn valid_for(&self, source: &str) -> bool {
        match self {
            Self::Migration { intent, handoff_id, intent_at } => matches!((source, intent.as_str()),
                ("import:ghost", "migrate_subscribers") | ("paste" | "import:csv", "import_subscribers"))
                && utc(intent_at) && handoff_id.len() == 64
                && handoff_id.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')),
            Self::Manual { statement, statement_at } => matches!(source, "import:csv" | "paste")
                && statement == IMPORT_STATEMENT && utc(statement_at),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct ImportBatch {
    pub version: usize,
    pub site_id: String,
    pub incarnation: String,
    #[serde(flatten)]
    pub audience: ImportAudience,
    pub batch_id: String,
    pub scope: String,
    #[serde(flatten)]
    pub authority: ImportAuthority,
    pub source: String,
    pub rows: Vec<TransferRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_of: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct TransferRow {
    pub email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscribed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppressed: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct ImportReceipt {
    pub version: usize,
    pub site_id: String,
    pub incarnation: String,
    #[serde(flatten)]
    pub audience: ImportAudience,
    pub batch_id: String,
    pub scope: String,
    pub results: Vec<ImportResult>,
    pub replayed: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct ImportResult {
    pub index: usize,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<String>,
}

#[derive(Deserialize)]
struct ImportState {
    site_id: String,
    incarnation: String,
    #[serde(flatten)]
    audience: ImportAudience,
    subscribers: Vec<ImportSubscriber>,
}

#[derive(Deserialize)]
struct ImportSubscriber {
    #[serde(flatten)]
    subscriber: Subscriber,
    sendable: bool,
    held: bool,
}

fn utc(value: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(value).is_ok_and(|date| date.offset().local_minus_utc() == 0)
}

fn import_id(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| id.get_version_num() == 4 && id.get_variant() == uuid::Variant::RFC4122 && id.to_string() == value)
}

impl ImportBatch {
    pub(crate) fn valid_for(&self, site_id: &str) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.version == 1 && self.site_id == site_id && !self.incarnation.trim().is_empty()
            && import_id(&self.batch_id) && self.scope.is_empty()
            && self.authority.valid_for(&self.source) && self.audience.valid() && (1..=IMPORT_LIMIT).contains(&self.rows.len())
            && self.retry_of.as_ref().is_none_or(|id| id != &self.batch_id && import_id(id))
            && self.rows.iter().all(|row| {
                matches!((row.subscribed, row.suppressed.as_deref()),
                    (Some(true), None) | (None, Some("unsubscribed" | "bounced" | "complained")))
                    && moss_build::identity::verify_email::validate_email(&row.email).is_ok()
                    && !row.email.chars().any(|c| matches!(c, ',' | '"' | '\u{feff}') || c < ' ')
                    && row.email.to_lowercase().encode_utf16().count() <= 254
                    && seen.insert(row.email.to_lowercase())
            })
    }
}

impl ImportReceipt {
    fn checked(self, batch: &ImportBatch) -> Result<Self, String> {
        if self.version != batch.version || self.site_id != batch.site_id || self.incarnation != batch.incarnation
            || self.audience != batch.audience || self.batch_id != batch.batch_id || self.scope != batch.scope || self.results.len() != batch.rows.len()
            || self.results.iter().enumerate().any(|(index, row)| {
                row.index != index || !matches!(row.status.as_str(), "added" | "listed" | "suppressed" | "skipped" | "deferred" | "held")
                    || row.retry_at.as_deref().is_some_and(|time| row.status != "deferred" || !utc(time))
                    || row.reason.as_deref().is_some_and(|reason| reason.contains('@') || reason.chars().any(char::is_control))
            })
        {
            return Err(IMPORT_ERROR.into());
        }
        Ok(self)
    }
}

impl EmailClient {
    /// Build an EmailClient bound to `site_id`, signing with `identity`,
    /// routing the inner seta client through `env`.
    ///
    /// `MossSetaClient::for_environment` resolves the seta base URL from the
    /// project's `HostingEnvironment` (production → api.mosspub.com, staging
    /// → the staging endpoint, or `MOSS_SETA_URL` override for tests).
    pub fn new(
        site_id: String,
        identity: &Identity,
        env: &crate::domain::types::HostingEnvironment,
    ) -> Self {
        Self {
            site_id,
            inner: MossSetaClient::for_environment(identity, env),
            pinned_origin: false,
        }
    }

    /// Private subscriber transfers must not follow a process-wide server override.
    pub(crate) fn for_import(site_id: String, identity: &Identity, env: &crate::domain::types::HostingEnvironment) -> Self {
        Self {
            site_id,
            inner: MossSetaClient::with_identity_and_url(identity, env.seta_url()),
            pinned_origin: true,
        }
    }

    #[cfg(test)]
    pub(crate) fn at(site_id: &str, identity: &Identity, url: &str) -> Self {
        Self { site_id: site_id.into(), inner: MossSetaClient::with_identity_and_url(identity, url), pinned_origin: true }
    }

    fn import_path(&self, batch: Option<&ImportBatch>) -> Result<String, String> {
        if !self.pinned_origin || moss_build::deploy::validate_site_id(&self.site_id).is_err()
            || batch.is_some_and(|b| !b.valid_for(&self.site_id)) {
            return Err(IMPORT_ERROR.into());
        }
        Ok(self.path("/subscribers/imports"))
    }

    pub(crate) async fn import_capability(&self, migrating: bool) -> Result<ImportCapability, String> {
        let mut path = self.import_path(None)?;
        if migrating { path.push_str("?intent=migrate_subscribers&scope="); }
        let capability: ImportCapability = self.inner.get_json(&path).await.map_err(|_| IMPORT_ERROR)?;
        self.check_capability(capability)
    }

    fn check_capability(&self, capability: ImportCapability) -> Result<ImportCapability, String> {
        if capability.version != 1 || capability.site_id != self.site_id || capability.incarnation.trim().is_empty()
            || moss_build::identity::verify_email::validate_email(&capability.owner_email).is_err()
            || !capability.audience.valid() || capability.scopes != [""] || capability.statement != IMPORT_STATEMENT
            || !(1..=IMPORT_LIMIT).contains(&capability.max_rows) {
            return Err(IMPORT_ERROR.into());
        }
        Ok(capability)
    }

    /// `None` when the service refused this batch alone; others may still go.
    pub(crate) async fn submit_import(&self, batch: &ImportBatch) -> Result<Option<ImportReceipt>, String> {
        let path = self.import_path(Some(batch))?;
        match self.inner.post_json::<_, ImportReceipt>(&path, batch).await {
            Ok(receipt) => receipt.checked(batch).map(Some),
            Err(SetaError::Api { status: 409, message }) if message == BATCH_CONFLICT => Ok(None),
            Err(_) => Err(IMPORT_ERROR.into()),
        }
    }

    pub(crate) async fn import_receipt(&self, batch: &ImportBatch) -> Result<Option<ImportReceipt>, String> {
        let path = format!("{}/{}", self.import_path(Some(batch))?, batch.batch_id);
        match self.inner.get_json::<ImportReceipt>(&path).await {
            Ok(receipt) if receipt.replayed => receipt.checked(batch).map(Some),
            Err(SetaError::Api { status: 404, .. }) => Ok(None),
            _ => Err(IMPORT_ERROR.into()),
        }
    }

    pub(crate) async fn import_state(&self, incarnation: &str, audience: &ImportAudience) -> Result<Vec<Subscriber>, String> {
        let path = format!("{}-state", self.import_path(None)?);
        let state: ImportState = self.inner.get_json(&path).await.map_err(|_| IMPORT_ERROR)?;
        if &state.audience != audience || !audience.valid() || state.site_id != self.site_id || incarnation.trim().is_empty() || state.incarnation != incarnation {
            return Err(IMPORT_ERROR.into());
        }
        let mut seen = std::collections::HashSet::new();
        let mut rows = Vec::with_capacity(state.subscribers.len());
        for ImportSubscriber { mut subscriber, sendable, held } in state.subscribers {
            if (sendable && held) || moss_build::identity::verify_email::validate_email(&subscriber.email).is_err()
                || !seen.insert(subscriber.email.to_lowercase()) {
                return Err(IMPORT_ERROR.into());
            }
            match subscriber.status {
                SubscriberStatus::Confirmed | SubscriberStatus::Unverified => {
                    if !sendable { subscriber.status = SubscriberStatus::Held; }
                }
                SubscriberStatus::Pending if held => subscriber.status = SubscriberStatus::Held,
                SubscriberStatus::Pending | SubscriberStatus::Unsubscribed | SubscriberStatus::Bounced
                    | SubscriberStatus::Complained if !sendable => {}
                _ => return Err(IMPORT_ERROR.into()),
            }
            rows.push(subscriber);
        }
        Ok(rows)
    }

    fn path(&self, suffix: &str) -> String {
        format!("/api/sites/{}{}", self.site_id, suffix)
    }

    /// GET /api/sites/{site}/subscribers — server-authoritative list.
    pub async fn list_subscribers(&self) -> Result<Vec<Subscriber>, SetaError> {
        let resp: ListSubscribersResp = self.inner.get_json(&self.path("/subscribers")).await?;
        Ok(resp.subscribers)
    }

    /// GET /api/sites/{site}/forms: every subscribe form with responses.
    pub async fn list_forms(&self) -> Result<Vec<FormSummary>, SetaError> {
        let resp: FormsResp = self.inner.get_json(&self.path("/forms")).await?;
        Ok(resp.forms)
    }

    /// GET /api/sites/{site}/forms/{scope}/responses, newest first. The
    /// site's own edition is the empty scope, sent as `-`.
    pub async fn form_responses(&self, scope: &str) -> Result<Vec<FormResponse>, SetaError> {
        let segment = if scope.is_empty() { "-".to_owned() } else { urlencoding::encode(scope).into_owned() };
        let resp: FormResponsesResp =
            self.inner.get_json(&self.path(&format!("/forms/{segment}/responses"))).await?;
        Ok(resp.responses)
    }

    /// POST /api/sites/{site}/newsletter/deliveries/{revision}/retry. seta
    /// answers `queued`, `replaced` (a newer answer carries the contact) or
    /// `not-failed`; none of them is an error.
    pub async fn retry_delivery(&self, revision: u32) -> Result<String, SetaError> {
        let resp: RetryResp = self
            .inner
            .post_json(&self.path(&format!("/newsletter/deliveries/{revision}/retry")), &Empty {})
            .await?;
        Ok(resp.outcome)
    }

    /// POST /api/sites/{site}/subscribers/batch — apply a batch of
    /// idempotent outbox ops and receive the reconciled state.
    pub async fn apply_ops(&self, ops: Vec<OutboxOp>) -> Result<SyncResult, SetaError> {
        self.inner
            .post_json(&self.path("/subscribers/batch"), &BatchReq { ops: &ops })
            .await
    }

    /// POST /api/sites/{site}/email/send — queue an article for delivery
    /// to the chosen `Audience` (all / scope / test address).
    pub async fn send_article(&self, send: &ArticleSend) -> Result<SendResult, SetaError> {
        self.inner.post_json(&self.path("/email/send"), send).await
    }

    /// POST /api/sites/{site}/email/sends/estimate: how long a send would take.
    /// `waiting` readers are still uploading and not on the service's list.
    pub async fn estimate_send(&self, audience: &Audience, waiting: usize) -> Result<SendEstimate, SetaError> {
        let body = serde_json::json!({ "audience": audience, "waiting": waiting });
        self.inner.post_json(&self.path("/email/sends/estimate"), &body).await
    }

    /// GET /api/sites/{site}/email/sends/{send_id} — one send's state. Only
    /// asked after a send answered `state: sending`, which only a server that
    /// has this endpoint does.
    pub async fn send_progress(&self, send_id: &str) -> Result<SendProgress, SetaError> {
        self.inner.get_json(&self.path(&format!("/email/sends/{send_id}"))).await
    }

    /// GET /api/sites/{site}/sent — list previously dispatched sends.
    pub async fn list_sent(&self) -> Result<Vec<SentRecord>, SetaError> {
        let resp: SentListResp = self.inner.get_json(&self.path("/sent")).await?;
        Ok(resp.sends)
    }

    /// The seta client and the site it is bound to, for calls moss-build owns.
    pub fn seta(&self) -> &MossSetaClient {
        &self.inner
    }

    pub fn site_id(&self) -> &str {
        &self.site_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMPORT_URL: &str = "/api/sites/site-1/subscribers/imports";

    fn ghost_client(server: &mockito::ServerGuard) -> EmailClient {
        EmailClient::at("site-1", &Identity::generate().unwrap(), &server.url())
    }

    fn audience() -> ImportAudience {
        ImportAudience { audience_id: "a".repeat(64), audience_revision: "b".repeat(64) }
    }

    fn batch() -> ImportBatch {
        ImportBatch {
            version: 1, site_id: "site-1".into(), incarnation: "first".into(), audience: audience(),
            batch_id: uuid::Uuid::new_v4().to_string(), scope: String::new(),
            authority: ImportAuthority::Manual { statement: IMPORT_STATEMENT.into(), statement_at: "2026-12-21T00:00:00Z".into() },
            source: "import:csv".into(), retry_of: None,
            rows: vec![
                TransferRow { email: "reader@example.test".into(), subscribed: Some(true), suppressed: None },
                TransferRow { email: "left@example.test".into(), subscribed: None, suppressed: Some("unsubscribed".into()) },
            ],
        }
    }

    fn receipt(batch: &ImportBatch) -> serde_json::Value {
        serde_json::json!({
            "version": 1, "site_id":"site-1", "incarnation":"first","audience_id":"a".repeat(64),"audience_revision":"b".repeat(64), "batch_id":batch.batch_id,
            "scope":"", "results":[{"index":0,"status":"added"},{"index":1,"status":"suppressed"}],
            "replayed":false
        })
    }

    #[tokio::test]
    async fn ghost_refresh_distinguishes_a_scope_named_held_from_a_delivery_hold() {
        refresh_with_hold("email,scope,status,subscribedAt,legacyPreScope\nreader@example.test,held,confirmed,2026-01-01,false\nwait@example.test,held,held,2026-01-01,false\n", "reader@example.test", "held").await;
    }

    #[tokio::test]
    async fn ghost_refresh_reads_legacy_scopes_and_holds_without_the_optional_flag() {
        refresh_with_hold("email,scope,status,subscribedAt\nsheldon@example.test,,confirmed,2026-01-01\nwait@example.test,,held,2026-01-01\n", "sheldon@example.test", "").await;
    }

    async fn refresh_with_hold(csv: &str, email: &str, scope: &str) {
        use crate::email::{storage, sync};
        let mut server = mockito::Server::new_async().await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("subscribers.csv");
        std::fs::write(&path, csv).unwrap();
        let fresh = server.mock("GET", "/api/sites/site-1/subscribers")
            .with_body(serde_json::json!({"subscribers":[{"email":email,"scope":scope,"status":"confirmed","subscribedAt":"2026-12-21"}]}).to_string())
            .create_async().await;
        let sent = server.mock("GET", "/api/sites/site-1/sent").with_body(r#"{"sends":[]}"#).create_async().await;
        assert!(sync::full_sync(&ghost_client(&server), dir.path(), |_| (), |_| ()).await.unwrap());
        let rows = storage::subscribers_read(&path).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].email, email);
        assert_eq!(rows[0].scope, scope);
        assert_eq!(rows[0].status, SubscriberStatus::Confirmed);
        assert_eq!(rows[1].email, "wait@example.test");
        assert_eq!(rows[1].status, SubscriberStatus::Held);
        fresh.assert_async().await;
        sent.assert_async().await;
    }

    #[tokio::test]
    async fn ghost_refresh_refuses_a_hidden_hold_in_a_damaged_csv() {
        use crate::email::sync;
        let mut server = mockito::Server::new_async().await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("subscribers.csv");
        let header = "email,scope,status,subscribedAt,legacyPreScope";
        let row = "wait@example.test,,held,2026-01-01,false";
        let cases = [
            row.to_string(),
            format!("{header}\n\"broken\n{row}"),
            format!("{header}\n,scope,held,2026-01-01,false"),
            format!("{header}\nwait@example.test,,confirmed,held,false"),
            format!("{header}\nwait@example.test,,held,2026-01-01"),
            format!("{header}\n{row},extra"),
            format!("email,status,scope,subscribedAt,legacyPreScope\nwait@example.test,confirmed,held,2026-01-01,false"),
        ];
        let fresh = server.mock("GET", "/api/sites/site-1/subscribers")
            .with_body(r#"{"subscribers":[]}"#).expect(cases.len()).create_async().await;
        for damaged in cases {
            std::fs::write(&path, &damaged).unwrap();
            assert!(sync::full_sync(&ghost_client(&server), dir.path(), |_| (), |_| ()).await.is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
        }
        fresh.assert_async().await;
    }

    #[tokio::test]
    async fn ghost_refresh_repairs_damaged_csv_without_releasing_holds() {
        use crate::email::{storage, sync};
        let mut server = mockito::Server::new_async().await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("subscribers.csv");
        std::fs::write(&path, "email,scope,status,subscribedAt,legacyPreScope\nbroken\nwait@example.test,,held,2026-01-01,false\n").unwrap();
        assert!(storage::subscribers_read(&path).is_err());
        let fresh = server.mock("GET", "/api/sites/site-1/subscribers")
            .with_body(r#"{"subscribers":[{"email":"fresh@example.test","scope":"","status":"confirmed","subscribedAt":"2026-12-21"}]}"#)
            .create_async().await;
        let sent = server.mock("GET", "/api/sites/site-1/sent").with_body(r#"{"sends":[]}"#).create_async().await;
        assert!(sync::full_sync(&ghost_client(&server), dir.path(), |_| (), |_| ()).await.unwrap());
        let rows = storage::subscribers_read(&path).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].email, "fresh@example.test");
        assert_eq!(rows[1].email, "wait@example.test");
        assert_eq!(rows[1].status, SubscriberStatus::Held);
        fresh.assert_async().await;
        sent.assert_async().await;
    }

    #[tokio::test]
    async fn ghost_regular_ack_survives_failed_refresh_and_restart_without_replay() {
        use crate::email::{storage, sync};
        let mut server = mockito::Server::new_async().await;
        let dir = tempfile::tempdir().unwrap();
        let outbox = dir.path().join("outbox.jsonl");
        storage::outbox_append(&outbox, &OutboxOp::Remove {
            id: "op".into(), ts: 1, email: "gone@example.test".into(),
        }).unwrap();
        storage::outbox_append(&outbox, &OutboxOp::Import {
            id: "import".into(), ts: 2, mode: ImportMode::Trusted,
            rows: vec![ImportRow { email: "fresh@example.test".into(), scope: String::new() }],
        }).unwrap();
        let original = std::fs::read(&outbox).unwrap();
        let retry = server.mock("POST", "/api/sites/site-1/subscribers/batch")
            .with_status(503).create_async().await;
        assert!(sync::full_sync(&ghost_client(&server), dir.path(), |_| panic!(), |_| panic!()).await.is_err());
        assert_eq!(std::fs::read(&outbox).unwrap(), original);
        retry.assert_async().await;
        retry.remove_async().await;
        let ack = server.mock("POST", "/api/sites/site-1/subscribers/batch")
            .with_body(r#"{"applied":["op","import"],"rejected":[],"partial":[],"state":[]}"#)
            .expect(1).create_async().await;
        let broken = server.mock("GET", "/api/sites/site-1/subscribers").with_status(503).create_async().await;
        assert!(sync::full_sync(&ghost_client(&server), dir.path(), |_| (), |_| ()).await.is_err());
        assert!(storage::outbox_read(&outbox).unwrap().is_empty());
        broken.assert_async().await;
        broken.remove_async().await;
        let fresh = server.mock("GET", "/api/sites/site-1/subscribers")
            .with_body(r#"{"subscribers":[{"email":"fresh@example.test","scope":"","status":"confirmed","subscribedAt":"2026-12-21"}]}"#)
            .create_async().await;
        let sent = server.mock("GET", "/api/sites/site-1/sent").with_body(r#"{"sends":[]}"#).create_async().await;
        assert!(sync::full_sync(&ghost_client(&server), dir.path(), |_| (), |_| ()).await.unwrap());
        assert_eq!(storage::subscribers_read(&dir.path().join("subscribers.csv")).unwrap()[0].email, "fresh@example.test");
        ack.assert_async().await;
        fresh.assert_async().await;
        sent.assert_async().await;
    }

    #[test]
    fn ghost_batches_reject_invalid_service_rows_before_upload() {
        let mut request = batch();
        for email in ["a,b", "a\"b", "a\0b", "a\u{feff}b", &"😀".repeat(122)] {
            request.rows[1].email = format!("{email}@example.test");
            assert!(!request.valid_for("site-1"));
        }
        request.rows[1].email = format!("{}@example.test", "a".repeat(241));
        assert!(request.valid_for("site-1"));
        request.batch_id = "00000000-0000-1000-8000-000000000000".into();
        assert!(!request.valid_for("site-1"));
    }

    #[tokio::test]
    async fn ghost_owner_gate_and_signed_batch_never_use_the_legacy_outbox() {
        let mut server = mockito::Server::new_async().await;
        let client = ghost_client(&server);
        let cap = server.mock("GET", IMPORT_URL)
            .match_header("authorization", mockito::Matcher::Regex("^Nostr ".into()))
            .with_body(serde_json::json!({
                "version":1,"site_id":"site-1","incarnation":"first","audience_id":"a".repeat(64),"audience_revision":"b".repeat(64),"scopes":[""],
                "owner_email":"writer@example.test","statement":IMPORT_STATEMENT,"max_rows":10000,"ready":true
            }).to_string()).create_async().await;
        assert!(client.import_capability(false).await.unwrap().ready);
        cap.assert_async().await;
        let batch = batch();
        let mut response = receipt(&batch);
        let send = server.mock("POST", IMPORT_URL)
            .match_header("authorization", mockito::Matcher::Regex("^Nostr ".into()))
            .match_body(mockito::Matcher::Json(serde_json::json!({
                "version":1,"site_id":"site-1","incarnation":"first","audience_id":"a".repeat(64),"audience_revision":"b".repeat(64),"batch_id":batch.batch_id,
                "scope":"","statement":IMPORT_STATEMENT,"statement_at":"2026-12-21T00:00:00Z","source":"import:csv",
                "rows":[{"email":"reader@example.test","subscribed":true},{"email":"left@example.test","suppressed":"unsubscribed"}]
            }))).with_body(response.to_string()).create_async().await;
        let got = client.submit_import(&batch).await.unwrap().unwrap();
        assert!(!got.replayed);
        response["replayed"] = true.into();
        let path = format!("{IMPORT_URL}/{}", batch.batch_id);
        let lookup = server.mock("GET", path.as_str()).with_body(response.to_string()).create_async().await;
        assert!(client.import_receipt(&batch).await.unwrap().unwrap().replayed);
        send.assert_async().await;
        lookup.assert_async().await;
    }

    #[tokio::test]
    async fn import_receipt_lookup_distinguishes_missing_from_failure_and_redacts_errors() {
        for status in [404, 403, 502] {
            let mut server = mockito::Server::new_async().await;
            let client = ghost_client(&server);
            let batch = batch();
            let path = format!("{IMPORT_URL}/{}", batch.batch_id);
            let lookup = server.mock("GET", path.as_str()).with_status(status)
                .with_body(r#"{"error":"reader@example.test"}"#).create_async().await;
            let result = client.import_receipt(&batch).await;
            if status == 404 {
                assert!(matches!(result, Ok(None)));
            } else {
                assert_eq!(result.err().as_deref(), Some(IMPORT_ERROR));
            }
            lookup.assert_async().await;
        }
    }

    #[tokio::test]
    async fn only_a_refused_batch_is_told_apart_from_a_failed_submission() {
        for (status, code, refused) in [
            (409, "batch_conflict", true), (409, "audience_changed", false), (409, "site_changed", false),
            (409, "not_ready", false), (409, "reader@example.test", false), (502, "batch_conflict", false),
        ] {
            let mut server = mockito::Server::new_async().await;
            let client = ghost_client(&server);
            let sent = server.mock("POST", IMPORT_URL).with_status(status)
                .with_body(serde_json::json!({ "error": code }).to_string()).create_async().await;
            let result = client.submit_import(&batch()).await;
            if refused {
                assert!(matches!(result, Ok(None)), "{status} {code}");
            } else {
                assert_eq!(result.err().as_deref(), Some(IMPORT_ERROR), "{status} {code}");
            }
            sent.assert_async().await;
        }
    }

    #[tokio::test]
    async fn ghost_rejects_partial_reordered_and_unbound_receipts() {
        let batch = batch();
        for (key, value) in [
            ("version", serde_json::json!(2)), ("site_id", "another".into()),
            ("audience_revision", "c".repeat(64).into()), ("audience_id", "d".repeat(64).into()), ("incarnation", "changed".into()), ("scope", "en".into()), ("batch_id", "other".into()),
            ("results", serde_json::json!([{"index":0,"status":"added"}])),
            ("results", serde_json::json!([{"index":1,"status":"added"},{"index":0,"status":"listed"}])),
            ("results", serde_json::json!([{"index":0,"status":"unknown"},{"index":1,"status":"listed"}])),
            ("results", serde_json::json!([{"index":0,"status":"deferred","retry_at":"bad"},{"index":1,"status":"skipped"}])),
        ] {
            let mut server = mockito::Server::new_async().await;
            let client = ghost_client(&server);
            let mut response = receipt(&batch);
            response[key] = value;
            let sent = server.mock("POST", IMPORT_URL).with_body(response.to_string()).create_async().await;
            assert_eq!(client.submit_import(&batch).await.err().as_deref(), Some(IMPORT_ERROR));
            sent.assert_async().await;
        }
    }

    #[tokio::test]
    async fn ghost_never_submits_unbound_or_conflicting_consent() {
        let mut server = mockito::Server::new_async().await;
        let client = ghost_client(&server);
        let refused = server.mock("POST", IMPORT_URL).expect(0).create_async().await;
        let mut wrong = batch();
        wrong.site_id = "other".into();
        assert!(client.submit_import(&wrong).await.is_err());
        let mut conflicting = batch();
        conflicting.rows[1].subscribed = Some(true);
        assert!(client.submit_import(&conflicting).await.is_err());
        let mut missing = batch();
        missing.rows[0].subscribed = None;
        assert!(client.submit_import(&missing).await.is_err());
        refused.assert_async().await;
    }

    #[tokio::test]
    async fn import_state_respects_holds_and_refuses_inconsistent_delivery_flags() {
        for (sendable, held) in [(false, true), (true, true), (true, false), (false, false)] {
            let mut server = mockito::Server::new_async().await;
            let client = ghost_client(&server);
            let state = server.mock("GET", "/api/sites/site-1/subscribers/imports-state")
                .with_body(serde_json::json!({
                    "site_id":"site-1","incarnation":"first","audience_id":"a".repeat(64),"audience_revision":"b".repeat(64),
                    "subscribers":[{"email":"reader@example.test","scope":"","status":"unverified",
                        "subscribedAt":"2026-12-20","sendable":sendable,"held":held}]
                }).to_string()).create_async().await;
            let got = client.import_state("first", &audience()).await;
            if sendable && held {
                assert!(got.is_err());
            } else {
                let expected = if sendable { SubscriberStatus::Unverified } else { SubscriberStatus::Held };
                assert_eq!(got.unwrap()[0].status, expected);
            }
            state.assert_async().await;
        }
    }

    #[tokio::test]
    async fn list_subscribers_calls_correct_endpoint() {
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/api/sites/site-1/subscribers")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(r#"{"subscribers":[]}"#)
            .create_async()
            .await;

        // mockito serves on 127.0.0.1, which passes the seta
        // is_safe_base_url check (localhost http is allowed).
        std::env::set_var("MOSS_SETA_URL", server.url());
        let identity = Identity::generate().expect("generate test identity");
        let client = EmailClient::new(
            "site-1".into(),
            &identity,
            &crate::domain::types::HostingEnvironment::Production,
        );
        let subs = client.list_subscribers().await.expect("list_subscribers should succeed");
        std::env::remove_var("MOSS_SETA_URL");

        assert!(subs.is_empty());
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn form_responses_sends_the_site_edition_as_a_dash_and_reads_answers_as_lists() {
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/api/sites/site-1/forms/-/responses")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(r#"{"responses":[{"id":"e1","at":1763700000,"page":"/join","answers":{"Name":"A","Heard":["X","Y"],"Note":""},"questions":[{"name":"Heard","type":"checkbox","required":true,"options":["X","Y"]},{"name":"Heard_other","type":"text","required":false,"other_of":"Heard"}],"delivery":"failed","revision":7,"subscriber":"confirmed"}]}"#)
            .create_async()
            .await;
        std::env::set_var("MOSS_SETA_URL", server.url());
        let identity = Identity::generate().expect("generate test identity");
        let client = EmailClient::new("site-1".into(), &identity, &crate::domain::types::HostingEnvironment::Production);
        let got = client.form_responses("").await.expect("form_responses should succeed");
        std::env::remove_var("MOSS_SETA_URL");

        mock.assert_async().await;
        assert_eq!(got[0].answers["Name"], vec!["A"]);
        assert_eq!(got[0].answers["Heard"], vec!["X", "Y"]);
        assert!(got[0].answers["Note"].is_empty());
        assert_eq!(got[0].delivery, Some(ResponseDelivery::Failed));
        assert_eq!(got[0].revision, Some(7));
        let questions = got[0].questions.as_deref().unwrap_or_default();
        assert_eq!((questions[1].name.as_str(), questions[1].other_of.as_deref()), ("Heard_other", Some("Heard")));
    }

    #[tokio::test]
    async fn retry_delivery_reads_an_outcome_that_is_not_queued_as_an_answer() {
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("POST", "/api/sites/site-1/newsletter/deliveries/7/retry")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(r#"{"outcome":"replaced"}"#)
            .create_async()
            .await;
        std::env::set_var("MOSS_SETA_URL", server.url());
        let identity = Identity::generate().expect("generate test identity");
        let client = EmailClient::new("site-1".into(), &identity, &crate::domain::types::HostingEnvironment::Production);
        let got = client.retry_delivery(7).await;
        std::env::remove_var("MOSS_SETA_URL");

        mock.assert_async().await;
        assert_eq!(got.expect("a replaced delivery is not an error"), "replaced");
    }

    /// The head of a page an edge serves in place of an origin 502.
    const EDGE_502_PAGE: &str = "<!DOCTYPE html>\n<!--[if IE]> <html class=\"old\" lang=\"en\"> <![endif]-->\n<head>\n<title>site.example | 502: Bad gateway</title>\n</head>";

    /// What the composer shows for a test send the server answers with
    /// `status` and `body`: the string `email_send_article` hands the UI.
    async fn test_send_error(status: usize, content_type: &str, body: &str) -> String {
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("POST", "/api/sites/site-1/email/send")
            .with_status(status)
            .with_header("content-type", content_type)
            .with_body(body)
            .create_async()
            .await;
        std::env::set_var("MOSS_SETA_URL", server.url());
        let identity = Identity::generate().expect("generate test identity");
        let client = EmailClient::new(
            "site-1".into(),
            &identity,
            &crate::domain::types::HostingEnvironment::Production,
        );
        let send: ArticleSend = serde_json::from_value(serde_json::json!({
            "site_id": "site-1", "article_id": "a", "send_id": "s", "title": "T",
            "subject": "T", "preview": "", "from_name": "Site", "body_html": "<p>x</p>",
            "body_text": "x", "read_on_web_url": "https://example.com/a", "article_scope": "",
            "audience": { "type": "test", "value": "me@example.com" },
        }))
        .expect("article send");
        let err = client.send_article(&send).await.expect_err("the server refused the send");
        std::env::remove_var("MOSS_SETA_URL");
        crate::email::audience::send_error(err, &send.audience)
    }

    #[tokio::test]
    async fn an_error_page_from_the_edge_reads_as_a_sentence_not_markup() {
        let shown = test_send_error(502, "text/html", EDGE_502_PAGE).await;
        assert_eq!(shown, "moss's server didn't answer (HTTP 502). Try again in a few minutes.");
    }

    #[tokio::test]
    async fn a_first_newsletter_the_server_refuses_shows_the_servers_sentence() {
        let sentence = "This would be the first newsletter for 1,240 imported readers. It can go to at most 500, so nothing was sent.";
        let body = serde_json::json!({
            "code": "first_newsletter_limit", "readers": 1240, "limit": 500, "error": sentence,
        });
        assert_eq!(test_send_error(409, "application/json", &body.to_string()).await, sentence);
    }

    #[tokio::test]
    async fn a_dispatch_the_email_service_refused_reads_as_a_sentence() {
        let shown = test_send_error(503, "application/json", r#"{"error":"dispatch_failed"}"#).await;
        assert_eq!(shown, "The email service didn't accept the send. Try again in a few minutes.");
    }
}
