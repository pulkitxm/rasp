use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::Result;

use super::{
    Contents, FileCtx, FilePlan, Plan, Planned, Request, contents, is_in_pruned_dir, name_skip,
    read_bytes, rebased, to_diagnostics,
};
use crate::config::{Config, Home, RuleSetting, Tree};
use crate::diagnostic::{Diagnostic, Severity};
use crate::lang::Lang;
use crate::rules;

const RULE: &str = "no-em-dash";
const DATA: &str = ".dat";
const KEPT: &str = "rasp never changes this file";

static LINKS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static HAS_READ_A_LINK: AtomicBool = AtomicBool::new(false);

pub(crate) fn add_link(path: PathBuf) {
    LINKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path);
}

pub(crate) fn forget_links() {
    LINKS.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

#[cfg(unix)]
pub(crate) fn read_a_link() -> bool {
    HAS_READ_A_LINK.load(Ordering::Relaxed)
}

pub(super) fn are_asked_for(config: &Config, rule_filter: &[String]) -> bool {
    let named = config.setting(RULE).and_then(RuleSetting::level);
    let is_on = |level: Option<Severity>| level.is_some_and(|level| level != Severity::Off);
    let of_places = config.overrides.iter().map(|place| place.rules.get(RULE));
    rule_filter.iter().any(|rule| rule == RULE)
        || config.preset == crate::config::Preset::Strict
        || is_on(named)
        || of_places
            .flatten()
            .any(|setting| is_on(RuleSetting::level(setting)))
}

fn is_kept_from_other_rules(rel: &str, reason: &str) -> bool {
    let end = rel.len().checked_sub(DATA.len());
    let is_data = end.and_then(|end| rel.get(end..));
    reason == "lock file" || is_data.is_some_and(|end| end.eq_ignore_ascii_case(DATA))
}

impl FilePlan<'_> {
    fn dashes(&self, path: &Path, rel: &str, note: &str) -> Vec<Diagnostic> {
        let level = self.level(RULE);
        let most = crate::skipped::MAX_BYTES.max(self.options.max_bytes);
        let is_read = std::fs::metadata(path).is_ok_and(|about| about.len() <= most);
        if level == Severity::Off || !is_read {
            return Vec::new();
        }
        let Some(Contents::Text(text) | Contents::Damaged(text, _)) =
            read_bytes(path).map(|bytes| contents(rel, bytes))
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        rules::no_em_dash(&FileCtx::new(rel, &text, Lang::of(rel, &text)), &mut found);
        for finding in &mut found {
            finding.lose_fix(note);
        }
        let found = found
            .into_iter()
            .map(|finding| (RULE.to_owned(), level, finding));
        to_diagnostics(rel, &text, found.collect())
    }
}

pub(super) fn in_a_kept_file(
    plan: &Plan,
    (path, rel): (&Path, &str),
    reason: &str,
) -> Option<Vec<Diagnostic>> {
    if !plan.asks_for_dashes || !is_kept_from_other_rules(rel, reason) {
        return None;
    }
    let found = plan.for_file(rel).dashes(path, rel, KEPT);
    (!found.is_empty()).then_some(found)
}

struct Places<'a> {
    root: &'a Path,
    real_root: PathBuf,
    tree: &'a Tree,
    read: HashSet<&'a Path>,
}

impl Places<'_> {
    fn is_read_elsewhere_or_left_out(&self, target: &Path) -> bool {
        let Ok(inside) = target.strip_prefix(&self.real_root) else {
            return target.components().any(|part| part.as_os_str() == ".git");
        };
        let place = self.root.join(inside);
        let home = self.tree.home(place.parent().unwrap_or(self.root));
        self.read.contains(place.as_path())
            || inside.components().any(|part| part.as_os_str() == ".git")
            || home.is_ok_and(|home| home.excludes(&place))
            || is_in_pruned_dir(self.root, &place, false)
    }
}

fn found_behind(link: &Path, home: &Home, plan: &Plan, places: &Places<'_>) -> Vec<Diagnostic> {
    let rel = home.rel(link);
    let skips = name_skip(&rel).is_some_and(|reason| !is_kept_from_other_rules(&rel, reason));
    let Ok(target) = link.canonicalize() else {
        return Vec::new();
    };
    if skips || !target.is_file() || places.is_read_elsewhere_or_left_out(&target) {
        return Vec::new();
    }
    let shown = std::fs::read_link(link).unwrap_or(target);
    let note = format!("this file is a link to {}", shown.display());
    plan.for_file(&rel).dashes(link, &rel, &note)
}

pub(super) fn behind_links(
    request: &Request<'_>,
    scopes: &[Planned<'_>],
) -> Result<Vec<Diagnostic>> {
    let mut links = std::mem::take(&mut *LINKS.lock().unwrap_or_else(PoisonError::into_inner));
    links.sort_unstable();
    links.dedup();
    if let Some(only) = &request.only {
        links.retain(|link| only.contains(link));
    }
    if links.is_empty() {
        return Ok(Vec::new());
    }
    let files = scopes.iter().flat_map(|scope| &scope.group.files);
    let places = Places {
        root: request.root,
        real_root: request.root.canonicalize()?,
        tree: request.tree,
        read: files.map(PathBuf::as_path).collect(),
    };
    let mut found = Vec::new();
    for group in request.tree.groups(links)? {
        let plan = Plan::new(&group.home, &request.rule_filter)?;
        if !plan.asks_for_dashes {
            continue;
        }
        HAS_READ_A_LINK.store(true, Ordering::Relaxed);
        for link in &group.files {
            let more = found_behind(link, &group.home, &plan, &places).into_iter();
            found.extend(more.map(|one| rebased(request.root, &group.home, one)));
        }
    }
    Ok(found)
}
