use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use serde_json::{Value, json};

pub const ENGINE_LIMIT: usize = 10;
pub const RUN_LIMIT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crash {
    pub engine: String,
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub engine: &'static str,
    pub path: PathBuf,
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub what: String,
    pub path: PathBuf,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Earlier {
    pub crashes: Vec<Crash>,
    pub kept: Vec<Kept>,
}

impl Earlier {
    #[must_use]
    pub fn to_json(&self) -> Value {
        let crashes: Vec<Value> = self
            .crashes
            .iter()
            .map(|crash| json!([crash.engine, exact::to_json(&crash.path), crash.reason]))
            .collect();
        let kept: Vec<Value> = self
            .kept
            .iter()
            .map(|kept| json!([kept.what, exact::to_json(&kept.path), kept.value]))
            .collect();
        json!({ "crashes": crashes, "kept": kept })
    }

    #[must_use]
    pub fn from_json(state: &Value) -> Option<Self> {
        let mut earlier = Self::default();
        for entry in state.get("crashes")?.as_array()? {
            let (engine, path, reason) = entry_from_json(entry)?;
            earlier.crashes.push(Crash {
                engine,
                path,
                reason,
            });
        }
        for entry in state.get("kept")?.as_array()? {
            let (what, path, value) = entry_from_json(entry)?;
            earlier.kept.push(Kept { what, path, value });
        }
        Some(earlier)
    }
}

fn entry_from_json(entry: &Value) -> Option<(String, PathBuf, String)> {
    let text = |index: usize| Some(entry.get(index)?.as_str()?.to_owned());
    Some((text(0)?, exact::from_json(entry.get(1)?)?, text(2)?))
}

mod exact {
    use std::path::{Path, PathBuf};

    use serde_json::{Value, json};

    pub(crate) fn to_json(path: &Path) -> Value {
        path.to_str()
            .map_or_else(|| json!(raw(path)), |text| json!(text))
    }

    pub(crate) fn from_json(path: &Value) -> Option<PathBuf> {
        if let Some(text) = path.as_str() {
            return Some(text.into());
        }
        let mut units = Vec::new();
        for unit in path.as_array()? {
            units.push(u16::try_from(unit.as_u64()?).ok()?);
        }
        Some(name(&units))
    }

    #[cfg(unix)]
    fn raw(path: &Path) -> Vec<u16> {
        use std::os::unix::ffi::OsStrExt as _;
        path.as_os_str()
            .as_bytes()
            .iter()
            .copied()
            .map(u16::from)
            .collect()
    }

    #[cfg(unix)]
    fn name(units: &[u16]) -> PathBuf {
        use std::os::unix::ffi::OsStringExt as _;
        let bytes = units.iter().filter_map(|unit| u8::try_from(*unit).ok());
        std::ffi::OsString::from_vec(bytes.collect()).into()
    }

    #[cfg(windows)]
    fn raw(path: &Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt as _;
        path.as_os_str().encode_wide().collect()
    }

    #[cfg(windows)]
    fn name(units: &[u16]) -> PathBuf {
        use std::os::windows::ffi::OsStringExt as _;
        std::ffi::OsString::from_wide(units).into()
    }

    #[cfg(not(any(unix, windows)))]
    fn raw(path: &Path) -> Vec<u16> {
        path.to_string_lossy().encode_utf16().collect()
    }

    #[cfg(not(any(unix, windows)))]
    fn name(units: &[u16]) -> PathBuf {
        String::from_utf16_lossy(units).into()
    }
}

#[derive(Debug, Default)]
struct Known {
    crashes: Vec<Crash>,
    resolved: Vec<PathBuf>,
    stopped: Vec<String>,
    kept: Vec<Kept>,
    places: HashMap<String, usize>,
}

static KNOWN: OnceLock<Known> = OnceLock::new();
static FINAL: AtomicBool = AtomicBool::new(false);
static CRASHING: AtomicBool = AtomicBool::new(false);
static TOLD: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

struct Works {
    all: Vec<Work>,
    under_way: usize,
}

thread_local! {
    static WORK: RefCell<Works> = const {
        RefCell::new(Works {
            all: Vec::new(),
            under_way: 0,
        })
    };
}

impl Works {
    fn start(&mut self, engine: &'static str, path: &Path, optional: bool) {
        if let Some(place) = self.all.get_mut(self.under_way) {
            place.engine = engine;
            place.optional = optional;
            let name = place.path.as_mut_os_string();
            name.clear();
            name.push(path);
        } else {
            self.all.push(Work {
                engine,
                path: path.to_path_buf(),
                optional,
            });
        }
        self.under_way += 1;
    }

    fn current(&self) -> Option<&Work> {
        self.all.get(self.under_way.checked_sub(1)?)
    }
}

#[derive(Debug)]
#[must_use = "the file is only named while this is alive"]
pub struct Working(());

impl Drop for Working {
    fn drop(&mut self) {
        _ = WORK.try_with(|work| {
            if let Ok(mut work) = work.try_borrow_mut() {
                work.under_way = work.under_way.saturating_sub(1);
            }
        });
    }
}

pub fn stop_working() {
    CRASHING.store(true, Ordering::Release);
}

pub fn wait_if_stopped() {
    while CRASHING.load(Ordering::Acquire) {
        std::thread::park();
    }
}

fn enter(engine: &'static str, path: &Path, optional: bool) -> Working {
    wait_if_stopped();
    _ = WORK.try_with(|work| {
        if let Ok(mut work) = work.try_borrow_mut() {
            work.start(engine, path, optional);
        }
    });
    Working(())
}

fn start(engine: &'static str, path: &Path, optional: bool) -> Working {
    let working = enter(engine, path, optional);
    rehearse(engine, path);
    working
}

pub fn carried<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let current = current();
    move || {
        let _working = current.map(|work| enter(work.engine, &work.path, work.optional));
        work()
    }
}

