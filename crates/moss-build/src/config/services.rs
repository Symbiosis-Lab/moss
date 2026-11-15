//! `[services]` schema v2 — the typed shape of `.moss/config.toml`'s services.
//!
//! The build tree decides footer chrome and slot resolution from these types,
//! so they must be reachable from `moss-build`. The
//! path-taking readers live in `build::site_config` and the write primitive in
//! `vault::config` — this module is the vocabulary,
//! not the file access.
//!
//! One concept: `[services.<kind>]` is the single place a site says HOW an
//! integration is wired. Presence of a section implies the service is enabled
//! unless `enabled = false`. Analytics is the exception: `enabled` is not read
//! there. A moss-hosted site is counted by the visit counter
//! (`build::emit::beacon`), and a `script` adds the site's own counter.

use super::environment::HostingEnvironment;
use serde::{Deserialize, Serialize};

/// Fields common to every `[services.<kind>]` entry.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[derive(specta::Type)]
pub struct ServiceCommon {
    /// Explicit on/off. `None` means "on by presence." Not read for analytics.
    pub enabled: Option<bool>,
    /// Provider identifier. Required whenever the service is enabled on a
    /// self-hosted site.
    pub provider: Option<String>,
}

/// `[services.analytics]`. Provider: `goatcounter`, or the name of a plugin in
/// the site's folder that is an analytics service, with the site's `site_id`
/// there.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[derive(specta::Type)]
pub struct AnalyticsService {
    #[serde(flatten)]
    pub common: ServiceCommon,
    pub script: Option<String>,
    pub site_id: Option<String>,
}

impl AnalyticsService {
    /// The plugin that serves analytics, and the site's id there.
    pub fn plugin(&self) -> Option<(&str, &str)> {
        self.common.provider.as_deref().filter(|p| *p != "goatcounter").map(|p| (p, self.site_id.as_deref().unwrap_or_default()))
    }
}

/// `[services.comments]`. Provider: `artalk`.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[derive(specta::Type)]
pub struct CommentsService {
    #[serde(flatten)]
    pub common: ServiceCommon,
    pub server_url: Option<String>,
}

impl CommentsService {
    /// Resolved Artalk server (design §3): explicit self-hosted override →
    /// env-derived moss-operated server (requires the site to be DEPLOYED — a
    /// custom domain OR a moss `site_id`) → empty string (never deployed: render
    /// inactive form, skip sync). A moss-hosted site has a `site_id` but often no
    /// custom domain, and its comments still live at the env host — so deployment
    /// is signalled by EITHER, not by a custom domain alone.
    pub fn resolved_server_url(
        &self,
        domain: Option<&str>,
        site_id: Option<&str>,
        env: &HostingEnvironment,
    ) -> String {
        if let Some(custom) = &self.server_url {
            return custom.clone();
        }
        if domain.is_some() || site_id.is_some() {
            return env.comments_server_url().to_string();
        }
        String::new()
    }
}

/// `[services.email]`, which no longer chooses anything: a newsletter's
/// provider is `[channels.email] provider`. Read so an old folder still builds.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[derive(specta::Type)]
pub struct EmailService {
    #[serde(flatten)]
    pub common: ServiceCommon,
    pub api_key: Option<String>,
}

/// `[services.forms]`. Where request forms post: `<endpoint>/<form name>`.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[derive(specta::Type)]
pub struct FormsService {
    #[serde(flatten)]
    pub common: ServiceCommon,
    pub endpoint: Option<String>,
}

pub mod booking;
pub use booking::BookingService;

/// A service address must be a web address; the message names the table it came from.
pub(crate) fn endpoint_problem(table: &str, endpoint: &str) -> Option<String> {
    (!endpoint.starts_with("https://") && !endpoint.starts_with("http://"))
        .then(|| format!("[services.{table}] endpoint '{endpoint}' must start with https:// or http://"))
}

/// Root `[services]` table, one field per service.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[derive(specta::Type)]
pub struct ServicesConfig {
    pub analytics: Option<AnalyticsService>,
    pub comments: Option<CommentsService>,
    pub email: Option<EmailService>,
    pub forms: Option<FormsService>,
}

/// Why a site's request forms have nowhere to post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormsOff {
    /// `[services.forms] enabled = false`.
    SwitchedOff,
    /// Off the moss host, with no `[services.forms] endpoint`.
    NoEndpoint,
}

impl ServicesConfig {
    /// The comments service, unless it is absent or `enabled = false`: comments
    /// are opt-in on every host, and a present-but-disabled section behaves
    /// like an absent one.
    pub fn comments_on(&self) -> Option<&CommentsService> {
        self.comments.as_ref().filter(|c| c.common.enabled != Some(false))
    }

