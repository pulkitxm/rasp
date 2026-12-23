use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lsp_server::RequestId;
use lsp_types::{CodeActionParams, Url};

use super::analysis::{Analysis, Found};
use super::pool::Cancel;
use super::text::Text;
use super::worker::{Kind, State};
use crate::diagnostic::Fix;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Slot {
    Buffer(Kind),
    Disk,
}

#[derive(Debug)]
pub(super) struct Run {
    pub(super) id: u64,
    pub(super) text: Text,
    pub(super) edits: Vec<Fix>,
    #[expect(dead_code, reason = "dropping it cancels the run")]
    pub(super) cancel: Cancel,
}

#[derive(Debug)]
pub(super) struct Document {
    pub(super) uri: Url,
    pub(super) path: PathBuf,
    pub(super) names: Vec<PathBuf>,
    pub(super) folder: PathBuf,
    pub(super) is_file: bool,
    pub(super) version: i32,
    pub(super) generation: u64,
    pub(super) text: Text,
    pub(super) due: Option<Instant>,
    pub(super) runs: BTreeMap<Slot, Run>,
    pub(super) results: BTreeMap<Slot, Analysis>,
    pub(super) tried_disk: Option<u64>,
    pub(super) started: Instant,
    pub(super) cost: Duration,
    pub(super) waiting: Vec<(RequestId, CodeActionParams)>,
}

const SOON: Duration = Duration::from_millis(5);
const LEAST_PAUSE: Duration = Duration::from_millis(20);
const LONGEST_PAUSE: Duration = Duration::from_millis(250);

pub(super) fn names(path: &Path) -> Vec<PathBuf> {
    let real = dunce::canonicalize(path).ok().or_else(|| {
        let folder = dunce::canonicalize(path.parent()?).ok()?;
        Some(folder.join(path.file_name()?))
    });
    std::iter::once(path.to_path_buf()).chain(real).collect()
}

impl Document {
    pub(super) fn is_settled(&self) -> bool {
        self.due.is_none() && !self.runs.keys().any(|slot| matches!(slot, Slot::Buffer(_)))
    }

    pub(super) fn changed(&mut self, version: i32, edits: &[Fix], generation: u64) {
        let busy = !self.is_settled();
        self.version = version;
        self.generation = generation;
        self.runs.retain(|slot, _| *slot == Slot::Disk);
        for run in self.runs.values_mut() {
            run.edits.extend_from_slice(edits);
        }
        for analysis in self.results.values_mut() {
            for edit in edits {
                analysis.follow(edit);
            }
        }
        if self.is_file {
            let pause = if busy {
                self.cost.clamp(LEAST_PAUSE, LONGEST_PAUSE)
            } else {
                SOON
            };
            self.due = Some(Instant::now() + pause);
        }
    }

    pub(super) fn refresh(&mut self) {
        if self.is_file {
            self.runs.clear();
            self.tried_disk = None;
            self.due = Some(Instant::now());
        }
    }

    pub(super) fn saved(&mut self) {
        let was_missing = self
            .results
            .values()
            .any(|analysis| analysis.state == State::Missing);
        if was_missing {
            self.names = names(&self.path);
            self.refresh();
        }
        drop(self.runs.remove(&Slot::Disk));
        self.tried_disk = None;
    }

    pub(super) fn wants_disk_run(&self) -> bool {
        self.is_settled()
            && !self.runs.contains_key(&Slot::Disk)
            && self.tried_disk != Some(self.generation)
            && self
                .results
                .get(&Slot::Buffer(Kind::Lint))
                .is_some_and(|lint| lint.state == State::External)
    }

    pub(super) fn found(&self) -> impl Iterator<Item = (Slot, &Found)> {
        self.results
            .iter()
            .flat_map(|(slot, analysis)| analysis.found.iter().map(|found| (*slot, found)))
    }
}