#[cfg_attr(
    not(debug_assertions),
    expect(unused_variables, reason = "a release never crashes on purpose")
)]
#[inline]
pub fn rehearse(engine: &str, path: &Path) {
    #[cfg(debug_assertions)]
    planned::crash(engine, path);
}

pub fn working(engine: &'static str, path: &Path) -> Option<Working> {
    may_work(engine, path).then(|| start(engine, path, true))
}

#[inline]
fn may_work(engine: &str, path: &Path) -> bool {
    KNOWN.get().is_none() || left_out(engine, path).is_none()
}

pub fn reading(engine: &'static str, path: &Path) -> Working {
    start(engine, path, false)
}

#[must_use]
pub fn current() -> Option<Work> {
    WORK.try_with(|work| work.try_borrow().ok()?.current().cloned())
        .ok()
        .flatten()
}

pub fn carry_on(work: Option<Work>) -> Option<Working> {
    work.map(|work| {
        _ = WORK.try_with(|works| {
            if let Ok(mut works) = works.try_borrow_mut() {
                works.start(work.engine, &work.path, work.optional);
            }
        });
        Working(())
    })
}

fn stops(crashes: &[Crash]) -> Vec<String> {
    let mut stopped: Vec<String> = Vec::new();
    for (earlier, crash) in crashes.iter().enumerate() {
        let crashes_so_far = crashes
            .iter()
            .take(earlier + 1)
            .filter(|other| other.engine == crash.engine)
            .count();
        let stops = earlier >= RUN_LIMIT || crashes_so_far >= ENGINE_LIMIT;
        if stops && !stopped.contains(&crash.engine) {
            stopped.push(crash.engine.clone());
        }
    }
    stopped
}

fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

pub fn end_on_a_panic() {
    FINAL.store(true, Ordering::Release);
}

#[must_use]
pub fn panics_are_final() -> bool {
    cfg!(panic = "abort") || FINAL.load(Ordering::Acquire)
}

pub fn recall(earlier: Earlier) {
    let stopped = stops(&earlier.crashes);
    drop(
        KNOWN.set(Known {
            resolved: earlier
                .crashes
                .iter()
                .map(|crash| resolved(&crash.path))
                .collect(),
            crashes: earlier.crashes,
            stopped,
            places: earlier
                .kept
                .iter()
                .enumerate()
                .map(|(place, kept)| (key(&kept.what, &kept.path), place))
                .collect(),
            kept: earlier.kept,
        }),
    );
}

#[must_use]
pub fn crashes() -> &'static [Crash] {
    KNOWN.get().map_or(&[], |known| &known.crashes)
}

#[must_use]
pub fn stopped() -> &'static [String] {
    KNOWN.get().map_or(&[], |known| &known.stopped)
}

#[must_use]
pub fn same_file(one: &Path, other: &Path) -> bool {
    one == other || resolved(one) == resolved(other)
}

fn crash_of(engine: &str, path: &Path) -> Option<&'static Crash> {
    let known = KNOWN.get()?;
    let mut crashes = known
        .crashes
        .iter()
        .zip(&known.resolved)
        .filter(|(crash, _)| crash.engine == engine)
        .peekable();
    _ = crashes.peek()?;
    let path = resolved(path);
    crashes
        .find(|(_, crashed)| **crashed == path)
        .map(|(crash, _)| crash)
}

