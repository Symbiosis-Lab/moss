//! The manager's half of syndication: which installed channels take copies,
//! and calling one channel's copy hook with one job.

use std::collections::BTreeMap;

use super::{context_for_plugin, PluginManager};
use crate::engine::app_host::Holder;
use crate::plugins::types::{HookResult, Plugin, PluginManifest};
use crate::syndication::channel::{ChannelSpec, Form};
use crate::syndication::copy_run::{CopyHeld, RunHeld};
use crate::syndication::job::{AccountQuery, CopyJob, Op};
use crate::syndication::record::Cause;
use crate::syndication::signals::{PressCheck, Seen};

/// What a channel that takes copies declares.
#[derive(Debug, Clone, Default)]
pub struct CopyChannel {
    pub spec: ChannelSpec,
    /// Hosts its copies live on, so a `syndicated:` address there is taken as
    /// this channel's copy rather than posted again: the manifest's `domains`
    /// (else `domain`), the host of the setting `host_setting` names, and the
    /// host of the account the folder is signed in to.
    pub domains: Vec<String>,
    /// The name its network goes by, which a `syndicate:` entry may use for it.
    pub name: Option<String>,
}

/// How a copy hook call ended.
#[derive(Debug)]
pub enum CopyCall {
    Answered(HookResult),
    /// The channel does not export this hook.
    NoExport,
    /// It threw, timed out, or returned nothing: whether a copy exists is unknown.
    Unknown(String),
}

/// A copy hook that returns `success: false` is answering, not failing: the
/// network refused, and the refusal's cause is what the sender acts on. So is
/// `copy_account`, whose auth refusal means signed out. Every other hook's
/// `success: false` stays an error.
pub(super) fn refusal_is_an_answer(hook: &str) -> bool {
    hook == "copy_account" || Op::ALL.iter().any(|op| op.hook() == hook)
}

/// `name` as a person may be shown it: none when empty or when it is the
/// account's id.
pub(super) fn shown_name(name: Option<String>, id: Option<&str>) -> Option<String> {
    name.filter(|n| !n.is_empty() && Some(n.as_str()) != id)
}

/// The channel's `syndication` block, when it posts through the copy contract.
pub fn copy_spec(manifest: &PluginManifest) -> Option<&ChannelSpec> {
    manifest.contributes.as_ref()?.channel.as_ref()?.syndication.as_ref()
}

/// The channels among `plugins` that the site has set up and that take
/// copies. Reads manifests only, so a publish can plan without an engine.
pub fn copy_channels_of(project_path: &str, plugins: &[Plugin]) -> BTreeMap<String, CopyChannel> {
    let installed = crate::plugins::discovery::get_channels_config(project_path).unwrap_or_default();
    plugins
        .iter()
        .filter(|p| installed.is_installed(&p.manifest.name))
        .filter_map(|p| {
            let mut spec = copy_spec(&p.manifest)?.clone();
            let mut domains: Vec<String> = p.manifest.declared_domains().iter().filter_map(|d| host_of(d)).collect();
            let mut host = None;
            if spec.host_setting.is_some() || spec.long_setting.is_some() {
                let config = super::hook_context::hook_config_for_plugin(project_path, p);
                if let Some(key) = &spec.host_setting {
                    host = config.get(key).and_then(|v| v.as_str()).map(str::to_string);
                    domains.extend(host.as_deref().and_then(host_of));
                }
                if spec.long_setting.as_ref().is_some_and(|key| config.get(key).and_then(|v| v.as_bool()) != Some(true)) {
                    spec.forms.retain(|form| *form != Form::Long);
                }
            }
            domains.extend(super::accounts::account_host(project_path, &p.manifest.name).as_deref().and_then(host_of));
            spec.signals = spec.signals.take().and_then(|s| s.in_force(&p.path, host.as_deref().map(|h| h.strip_prefix("https://").map_or(h, |rest| rest.trim_end_matches('/'))), &domains));
            let channel = p.manifest.contributes.as_ref().and_then(|c| c.channel.as_ref());
            let name = channel.and_then(|c| c.display_name.clone()).or_else(|| p.manifest.display_name.clone());
            spec.name = name.clone();
            Some((p.manifest.name.clone(), CopyChannel { spec, domains, name }))
        })
        .collect()
}

