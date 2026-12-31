//! `moss import` of a downloaded Ghost export leaves its readers waiting where
//! the app looks for them.
use std::{fs, path::{Path, PathBuf}, process::Command};
use moss_build::vault::import::waiting_readers::{member_directory, write_record, MemberHandoff, RECORD};

struct Computer { root: tempfile::TempDir }

impl Computer {
    fn new() -> Self {
        let computer = Self { root: tempfile::tempdir().unwrap() };
        for dir in ["home", "site", "export"] { fs::create_dir(computer.path(dir)).unwrap(); }
        let database = Path::new(env!("CARGO_MANIFEST_DIR")).join("../moss-build/tests/fixtures/ghost-bundle/export.json");
        fs::copy(database, computer.path("export/journal.ghost.json")).unwrap();
        fs::write(computer.path("export/members.csv"), "email,subscribed_to_emails\nada@example.test,true\n").unwrap();
        computer
    }
    fn path(&self, name: &str) -> PathBuf { self.root.path().join(name) }
    fn data(&self) -> PathBuf {
        let data = if cfg!(target_os = "macos") { "home/Library/Application Support/host.moss.publisher" } else { "home/data/host.moss.publisher" };
        self.path(data)
    }
    /// The app's place for this site's waiting list.
    fn list(&self) -> PathBuf {
        fs::create_dir_all(self.data()).unwrap();
        member_directory(&self.data(), &self.path("site")).unwrap()
    }
    fn import(&self, more: &[&str]) -> (bool, String) { self.import_into("site", more) }
    fn import_into(&self, folder: &str, more: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_moss-cli"))
            .arg("import").arg(self.path("export")).arg(self.path(folder)).args(more)
            .env("HOME", self.path("home")).env("XDG_DATA_HOME", self.path("home/data")).env("MOSS_HOME", self.path("home/.moss"))
            .output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

fn record(list: &Path) -> MemberHandoff { serde_json::from_slice(&fs::read(list.join(RECORD)).unwrap()).unwrap() }

/// Every kept reader file under `dir`.
fn reader_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).flat_map(|path| match path.is_dir() {
        true => reader_files(&path),
        false => Vec::from_iter(path.ends_with("members.csv").then_some(path)),
    }).collect()
}

#[test]
fn a_ghost_exports_readers_wait_for_the_site() {
    let computer = Computer::new();
    let (ok, said) = computer.import(&[]);
    assert!(ok && said.contains("Add to subscribers"), "{said}");
    let list = computer.list();
    let first = record(&list);
    assert_eq!((first.directory, first.folder), (list.clone(), fs::canonicalize(computer.path("site")).unwrap()));
    assert_eq!(reader_files(&list).len(), 1);
    assert!(reader_files(&computer.path("site")).is_empty());

    // A second import never replaces the list, and says where its own files are.
    let (ok, said) = computer.import(&[]);
    assert!(ok && said.contains("already waiting"), "{said}");
    assert_eq!(record(&list).id, first.id);
    let apart = reader_files(&computer.data()).into_iter().find(|file| !file.starts_with(&list)).expect("the second import's files");
    assert!(said.contains(apart.to_str().unwrap()), "{said}");
}

/// An import makes its folder a site of its own, inside another site too.
#[test]
fn readers_imported_below_a_site_wait_for_the_folder_the_command_names() {
    let computer = Computer::new();
    fs::create_dir(computer.path("site/.moss")).unwrap();
    let (ok, said) = computer.import_into("site/journal", &[]);
    let journal = fs::canonicalize(computer.path("site/journal")).unwrap();
    assert!(ok && journal.join(".moss/config.toml").is_file());
    assert!(said.contains("site/journal. After the first publish"), "{said}");
    assert_eq!(record(&member_directory(&computer.data(), &journal).unwrap()).folder, journal);
    assert!(!computer.list().exists());
}

#[test]
fn an_import_running_in_the_app_keeps_its_claim() {
    let computer = Computer::new();
    let list = computer.list();
    fs::create_dir(&list).unwrap();
    let id = write_record(&list, &list, &computer.path("site"), None, false).unwrap();
    let (ok, said) = computer.import(&[]);
    assert!(ok && said.contains("already waiting"), "{said}");
    assert_eq!(record(&list).id, id);
    assert!(reader_files(&list).is_empty());
}

#[test]
fn a_chosen_members_directory_keeps_the_files_and_no_list_waits() {
    let computer = Computer::new();
    let own = computer.path("own");
    let (ok, said) = computer.import(&["--members-dir", own.to_str().unwrap()]);
    assert!(ok && !said.contains("Add to subscribers"), "{said}");
    assert_eq!(reader_files(&own).len(), 1);
    assert!(!computer.list().exists());
}
