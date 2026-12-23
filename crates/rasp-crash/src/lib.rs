use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex, MutexGuard, Once, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
    Weak,
};
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub const ENGINE_LIMIT: usize = 10;
const DEEPEST: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crash {
    pub engine: String,
    #[serde(with = "exact")]
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub engine: &'static str,
    pub path: Arc<Path>,
    pub optional: bool,
    pub timed: bool,
    pub since: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suspect {
    pub engine: String,
    #[serde(with = "exact")]
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub what: String,
    #[serde(with = "exact")]
    pub path: PathBuf,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Earlier {
    pub crashes: Vec<Crash>,
    pub suspects: Vec<Suspect>,
    pub rounds: usize,
    pub kept: Vec<Kept>,
}

mod exact {
    use std::path::{Path, PathBuf};

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Name {
        Text(String),
        Raw(Vec<u16>),
    }

    pub(crate) fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        path.to_str()
            .map_or_else(|| Name::Raw(raw(path)), |text| Name::Text(text.to_owned()))
            .serialize(serializer)
    }

    pub(crate) fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<PathBuf, D::Error> {
        Ok(match Name::deserialize(from)? {
            Name::Text(text) => text.into(),
            Name::Raw(units) => name(&units),
        })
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
    stopped: Vec<String>,
    suspects: Vec<Suspect>,
    rounds: usize,
    kept: BTreeMap<(String, PathBuf), String>,
}

static KNOWN: OnceLock<Known> = OnceLock::new();
static TOLD: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

type Slot = Arc<Mutex<Vec<Work>>>;

static SLOTS: Mutex<Vec<Weak<Mutex<Vec<Work>>>>> = Mutex::new(Vec::new());
static FIRST: Once = Once::new();
static BEFORE_FIRST: OnceLock<fn()> = OnceLock::new();
static SOLO: RwLock<()> = RwLock::new(());

thread_local! {
    static WORK: Slot = {
        let slot = Slot::new(Mutex::new(Vec::with_capacity(DEEPEST)));
        let mut slots = lock(&SLOTS);
        slots.retain(|slot| slot.strong_count() > 0);
        slots.push(Arc::downgrade(&slot));
        slot
    };
}

#[derive(Debug)]
#[expect(dead_code, reason = "the locks are only held")]
enum Turn {
    Free,
    Shared(RwLockReadGuard<'static, ()>),
    Alone(RwLockWriteGuard<'static, ()>),
}

#[derive(Debug)]
#[must_use = "the file is only named while this is alive"]
pub struct Working(#[expect(dead_code, reason = "the turn ends with the work")] Turn);

impl Drop for Working {
    fn drop(&mut self) {
        _ = WORK.try_with(|work| drop(lock(work).pop()));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn before_first(run: fn()) {
    _ = BEFORE_FIRST.set(run);
}

pub fn prepare() {
    FIRST.call_once(|| {
        if let Some(run) = BEFORE_FIRST.get() {
            run();
        }
    });
}

fn turn(engine: &str, path: &Path) -> Turn {
    let Some(known) = KNOWN.get().filter(|known| !known.suspects.is_empty()) else {
        return Turn::Free;
    };
    if current().is_some() {
        Turn::Free
    } else if known
        .suspects
        .iter()
        .any(|suspect| suspect.engine == engine && suspect.path == path)
    {
        Turn::Alone(SOLO.write().unwrap_or_else(PoisonError::into_inner))
    } else {
        Turn::Shared(SOLO.read().unwrap_or_else(PoisonError::into_inner))
    }
}

fn start(engine: &'static str, path: &Path, optional: bool) -> Working {
    prepare();
    let turn = turn(engine, path);
    let new = Work {
        engine,
        path: path.into(),
        optional,
        timed: true,
        since: Instant::now(),
    };
    _ = WORK.try_with(|work| lock(work).push(new));
    #[cfg(debug_assertions)]
    planned::crash(engine, path);
    Working(turn)
}

pub fn working(engine: &'static str, path: &Path) -> Option<Working> {
    left_out(engine, path)
        .is_none()
        .then(|| start(engine, path, true))
}

pub fn reading(engine: &'static str, path: &Path) -> Working {
    start(engine, path, false)
}

#[derive(Debug)]
#[must_use = "the time only stands still while this is alive"]
pub struct Untimed(bool);

impl Drop for Untimed {
    fn drop(&mut self) {
        if self.0 {
            set_timed(true);
        }
    }
}

fn set_timed(timed: bool) -> bool {
    WORK.try_with(|work| {
        lock(work).last_mut().is_some_and(|work| {
            work.since = Instant::now();
            std::mem::replace(&mut work.timed, timed)
        })
    })
    .unwrap_or_default()
}

pub fn untimed() -> Untimed {
    Untimed(set_timed(false))
}

#[must_use]
pub fn current() -> Option<Work> {
    WORK.try_with(|work| lock(work).last().cloned())
        .ok()
        .flatten()
}

#[must_use]
pub fn open() -> Vec<Work> {
    let slots: Vec<Slot> = lock(&SLOTS).iter().filter_map(Weak::upgrade).collect();
    slots
        .iter()
        .filter_map(|slot| lock(slot).last().cloned())
        .collect()
}

#[must_use]
pub fn has_room_for(bytes: u64) -> bool {
    let number = |file: &str, name: &str| {
        let text = std::fs::read_to_string(file).ok()?;
        let line = text.lines().find_map(|line| line.strip_prefix(name))?;
        line.split_whitespace().next()?.parse::<u64>().ok()
    };
    number("/proc/self/limits", "Max address space").is_none_or(|limit| {
        let used = number("/proc/self/status", "VmSize:").unwrap_or_default() * 1024;
        limit.saturating_sub(used) / 2 >= bytes
    })
}

#[must_use]
pub fn rounds() -> usize {
    KNOWN.get().map_or(0, |known| known.rounds)
}

#[must_use]
pub fn suspects() -> &'static [Suspect] {
    KNOWN.get().map_or(&[], |known| &known.suspects)
}

pub fn recall(earlier: Earlier) {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for crash in &earlier.crashes {
        *counts.entry(&crash.engine).or_default() += 1;
    }
    let stopped = counts
        .into_iter()
        .filter(|(_, count)| *count >= ENGINE_LIMIT)
        .map(|(engine, _)| engine.to_owned())
        .collect();
    drop(
        KNOWN.set(Known {
            crashes: earlier.crashes,
            stopped,
            suspects: earlier.suspects,
            rounds: earlier.rounds,
            kept: earlier
                .kept
                .into_iter()
                .map(|kept| ((kept.what, kept.path), kept.value))
                .collect(),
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
pub fn crash_of(engine: &str, path: &Path) -> Option<&'static Crash> {
    crashes()
        .iter()
        .find(|crash| crash.engine == engine && crash.path == path)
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
            let crashes = crashes_of(engine);
            format!("{engine} crashed on {crashes} other files, so it was stopped")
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
pub fn looked_at(engine: &str, files: &[PathBuf]) -> usize {
    files
        .iter()
        .filter(|file| left_out(engine, file).is_none())
        .count()
}

pub fn tell(engine: &str, path: &Path) {
    lock(&TOLD).push((engine.to_owned(), path.to_path_buf()));
}

#[must_use]
pub fn untold() -> Vec<&'static Crash> {
    let told = lock(&TOLD);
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
    let told = lock(&TOLD);
    lock(&KEPT).extend(told.iter().map(|(engine, path)| Kept {
        what: told_by(engine),
        path: path.clone(),
        value: String::new(),
    }));
}

pub fn keep(what: &'static str, path: &Path, value: String) {
    lock(&KEPT).push(Kept {
        what: what.to_owned(),
        path: path.to_path_buf(),
        value,
    });
}

#[must_use]
pub fn kept(what: &str, path: &Path) -> Option<&'static str> {
    let known = KNOWN.get().filter(|known| !known.kept.is_empty())?;
    known
        .kept
        .get(&(what.to_owned(), path.to_path_buf()))
        .map(String::as_str)
}

#[must_use]
pub fn all_kept() -> Vec<Kept> {
    let mut all = KNOWN
        .get()
        .map(|known| known.kept.clone())
        .unwrap_or_default();
    for kept in lock(&KEPT).iter() {
        drop(all.insert((kept.what.clone(), kept.path.clone()), kept.value.clone()));
    }
    all.into_iter()
        .map(|((what, path), value)| Kept { what, path, value })
        .collect()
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

    fn deeper(level: u64) -> u64 {
        let frame = std::hint::black_box([level; 32]);
        if level == 0 {
            0
        } else {
            deeper(level + 1) + frame[7]
        }
    }

    pub(crate) fn crash(engine: &str, path: &Path) {
        let planned = PLAN.iter().any(|(wanted, end)| {
            wanted == engine && path.to_string_lossy().ends_with(end.as_str())
        });
        if !planned {
            return;
        }
        match std::env::var("RASP_CRASH_HOW").as_deref() {
            Ok("overflow") => _ = std::hint::black_box(deeper(1)),
            Ok("abort") => std::process::abort(),
            Ok("loop") => loop {
                std::thread::sleep(std::time::Duration::from_millis(10));
            },
            Ok("memory") => {
                let mut kept: Vec<Vec<u8>> = Vec::new();
                loop {
                    kept.push(vec![1; 16 << 20]);
                }
            }
            _ => panic!("a planned crash\nwith a second line"),
        }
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
        {
            let _waits = untimed();
            let _waits_more = untimed();
            assert!(!current().unwrap().timed);
        }
        assert!(current().unwrap().timed);
        assert_eq!(&*current().unwrap().path, Path::new("a.md"));
        drop(outer);
        assert_eq!(current(), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_utf_8_survives() {
        use std::os::unix::ffi::OsStrExt as _;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"caf\xe9.css"));
        let crash = Crash {
            engine: "a".to_owned(),
            path: path.to_path_buf(),
            reason: String::new(),
        };
        let text = serde_json::to_string(&crash).unwrap();
        assert_eq!(serde_json::from_str::<Crash>(&text).unwrap(), crash);
    }

    #[test]
    fn a_crash_leaves_out_one_file_and_ten_stop_the_engine() {
        let crash = |engine: &str, path: String| Crash {
            engine: engine.to_owned(),
            path: path.into(),
            reason: "boom".to_owned(),
        };
        let mut crashes: Vec<Crash> = (0..ENGINE_LIMIT)
            .map(|n| crash("ruff", format!("{n}.py")))
            .collect();
        crashes.push(crash("sqruff", "a.sql".to_owned()));
        keep("fmt", Path::new("new"), "3".to_owned());
        recall(Earlier {
            crashes,
            kept: vec![Kept {
                what: "fmt".to_owned(),
                path: "old".into(),
                value: "2".to_owned(),
            }],
            ..Earlier::default()
        });
        assert_eq!(
            left_out("sqruff", Path::new("a.sql")).unwrap(),
            "sqruff crashed: boom"
        );
        assert_eq!(left_out("sqruff", Path::new("b.sql")), None);
        assert_eq!(left_out("fmt", Path::new("a.sql")), None);
        assert!(left_out("ruff", Path::new("other.py")).is_some());
        assert_eq!(stopped(), ["ruff"]);
        assert_eq!(kept("fmt", Path::new("old")), Some("2"));
        assert_eq!(kept("spell", Path::new("old")), None);
        assert_eq!(all_kept().len(), 2);
    }
}
