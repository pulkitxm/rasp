use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::{Result, bail};
use serde_json::value::{RawValue, to_raw_value};

use super::place;
use super::wire::{Job, Shadow};
use crate::cache::ResultCache;
use crate::config::Tree;
use crate::engine::{self, Outcome, Request};

const MAX_OUTCOME: usize = 4 << 20;

pub(super) fn run() -> Result<ExitCode> {
    let job: Job = serde_json::from_reader(std::io::stdin().lock())?;
    let started = Instant::now();
    let tree = Tree::new(&job.root, None)?;
    let request = Request {
        root: &job.root,
        tree: &tree,
        paths: Vec::new(),
        only: None,
        fix: false,
        rule_filter: job.rules,
        walked: None,
    };
    let key = Job::of(&request)?.key;
    let nothing = |key: String| -> Result<Shadow<Box<RawValue>>> {
        Ok(Shadow {
            build: place::build().to_owned(),
            key,
            outcome: to_raw_value(&Outcome::default())?,
            files: Vec::new(),
            dirs: Vec::new(),
            left_out: Vec::new(),
            large: false,
            nested: false,
            reads_more: false,
        })
    };
    if key != job.key {
        return print(&nothing(key)?);
    }
    rasp_write::start_workers(None)?;
    let vendored = tree.home(request.root)?.config.files.vendored;
    let (entries, layout) = engine::project_entries(request.root, vendored);
    if layout.is_nested() {
        return print(&Shadow {
            nested: true,
            ..nothing(key)?
        });
    }
    let dirs: Vec<PathBuf> = entries
        .iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| entry.path.clone())
        .chain([request.root.to_path_buf()])
        .collect();
    let groups = engine::grouped(&request, entries, layout.is_nested())?;
    let shared = ResultCache::open(request.root, "check", 0).by_content();
    let scopes = engine::scopes(&request, &groups, "check", &shared)?;
    let mut outcome = engine::check_scopes(&request, &scopes, &|_| {});
    drop(scopes);
    if engine::dashes::read_a_link() || engine::releases::were_read() {
        return print(&Shadow {
            nested: true,
            ..nothing(key)?
        });
    }
    let files = engine::flattened(groups);
    if !outcome.failed.is_empty() || outcome.skipped.iter().any(|file| file.said) {
        bail!("a file could not be read");
    }
    outcome.duration = started.elapsed();
    let outcome = to_raw_value(&outcome)?;
    if outcome.get().len() > MAX_OUTCOME {
        return print(&Shadow {
            large: true,
            ..nothing(key)?
        });
    }
    print(&Shadow {
        build: place::build().to_owned(),
        key,
        outcome,
        files,
        dirs,
        left_out: crate::left_out::folders(),
        large: false,
        nested: false,
        reads_more: crate::skipped::has_told_that_it_waits(),
    })
}

fn print(answer: &Shadow<Box<RawValue>>) -> Result<ExitCode> {
    serde_json::to_writer(std::io::BufWriter::new(std::io::stdout().lock()), answer)?;
    Ok(ExitCode::SUCCESS)
}