/// The host of an address or bare domain, with or without its scheme, in
/// the one form two spellings of it share: lowercase, with no port and no
/// trailing dot. `BSKY.APP`, `bsky.app.` and `https://bsky.app:443/x` are all
/// `bsky.app`.
pub(crate) fn host_of(address: &str) -> Option<String> {
    let address = address.trim();
    let parsed = url::Url::parse(address).ok().filter(|u| u.has_host()).or_else(|| url::Url::parse(&format!("https://{address}")).ok())?;
    let host = parsed.host_str()?.trim_end_matches('.');
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// The account a channel is signed in to now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Account {
    /// The channel exports no `copy_account`; its copies are not tied to one.
    NoExport,
    /// `copy_account` answered a live session that names no account (a fresh
    /// sign-in): signed in, with nothing to bind a copy to.
    Unnamed,
    /// `copy_account` answered that nobody is signed in, and that a stored
    /// credential sends the copies all the same.
    NoSession,
    /// `id` binds copies; `name` is only shown.
    Known { id: String, name: Option<String> },
    /// The channel answered that it has no usable session, or refused for
    /// want of a credential; someone signs in.
    SignedOut,
    /// It exports `copy_account`, which failed.
    Unknown(String),
}

/// How long a copy has to answer once the page it waits on has closed.
const CLOSED_PAGE_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// A copy whose draft the network says is out has nothing left to answer: its
/// hook's own answer is never read, so waiting for it only holds the next site back.
pub(crate) fn hook_grace(out: bool) -> std::time::Duration {
    if out { std::time::Duration::ZERO } else { CLOSED_PAGE_GRACE }
}

impl PluginManager {
    /// Installed channels whose manifest declares a `syndication` block,
    /// keyed by channel id.
    pub fn copy_channels(&self) -> BTreeMap<String, CopyChannel> {
        copy_channels_of(&self.project_path, &self.plugins.read().unwrap_or_else(|e| e.into_inner()))
    }

    /// Call `job.channel`'s hook for `job.op`, with the channel's own config.
    pub async fn send_copy(&self, job: &CopyJob) -> CopyCall {
        self.call_channel(&job.channel, job.op.hook(), job).await
    }

    /// End `channel`'s running copy hook, as when the person closes the panel
    /// it waits on. The hook hears of the close too, and one that answers in
    /// the grace keeps its answer (a draft's address). The send opens no other
    /// editor; the copies it has not come to stay due.
    pub fn cancel_copy(&self, channel: &str) {
        if self.shut_copy(channel) {
            self.page_closed(channel);
        }
    }

    /// The first half of [`cancel_copy`](Self::cancel_copy), done before the plugin hears
    /// its panel closed: the send stops and the copy refuses writes, so a hook that answers
    /// at once cannot win. False when the channel has no copy or page to end.
    pub fn shut_copy(&self, channel: &str) -> bool {
        let live = self.host.state.hooks.copies.cancel(&self.holder(channel));
        if live {
            self.host.state.hooks.copies.mark_shut(&self.holder(channel));
        }
        live
    }

    /// The second half, once the page is gone: the panel is free and the hook has its grace.
    pub fn page_closed(&self, channel: &str) {
        self.host.state.hooks.copies.page_left(&self.holder(channel));
        self.end_hook(channel, false);
    }

    /// The copies begun so far: see [`page_done`](Self::page_done).
    pub fn copy_mark(&self) -> u64 {
        self.host.state.hooks.copies.mark()
    }

    /// `channel`'s copies begun after `mark` finished and left nothing in their page for the person.
    pub fn page_done(&self, channel: &str, mark: u64) {
        self.host.state.hooks.copies.pages_left(&self.holder(channel), mark);
    }

    /// Until no page of this folder's send is in the panel.
    pub async fn panel_free(&self) {
        self.host.state.hooks.copies.panel_free(&self.project_path).await;
    }

    /// Open no more editors in this folder's send.
    pub fn stop_send(&self) {
        self.host.state.hooks.copies.stop(&self.project_path);
    }

    /// [`cancel_copy`](Self::cancel_copy), the send going on with its other channels.
    pub fn skip_copy(&self, channel: &str) {
        self.host.state.hooks.copies.page_shut(&self.holder(channel));
        self.end_hook(channel, false);
    }

    /// The author says `channel`'s open editor is published: its copy is recorded as
    /// posted without an address and the send goes on. False when no editor waits.
    pub fn confirm_copy(&self, channel: &str) -> bool {
        let told = self.host.state.hooks.copies.told(&self.holder(channel));
        if told {
            self.end_hook(channel, true);
        }
        told
    }