#[must_use]
pub fn left_out(engine: &str, path: &Path) -> Option<String> {
    let known = KNOWN.get()?;
    if let Some(crash) = crash_of(engine, path) {
        return Some(format!("{engine} crashed: {}", crash.reason));
    }
    known
        .stopped
        .iter()
        .any(|stopped| stopped == engine)
        .then(|| {
            let files = if crashes_of(engine) == 1 {
                "another file".to_owned()
            } else {
                format!("{} other files", crashes_of(engine))
            };
            format!("{engine} crashed on {files}, so it was stopped")
        })
}

#[must_use]
pub fn crashes_of(engine: &str) -> usize {
    crashes()
        .iter()
        .filter(|crash| crash.engine == engine)
        .count()
}

#[must_use]
pub fn crashed(path: &Path) -> bool {
    let known = KNOWN.get().filter(|known| !known.resolved.is_empty());
    known.is_some_and(|known| known.resolved.contains(&resolved(path)))
}

#[must_use]
pub fn looked_at(engine: &str, files: &[PathBuf]) -> usize {
    if KNOWN.get().is_none() {
        return files.len();
    }
    files
        .iter()
        .filter(|file| left_out(engine, file).is_none())
        .count()
}

pub fn tell(engine: &str, path: &Path) {
    let path = crash_of(engine, path).map_or(path, |crash| &crash.path);
    TOLD.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((engine.to_owned(), path.to_path_buf()));
}

#[must_use]
pub fn untold() -> Vec<&'static Crash> {
    let told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    crashes()
        .iter()
        .filter(|crash| {
            !told
                .iter()
                .any(|(engine, path)| *engine == crash.engine && *path == crash.path)
                && kept(&told_by(&crash.engine), &crash.path).is_none()
        })
        .collect()
}

fn told_by(engine: &str) -> String {
    format!("told: {engine}")
}

pub fn keep_told() {
    let told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(told.iter().map(|(engine, path)| Kept {
            what: told_by(engine),
            path: path.clone(),
            value: String::new(),
        }));
}

pub fn keep(what: &'static str, path: &Path, value: String) {
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Kept {
            what: what.to_owned(),
            path: path.to_path_buf(),
            value,
        });
}

#[must_use]
pub fn kept(what: &str, path: &Path) -> Option<&'static str> {
    let known = KNOWN.get().filter(|known| !known.kept.is_empty())?;
    let place = *known.places.get(&key(what, path))?;
    known.kept.get(place).map(|kept| kept.value.as_str())
}

#[must_use]
pub fn kept_so_far(what: &str, path: &Path) -> Option<String> {
    let now = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    now.iter()
        .rev()
        .find(|kept| kept.what == what && kept.path == path)
        .map(|kept| kept.value.clone())
        .or_else(|| kept(what, path).map(str::to_owned))
}

fn key(what: &str, path: &Path) -> String {
    let path: PathBuf = path.components().collect();
    path.to_str().map_or_else(
        || format!("{what}\0\0{path:?}"),
        |path| format!("{what}\0{path}"),
    )
}

#[must_use]
pub fn all_kept() -> Vec<Kept> {
    let mut all = KNOWN
        .get()
        .map(|known| known.kept.clone())
        .unwrap_or_default();
    all.extend(
        KEPT.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned(),
    );
    all
}

#[cfg(debug_assertions)]
mod planned {
    use std::path::Path;
    use std::sync::LazyLock;

