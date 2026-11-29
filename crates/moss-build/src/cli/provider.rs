//! CLI subcommand: `moss provider [status|connect|disconnect]`, the site's
//! outside providers of its parts. The newsletter connects through the hosting
//! service with the folder's own signing key; analytics connects in the
//! plugin's own code, which keeps the key outside the folder.
//!
//!   moss provider status <folder> [<part>]        Every part, or one: the provider named, whether
//!                                                 its plugin is installed, the service's state;
//!                                                 and every account a plugin holds, with its parts
//!                                                 and their costs.
//!   moss provider connect <folder> <part> [--provider <id>] [--list <id> | --new-list <name>]
//!                                                 The key from the variable the part's credential
//!                                                 names, else stdin; never an argument.
//!   moss provider disconnect <folder> <part>
//!   All take `--json` for a stable object.
//!
//! Exit codes:
//!   0  success (`status`: every part that names a provider is connected)
//!   1  usage / precondition failure (bad folder, no key, a key of the wrong shape)
//!   2  `connect` without a list: the account's lists are printed, nothing is written
//!   3  the service or the hosting service refused, or `status`: a part is not connected

use std::io::{IsTerminal, Read};
use std::path::Path;

use crate::build::site_config::{read_project_config, site_id_for_folder};
use crate::cli::{client_for_folder, emit, run_async, Outcome};
use crate::plugins::contributions::provider::{newsletter_provider, Credential, Newsletter, Part};
use crate::seta::client::MossSetaClient;
use crate::seta::newsletter::{ConnectAnswer, ConnectionState, ListPick, NewsletterRefusal, SetaNewsletter};
use crate::vault::read_back;
use crate::vault::swap_report::{swap_report, SwapReport};
use crate::vault_root::VaultRoot;

const PARTS: &str = "newsletter, analytics";

fn part(name: &str) -> Result<Part, String> {
    match name {
        "newsletter" => Ok(Part::Newsletter),
        "analytics" => Ok(Part::Analytics),
        other => Err(format!("`{other}` is not a part a provider serves; the parts are: {PARTS}")),
    }
}

struct Connect {
    provider: Option<String>,
    list: Option<ListPick>,
}

fn parse_connect(flags: &[String]) -> Result<Connect, String> {
    let mut c = Connect { provider: None, list: None };
    let mut it = flags.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{flag} takes a value"));
        match flag.as_str() {
            "--provider" => c.provider = Some(value()?),
            "--list" if c.list.is_none() => c.list = Some(ListPick::Id(value()?)),
            "--new-list" if c.list.is_none() => c.list = Some(ListPick::New { new: value()? }),
            "--list" | "--new-list" => return Err("pass one of --list and --new-list".into()),
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok(c)
}

/// Entry point for `moss provider`. `args` is everything after the verb.
pub fn run(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let args: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let usage = |text: &str| emit(Outcome::fail(json, 1, format!("usage: moss provider {text} [--json]")));
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("status"), Some(folder)) => match args.get(2).map(|p| part(p)).transpose() {
            Ok(_) => run_async(cmd_status(folder, json)),
            Err(e) => emit(Outcome::fail(json, 1, e)),
        },
        (Some(verb @ ("connect" | "disconnect")), Some(folder)) => {
            let Some(named) = args.get(2) else { return usage(&format!("{verb} <folder> <part>")) };
            if let Err(e) = part(named) {
                return emit(Outcome::fail(json, 1, e));
            }
            if named == "analytics" && verb == "disconnect" {
                return emit(Outcome::fail(json, 1, "remove [services.analytics] from .moss/config.toml to stop counting"));
            }
            if verb == "disconnect" {
                return run_async(cmd_disconnect(folder, json));
            }
            match parse_connect(&args[3..]) {
                Ok(c) if named == "analytics" => run_async(cmd_connect_analytics(folder, c.provider, json)),
                Ok(c) => run_async(cmd_connect(folder, c, json)),
                Err(e) => emit(Outcome::fail(json, 1, e)),
            }
        }
        (Some("--help" | "-h" | "help"), _) | (None, _) => {
            print_help();
            i32::from(args.is_empty())
        }
        (Some(verb @ ("status" | "connect" | "disconnect")), None) => usage(&format!("{verb} <folder>")),
        (Some(other), _) => {
            eprintln!("Unknown provider subcommand: {other}");
            print_help();
            1
        }
    }
}

fn print_help() {
    println!("moss provider status <folder> [<part>] [--json]");
    println!("moss provider connect <folder> <part> [--provider <id>] [--list <id> | --new-list <name>] [--json]");
    println!("moss provider disconnect <folder> <part> [--json]");
    println!();
    println!("Parts: {PARTS}. connect reads the key from the variable the provider names (such as SENDGRID_API_KEY), or from stdin.");
}

