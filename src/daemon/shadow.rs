use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::Result;

use super::place;
use super::wire::{Job, Shadow};
use crate::engine::{self, Plan, Request};

pub(super) fn run() -> Result<ExitCode> {
    let job: Job = serde_json::from_reader(std::io::stdin().lock())?;
    let started = Instant::now();
    let loaded = crate::config::load(&job.root, None)?;
    let request = Request {
        root: &job.root,
        config: &loaded.config,
        paths: job.paths,
        only: None,
        fix: false,
        rule_filter: job.rules,
    };
    let plan = Plan::new(request.config, &request.rule_filter)?;
    let entries = engine::project_entries(request.root, &request.paths, request.config);
    let starts = if request.paths.is_empty() {
        vec![request.root.to_path_buf()]
    } else {
        request.paths.clone()
    };
    let dirs: Vec<PathBuf> = entries
        .iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| entry.path.clone())
        .chain(starts)
        .collect();
    let files = engine::kept_files(request.root, entries, request.config)?;
    let results = engine::result_cache(&request, "check");
    let mut outcome = engine::check_files(&request, &plan, &files, &results, &|_| {});
    outcome.duration = started.elapsed();
    let answer = Shadow {
        build: place::build().to_owned(),
        key: Job::of(&request).key,
        outcome,
        files,
        dirs,
    };
    serde_json::to_writer(std::io::BufWriter::new(std::io::stdout().lock()), &answer)?;
    Ok(ExitCode::SUCCESS)
}