    static PLAN: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
        std::env::var("RASP_CRASH_ON")
            .unwrap_or_default()
            .split(',')
            .filter_map(|entry| entry.split_once('='))
            .map(|(engine, end)| (engine.to_owned(), end.to_owned()))
            .collect()
    });

    pub(crate) fn crash(engine: &str, path: &Path) {
        let path = path.to_string_lossy();
        let path = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path.into_owned()
        };
        let planned = PLAN
            .iter()
            .any(|(wanted, end)| wanted == engine && path.ends_with(end.as_str()));
        assert!(!planned, "a planned crash\nwith a second line");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_innermost_work_is_the_current_one() {
        assert_eq!(current(), None);
        let outer = working("fmt", Path::new("a.md")).unwrap();
        {
            let _inner = reading("ruff", Path::new("b.py"));
            let work = current().unwrap();
            assert_eq!((work.engine, work.optional), ("ruff", false));
        }
        assert_eq!(current().unwrap().path, Path::new("a.md"));
        for name in ["a longer name.py", "c", ""] {
            let _inner = reading("oxlint", Path::new(name));
            assert_eq!(current().unwrap().path, Path::new(name));
        }
        assert_eq!(current().unwrap().engine, "fmt");
        drop(outer);
        assert_eq!(current(), None);
    }

    #[test]
    fn another_thread_can_carry_on_the_work() {
        let _outer = working("ktlint", Path::new("a.kt")).unwrap();
        let work = current();
        let seen = std::thread::spawn(move || {
            assert_eq!(current(), None);
            let carried = carry_on(work);
            let seen = current();
            drop(carried);
            (seen, current())
        });
        assert_eq!(seen.join().unwrap(), (current(), None));
        assert!(carry_on(None).is_none());
    }

    #[test]
    fn a_helper_thread_carries_the_work_of_its_thread() {
        let on_a_helper = || {
            let helper = carried(current);
            std::thread::scope(|scope| scope.spawn(helper).join().unwrap())
        };
        assert_eq!(on_a_helper(), None);
        let _working = working("tflint", Path::new("modules/a")).unwrap();
        assert_eq!(on_a_helper(), current());
        assert!(current().is_some_and(|work| work.optional));
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_utf_8_survives() {
        use std::os::unix::ffi::OsStrExt as _;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"\xe9.css"));
        let crash = Crash {
            engine: "a".to_owned(),
            path: path.to_path_buf(),
            reason: String::new(),
        };
        let earlier = Earlier {
            crashes: vec![crash],
            kept: vec![Kept {
                what: "b".to_owned(),
                path: path.to_path_buf(),
                value: "c".to_owned(),
            }],
        };
        let text = earlier.to_json().to_string();
        let state = serde_json::from_str(&text).unwrap();
        assert_eq!(Earlier::from_json(&state), Some(earlier));
    }

    fn crash(engine: &str, path: String) -> Crash {
        Crash {
            engine: engine.to_owned(),
            path: path.into(),
            reason: "boom".to_owned(),
        }
    }

    #[test]
    fn a_kept_value_is_found_by_every_spelling_of_its_path() {
        let folder = Path::new("a").join("b");
        assert_eq!(
            key("x", &folder.join("c/d")),
            key("x", &folder.join("c").join("d"))
        );
        assert_eq!(key("x", Path::new("a//b/./c")), key("x", &folder.join("c")));
        assert_ne!(key("x", &folder), key("y", &folder));
        assert_ne!(key("x", &folder), key("x", Path::new("a")));
    }

    #[test]
    fn after_many_crashes_the_next_one_stops_its_engine() {
        let crashes = |count: usize| -> Vec<Crash> {
            (0..count)
                .map(|n| crash(&format!("engine {}", n % 5), format!("{n}.css")))
                .collect()
        };
        assert_eq!(stops(&crashes(RUN_LIMIT)), Vec::<String>::new());
        assert_eq!(stops(&crashes(RUN_LIMIT + 2)), ["engine 0", "engine 1"]);
        let mut late = crashes(RUN_LIMIT);
        late.push(crash("new", "a.css".to_owned()));
        assert_eq!(stops(&late), ["new"]);
    }

    #[test]
    fn a_crash_leaves_out_one_file_and_ten_stop_the_engine() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("a.sql");
        std::fs::write(&real, "").unwrap();
        std::fs::create_dir(folder.path().join("sub")).unwrap();
        let other_name = folder.path().join("sub").join("..").join("a.sql");
        let mut crashes: Vec<Crash> = (0..ENGINE_LIMIT)
            .map(|n| crash("ruff", format!("{n}.py")))
            .collect();
        crashes.push(crash("sqruff", "a.sql".to_owned()));
        crashes.push(crash("spell", real.to_string_lossy().into_owned()));
        keep("fmt", Path::new("new"), "3".to_owned());
        recall(Earlier {
            crashes,
            kept: vec![Kept {
                what: "fmt".to_owned(),
                path: "old".into(),
                value: "2".to_owned(),
            }],
        });
        assert_eq!(
            left_out("sqruff", Path::new("a.sql")).unwrap(),
            "sqruff crashed: boom"
        );
        assert_eq!(left_out("sqruff", Path::new("b.sql")), None);
        assert!(left_out("spell", &other_name).is_some());
        assert!(crashed(&other_name));
        assert!(!crashed(Path::new("b.sql")));
        assert_eq!(untold().len(), ENGINE_LIMIT + 2);
        tell("spell", &other_name);
        assert_eq!(untold().len(), ENGINE_LIMIT + 1);
        assert_eq!(left_out("fmt", Path::new("a.sql")), None);
        assert!(left_out("ruff", Path::new("other.py")).is_some());
        assert_eq!(stopped(), ["ruff"]);
        assert_eq!(kept("fmt", Path::new("old")), Some("2"));
        assert_eq!(kept("spell", Path::new("old")), None);
        assert_eq!(all_kept().len(), 2);
    }
}