/// The folder, its site and a signed client, or the failure to print.
fn site(folder: &str, json: bool) -> Result<(String, String, MossSetaClient), Outcome> {
    let root = VaultRoot::resolve(folder);
    let path = root.path();
    let client = client_for_folder(path).map_err(|e| Outcome::fail(json, 1, e))?;
    let site_id = site_id_for_folder(path).map_err(|e| Outcome::fail(json, 1, e))?;
    Ok((path.to_string_lossy().into_owned(), site_id, client))
}

/// `[channels.email] provider`, `None` when the folder names none.
fn named_provider(folder: &str) -> Result<Option<String>, String> {
    read_project_config(folder)?.newsletter_service().transpose()
}

async fn cmd_status(folder: &str, json: bool) -> i32 {
    let (path, site_id, client) = match site(folder, json) {
        Ok(s) => s,
        Err(o) => return emit(o),
    };
    emit(status_flow(&client, &site_id, &path, json).await)
}

async fn status_flow(client: &MossSetaClient, site_id: &str, folder: &str, json: bool) -> Outcome {
    let named = match named_provider(folder) {
        Ok(n) => n,
        Err(e) => return Outcome::fail(json, 1, e),
    };
    let installed = named.as_deref().map(|n| newsletter_provider(folder, n).map(|_| ()));
    let seta: Option<SetaNewsletter> = match client.newsletter_status(site_id).await {
        Ok(s) => Some(s),
        Err(e) => return Outcome::fail(json, 3, e),
    };
    let connected = seta.as_ref().and_then(|s| s.connection.as_ref()).is_some_and(|c| c.state == ConnectionState::Connected);
    let ok = named.is_none() || (connected && matches!(installed, Some(Ok(()))));
    let code = if ok { 0 } else { 3 };
    let newsletter = serde_json::json!({
        "provider": named,
        "installed": installed.as_ref().map(Result::is_ok),
        "problem": installed.and_then(Result::err),
        "connected": connected,
        "seta": seta,
    });
    let accounts = match accounts(folder) {
        Ok(a) => a,
        Err(e) => return Outcome::fail(json, 1, e),
    };
    let services = crate::build::site_config::get_services_config(folder).ok();
    let counted = services.as_ref().and_then(|s| s.analytics.as_ref()?.plugin());
    if json {
        let analytics = counted.map(|(provider, site_id)| serde_json::json!({ "provider": provider, "site_id": site_id }));
        return Outcome { code, out: format!("{}\n", serde_json::json!({ "newsletter": newsletter, "analytics": analytics, "accounts": accounts })), err: String::new() };
    }
    let words = match (&newsletter["provider"], connected) {
        (serde_json::Value::Null, _) => "the hosting service sends it".to_string(),
        (p, true) => format!("{} (connected)", p.as_str().unwrap_or_default()),
        (p, false) => format!("{} (not connected)", p.as_str().unwrap_or_default()),
    };
    let problem = newsletter["problem"].as_str().map(|p| format!("\n  {p}")).unwrap_or_default();
    let rows: String = accounts.iter().map(AccountStatus::row).collect();
    let analytics = counted.map(|(p, id)| format!("analytics: {p} counts it as {id}\n")).unwrap_or_default();
    Outcome { code, out: format!("newsletter: {words}{problem}\n{analytics}{rows}"), err: String::new() }
}

/// Every installed plugin that holds an account: how it signs in, and the
/// parts that one sign-in serves with what each needs and costs.
fn accounts(folder: &str) -> Result<Vec<AccountStatus>, String> {
    use crate::plugins::contributions::provider::{parts, sign_in};
    let installed = crate::plugins::discovery::scan_installed_plugins(folder)?;
    Ok(installed.loaded.into_iter().filter_map(|p| {
        let sign_in = sign_in(&p.manifest)?.kind();
        Some(AccountStatus { parts: parts(&p.manifest), plugin: p.manifest.name, sign_in })
    }).collect())
}

#[derive(serde::Serialize)]
struct AccountStatus {
    plugin: String,
    sign_in: &'static str,
    parts: Vec<crate::plugins::contributions::provider::ProviderEntry>,
}

impl AccountStatus {
    fn row(&self) -> String {
        let parts: Vec<_> = self.parts.iter().map(|p| p.part.name()).collect();
        format!("{}: one {} sign-in for {}\n", self.plugin, self.sign_in, parts.join(", "))
    }
}

