use std::path::Path;

use super::*;
use crate::build::manifest::{hold_back_for_tests, keep_articles_for_tests};
use crate::config::deployment::DomainDeploymentConfig;
use crate::syndication::channel::Form;
use crate::syndication::record::{Handoff, Records, RemoteRef, State, Stays};
use crate::syndication::send::{after_live, send_due, HeldWhy, Outcome, SendOptions, Sent};

const UID: &str = "aaaa0001";
const SITE: &str = "https://www.example.org";

/// Fake network: return the outbound job in the posted address.
fn echo_channel(root: &Path, name: &str, idempotent: bool) {
    let posted = "async function (job) { return { success: true, copy: { id: '1', url: 'https://network.example/' + encodeURIComponent(JSON.stringify(job)) } }; }";
    let drafted = "async function (job) { return { success: true, copy: { handoff: { id: 'd-1', text: JSON.stringify(job), open_url: 'https://network.example/d-1' } } }; }";
    let update = format!("async function (job) {{ return job.previous.id === 'd-1' ? await ({drafted})(job) : await ({posted})(job); }}");
    let find = "async function () { return { success: true, copy: { handoff: { id: 'd-1', text: '', open_url: 'https://network.example/d-1' } } }; }";
    crate::syndication::test_channel(root, name, &format!("{{ publish_copy: {posted}, update_copy: {update}, find_copy: {find} }}"));
    let path = root.join(".moss/plugins").join(name).join("manifest.json");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["contributes"]["channel"]["syndication"] = serde_json::json!({ "forms": [name], "idempotent": idempotent });
    std::fs::write(path, manifest.to_string()).unwrap();
}

fn echoed_job(url: &str) -> String {
    percent_encoding::percent_decode_str(url.strip_prefix("https://network.example/").unwrap())
        .decode_utf8_lossy().into_owned()
}

/// The post as one build holds it: `words` are its title, text, description and cover.
fn built(folder: &std::path::Path, words: &str, dressed: bool) -> ArticleMap {
    let front = if dressed { serde_json::json!({ "description": format!("{words} description"), "cover": format!("{words}.png") }) } else { serde_json::json!({}) };
    let post: ArticleInfo = serde_json::from_value(serde_json::json!({
        "source_path": "a.md", "title": words,
        "url_path": "a/", "date": null, "uid": UID, "syndicate": ["long", "short"], "frontmatter": front
    })).unwrap();
    let mut map = ArticleMap::default();
    map.page_site_names.insert(post.url_path.clone(), format!("{words} site"));
    map.articles.insert(post.url_path.clone(), post);
    crate::build::scan::article_bodies::give_bodies(folder, &mut map, &[("a/", &format!("{words} text."), Some(&format!("<p>{words} text.</p>")))]).unwrap();
    map
}

struct Site {
    dir: tempfile::TempDir,
    folder: ArticleMap,
}

impl Site {
    /// A folder whose page reads "Folder" and whose last publish, at `domain`'s
    /// own host, reads "Live". `long` takes articles and `short` takes posts;
    /// each writes the job it was given into its answer's address.
    fn new(idempotent: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.md"), "---\ntitle: Folder\n---\nFolder text.\n").unwrap();
        for name in ["long", "short"] {
            echo_channel(root, name, idempotent);
        }
        let folder = built(root, "Folder", true);
        let live = built(root, "Live", true);
        let site = Self { dir, folder };
        site.publish("g2", Some(&live));
        site
    }

    fn root(&self) -> &Path { self.dir.path() }

    fn publish(&self, generation: &str, map: Option<&ArticleMap>) {
        if let Some(map) = map {
            let (mut kept, words) = (map.clone(), map.articles.get("a/").map(|a| a.title.clone()).unwrap_or_default());
            let texts: &[(&str, &str, Option<&str>)] = &[("a/", &format!("{words} text."), Some(&format!("<p>{words} text.</p>")))];
            crate::build::scan::article_bodies::give_bodies(self.root(), &mut kept, if map.articles.contains_key("a/") { texts } else { &[] }).unwrap();
            keep_articles_for_tests(self.root(), generation, &kept).unwrap();
        }
        let config = DomainDeploymentConfig {
            site_id: Some("example".into()), last_deployment_url: Some("https://example.org".into()),
            last_deployed_generation_id: Some(generation.into()), ..Default::default()
        };
        crate::vault::deployment_state::save_domain_config(&self.root().to_string_lossy(), &config).unwrap();
        crate::vault::deployment_state::record_site_id(&self.root().to_string_lossy(), "example").unwrap();
    }

    fn records(&self) -> Records { Records::in_vault(&crate::moss_paths::MossPaths::new(self.root())) }

