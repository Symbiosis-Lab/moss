// EmailClient — wraps `MossSetaClient` with email-specific endpoints for a
// single site. Path-only signing matches the existing whoami/send_logs
// pattern; the body is sent in the clear and trusted once auth passes.

use crate::domain::seta::client::{MossSetaClient, SetaError};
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
        }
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
    async fn a_dispatch_the_email_service_refused_reads_as_a_sentence() {
        let shown = test_send_error(503, "application/json", r#"{"error":"dispatch_failed"}"#).await;
        assert_eq!(shown, "The email service didn't accept the send. Try again in a few minutes.");
    }
}
