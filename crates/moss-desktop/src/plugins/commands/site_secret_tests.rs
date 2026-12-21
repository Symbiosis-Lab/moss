use super::*;
use std::cell::RefCell;

/// The service's side of the contract: it keeps one value, or remembers a disconnect.
#[derive(Default)]
struct Service {
    value: Option<String>,
    forgotten: bool,
    sent: usize,
}

impl Service {
    fn post(&mut self, value: Option<&str>) -> ServiceState {
        self.sent += 1;
        self.forgotten = value.is_none();
        self.value = value.map(str::to_string);
        self.get()
    }
    fn get(&self) -> ServiceState {
        let state = if self.value.is_some() { Held::Set } else if self.forgotten { Held::Forgotten } else { Held::None };
        ServiceState { state, fingerprint: self.value.as_deref().map(fingerprint), read_at: None, error: None }
    }
}

/// One computer's own store.
struct Mac {
    _dir: tempfile::TempDir,
    store: SecretStore,
}

impl Mac {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = SecretStore::in_app_data(dir.path());
        Self { _dir: dir, store }
    }
    fn local(&self) -> Option<String> {
        let (scope, key) = entry("booking", "her-site", "calendar").unwrap();
        self.store.get(&scope, &key).unwrap()
    }
    /// This computer talking to `service`, through the commands' own [`set`] and [`open`].
    fn on<'a>(&'a self, service: &'a RefCell<Service>) -> Site<'a> {
        Site { mac: self, service }
    }
}

struct Site<'a> {
    mac: &'a Mac,
    service: &'a RefCell<Service>,
}

impl SecretSite for Site<'_> {
    async fn fetch(&self) -> Result<ServiceState, String> {
        Ok(self.service.borrow().get())
    }
    async fn send(&self, value: Option<&str>) -> Result<ServiceState, String> {
        Ok(self.service.borrow_mut().post(value))
    }
    fn local(&self) -> Result<Option<String>, String> {
        Ok(self.mac.local())
    }
    fn keep(&self, value: Option<&str>) -> Result<(), String> {
        let (scope, key) = entry("booking", "her-site", "calendar").unwrap();
        match value {
            Some(v) => self.mac.store.set(&scope, &key, v),
            None => self.mac.store.remove(&scope, &key),
        }
        .map_err(|e| format!("{e:?}"))
    }
}

const OLD: &str = "https://calendar.example/private-old/basic.ics";
const NEW: &str = "webcal://calendar.example/private-new/basic.ics";

#[tokio::test]
async fn a_disconnect_on_one_mac_is_not_undone_by_the_others_copy() {
    let (a, b, service) = (Mac::new(), Mac::new(), RefCell::new(Service::default()));
    set(&b.on(&service), Some(OLD)).await.unwrap();
    set(&a.on(&service), None).await.unwrap();
    let shown = open(&b.on(&service)).await.unwrap();
    assert!(!shown.connected);
    assert_eq!(b.local(), None);
    assert_eq!(service.borrow().get().state, Held::Forgotten);
    assert_eq!(service.borrow().sent, 2);
}

#[tokio::test]
async fn a_replacement_on_one_mac_drops_the_others_copy_and_sends_nothing() {
    let (a, b, service) = (Mac::new(), Mac::new(), RefCell::new(Service::default()));
    set(&b.on(&service), Some(OLD)).await.unwrap();
    set(&a.on(&service), Some(NEW)).await.unwrap();
    let shown = open(&b.on(&service)).await.unwrap();
    assert!(shown.connected);
    assert_eq!(shown.host, None);
    assert_eq!(b.local(), None);
    assert_eq!(service.borrow().value.as_deref(), Some(NEW));
    assert_eq!(service.borrow().sent, 2);
}

#[tokio::test]
async fn a_service_with_none_is_sent_the_copy_exactly_once() {
    let (a, service) = (Mac::new(), RefCell::new(Service::default()));
    set(&a.on(&service), Some(NEW)).await.unwrap();
    let fresh = RefCell::new(Service::default());
    let shown = open(&a.on(&fresh)).await.unwrap();
    assert!(shown.connected);
    assert_eq!(shown.host.as_deref(), Some("calendar.example"));
    assert_eq!(fresh.borrow().value.as_deref(), Some(NEW));
    open(&a.on(&fresh)).await.unwrap();
    assert_eq!(fresh.borrow().sent, 1);
}

#[test]
fn an_answer_with_an_unknown_state_or_error_is_refused() {
    let parse = |json: &str| serde_json::from_str::<ServiceState>(json);
    assert_eq!(parse(r#"{"state":"set","fingerprint":"ba7816bf","read_at":5,"error":"gone"}"#).unwrap().error, Some(SecretError::Gone));
    assert!(parse(r#"{"state":"pending","fingerprint":null,"read_at":null,"error":null}"#).is_err());
    assert!(parse(r#"{"state":"set","fingerprint":null,"read_at":null,"error":"timeout"}"#).is_err());
}

#[test]
fn the_fingerprint_is_the_first_eight_hex_of_the_sha256() {
    assert_eq!(fingerprint("abc"), "ba7816bf");
}
