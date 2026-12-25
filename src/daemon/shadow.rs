use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::{Result, bail};
use serde_json::value::{RawValue, to_raw_value};

use super::place;
use super::wire::{Job, Shadow};
use crate::engine::{self, Outcome, Plan, Request};

const MAX_OUTCOME: usize = 4 << 20;

pub(super) fn run() -> Result<ExitCode> {
    let job: Job = serde_json::from_reader(std::io::stdin().lock())?;
    let started = Instant::now();
    let loaded = crate::config::load(&job.root, None)?;
    let request = Request {
        root: &job.root,
        config: &loaded.config,
        paths: Vec::new(),
        only: None,
        fix: false,
        rule_filter: job.rules,
    };
    let key = Job::of(&request).key;
    if key != job.key {
        return print(&Shadow {
            build: place::build().to_owned(),
            key,
            outcome: to_raw_value(&Outcome::default())?,
            files: Vec::new(),
            dirs: Vec::new(),
            left_out: Vec::new(),
            large: false,
        });
    }
    let plan = Plan::new(request.config, &request.rule_filter)?;
    let entries = engine::project_entries(request.root, &[], &[], request.config);
    let dirs: Vec<PathBuf> = entries
        .iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| entry.path.clone())
        .chain([request.root.to_path_buf()])
        .collect();
    let files = engine::kept_files(request.root, entries, request.config)?;
    let results = engine::result_cache(&request, "check").by_content();
    let mut outcome = engine::check_files(&request, &plan, &files, &results, &|_| {});
    if !outcome.failed.is_empty() || outcome.skipped.iter().any(|file| file.said) {
        bail!("a file could not be read");
    }
    outcome.duration = started.elapsed();
    let outcome = to_raw_value(&outcome)?;
    if outcome.get().len() > MAX_OUTCOME {
        return print(&Shadow {
            build: place::build().to_owned(),
            key,
            outcome: to_raw_value(&Outcome::default())?,
            files: Vec::new(),
            dirs: Vec::new(),
            left_out: Vec::new(),
            large: true,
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
    })
}

fn print(answer: &Shadow<Box<RawValue>>) -> Result<ExitCode> {
    serde_json::to_writer(std::io::BufWriter::new(std::io::stdout().lock()), answer)?;
    Ok(ExitCode::SUCCESS)
}
