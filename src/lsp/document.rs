use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lsp_server::RequestId;
use lsp_types::Url;

use super::actions::Wish;
use super::analysis::{Analysis, Found, UNCHECKED};
use super::pool::Cancel;
use super::text::Text;
use super::worker::{Job, Kind, Source, State};
use crate::diagnostic::Fix;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Slot {
    Buffer(Kind),
    Disk,
}

#[derive(Debug)]
pub(super) struct Run {
    pub(super) id: u64,
    pub(super) edits: Vec<Fix>,
    #[expect(dead_code, reason = "dropping it cancels the run")]
    pub(super) cancel: Cancel,
}

#[derive(Debug)]
pub(super) struct Document {
    pub(super) uri: Url,
    pub(super) name: String,
    pub(super) path: PathBuf,
    pub(super) folder: PathBuf,
    pub(super) is_file: bool,
    pub(super) is_inside: bool,
    pub(super) is_lost: bool,
    pub(super) doubted: Option<Instant>,
    pub(super) version: i32,
    pub(super) generation: u64,
    pub(super) text: Text,
    pub(super) due: Option<Instant>,
    pub(super) outdated: Option<Instant>,
    pub(super) saved: Option<u64>,
    pub(super) runs: BTreeMap<Slot, Run>,
    pub(super) results: BTreeMap<Slot, Analysis>,
    pub(super) tried_disk: Option<u64>,
    pub(super) started: Instant,
    pub(super) cost: Duration,
    pub(super) waiting: Vec<(RequestId, Wish)>,
}

const SOON: Duration = Duration::from_millis(5);
const LEAST_PAUSE: Duration = Duration::from_millis(20);
const LONGEST_PAUSE: Duration = Duration::from_millis(250);
const GATHERING: Duration = Duration::from_millis(30);

impl Document {
    pub(super) fn is_settled(&self) -> bool {
        self.due.is_none() && !self.is_checking()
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

    fn is_checking(&self) -> bool {
        self.runs.keys().any(|slot| matches!(slot, Slot::Buffer(_)))
    }

    pub(super) fn refresh(&mut self) {
        if self.is_file && !self.is_lost {
            let soon = Instant::now() + GATHERING;
            self.outdated = self.outdated.or(Some(soon));
        }
    }

    pub(super) fn look_again(&mut self) {
        if self.is_file && !self.is_lost {
            let soon = Instant::now() + GATHERING;
            self.due = self.due.or(Some(soon));
        }
    }

    pub(super) fn lose(&mut self, generation: u64) {
        self.generation = generation;
        self.is_lost = true;
        self.due = None;
        self.outdated = None;
        self.runs.clear();
        let reason = "rasp could not read the last change the editor sent: open the file again";
        self.results = BTreeMap::from([(Slot::Buffer(Kind::Check), Analysis::broken(reason))]);
    }

    pub(super) fn next(&self) -> Option<Instant> {
        self.due
            .or_else(|| self.outdated.filter(|_| !self.is_checking()))
    }

    pub(super) fn begin(&mut self, now: Instant) {
        self.due = None;
        self.started = now;
        if self.outdated.take().is_some() {
            self.runs.clear();
            self.tried_disk = None;
            self.doubted = Some(now);
        }
    }

    pub(super) fn put_off(&mut self) {
        let is_new = !self.results.contains_key(&Slot::Disk);
        let disk = self.results.entry(Slot::Disk).or_default();
        if is_new || disk.is_broken() {
            disk.found.retain(|found| found.rule != UNCHECKED);
            disk.found.push(Found::waiting(
                "rasp lints this file once it is saved to disk",
            ));
        }
    }

    pub(super) fn saved(&mut self) {
        self.saved = Some(self.generation);
        let is_incomplete = self
            .results
            .values()
            .any(|analysis| analysis.state == State::Missing || analysis.is_broken());
        if is_incomplete {
            self.refresh();
        }
        drop(self.runs.remove(&Slot::Disk));
        self.tried_disk = None;
    }

    pub(super) fn is_as_saved(&self) -> bool {
        self.saved == Some(self.generation) && self.tried_disk == self.saved
    }

    pub(super) fn job(&self, source: Source) -> Job {
        Job {
            folder: self.folder.clone(),
            inside: self.is_inside,
            file: self.path.clone(),
            text: self.text.body().to_owned(),
            source,
            marked: self.text.base() > 0,
            fix: Vec::new(),
        }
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