    /// A note for the one analytics config that contradicts itself: a `script`
    /// beside `enabled = false`. The script runs, since `enabled` is not read.
    pub fn analytics_note(&self) -> Option<&'static str> {
        let a = self.analytics.as_ref()?;
        (a.script.is_some() && a.common.enabled == Some(false)).then_some(
            "[services.analytics] enabled = false does nothing in .moss/config.toml; remove the `script` line to stop the counter",
        )
    }

    /// Where request forms post, without a trailing slash: the site's own
    /// endpoint, else seta's forms route for a site on the moss host (`hosted`
    /// is seta's address and the site's id).
    pub fn forms_endpoint(&self, hosted: Option<(&str, &str)>) -> Result<String, FormsOff> {
        if self.forms.as_ref().and_then(|f| f.common.enabled) == Some(false) {
            return Err(FormsOff::SwitchedOff);
        }
        let own = self.forms.as_ref().and_then(|f| f.endpoint.as_deref()).map(|e| e.trim().trim_end_matches('/')).filter(|e| !e.is_empty());
        match (own, hosted) {
            (Some(endpoint), _) => Ok(endpoint.to_string()),
            (None, Some((seta, site_id))) => Ok(format!("{seta}/sites/{}/forms", urlencoding::encode(site_id))),
            (None, None) => Err(FormsOff::NoEndpoint),
        }
    }

    /// The first provider value or wiring the build cannot act on. Every build
    /// reports it as a problem and builds on without it.
    ///
    /// - Analytics does not read `enabled`, and comments are always wired by the
    ///   server address, so neither has a wiring rule. Comments are `artalk`.
    /// - Email: no provider, since the newsletter's lives in `[channels.email]`.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(a) = &self.analytics {
            if let Some((plugin, "")) = a.plugin() {
                return Err(format!("[services.analytics] provider is \"{plugin}\", which needs the site's site_id there"));
            }
        }
        if let Some(p) = self.comments.as_ref().and_then(|c| c.common.provider.as_deref()).filter(|p| *p != "artalk") {
            return Err(format!("[services.comments] unknown provider '{p}' (allowed: [\"artalk\"])"));
        }
        if let Some(p) = self.email.as_ref().and_then(|e| e.common.provider.as_deref()) {
            return Err(format!("[services.email] provider = \"{p}\" does nothing: a newsletter's provider is [channels.email] provider"));
        }
        if let Some(problem) = self.forms.as_ref().and_then(|f| f.endpoint.as_deref()).and_then(|e| endpoint_problem("forms", e)) {
            return Err(problem);
        }
        Ok(())
    }
}

#[cfg(test)]
mod forms_tests {
    use super::*;

    fn parse(toml_src: &str) -> ServicesConfig {
        toml::from_str::<toml::Value>(toml_src).unwrap()["services"].clone().try_into().unwrap()
    }

    #[test]
    fn the_endpoint_is_read_and_loses_a_trailing_slash() {
        let s = parse("[services.forms]\nendpoint = \"https://forms.example/f/\"\n");
        assert_eq!(s.forms_endpoint(None).as_deref(), Ok("https://forms.example/f"));
    }

    #[test]
    fn a_services_email_provider_points_at_channels_email() {
        let err = parse("[services.email]\nprovider = \"buttondown\"\napi_key = \"btd\"\n").validate().unwrap_err();
        assert!(err.contains("[channels.email] provider"), "{err}");
        assert_eq!(parse("[services.email]\napi_key = \"btd\"\n").validate(), Ok(()));
    }

    #[test]
    fn no_section_or_no_endpoint_or_disabled_is_no_endpoint() {
        assert_eq!(ServicesConfig::default().forms_endpoint(None), Err(FormsOff::NoEndpoint));
        assert_eq!(parse("[services.forms]\n").forms_endpoint(None), Err(FormsOff::NoEndpoint));
        let off = parse("[services.forms]\nendpoint = \"https://forms.example\"\nenabled = false\n");
        assert_eq!(off.forms_endpoint(None), Err(FormsOff::SwitchedOff));
        assert_eq!(off.forms_endpoint(HOSTED), Err(FormsOff::SwitchedOff));
    }

    const HOSTED: Option<(&str, &str)> = Some(("https://api.mosspub.com", "harbor-notes"));

    #[test]
    fn on_the_moss_host_forms_post_to_seta_unless_switched_off_or_sent_elsewhere() {
        assert_eq!(ServicesConfig::default().forms_endpoint(HOSTED).as_deref(), Ok("https://api.mosspub.com/sites/harbor-notes/forms"));
        assert_eq!(parse("[services.forms]\n").forms_endpoint(HOSTED).as_deref(), Ok("https://api.mosspub.com/sites/harbor-notes/forms"));
        assert_eq!(parse("[services.forms]\nenabled = false\n").forms_endpoint(HOSTED), Err(FormsOff::SwitchedOff));
        let own = parse("[services.forms]\nendpoint = \"https://forms.example/f\"\n");
        assert_eq!(own.forms_endpoint(HOSTED).as_deref(), Ok("https://forms.example/f"));
    }

    #[test]
    fn an_endpoint_that_is_not_a_web_address_is_a_load_error() {
        let bad = parse("[services.forms]\nendpoint = \"forms.example\"\n");
        assert!(bad.validate().unwrap_err().contains("[services.forms] endpoint"));
        assert!(parse("[services.forms]\nendpoint = \"https://forms.example\"\n").validate().is_ok());
    }
}