    /// Each channel's record, planned by an earlier publish of the page: "Old", with no description and no cover.
    fn record(&self, state: State, tweak: impl Fn(&mut CopyRecord)) {
        let old = built(self.dir.path(), "Old", false);
        for channel in ["long", "short"] {
            let mut r = CopyRecord::due(UID, channel, "a.md", "a/");
            r.state = state;
            r.site_url = Some(SITE.into());
            r.post = Some(Box::new(PublishedPost::new(&old.articles["a/"], &old).unwrap()));
            tweak(&mut r);
            self.records().save(&r).unwrap();
        }
    }

    /// Send to one channel alone, with the website left out; what it said and the job it was given.
    async fn send(&self, channel: &str, retry: bool) -> (Option<Outcome>, serde_json::Value) {
        let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&self.root().to_string_lossy()).unwrap();
        let emit = |_: &Sent| {};
        let channels = [channel.to_string()];
        let opts = SendOptions { only_source: Some("a.md"), only_channel: Some(channel), retry: if retry { &channels } else { &[] }, ..SendOptions::test(SITE, &emit) };
        let outcome = send_due(self.root(), &manager, &self.folder, &opts).await.pop().map(|s| s.outcome);
        let job = match &outcome {
            Some(Outcome::HandedOff { text, .. }) => text.clone(),
            Some(Outcome::Posted { url } | Outcome::Updated { url }) => echoed_job(url),
            _ => String::new(),
        };
        (outcome, serde_json::from_str(&job).unwrap_or_default())
    }

    /// Every channel is given the page as `words`: text, description and cover.
    async fn each_sends(&self, words: &str, retry: bool) {
        let (said, job) = self.send("long", retry).await;
        let article = &job["article"];
        assert_eq!(article["title"], words, "{said:?}");
        assert!(article["html"].as_str().unwrap().contains(&format!("{words} text.")), "{article}");
        let dressed = words != "Old";
        assert_eq!(article["description"].as_str(), dressed.then(|| format!("{words} description")).as_deref(), "{article}");
        assert_eq!(article["cover"].as_str(), dressed.then(|| format!("{SITE}/{words}.png")).as_deref(), "{article}");
        let (said, job) = self.send("short", retry).await;
        assert!(job["parts"][0]["text"].as_str().is_some_and(|t| t.contains(&format!("{words} text."))), "{said:?} {job}");
    }
}

fn draft(r: &mut CopyRecord) {
    r.handoff = Some(Handoff { text: String::new(), open_url: Some("https://network.example/d-1".into()), id: Some("d-1".into()), missing: vec![], scheduled: false, unread: false, unseen: false });
}

fn posted(r: &mut CopyRecord) {
    r.remote = Some(RemoteRef { id: "1".into(), url: "https://network.example/1".into() });
    r.form = Some(if r.channel == "long" { Form::Long } else { Form::Short });
}

/// A draft made from a page that had no description and no cover is sent again,
/// to its channel alone, after the site was published with both. The folder is
/// ahead of the site.
#[tokio::test]
async fn a_draft_sent_again_to_one_channel_alone_carries_the_live_page() {
    let site = Site::new(false);
    site.record(State::HandedOff, draft);
    site.each_sends("Live", false).await;
    let kept = site.records().get(UID, "long").unwrap();
    assert_eq!(kept.post.unwrap().article.title, "Live", "the draft is compared with the next publish as it stands now");
}