async fn cmd_connect(folder: &str, c: Connect, json: bool) -> i32 {
    let (path, site_id, client) = match site(folder, json) {
        Ok(s) => s,
        Err(o) => return emit(o),
    };
    emit(connect_flow(&client, &site_id, &path, c, read_key, json).await)
}

/// The key from `credential.env`, else from stdin when it is not a terminal.
fn read_key(credential: &Credential) -> Result<String, String> {
    if let Some(key) = credential.env.as_deref().and_then(|v| std::env::var(v).ok()).filter(|k| !k.trim().is_empty()) {
        return Ok(key);
    }
    let mut stdin = std::io::stdin();
    if !stdin.is_terminal() {
        let mut key = String::new();
        stdin.read_to_string(&mut key).map_err(|e| format!("reading the key from stdin: {e}"))?;
        if !key.trim().is_empty() {
            return Ok(key);
        }
    }
    let from = credential.env.as_deref().map(|v| format!("set {v}, or ")).unwrap_or_default();
    Err(format!("no key: {from}pipe it in, as in `… | moss provider connect <folder> newsletter`"))
}

async fn connect_flow(
    client: &MossSetaClient,
    site_id: &str,
    folder: &str,
    c: Connect,
    read_key: impl FnOnce(&Credential) -> Result<String, String>,
    json: bool,
) -> Outcome {
    let named = match named_provider(folder) {
        Ok(n) => n,
        Err(e) => return Outcome::fail(json, 1, e),
    };
    let provider = match (named.clone(), c.provider) {
        (Some(a), Some(b)) if a != b => {
            return Outcome::fail(json, 1, format!("this folder's provider is {a}, not {b}: disconnect {a} first"));
        }
        (Some(p), _) | (None, Some(p)) => p,
        (None, None) => return Outcome::fail(json, 1, "this folder names no newsletter provider: pass --provider <id>"),
    };
    let newsletter = match newsletter_provider(folder, &provider) {
        Ok(p) => p,
        Err(e) => return Outcome::fail(json, 1, e),
    };
    let credential = &newsletter.key;
    let paste = match read_key(credential) {
        Ok(k) => k,
        Err(e) => return Outcome::fail(json, 1, e),
    };
    let Some(key) = credential.fits(&paste) else {
        return Outcome::fail(json, 1, format!("that is not a {provider} key: {}", credential.shape()));
    };
    let answer = match client.newsletter_connect(site_id, &key, c.list).await {
        Ok(a) => a,
        Err(e) => return Outcome::fail(json, 3, e),
    };
    let mut report = None;
    let (code, text) = match &answer {
        ConnectAnswer::Lists { account, lists } => {
            let rows: String = lists.iter().map(|l| format!("  {}  {} ({})\n", l.id, l.name, l.count)).collect();
            (2, format!("{account} has these lists; pass --list <id> or --new-list <name>:\n{rows}"))
        }
        ConnectAnswer::Refused { refused } => (3, format!("{}\n", refusal_words(*refused, &provider, &newsletter))),
        ConnectAnswer::Connected(done) => {
            if named.is_none() {
                if let Err(e) = crate::vault::config::save_newsletter_provider(folder, Some(&provider)) {
                    return Outcome::fail(json, 1, format!("connected, but [channels.email] provider was not written: {e}"));
                }
            }
            let carry = client.newsletter_status_and_carry(site_id).await.ok().map(|(_, carry)| carry);
            let lines = swap_report(read_back::Part::Newsletter, &provider_name(folder, &provider), carry, Path::new(folder));
            let text = format!("connected: {} sends to {}\n{}", done.account, done.list.name, lines.lines());
            report = Some(lines);
            (0, text)
        }
    };
    let out = if json { format!("{}\n", with_report(serde_json::json!(answer), report)) } else { text };
    Outcome { code, out, err: String::new() }
}

/// `answer` with the report's `carried` and `kept` lines, when there is a report.
fn with_report(mut answer: serde_json::Value, report: Option<SwapReport>) -> serde_json::Value {
    if let (Some(report), Some(object)) = (report, answer.as_object_mut()) {
        object.insert("carried".into(), serde_json::json!(report.carried));
        object.insert("kept".into(), serde_json::json!(report.kept));
    }
    answer
}

/// The provider's name as its manifest gives it, else the plugin's id.
fn provider_name(folder: &str, plugin: &str) -> String {
    crate::plugins::bundled::read_installed_manifest(&crate::plugins::plugin_dir(folder, plugin))
        .map(|m| m.display_name.unwrap_or(m.name))
        .unwrap_or_else(|| plugin.to_string())
}

async fn cmd_connect_analytics(folder: &str, provider: Option<String>, json: bool) -> i32 {
    let root = VaultRoot::resolve(folder);
    emit(connect_analytics_flow(root.as_str(), provider, read_key, json).await)
}