    fn holder(&self, channel: &str) -> Holder {
        Holder { folder: self.project_path.clone(), plugin: channel.to_string() }
    }

    pub(crate) fn begin_send(&self) -> RunHeld {
        self.host.state.hooks.copies.begin_run(&self.project_path)
    }

    /// Whether a send of this folder was stopped and has not ended yet.
    pub fn send_stopping(&self) -> bool {
        self.host.state.hooks.copies.stopping(&self.project_path)
    }

    pub(crate) fn begin_copy(&self, channel: &str, press: Option<PressCheck>) -> CopyHeld {
        self.host.state.hooks.copies.begin_copy(self.holder(channel), press)
    }

    /// The document `channel`'s running copy was filled in is at `url` now.
    pub fn draft_at(&self, channel: &str, url: &str) {
        self.host.state.hooks.copies.seen_at(&self.holder(channel), url);
    }

    /// Answers `channel`'s page got after it was filled. True when one is the network's own
    /// reply to a press, naming the draft this send filled, and says it is published or
    /// scheduled: the copy is settled by it, with the address the reply gives, with no ask
    /// of the network, and its send goes on.
    ///
    /// The page can fake an answer, and a faked "published" records a copy that never went
    /// out, so its author is not offered Send again. What bounds that is the source: only the
    /// network's own editor, answering a press on the draft this send filled (its id, a 2xx
    /// status, the published word and an https address on the network's domain, as its
    /// recordings prove), counts. A bare request, which says only that a press was sent,
    /// never does: it only hints.
    pub fn pressed(&self, channel: &str, seen: &[Seen]) -> bool {
        self.host.state.hooks.copies.pressed(&self.holder(channel), seen)
    }

    /// `channel`'s page hints that the draft it was filled on may be out.
    pub fn hinted(&self, channel: &str, how: crate::syndication::copy_run::Hinted) {
        self.host.state.hooks.copies.hinted(&self.holder(channel), how);
    }

    /// `channel`'s page is at `url`: a hint where that is not the editor of the draft it was filled on.
    pub fn address_at(&self, channel: &str, url: &str) {
        self.host.state.hooks.copies.left_at(&self.holder(channel), url);
    }

    /// `channel`'s copy opened its page at `url`, the editor of a draft it made without a fill.
    pub fn opened_draft(&self, channel: &str, url: &str) -> bool {
        self.host.state.hooks.copies.opened_draft(&self.holder(channel), url)
    }

    /// `seen`: answers `channel`'s page got after it was filled; one may be its declared press request.
    pub fn hinted_by(&self, channel: &str, seen: &[Seen]) {
        self.host.state.hooks.copies.hinted_by(&self.holder(channel), seen);
    }

    /// End `channel`'s running copy hook, with the grace to answer; `out`: its draft is out.
    pub(crate) fn end_hook(&self, channel: &str, out: bool) {
        for op in Op::ALL {
            self.engine.cancel_hook(channel, op.hook(), hook_grace(out));
        }
    }

    /// Ask `channel`'s `copy_account` which account it is signed in to.
    pub async fn copy_account(&self, channel: &str) -> Account {
        let query = AccountQuery { channel: channel.to_string(), config: Default::default() };
        match self.call_channel(channel, "copy_account", &query).await {
            CopyCall::NoExport => Account::NoExport,
            CopyCall::Answered(r) if !r.success => match r.copy.as_ref().and_then(|c| c.refused.as_ref()) {
                Some(refused) if refused.cause == Cause::Auth => Account::SignedOut,
                _ => Account::Unknown(r.message.unwrap_or_else(|| "copy_account failed".into())),
            },
            CopyCall::Answered(r) => match r.copy {
                Some(c) if c.signed_out => Account::SignedOut,
                Some(c) if c.no_session => Account::NoSession,
                Some(c) => match c.account.filter(|a| !a.is_empty()) {
                    Some(id) => Account::Known { name: shown_name(c.name, Some(&id)), id },
                    None => Account::Unnamed,
                },
                None => Account::Unnamed,
            },
            CopyCall::Unknown(e) => Account::Unknown(e),
        }
    }