#[tokio::test]
async fn a_first_copy_and_a_rewritten_one_carry_the_live_page() {
    let site = Site::new(false);
    site.record(State::Due, |_| {});
    site.each_sends("Live", false).await;
    let site = Site::new(false);
    site.record(State::Posted, posted);
    site.each_sends("Live", true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_deleted_copy_resent_after_an_unpublished_rebuild_carries_the_live_article() {
    use crate::build::manifest::{published_article, SealedManifest};
    use crate::deploy::one_shot::{build_and_seal, require_sealed};
    use crate::moss_paths::MossPaths;
    use crate::vault::deployment_state::{record_publish, PublishOutcome};

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let root = crate::vault::paths::VaultRoot::resolve(folder);
    let session = crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(root.as_str()));
    echo_channel(folder, "long", false);
    std::fs::write(folder.join(".moss/state.toml"), "[deployment]\nsite_id = \"site-1\"\n").unwrap();
    std::fs::write(folder.join("index.md"), "---\ntitle: Home\n---\nWelcome.\n").unwrap();
    let write_article = |body: &str| {
        std::fs::write(folder.join("a.md"), format!("---\ntitle: A note\nuid: {UID}\nsyndicate: [long]\n---\n{body}\n")).unwrap();
    };
    let build = || async {
        let host = crate::cli::host::cli_host_ports(&session);
        require_sealed(build_and_seal(&root, host, crate::build::PluginMode::Skip, false).await.unwrap()).unwrap()
    };
    let cache = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned());
    let emit = |_: &Sent| {};
    let send = async |retry| {
        let channels = ["long".to_string()];
        let opts = SendOptions { only_source: Some("a.md"), retry: if retry { &channels } else { &[] }, ..SendOptions::test(SITE, &emit) };
        let sent = after_live(folder, &opts, || cache.get_or_create(root.as_str())).await;
        let [Sent { outcome: Outcome::Posted { url }, .. }] = sent.as_slice() else {
            panic!("expected one posted copy, got {sent:?}");
        };
        serde_json::from_str::<serde_json::Value>(&echoed_job(url)).unwrap()
    };

    let published_words = "The published article.";
    let unpublished_words = "The unpublished edit.";
    write_article(published_words);
    let published: SealedManifest = build().await;
    crate::deploy::landed::tests::land(folder, &published).await;
    record_publish(root.as_str(), "moss:site-1", PublishOutcome {
        url: SITE.into(), generation_id: Some(published.generation_id().to_string()), ..Default::default()
    }).unwrap();
    let first = send(false).await;
    assert!(first["article"]["html"].as_str().unwrap().contains(published_words), "{first}");

    write_article(unpublished_words);
    let rebuilt = build().await;
    assert_ne!(rebuilt.generation_id(), published.generation_id());
    let mp = MossPaths::new(folder);
    let latest = serde_json::from_slice::<ArticleMap>(&std::fs::read(mp.article_map()).unwrap()).unwrap().read_from_latest(&mp);
    let latest_article = latest.articles.values().find(|a| a.source_path == "a.md").unwrap();
    assert!(latest.body_of(latest_article).unwrap().content.contains(unpublished_words), "latest build: {latest_article:?}");
    let live = crate::build::site_config::get_domain_config(root.as_str()).unwrap();
    assert_eq!(live.last_deployed_generation_id.as_deref(), Some(published.generation_id()));
    assert!(published_article(folder, "a.md").unwrap().unwrap().content.contains(published_words));

    let records = Records::in_vault(&mp);
    let mut prior = records.get(UID, "long").unwrap();
    assert_eq!((prior.state, prior.post.as_ref(), prior.update_due), (State::Posted, None, false));
    // The remote copy is gone and forgotten, so the retry posts again even if its text is unchanged.
    prior.start_over();
    records.save(&prior).unwrap();
    let resent = send(true).await;
    let body = resent["article"]["html"].as_str().unwrap();
    assert!(body.contains(published_words) && !body.contains(unpublished_words),
        "expected the resend to carry {published_words:?}, but its outbound article was {body:?}");
}

/// The network may already hold the copy that was cut off, under this same key.
#[tokio::test]
async fn an_interrupted_attempt_is_finished_with_the_post_it_began_with() {
    let site = Site::new(true);
    site.record(State::Sending, |_| {});
    site.each_sends("Old", false).await;
}

#[tokio::test]
async fn an_attempt_records_the_post_it_gave_the_network() {
    let site = Site::new(true);
    site.record(State::Due, |_| {});
    let bundle = site.root().join(".moss/plugins/long/main.bundle.js");
    std::fs::write(&bundle, "window.LONGPlugin = { publish_copy: async function () { throw new Error('cut off'); } };").unwrap();
    assert!(matches!(site.send("long", false).await.0, Some(Outcome::Held { why: HeldWhy::Failed, .. })));
    let cut = site.records().get(UID, "long").unwrap();
    assert!(!cut.definite_first() && cut.post.as_ref().unwrap().article.title == "Live", "{cut:?}");
}