#[cfg(test)]
mod analytics_tests {
    use super::*;

    fn parse(toml_src: &str) -> ServicesConfig {
        toml::from_str::<toml::Value>(toml_src).unwrap()["services"].clone().try_into().unwrap()
    }

    #[test]
    fn enabled_is_read_as_nothing() {
        for line in ["enabled = true", "enabled = false"] {
            let s = parse(&format!("[services.analytics]\n{line}\n"));
            assert!(s.validate().is_ok(), "{line}");
            assert_eq!(s.analytics_note(), None, "{line} with no script needs no note");
        }
    }

    #[test]
    fn a_script_switched_off_gets_the_note_and_a_plugin_without_its_site_id_is_still_refused() {
        let off = parse("[services.analytics]\nscript = \"https://x.example/count\"\nenabled = false\n");
        assert!(off.analytics_note().unwrap().contains("remove the `script` line"));
        let on = parse("[services.analytics]\nscript = \"https://x.example/count\"\n");
        assert_eq!(on.analytics_note(), None);
        let bad = parse("[services.analytics]\nprovider = \"counter\"\nenabled = false\n");
        assert!(bad.validate().unwrap_err().contains("needs the site's site_id"));
    }
}

/// Who may subscribe; a subscriber may read members pages.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MembersConfig {
    #[serde(default)]
    pub join: MemberJoin,
    /// Where readers' replies to the site's mail go; unset, the owner's login
    /// email. Private: never in the public `members.json`.
    #[serde(default, skip_serializing)]
    pub reply_to: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MemberJoin {
    #[default]
    Open,
    Invite,
}

impl MembersConfig {
    pub fn read(config: &crate::config::ConfigFile) -> Result<Self, String> {
        let mut members: Self = config.section(&["members"]).map_or(Ok(Self::default()), |table| {
            table.clone().try_into().map_err(|e| format!("[members]: {e}"))
        })?;
        members.reply_to = members.reply_to.map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
        if let Some(address) = &members.reply_to {
            if !is_plain_address(address) {
                return Err(format!("[members] reply_to: \"{address}\" is not one email address, such as \"desk@example.org\""));
            }
        }
        Ok(members)
    }
}

/// One `name@domain.tld`, the only shape a mail header takes from it as is.
fn is_plain_address(address: &str) -> bool {
    let Some((local, domain)) = address.split_once('@') else { return false };
    let part = |s: &str| !s.is_empty() && !s.chars().any(|c| c.is_whitespace() || c.is_control() || "@<>()[],;:\"\\".contains(c));
    address.len() <= 254 && part(local) && part(domain) && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

#[cfg(test)]
mod members_tests {
    use super::MembersConfig;

    fn read(toml_src: &str) -> Result<MembersConfig, String> {
        MembersConfig::read(&crate::config::ConfigFile::parse(toml_src).unwrap())
    }

    #[test]
    fn reply_to_is_one_address_trimmed_and_blank_is_unset() {
        assert_eq!(read("[members]\nreply_to = \" desk@harbor-mail.org \"\n").unwrap().reply_to.as_deref(), Some("desk@harbor-mail.org"));
        assert_eq!(read("[members]\nreply_to = \"\"\n").unwrap().reply_to, None);
        assert_eq!(read("").unwrap().reply_to, None);
    }

    #[test]
    fn reply_to_that_is_not_one_plain_address_stops_the_build() {
        for bad in ["desk", "Desk <desk@harbor-mail.org>", "a@harbor-mail.org, b@harbor-mail.org", "a@harbor-mail.org\\r\\nBcc: x@y.org", "a@b@harbor-mail.org", "desk@localhost"] {
            let err = read(&format!("[members]\nreply_to = \"{bad}\"\n")).unwrap_err();
            assert!(err.starts_with("[members] reply_to:"), "{bad}: {err}");
        }
    }

    #[test]
    fn reply_to_never_reaches_the_public_policy() {
        let members = read("[members]\njoin = \"invite\"\nreply_to = \"desk@harbor-mail.org\"\n").unwrap();
        assert_eq!(serde_json::to_string(&members).unwrap(), r#"{"join":"invite"}"#);
    }
}

#[cfg(test)]
mod analytics_plugin_tests {
    #[test]
    fn a_plugin_provider_needs_the_site_s_id() {
        let services = |toml: &str| toml::from_str::<super::ServicesConfig>(toml).unwrap().validate();
        assert_eq!(services("[analytics]\nprovider = \"cloudflare\"\nsite_id = \"t0ken\"\n"), Ok(()));
        assert!(services("[analytics]\nprovider = \"cloudflare\"\n").unwrap_err().contains("site_id"));
        assert_eq!(services("[analytics]\nprovider = \"goatcounter\"\nscript = \"https://x.goatcounter.com/count\"\n"), Ok(()));
    }
}