    async fn call_channel<C: super::hook_context::HookContext + serde::Serialize>(&self, channel: &str, hook: &str, context: &C) -> CopyCall {
        let plugin = {
            let plugins = self.plugins.read().unwrap_or_else(|e| e.into_inner());
            plugins.iter().find(|p| p.manifest.name == channel).cloned()
        };
        let Some(plugin) = plugin else {
            return CopyCall::Unknown(format!("the {channel} plugin is not loaded"));
        };
        let context = context_for_plugin(&self.project_path, context, &plugin);
        match self.execute_hook_with_result(&plugin, hook, &context).await {
            Ok(Some(result)) => CopyCall::Answered(result),
            Ok(None) => CopyCall::Unknown(format!("{hook} returned no result")),
            Err(e) if crate::engine::is_missing_export(&e) => CopyCall::NoExport,
            Err(e) => CopyCall::Unknown(e),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_hook_whose_draft_is_out_is_ended_at_once_and_a_closed_page_is_given_time_to_answer() {
        assert!(super::hook_grace(true).is_zero());
        assert!(super::hook_grace(false) >= std::time::Duration::from_secs(1));
    }

    #[test]
    fn a_channel_on_the_authors_own_server_owns_that_servers_addresses() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let plugin = root.join(".moss/plugins/social");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("manifest.json"), serde_json::json!({
            "name": "social", "version": "0.0.1", "display_name": "Social", "description": "", "author": "",
            "entry": "main.bundle.js", "global_name": "SocialPlugin",
            "contributes": {"channel": {"syndication": {"forms": ["short"], "host_setting": "server"}}}
        }).to_string()).unwrap();
        std::fs::write(plugin.join("main.bundle.js"), "window.SocialPlugin = {};").unwrap();
        std::fs::write(plugin.join("config.json"), r#"{"server": "https://social.example.net/"}"#).unwrap();
        std::fs::write(root.join(".moss/config.toml"), "[channels.social]\n").unwrap();
        let channels = crate::syndication::landing::channels(root);
        assert_eq!(channels["social"].domains, ["social.example.net"]);
        assert_eq!(channels["social"].spec.name.as_deref(), Some("Social"), "a refusal names the channel");
    }

    #[test]
    fn a_channel_takes_articles_only_while_its_setting_is_on() {
        use crate::syndication::channel::Form;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let plugin = root.join(".moss/plugins/social");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("manifest.json"), serde_json::json!({
            "name": "social", "version": "0.0.1", "display_name": "Social", "description": "", "author": "",
            "entry": "main.bundle.js", "global_name": "SocialPlugin",
            "contributes": {"channel": {"syndication": {"forms": ["short", "long", "teaser"], "long_setting": "articles"}}}
        }).to_string()).unwrap();
        std::fs::write(plugin.join("main.bundle.js"), "window.SocialPlugin = {};").unwrap();
        std::fs::write(root.join(".moss/config.toml"), "[channels.social]\n").unwrap();
        let forms = || crate::syndication::landing::channels(root)["social"].spec.forms.clone();
        assert_eq!(forms(), [Form::Short, Form::Teaser], "unset is off");
        std::fs::write(plugin.join("config.json"), r#"{"articles": false}"#).unwrap();
        assert_eq!(forms(), [Form::Short, Form::Teaser]);
        std::fs::write(plugin.join("config.json"), r#"{"articles": true}"#).unwrap();
        assert_eq!(forms(), [Form::Short, Form::Long, Form::Teaser]);

        // An article posted while the setting was on is left as posted once it is off.
        use crate::syndication::{record::{CopyRecord, RemoteRef}, shape};
        let mut posted = CopyRecord::due("u", "social", "page.md", "page/");
        posted.form = Some(Form::Long);
        posted.remote = Some(RemoteRef { id: "1".into(), url: "https://social.example.net/1".into() });
        let post = crate::syndication::record::PublishedPost::fixture(serde_json::json!({ "source_path": "page.md", "title": "Page", "content": "Body.", "url_path": "page/", "date": null }));
        let reshape = || shape::shape_record(&post.bodied(), &crate::syndication::landing::channels(root)["social"].spec, "https://example.org", &shape::ShapeOptions::default(), &posted);
        assert!(reshape().is_ok());
        std::fs::write(plugin.join("config.json"), r#"{"articles": false}"#).unwrap();
        assert_eq!(reshape().unwrap_err(), "retaining the prior version: the channel no longer accepts its original form");
    }
}