/// An update that failed leaves the draft's own post in its record, so the next publish still sees that it is behind.
#[tokio::test]
async fn a_draft_the_network_refused_to_rewrite_keeps_its_own_post() {
    let site = Site::new(false);
    site.record(State::HandedOff, draft);
    let bundle = site.root().join(".moss/plugins/long/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap();
    std::fs::write(&bundle, js.replace("update_copy: ", "update_copy: async function () { return { success: false, message: 'no' }; }, unused: ")).unwrap();
    assert!(matches!(site.send("long", false).await.0, Some(Outcome::Refused { .. })));
    assert_eq!(site.records().get(UID, "long").unwrap().post.unwrap().article.title, "Old");
}

/// The press would give the network the words it has: what changed is only in the folder.
#[tokio::test]
async fn a_press_on_a_copy_that_already_says_what_the_site_says_waits_for_a_publish() {
    for stays in [None, Some(Stays::Locked)] {
        let mut site = Site::new(false);
        site.record(State::Due, |_| {});
        assert!(matches!(site.send("long", false).await.0, Some(Outcome::Posted { .. })));
        let mut r = site.records().get(UID, "long").unwrap();
        r.stays = stays;
        site.records().save(&r).unwrap();
        let (said, _) = site.send("long", true).await;
        assert!(matches!(said, Some(Outcome::Held { why: HeldWhy::NotPublished, .. })), "{said:?}");
        assert_eq!(site.records().get(UID, "long").unwrap(), r, "the copy stands as it was");
        site.folder = built(site.dir.path(), "Live", true);
        let (said, _) = site.send("long", true).await;
        assert!(matches!(said, Some(Outcome::Updated { .. } | Outcome::Posted { .. })), "with nothing new in the folder the press writes it again: {said:?}");
    }
}

#[tokio::test]
async fn a_page_the_last_publish_does_not_serve_is_not_sent() {
    for (state, tweak) in [(State::Due, (|_| {}) as fn(&mut CopyRecord)), (State::HandedOff, draft), (State::Posted, posted)] {
        let site = Site::new(false);
        site.record(state, tweak);
        hold_back_for_tests(site.root(), "g2", &["a/index.html"]).unwrap();
        let (said, _) = site.send("long", state == State::Posted).await;
        assert!(matches!(said, Some(Outcome::Held { why: HeldWhy::NotPublished, .. })), "held back, {state:?}: {said:?}");
        site.publish("g3", Some(&ArticleMap::default()));
        let (said, _) = site.send("long", state == State::Posted).await;
        assert!(matches!(said, Some(Outcome::Held { why: HeldWhy::NotPublished, .. })), "absent, {state:?}: {said:?}");
    }
}

#[tokio::test]
async fn a_copy_of_another_target_or_from_another_computer_carries_the_post_its_record_keeps() {
    let site = Site::new(false);
    site.record(State::Due, |r| r.site_url = Some("https://elsewhere.example".into()));
    let (said, job) = site.send("long", false).await;
    assert_eq!(job["article"]["title"], "Old", "{said:?}");

    let site = Site::new(false);
    site.publish("not-here", None);
    site.record(State::Due, |_| {});
    site.each_sends("Old", false).await;
    let site = Site::new(false);
    site.publish("not-here", None);
    site.record(State::Due, |r| r.post = None);
    site.each_sends("Folder", false).await;
}

/// A site at an onion address keeps its domain's copies apart from the onion's publish.
#[test]
fn an_onion_publish_is_not_what_the_domain_serves() {
    let site = Site::new(false);
    let config = DomainDeploymentConfig {
        deploy_method: Some("onionpress".into()), domain: Some("example.org".into()),
        site_url: Some(format!("http://{}.onion", "a".repeat(56))), last_deployed_generation_id: Some("g2".into()), ..Default::default()
    };
    crate::vault::deployment_state::save_domain_config(&site.root().to_string_lossy(), &config).unwrap();
    std::fs::OpenOptions::new().append(true).open(site.root().join(".moss/config.toml")).and_then(|mut f| std::io::Write::write_all(&mut f, b"[site]\nurl = \"https://example.org\"\n[hooks]\ndeploy = \"onionpress\"\n")).unwrap();
    let by_uid = HashMap::new();
    let pages = Pages::read(site.root(), &site.folder, &by_uid);
    assert!(!pages.serves("https://example.org"), "{:?}", pages.hosts);
    assert!(pages.serves(&format!("http://{}.onion/", "a".repeat(56))), "{:?}", pages.hosts);
}

/// Its words, the site's name and its drawn formulas come from one build, and
/// its address goes into the file where that is now.
#[test]
fn a_live_page_is_shaped_from_its_own_build() {
    let mut site = Site::new(false);
    site.folder.articles.get_mut("a/").unwrap().source_path = "moved.md".into();
    let post = site.folder.articles["a/"].clone();
    let by_uid = HashMap::from([(UID.to_string(), &post)]);
    let pages = Pages::read(site.root(), &site.folder, &by_uid);
    let page = pages.of(&CopyRecord::due(UID, "long", "a.md", "a/"), SITE, true).unwrap().unwrap();
    let shape = page.shape(&crate::config::ConfigFile::parse("").unwrap(), site.root(), "long");
    assert_eq!(shape.site_name.as_deref(), Some("Live site"));
    assert_eq!(shape.output, Some(crate::moss_paths::MossPaths::new(site.root()).generation_dir("g2")));
    assert_eq!((page.published.article.title.as_str(), page.published.article.source_path.as_str()), ("Live", "moved.md"));
}