/// The plugin named by `--provider` or `[services.analytics]`, its key read
/// as for a newsletter; with no key to read, the one kept is used.
async fn connect_analytics_flow(
    folder: &str,
    provider: Option<String>,
    read_key: impl FnOnce(&Credential) -> Result<String, String>,
    json: bool,
) -> Outcome {
    use crate::plugins::contributions::provider::{sign_in, SignIn};
    use crate::plugins::manager::part_call::PartRefusal;
    let named = crate::build::site_config::get_services_config(folder).ok().and_then(|s| s.analytics).and_then(|a| a.plugin().map(|(p, _)| p.to_string()));
    let Some(plugin) = provider.or(named) else {
        return Outcome::fail(json, 1, "this folder names no analytics provider: pass --provider <plugin>");
    };
    let manager = match crate::plugins::manager::PluginManager::new(folder, crate::plugins::adapter_host::AdapterHost::headless(crate::build::ports::reporter::discard_owned())) {
        Ok(m) => m,
        Err(e) => return Outcome::fail(json, 1, e),
    };
    let manifest = crate::plugins::bundled::read_installed_manifest(&crate::plugins::plugin_dir(folder, &plugin));
    let credential = manifest.and_then(|m| match sign_in(&m) {
        Some(SignIn::Key(c)) => Some(c),
        _ => None,
    });
    let read = credential.as_ref().map(read_key);
    let paste = read.as_ref().and_then(|r| r.as_ref().ok());
    let refusal = match manager.connect_analytics(&plugin, paste.map(String::as_str)).await {
        Ok(site_id) => {
            let report = swap_report(read_back::Part::Analytics, &provider_name(folder, &plugin), None, Path::new(folder));
            let out = match json {
                true => format!("{}\n", with_report(serde_json::json!({ "status": "connected", "provider": plugin, "site_id": site_id }), Some(report))),
                false => format!("connected: {plugin} counts this site as {site_id}\n{}", report.lines()),
            };
            return Outcome { code: 0, out, err: String::new() };
        }
        Err(r) => r,
    };
    let code = if matches!(refusal, PartRefusal::NotServed | PartRefusal::WrongKey { .. }) { 1 } else { 3 };
    let why = match (&refusal, read.and_then(Result::err)) {
        (PartRefusal::SignIn, Some(no_key)) => no_key,
        _ => refusal.words(&plugin, credential.as_ref().map(|c| c.url.as_str())),
    };
    Outcome::fail(json, code, why)
}

/// What a refusal means and what to do about it, in the provider's own words.
fn refusal_words(refused: NewsletterRefusal, provider: &str, newsletter: &Newsletter) -> String {
    let at = |url: Option<&String>| url.map(|u| format!(" at {u}")).unwrap_or_default();
    let keys = at(Some(&newsletter.key.url));
    let body = &newsletter.body;
    match refused {
        NewsletterRefusal::Auth => format!("{provider} did not accept the key: make a new one{keys}"),
        NewsletterRefusal::Scopes => {
            let permission = &newsletter.needs;
            format!("the key does not have {permission}: make a new one with {permission}{keys}")
        }
        NewsletterRefusal::WebhooksFull => {
            format!("{provider} has no room for another webhook: remove one{}, then connect again", at(body.webhooks_url.as_ref()))
        }
        NewsletterRefusal::Sender => format!("{provider} cannot send from that address: add it{}", at(body.senders_url.as_ref())),
        NewsletterRefusal::CannotSend => "the connected key cannot send: connect again with a new key".to_string(),
        NewsletterRefusal::Unknown => format!("{provider} refused the key and gave no reason moss knows"),
        NewsletterRefusal::Unreachable => "moss's server is not answering: try again".to_string(),
    }
}

async fn cmd_disconnect(folder: &str, json: bool) -> i32 {
    let (path, site_id, client) = match site(folder, json) {
        Ok(s) => s,
        Err(o) => return emit(o),
    };
    emit(disconnect_flow(&client, &site_id, &path, json).await)
}

/// The hosting service forgets the connection first, so a refused call leaves
/// the folder's line as it was.
async fn disconnect_flow(client: &MossSetaClient, site_id: &str, folder: &str, json: bool) -> Outcome {
    if let Err(e) = client.newsletter_disconnect(site_id).await {
        return Outcome::fail(json, 3, e);
    }
    if let Err(e) = crate::vault::config::save_newsletter_provider(folder, None) {
        return Outcome::fail(json, 1, e);
    }
    let out = if json { format!("{}\n", serde_json::json!({ "status": "disconnected" })) } else { "disconnected\n".into() };
    Outcome { code: 0, out, err: String::new() }
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
