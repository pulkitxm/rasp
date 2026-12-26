use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result};
use walkdir::WalkDir;

const SHORTEST_PAUSE: Duration = Duration::from_millis(200);
const LONGEST_PAUSE: Duration = Duration::from_secs(2);
const PAUSE_PER_SCAN: u32 = 20;

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum ChangeKind {
    Configuration,
    SourceFile,
}

#[derive(Debug, PartialEq, Eq)]
struct State {
    kind: ChangeKind,
    changed: Option<SystemTime>,
    length: u64,
}

type Snapshot = BTreeMap<PathBuf, State>;

pub(crate) struct Poll {
    roots: Vec<PathBuf>,
    seen: Snapshot,
    pause: Duration,
}

impl Poll {
    pub(crate) fn start(roots: Vec<PathBuf>) -> Result<Self> {
        for root in &roots {
            _ = std::fs::metadata(root)
                .with_context(|| format!("Failed to watch {}", root.display()))?;
        }
        let mut poll = Self {
            roots,
            seen: Snapshot::new(),
            pause: SHORTEST_PAUSE,
        };
        poll.seen = poll.scan();
        Ok(poll)
    }

    pub(crate) fn next_change(&mut self) -> ChangeKind {
        loop {
            std::thread::sleep(self.pause);
            let now = self.scan();
            let kind = difference(&self.seen, &now);
            self.seen = now;
            if let Some(kind) = kind {
                return kind;
            }
        }
    }

    fn scan(&mut self) -> Snapshot {
        let started = Instant::now();
        let found = self
            .roots
            .iter()
            .flat_map(|root| {
                WalkDir::new(root)
                    .into_iter()
                    .filter_entry(|entry| entry.file_name() != ".git")
                    .filter_map(Result::ok)
            })
            .filter_map(|entry| {
                let kind = match entry.path().extension()?.to_str()? {
                    "toml" => ChangeKind::Configuration,
                    "py" | "pyi" | "pyw" | "ipynb" => ChangeKind::SourceFile,
                    _ => return None,
                };
                let metadata = std::fs::metadata(entry.path()).ok()?;
                metadata.is_file().then(|| {
                    let state = State {
                        kind,
                        changed: metadata.modified().ok(),
                        length: metadata.len(),
                    };
                    (entry.into_path(), state)
                })
            })
            .collect();
        let taken = started.elapsed();
        self.pause = (taken * PAUSE_PER_SCAN)
            .clamp(SHORTEST_PAUSE, LONGEST_PAUSE)
            .max(taken);
        found
    }
}

fn difference(before: &Snapshot, after: &Snapshot) -> Option<ChangeKind> {
    let one_sided = |one: &Snapshot, other: &Snapshot| {
        one.iter()
            .filter(|(path, state)| other.get(*path) != Some(state))
            .map(|(_, state)| state.kind)
            .collect::<Vec<_>>()
    };
    let changed = [one_sided(before, after), one_sided(after, before)].concat();
    if changed.contains(&ChangeKind::Configuration) {
        return Some(ChangeKind::Configuration);
    }
    changed.first().copied()
}
