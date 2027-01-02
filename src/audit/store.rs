use std::collections::{BTreeMap, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::budget::TargetResult;
use super::discover::Folder;
use super::lighthouse::Measurement;
use super::problem::Audits;
use super::runtime::{Engine, Runtime};
use crate::cache::Later;
use crate::output::hex;

const FORMAT: u32 = 5;
const RESUME_FOR: Duration = Duration::from_hours(6);
const FILE_CLOCK_LAG: Duration = Duration::from_millis(20);
const KEEP_FOR: Duration = Duration::from_hours(24 * 30);
const VERSION_WITHIN: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Record {
    pub(crate) saved: u64,
    #[serde(skip)]
    pub(crate) touched: bool,
    #[serde(skip)]
    pub(crate) is_in_doubt: bool,
    pub(crate) files: Option<BTreeMap<String, Option<String>>>,
    pub(crate) elsewhere: Option<BTreeMap<String, String>>,
    pub(crate) result: TargetResult,
    pub(crate) samples: Vec<Measurement>,
    pub(crate) audits: Audits,
}

impl Record {
    pub(crate) fn without_files(self) -> Self {
        Self {
            files: None,
            elsewhere: None,
            ..self
        }
    }
}

type Print = Arc<OnceLock<Option<String>>>;

#[derive(Debug)]
pub(crate) struct Store {
    dir: PathBuf,
    settings: String,
    elsewhere: Mutex<HashMap<String, Print>>,
    tools: Vec<PathBuf>,
    opened: Later,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

pub(crate) fn digest(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hex(&hasher.finalize())
}

fn engine_print(engine: &Engine) -> String {
    match engine {
        Engine::Managed { .. } => super::worker::SCRIPT.to_owned(),
        Engine::Program(program) => std::fs::read(program)
            .map_or_else(|_| String::new(), |bytes| hex(&Sha256::digest(bytes))),
    }
}

fn is_a_script(program: &Path) -> bool {
    let mut start = [0_u8; 2];
    std::fs::File::open(program)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| start == *b"#!")
}

fn said_version(chrome: &Path, within: Duration) -> Option<String> {
    let mut command = Command::new(chrome);
    _ = command.arg("--version");
    super::environment::clean(&mut command);
    let said = crate::child::answer_within(&mut command, within).ok()??;
    let text = String::from_utf8_lossy(&said).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn starts_another(chrome: &Path, real: &Path) -> bool {
    cfg!(unix) && (is_a_script(real) || chrome.file_name() != real.file_name())
}

fn chrome_print(chrome: &Path) -> String {
    let real = chrome
        .canonicalize()
        .unwrap_or_else(|_| chrome.to_path_buf());
    let version = starts_another(chrome, &real)
        .then(|| said_version(chrome, VERSION_WITHIN))
        .flatten();
    let beside = real.parent().map(|dir| dir.join("chrome"));
    [Some(real), beside]
        .into_iter()
        .flatten()
        .filter_map(|path| {
            let meta = std::fs::metadata(&path).ok()?;
            let changed = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some(format!(
                "{}:{}:{}",
                path.display(),
                meta.len(),
                changed.as_secs()
            ))
        })
        .chain(version)
        .collect::<Vec<_>>()
        .join(";")
}

pub(crate) fn file_print(folder: &Folder, address: &str) -> Option<String> {
    let file = folder.file(address)?;
    Some(hex(&Sha256::digest(rasp_write::read_disk(file).ok()?)))
}

pub(crate) fn changed_since(folder: &Folder, address: &str, moment: SystemTime) -> bool {
    folder
        .file(address)
        .and_then(|file| std::fs::metadata(file).ok()?.modified().ok())
        .is_some_and(|changed| changed >= moment - FILE_CLOCK_LAG)
}

impl Store {
    pub(crate) fn open(root: &Path, runtime: &Runtime, runs: usize) -> Self {
        let opened = Later::from_now();
        let dir = crate::cache::configured_dir(root)
            .unwrap_or_else(|| root.join(crate::pipeline::cache::DIR))
            .join("audit");
        Self {
            dir,
            settings: digest(&[
                &FORMAT.to_string(),
                env!("CARGO_PKG_VERSION"),
                &runtime.lighthouse_label,
                &engine_print(&runtime.engine),
                &chrome_print(&runtime.chrome),
                &runs.to_string(),
            ]),
            elsewhere: Mutex::default(),
            tools: match &runtime.engine {
                Engine::Program(program) => vec![program, &runtime.chrome],
                Engine::Managed { .. } => vec![&runtime.chrome],
            }
            .into_iter()
            .filter(|tool| tool.is_file())
            .cloned()
            .collect(),
            opened,
        }
    }

    pub(crate) fn has_the_same_tools(&self) -> bool {
        let mut later = self.opened.clone();
        self.tools.iter().all(|tool| later.held(tool))
    }

    pub(crate) fn print_of(&self, url: &str) -> Option<String> {
        let print = Arc::clone(
            self.elsewhere
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(url.to_owned())
                .or_default(),
        );
        print.get_or_init(|| super::live::print(url)).clone()
    }

    pub(crate) fn key(&self, address: &str, form_factor: &str) -> String {
        digest(&[&self.settings, address, form_factor])
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }

    pub(crate) fn load(&self, key: &str, folder: Option<&Folder>) -> Option<Record> {
        let text = std::fs::read_to_string(self.path(key)).ok()?;
        let record: Record = serde_json::from_str(&text).ok()?;
        let age = Duration::from_secs(now().saturating_sub(record.saved));
        let usable = match (&record.files, folder) {
            (Some(files), Some(folder)) => {
                age < KEEP_FOR
                    && files
                        .iter()
                        .all(|(file, print)| file_print(folder, file) == *print)
                    && record
                        .elsewhere
                        .iter()
                        .flatten()
                        .all(|(url, print)| self.print_of(url).as_ref() == Some(print))
            }
            (None, None) => age < RESUME_FOR,
            _ => false,
        };
        usable.then_some(record)
    }

    pub(crate) fn save(&self, key: &str, mut record: Record) -> Result<()> {
        record.saved = now();
        rasp_write::create_folders(&self.dir)
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let ignore = self.dir.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n")?;
        }
        let path = self.path(key);
        crate::write::replace(&path, serde_json::to_string(&record)?)
            .with_context(|| format!("cannot write {}", path.display()))
    }

    pub(crate) fn forget(&self, key: &str) {
        drop(std::fs::remove_file(self.path(key)));
    }

    pub(crate) fn tidy(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
            let old = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .is_ok_and(|changed| changed.elapsed().is_ok_and(|age| age > KEEP_FOR));
            if old && path.extension().is_some_and(|e| e == "json") {
                drop(std::fs::remove_file(path));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::{Duration, SystemTime};

    use super::{KEEP_FOR, Record, Store, changed_since, file_print, now};
    use crate::audit::discover::Folder;
    use crate::audit::runtime::{Engine, Runtime};

    fn runtime() -> Runtime {
        Runtime {
            chrome: "/no/chrome".into(),
            chrome_label: "Chrome".to_owned(),
            engine: Engine::Program("lighthouse".into()),
            lighthouse_label: "Lighthouse 1".to_owned(),
        }
    }

    #[test]
    fn a_result_lasts_until_a_file_or_a_setting_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let site = root.join("dist");
        std::fs::create_dir_all(&site).unwrap();
        let folder = Folder {
            dir: site.clone(),
            mount: "/docs".to_owned(),
        };
        std::fs::write(site.join("index.html"), "one").unwrap();
        let store = Store::open(&root, &runtime(), 3);
        let key = store.key("dist/", "mobile");
        assert!(store.load(&key, Some(&folder)).is_none(), "empty");
        let print = |path: &str| (path.to_owned(), file_print(&folder, path));
        let record = Record {
            files: Some(BTreeMap::from([
                print("/docs/"),
                print("/docs/favicon.ico"),
            ])),
            ..Record::default()
        };
        store.save(&key, record).unwrap();
        assert!(store.load(&key, Some(&folder)).is_some(), "unchanged");
        assert!(store.load(&key, None).is_none(), "another kind of site");
        std::fs::write(site.join("favicon.ico"), "new").unwrap();
        assert!(
            store.load(&key, Some(&folder)).is_none(),
            "a missing file came"
        );
        std::fs::remove_file(site.join("favicon.ico")).unwrap();
        assert!(store.load(&key, Some(&folder)).is_some(), "back again");
        std::fs::write(site.join("index.html"), "two").unwrap();
        assert!(
            store.load(&key, Some(&folder)).is_none(),
            "the page changed"
        );
        let more = Store::open(&root, &runtime(), 5);
        assert_ne!(more.key("dist/", "mobile"), key, "runs");
        assert_ne!(store.key("dist/", "desktop"), key, "form factor");
    }

    #[test]
    fn a_file_stamped_by_a_clock_that_lags_counts_as_changed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Folder {
            dir: dir.path().canonicalize().unwrap(),
            mount: String::new(),
        };
        let file = std::fs::File::create(dir.path().join("index.html")).unwrap();
        let start = SystemTime::now();
        let written = |before: u64| {
            file.set_modified(start - Duration::from_millis(before))
                .unwrap();
            changed_since(&folder, "/", start)
        };
        assert!(written(0), "at the start");
        assert!(written(4), "one tick of the file clock behind");
        assert!(!written(1000), "before the start");
    }

    #[cfg(unix)]
    #[test]
    fn a_page_that_was_another_one_for_a_moment_is_in_doubt() {
        let held = |during: &dyn Fn(&std::path::Path)| {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap().join("dist");
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join("a.html"), "one").unwrap();
            let folder = Folder {
                dir: root.clone(),
                mount: String::new(),
            };
            std::thread::sleep(Duration::from_millis(40));
            let mut later = crate::cache::Later::from_now();
            during(&root);
            folder.held("/a", &mut later)
        };
        assert!(held(&|_| {}));
        assert!(!held(&|root| {
            std::fs::rename(root.join("a.html"), root.join("b")).unwrap();
            std::fs::rename(root.join("b"), root.join("a.html")).unwrap();
        }));
        assert!(!held(&|root| {
            std::fs::write(root.join("a"), "two").unwrap();
            std::fs::remove_file(root.join("a")).unwrap();
        }));
        assert!(!held(&|root| {
            let file = std::fs::File::options()
                .write(true)
                .open(root.join("a.html"))
                .unwrap();
            let before = file.metadata().unwrap().modified().unwrap();
            std::fs::write(root.join("a.html"), "two").unwrap();
            std::fs::write(root.join("a.html"), "one").unwrap();
            file.set_modified(before).unwrap();
        }));
    }

    #[test]
    fn using_a_result_does_not_make_it_younger() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("index.html"), "one").unwrap();
        let folder = Folder {
            dir: root.clone(),
            mount: String::new(),
        };
        let store = Store::open(&root, &runtime(), 1);
        let record = Record {
            files: Some(BTreeMap::from([("/".to_owned(), file_print(&folder, "/"))])),
            ..Record::default()
        };
        store.save("k", record.clone()).unwrap();
        assert!(store.load("k", Some(&folder)).is_some());
        let old = Record {
            saved: now() - KEEP_FOR.as_secs(),
            ..record
        };
        std::fs::write(store.path("k"), serde_json::to_string(&old).unwrap()).unwrap();
        assert!(store.load("k", Some(&folder)).is_none());
    }

    #[test]
    fn another_lighthouse_at_the_same_place_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("lighthouse");
        let mut runtime = runtime();
        runtime.engine = Engine::Program(program.clone());
        let key = |text: &str| {
            std::fs::write(&program, text).unwrap();
            Store::open(dir.path(), &runtime, 1).key("/", "mobile")
        };
        assert_ne!(key("one"), key("two"));
        assert_eq!(key("one"), key("one"));
    }

    #[cfg(unix)]
    #[test]
    fn another_browser_behind_the_same_script_starts_again() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let program = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        std::fs::create_dir_all(dir.path().join("lib")).unwrap();
        let mut runtime = runtime();
        runtime.chrome = program("chromium", "exec \"$(dirname \"$0\")/lib/chromium\" \"$@\"");
        let key = |version: &str| {
            drop(program("lib/chromium", &format!("echo Chromium {version}")));
            Store::open(dir.path(), &runtime, 1).key("/", "mobile")
        };
        assert_ne!(key("158.0.1"), key("159.0.1"));
        assert_eq!(key("159.0.1"), key("159.0.1"));
    }

    #[cfg(unix)]
    #[test]
    fn a_browser_that_never_tells_its_version_is_ended_with_all_it_started() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chromium");
        let pid = dir.path().join("chromium.pid");
        for (text, version) in [
            ("sleep 600 & echo $! > \"$0.pid\"; wait", None),
            (
                "sleep 600 & echo $! > \"$0.pid\"; echo Chromium 1",
                Some("Chromium 1"),
            ),
        ] {
            std::fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            let asked = std::time::Instant::now();
            let said = super::said_version(&path, Duration::from_secs(2));
            assert_eq!(said.as_deref(), version);
            assert!(asked.elapsed() < Duration::from_secs(60), "{text}");
            let sleeper = std::fs::read_to_string(&pid).unwrap();
            let is_alive = || {
                let mut ask = std::process::Command::new("kill");
                let asked = ask.args(["-0", sleeper.trim()]).output();
                asked.is_ok_and(|output| output.status.success())
            };
            for _ in 0..500 {
                if version.is_some() || !is_alive() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(is_alive(), version.is_some(), "{text}");
            drop(
                std::process::Command::new("kill")
                    .arg(sleeper.trim())
                    .status(),
            );
        }
    }

    #[test]
    fn live_results_only_serve_an_interrupted_run() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), &runtime(), 1);
        store.save("k", Record::default()).unwrap();
        assert!(store.load("k", None).is_some(), "continue");
        let path = store.path("k");
        let old = Record {
            saved: 1,
            ..Record::default()
        };
        std::fs::write(&path, serde_json::to_string(&old).unwrap()).unwrap();
        assert!(store.load("k", None).is_none(), "too old");
        store.forget("k");
        assert!(!path.exists(), "forgotten");
    }
}
