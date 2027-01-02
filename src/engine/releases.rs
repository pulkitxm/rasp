use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::Result;

use super::{
    ALL_FILES, Contents, FileCtx, Plan, Planned, Request, contents, name_skip, rebased,
    result_cache, to_diagnostics, walk_by,
};
use crate::cache::{FileState, ResultCache};
use crate::diagnostic::{Diagnostic, Severity};
use crate::lang::Lang;
use crate::rules;

const RULE: &str = "secrets";

static MET: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static WERE_READ: AtomicBool = AtomicBool::new(false);

pub(crate) fn are_in(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| name == "releases")
        && folder
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == ".yarn")
}

pub(crate) fn add(folder: &Path) {
    if are_in(folder) {
        _ = MET
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(folder.to_path_buf());
    }
}

pub(crate) fn forget() {
    MET.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

#[cfg(unix)]
pub(crate) fn were_read() -> bool {
    WERE_READ.load(Ordering::Relaxed)
}

fn secrets(rel: &str, level: Severity, text: &str) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    rules::secrets(&FileCtx::new(rel, text, Lang::of(rel, text)), &mut found);
    let found = found
        .into_iter()
        .map(|finding| (RULE.to_owned(), level, finding));
    to_diagnostics(rel, text, found.collect())
}

fn secrets_of(results: &ResultCache, plan: &Plan, path: &Path, rel: &str) -> Vec<Diagnostic> {
    let level = plan.level(RULE, rel);
    if level == Severity::Off || name_skip(rel).is_some() {
        return Vec::new();
    }
    let Ok(about) = std::fs::metadata(path) else {
        return Vec::new();
    };
    let state = FileState::of(path, &about);
    if state.len > crate::skipped::MAX_BYTES {
        return Vec::new();
    }
    let slot = format!("{rel}#{RULE}");
    let read = results.get_or_compute_known(path, &slot, &state, |bytes| {
        Some(match contents(rel, bytes?) {
            Contents::Text(text) | Contents::Damaged(text, _) => secrets(rel, level, &text),
            Contents::Binary => Vec::new(),
        })
    });
    read.unwrap_or_default()
}

pub(super) fn with_secrets(
    request: &Request<'_>,
    scopes: &[Planned<'_>],
) -> Result<Vec<Diagnostic>> {
    let folders = std::mem::take(&mut *MET.lock().unwrap_or_else(PoisonError::into_inner));
    if folders.is_empty() {
        return Ok(Vec::new());
    }
    let folders: Vec<PathBuf> = folders.into_iter().collect();
    let entries = walk_by(&folders, &[], ALL_FILES, true, false);
    let mut files: Vec<PathBuf> = entries
        .into_iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path)
        .collect();
    if let Some(only) = &request.only {
        files.retain(|path| only.contains(path));
    }
    let off = ResultCache::off();
    let shared = scopes.first().map_or(&off, |scope| &scope.results);
    let mut found = Vec::new();
    for group in request.tree.groups(files)? {
        let plan = Plan::new(&group.home, &request.rule_filter)?;
        let results = result_cache(request, &group.home, "check", &plan, shared);
        for path in &group.files {
            WERE_READ.store(true, Ordering::Relaxed);
            let more = secrets_of(&results, &plan, path, &group.home.rel(path)).into_iter();
            found.extend(more.map(|one| rebased(request.root, &group.home, one)));
        }
    }
    Ok(found)
}
