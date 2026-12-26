use std::cell::RefCell;

use super::*;

const PLUGIN: &str = "shop";
const MANIFEST: &str = r#"{"name":"shop","version":"1.0.0","contributes":{
  "public_data":{"keys":["timezone","open.*"]},
  "site_settings":{
    "settings":[{"key":"timezone","type":"string"},{"key":"desk_email","type":"string"},{"key":"open","type":"object","fields":[{"key":"mon","type":"array","items":{"type":"string"}}]}],
    "live":{"service":"commerce","path":"/sites/{site}/schedule","keys":["enabled","timezone","open","desk_email"],"connect":"/sites/{site}","published":"/sites/{site}/refresh"}}}}"#;

/// The service's side of the contract, shared by every computer.
#[derive(Default)]
struct Shop {
    known: bool,
    /// Another host's site has the id, until this one is introduced.
    others: bool,
    offline: bool,
    saved: Option<(String, Value)>,
    published: Option<String>,
    /// The published file the host serves.
    serving: String,
    calls: Vec<String>,
}

fn hash_of(v: &Value) -> String {
    format!("hash of {v}")
}

impl Service for &RefCell<Shop> {
    async fn call(&self, method: Method, path: &str, body: Option<&Value>) -> Result<(u16, Value), SetaError> {
        let mut s = self.borrow_mut();
        if s.offline {
            return Err(SetaError::Http(crate::system::proxy_reqwest::client().get("not an address").build().unwrap_err()));
        }
        s.calls.push(format!("{method} {path}"));
        if path == "/sites/her-site" {
            if body.unwrap()["address"] != "https://her-site.example" {
                return Ok((422, json!({"error": "unsupported_address"})));
            }
            s.known = true;
            s.others = false;
            return Ok((200, json!({"ok": true})));
        }
        if !s.known {
            return Ok((404, json!({"error": "unknown_site"})));
        }
        if s.others {
            return Ok((403, json!({"error": "Not authorized for this site"})));
        }
        if method == Method::POST {
            let hash = body.unwrap()["hash"].as_str().unwrap().to_string();
            if hash != s.serving {
                return Ok((409, json!({"error": "hash_mismatch"})));
            }
            s.published = Some(hash);
            return Ok((200, json!({"ok": true})));
        }
        let held = |s: &Shop| match &s.saved {
            Some((hash, settings)) => json!({"hash": hash, "settings": settings}),
            None => json!({"hash": null, "settings": null}),
        };
        if let Some(body) = body {
            let settings = &body["settings"];
            if !settings["timezone"].as_str().is_some_and(|z| z.contains('/')) {
                return Ok((422, json!({"error": "invalid_schedule", "field": "timezone", "detail": "booking.timezone: an IANA time zone"})));
            }
            let current = s.saved.as_ref().map(|(hash, _)| hash.clone());
            if current.as_deref() != Some(&hash_of(settings)) {
                if current.is_some() && current.as_deref() != body["base"].as_str() {
                    let mut said = held(&s);
                    said["error"] = "changed_elsewhere".into();
                    return Ok((409, said));
                }
                s.saved = Some((hash_of(settings), settings.clone()));
            }
        }
        Ok((200, held(&s)))
    }
}

/// One computer: its copy of the folder and its own record.
struct Mac {
    dir: tempfile::TempDir,
}

impl Mac {
    fn new(config: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let plugin = dir.path().join(".moss/plugins/shop");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("manifest.json"), MANIFEST).unwrap();
        let mac = Self { dir };
        mac.edit(config);
        mac
    }
    fn folder(&self) -> &str {
        self.dir.path().to_str().unwrap()
    }
    /// A hand edit, or a folder sync, of the config file.
    fn edit(&self, table: &str) {
        std::fs::write(self.dir.path().join(".moss/config.toml"), format!("schema_version = 6\n\n[services.shop]\n{table}\n")).unwrap();
    }
    fn live(&self) -> LiveSettings {
        manifest_of(self.folder(), PLUGIN).unwrap().0.contributes.unwrap().site_settings.unwrap().live.unwrap()
    }
    fn values(&self) -> Value {
        in_folder(self.folder(), PLUGIN, &self.live()).unwrap().unwrap()
    }
    fn site<'a>(&self, shop: &'a RefCell<Shop>) -> Site<&'a RefCell<Shop>> {
        let record_at = self.dir.path().join("record.json");
        Site {
            service: shop,
            path: "/sites/her-site/schedule".into(),
            connect: Some(("/sites/her-site".into(), json!({"address": "https://her-site.example"}))),
            published: Some("/sites/her-site/refresh".into()),
            record: read_record(&record_at, "https://shop.example"),
            record_at,
        }
    }
    async fn sync(&self, shop: &RefCell<Shop>) -> LiveStatus {
        self.site(shop).sync(&self.values(), false).await
    }
    async fn take(&self, shop: &RefCell<Shop>, hash: &str) -> Result<LiveStatus, String> {
        let declared = manifest_of(self.folder(), PLUGIN)?.0.contributes.unwrap().site_settings.unwrap();
        self.site(shop).take(self.folder(), PLUGIN, &declared, &self.live(), hash).await
    }
    async fn look(&self, shop: &RefCell<Shop>) -> LiveStatus {
        self.site(shop).sync(&self.values(), true).await
    }
}

const NEW_YORK: &str = "timezone = \"America/New_York\"\nopen = { mon = [\"09:00-14:30\"] }";
const BERLIN: &str = "timezone = \"Europe/Berlin\"\nopen = { mon = [\"10:00-16:00\"] }";

fn zone(shop: &RefCell<Shop>) -> String {
    shop.borrow().saved.as_ref().unwrap().1["timezone"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn changed_hours_are_live_without_a_publish_and_sent_once() {
    let (mac, shop) = (Mac::new(NEW_YORK), RefCell::new(Shop::default()));
    assert_eq!(mac.sync(&shop).await, LiveStatus::Live);
    assert_eq!(shop.borrow().calls, ["PUT /sites/her-site/schedule", "PUT /sites/her-site", "PUT /sites/her-site/schedule"], "the first call introduces the site");
    mac.edit(BERLIN);
    assert_eq!(mac.sync(&shop).await, LiveStatus::Live);
    assert_eq!(zone(&shop), "Europe/Berlin");
    let calls = shop.borrow().calls.len();
    assert_eq!(mac.sync(&shop).await, LiveStatus::Live);
    assert_eq!(shop.borrow().calls.len(), calls, "unchanged settings make no call");
    assert_eq!(shop.borrow().published, None);
}

#[tokio::test]
async fn a_change_made_offline_waits_and_goes_when_the_service_answers() {
    let (mac, shop) = (Mac::new(NEW_YORK), RefCell::new(Shop::default()));
    mac.sync(&shop).await;
    shop.borrow_mut().offline = true;
    assert_eq!(mac.look(&shop).await, LiveStatus::Live, "what the service took stays live");
    mac.edit(BERLIN);
    assert_eq!(mac.sync(&shop).await, pending(UNAVAILABLE));
    assert_eq!(zone(&shop), "America/New_York");
    shop.borrow_mut().offline = false;
    assert_eq!(mac.sync(&shop).await, LiveStatus::Live);
    assert_eq!(zone(&shop), "Europe/Berlin");
}

#[tokio::test]
async fn a_second_computer_with_older_hours_never_undoes_newer_ones() {
    let (a, b, shop) = (Mac::new(NEW_YORK), Mac::new(NEW_YORK), RefCell::new(Shop::default()));
    a.sync(&shop).await;
    b.sync(&shop).await;
    a.edit(BERLIN);
    a.sync(&shop).await;
    // Its folder has not caught up: nothing here changed, so nothing is sent.
    assert_eq!(b.sync(&shop).await, LiveStatus::Live);
    assert_eq!(zone(&shop), "Europe/Berlin");
    assert!(matches!(b.look(&shop).await, LiveStatus::Conflict { service, .. } if service["timezone"] == "Europe/Berlin"));
    // The folder sync brings the change, which the service already has.
    b.edit(BERLIN);
    assert_eq!(b.sync(&shop).await, LiveStatus::Live);

    a.edit(NEW_YORK);
    a.sync(&shop).await;
    b.edit("timezone = \"Asia/Tokyo\"");
    let LiveStatus::Conflict { folder, service, hash } = b.sync(&shop).await else { panic!("both changed") };
    assert_eq!((folder["timezone"].as_str(), service["timezone"].as_str()), (Some("Asia/Tokyo"), Some("America/New_York")));
    assert_eq!(zone(&shop), "America/New_York");
    // The person keeps this folder's.
    assert_eq!(b.site(&shop).send(&b.values(), Some(hash)).await, LiveStatus::Live);
    assert_eq!(zone(&shop), "Asia/Tokyo");
}

#[tokio::test]
async fn a_first_sync_with_different_hours_there_asks_and_can_take_them() {
    let (a, shop) = (Mac::new(BERLIN), RefCell::new(Shop::default()));
    a.edit(&format!("enabled = true\n{BERLIN}"));
    a.sync(&shop).await;
    let b = Mac::new(&format!("{NEW_YORK}\ndesk_email = \"old@her-site.example\"\nprice = 5"));
    let LiveStatus::Conflict { hash, .. } = b.sync(&shop).await else { panic!("the service holds other hours") };
    let declared = manifest_of(b.folder(), PLUGIN).unwrap().0.contributes.unwrap().site_settings.unwrap();
    assert!(matches!(b.take(&shop, "another").await, Ok(LiveStatus::Conflict { .. })), "it changed again since it was shown");
    assert_eq!(b.take(&shop, &hash).await, Ok(LiveStatus::Live));
    for key in ["enabled", "timezone", "open"] {
        assert_eq!(b.values()[key], a.values()[key]);
    }
    assert_eq!(crate::vault::config::plugin_settings(b.folder(), PLUGIN).unwrap()["price"], 5, "other settings stay");
    let calls = shop.borrow().calls.len();
    assert_eq!(b.sync(&shop).await, LiveStatus::Live);
    assert_eq!(shop.borrow().calls.len(), calls);

    let strange = json!({"enabled": {"a": 1}, "timezone": "Europe/Berlin"});
    assert!(crate::vault::config::adopt_live_settings(b.folder(), PLUGIN, &declared, &b.live().keys, &strange).is_err());
}

#[tokio::test]
async fn taking_the_services_copy_keeps_what_it_never_had_and_drops_what_was_removed_there() {
    let (a, shop) = (Mac::new(BERLIN), RefCell::new(Shop::default()));
    a.sync(&shop).await;
    let desk = "desk_email = \"desk@her-site.example\"";
    let b = Mac::new(&format!("{NEW_YORK}\n{desk}"));
    let LiveStatus::Conflict { service, hash, .. } = b.sync(&shop).await else { panic!("the service holds other hours") };
    assert_eq!(service["desk_email"], "desk@her-site.example", "the choice does not show it as lost");
    assert_eq!(b.take(&shop, &hash).await, Ok(LiveStatus::Live));
    assert_eq!((&b.values()["timezone"], &b.values()["desk_email"]), (&json!("Europe/Berlin"), &json!("desk@her-site.example")));
    assert_eq!(shop.borrow().saved.as_ref().unwrap().1, b.values(), "and the service has it now");

    // Both have it; the other computer removes it while this one changes its hours.
    a.edit(&format!("{BERLIN}\n{desk}"));
    a.sync(&shop).await;
    a.edit(NEW_YORK);
    assert_eq!(a.sync(&shop).await, LiveStatus::Live);
    b.edit(&format!("timezone = \"Asia/Tokyo\"\n{desk}"));
    let LiveStatus::Conflict { service, hash, .. } = b.sync(&shop).await else { panic!("both changed") };
    assert_eq!(service.get("desk_email"), None, "the choice shows it as removed");
    assert_eq!(b.take(&shop, &hash).await, Ok(LiveStatus::Live));
    assert_eq!(b.values(), a.values());
}

#[tokio::test]
async fn a_folder_that_only_adds_to_the_services_copy_is_sent_without_asking() {
    let (a, shop) = (Mac::new(BERLIN), RefCell::new(Shop::default()));
    a.sync(&shop).await;
    let b = Mac::new(&format!("{BERLIN}\ndesk_email = \"desk@her-site.example\""));
    assert_eq!(b.sync(&shop).await, LiveStatus::Live);
    assert_eq!(shop.borrow().saved.as_ref().unwrap().1, b.values());
}

#[tokio::test]
async fn a_value_the_service_refuses_is_named_and_the_last_good_one_stays() {
    let (mac, shop) = (Mac::new(BERLIN), RefCell::new(Shop::default()));
    mac.sync(&shop).await;
    mac.edit("timezone = \"Berlin\"");
    assert!(matches!(mac.sync(&shop).await, LiveStatus::Refused { field: Some(f), .. } if f == "timezone"));
    assert_eq!(zone(&shop), "Europe/Berlin");
}

#[tokio::test]
async fn a_service_that_lost_its_copy_is_sent_it_again() {
    let (mac, shop) = (Mac::new(BERLIN), RefCell::new(Shop::default()));
    mac.sync(&shop).await;
    *shop.borrow_mut() = Shop::default();
    assert_eq!(mac.look(&shop).await, LiveStatus::Live);
    assert_eq!(zone(&shop), "Europe/Berlin");
}

#[tokio::test]
async fn a_publish_names_its_file_until_the_service_reads_it_and_sends_no_hours() {
    let (mac, shop) = (Mac::new(BERLIN), RefCell::new(Shop::default()));
    mac.sync(&shop).await;
    let mut site = mac.site(&shop);
    site.remember(|r| r.published = Some(("new".into(), 0)));
    shop.borrow_mut().offline = true;
    assert!(!site.refresh().await);
    shop.borrow_mut().offline = false;
    assert!(!mac.site(&shop).refresh().await, "the host still serves the old file");
    shop.borrow_mut().serving = "new".into();
    let saved = shop.borrow().saved.clone();
    assert!(mac.site(&shop).refresh().await);
    assert_eq!(shop.borrow().published.as_deref(), Some("new"));
    assert_eq!(shop.borrow().saved, saved);
    let calls = shop.borrow().calls.len();
    assert!(mac.site(&shop).refresh().await);
    assert_eq!(shop.borrow().calls.len(), calls, "told once");
}

#[tokio::test]
async fn a_site_on_its_own_domain_is_not_introduced() {
    let (mac, shop) = (Mac::new(BERLIN), RefCell::new(Shop::default()));
    let mut site = mac.site(&shop);
    site.connect = Some(("/sites/her-site".into(), json!({"address": "https://her-own.example"})));
    assert_eq!(site.sync(&mac.values(), false).await, pending(UNSUPPORTED_ADDRESS));
}

#[tokio::test]
async fn an_id_another_host_gave_out_is_claimed_by_introducing_the_site() {
    let (mac, shop) = (Mac::new(BERLIN), RefCell::new(Shop { known: true, others: true, ..Shop::default() }));
    assert_eq!(mac.sync(&shop).await, LiveStatus::Live);
    assert_eq!(zone(&shop), "Europe/Berlin");
    // Where the site may not be introduced, the person is told they are not the owner.
    shop.borrow_mut().others = true;
    let mut site = mac.site(&shop);
    site.connect = Some(("/sites/her-site".into(), json!({"address": "https://her-own.example"})));
    site.record.sent = None;
    assert_eq!(site.sync(&mac.values(), false).await, pending(NOT_OWNER));
}

#[tokio::test]
async fn a_publish_noted_while_an_older_one_is_still_being_told_is_not_lost() {
    let (mac, shop) = (Mac::new(BERLIN), RefCell::new(Shop { serving: "old".into(), ..Shop::default() }));
    let mut telling = mac.site(&shop);
    telling.remember(|r| r.published = Some(("old".into(), 0)));
    mac.site(&shop).remember(|r| r.published = Some(("new".into(), 0)));
    assert!(telling.refresh().await);
    assert_eq!(mac.site(&shop).record.published, Some(("new".into(), 0)));
    // Nor by a settings sync that started before it.
    telling.record.published = None;
    telling.sync(&mac.values(), false).await;
    assert_eq!(mac.site(&shop).record.published, Some(("new".into(), 0)));
}

#[tokio::test(start_paused = true)]
async fn a_silent_service_does_not_hold_up_a_finished_publish() {
    let began = tokio::time::Instant::now();
    look_twice(std::future::pending).await;
    assert!(began.elapsed() <= Duration::from_secs(12), "{:?}", began.elapsed());
}

#[test]
fn the_log_names_the_state_and_no_value() {
    let private = json!({"desk_email": "desk@her-site.example"});
    let said = [LiveStatus::Conflict { folder: private.clone(), service: private.clone(), hash: "h".into() }, LiveStatus::Refused { field: Some("desk_email".into()), detail: private.to_string() }];
    assert_eq!(said.each_ref().map(state_of), ["conflict", "refused"]);
}

#[test]
fn a_record_from_another_service_is_not_this_ones() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("record.json");
    std::fs::write(&at, r#"{"service":"https://a.example","hash":"h","sent":{}}"#).unwrap();
    assert_eq!(read_record(&at, "https://a.example").hash.as_deref(), Some("h"));
    assert_eq!(read_record(&at, "https://b.example").hash, None);
}

#[test]
fn a_manifest_declares_live_keys_or_none() {
    let parse = |live: Value| {
        let text = json!({"name":"shop","version":"1.0.0","contributes":{"site_settings":{"settings":[],"live":live}}}).to_string();
        crate::plugins::types::PluginManifest::parse(&text).map_err(|e| e.to_string())
    };
    assert!(parse(Value::Null).unwrap().contributes.unwrap().site_settings.unwrap().live.is_none());
    assert!(parse(json!({"service":"commerce","path":"/sites/{site}/schedule","keys":["timezone"]})).is_ok());
    for bad in [
        json!({"service":"commerce","path":"/a","keys":[]}),
        json!({"service":"commerce","path":"/a","keys":["open.mon"]}),
        json!({"service":"commerce","path":"/a","keys":["api_key"]}),
        json!({"service":"commerce","path":"https://evil.example/a","keys":["timezone"]}),
        json!({"service":"commerce","path":"/a","keys":["timezone"],"connect":"//evil.example"}),
        json!({"service":"commerce","path":"/a","keys":["timezone"],"published":"/a/{other}"}),
    ] {
        assert!(parse(bad.clone()).is_err(), "{bad}");
    }
}
