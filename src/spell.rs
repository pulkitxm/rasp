pub(crate) const RULE: &str = "typos";

#[cfg(feature = "spell")]
pub(crate) use checker::run;

#[cfg(not(feature = "spell"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the spell-enabled run"
)]
pub(crate) fn run(
    _request: &crate::engine::Request<'_>,
    _progress: &(dyn Fn(usize) + Sync),
) -> anyhow::Result<crate::engine::Outcome> {
    Ok(crate::engine::Outcome::default())
}

#[cfg(feature = "spell")]
mod checker {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use anyhow::Result;
    use rayon::prelude::*;

    use crate::diagnostic::{Diagnostic, Finding, Severity};
    use crate::engine::{self, Outcome, Plan, Request};

    use super::RULE;

    struct Speller<'s> {
        engine: typos_cli::policy::ConfigEngine<'s>,
        root: PathBuf,
        explicit: Vec<PathBuf>,
        excludes: ignore::gitignore::Gitignore,
        ignore_hidden: bool,
    }

    impl<'s> Speller<'s> {
        fn new(
            storage: &'s typos_cli::policy::ConfigStorage,
            root: &Path,
            explicit: &[PathBuf],
        ) -> Result<Self> {
            let mut engine = typos_cli::policy::ConfigEngine::new(storage);
            engine.init_dir(root)?;
            let walk = engine.walk(root);
            let mut excludes = ignore::gitignore::GitignoreBuilder::new(root);
            for pattern in &walk.extend_exclude {
                _ = excludes.add_line(None, pattern)?;
            }
            let excludes = excludes.build()?;
            let ignore_hidden = walk.ignore_hidden();
            Ok(Self {
                engine,
                root: root.to_path_buf(),
                explicit: explicit.to_vec(),
                excludes,
                ignore_hidden,
            })
        }

        fn policy(&self, path: &Path) -> Option<typos_cli::policy::Policy<'_, '_, '_>> {
            let name = path.file_name()?.to_str()?;
            if typos_cli::config::SUPPORTED_FILE_NAMES.contains(&name) {
                return None;
            }
            if !path.starts_with(&self.root) {
                return Some(typos_cli::policy::Policy::new());
            }
            if !self.explicit.iter().any(|start| start == path)
                && (self.hidden(path)
                    || self
                        .excludes
                        .matched_path_or_any_parents(path, false)
                        .is_ignore())
            {
                return None;
            }
            Some(self.engine.policy(path))
        }

        fn hidden(&self, path: &Path) -> bool {
            let base = self
                .explicit
                .iter()
                .filter(|start| path.starts_with(start))
                .max_by_key(|start| start.components().count())
                .unwrap_or(&self.root);
            self.ignore_hidden
                && path.strip_prefix(base).is_ok_and(|rel| {
                    rel.components()
                        .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
                })
        }
    }

    fn find(text: &str, policy: &typos_cli::policy::Policy<'_, '_, '_>) -> Vec<Finding> {
        let ignored: Vec<std::ops::Range<usize>> = policy
            .ignore
            .iter()
            .flat_map(|pattern| pattern.find_iter(text).map(|found| found.range()))
            .collect();
        typos::check_str(text, policy.tokenizer, policy.dict)
            .filter(|typo| {
                let first = typo.byte_offset;
                let last = (first + typo.typo.len()).saturating_sub(1);
                !ignored
                    .iter()
                    .any(|range| range.contains(&first) || range.contains(&last))
            })
            .filter_map(|typo| {
                let start = typo.byte_offset;
                let end = start + typo.typo.len();
                describe(&typo).map(|(message, fix)| {
                    let finding = Finding::new(start, end, message);
                    match fix {
                        Some(fix) => finding.with_fix(fix),
                        None => finding,
                    }
                })
            })
            .collect()
    }

    fn describe<'t>(typo: &'t typos::Typo<'t>) -> Option<(String, Option<&'t str>)> {
        match &typo.corrections {
            typos::Status::Valid => None,
            typos::Status::Invalid => Some((format!("`{}` is disallowed", typo.typo), None)),
            typos::Status::Corrections(corrections) => {
                let list = corrections
                    .iter()
                    .map(|c| format!("`{c}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let fix = match corrections.as_slice() {
                    [only] => Some(only.as_ref()),
                    _ => None,
                };
                Some((format!("`{}` should be {list}", typo.typo), fix))
            }
        }
    }

    fn file_name_typos(path: &Path, policy: &typos_cli::policy::Policy<'_, '_, '_>) -> Vec<String> {
        if !policy.check_filenames {
            return Vec::new();
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Vec::new();
        };
        find(name, policy)
            .into_iter()
            .map(|finding| format!("file name {}", finding.message))
            .collect()
    }

    pub(crate) fn run(request: &Request<'_>, progress: &(dyn Fn(usize) + Sync)) -> Result<Outcome> {
        let started = Instant::now();
        let storage = typos_cli::policy::ConfigStorage::new();
        let speller = Speller::new(&storage, request.root, &request.paths)?;
        let plan = Plan::new(request.config, &request.rule_filter)?;
        let files = engine::select_files(request)?;
        let done = AtomicUsize::new(0);
        let fixed_files = AtomicUsize::new(0);
        let fixes_applied = AtomicUsize::new(0);
        let mut diagnostics: Vec<Diagnostic> = files
            .par_iter()
            .flat_map_iter(|path| {
                let count = done.fetch_add(1, Ordering::Relaxed) + 1;
                if count.is_multiple_of(64) {
                    progress(count);
                }
                let rel = engine::relative(request.root, path);
                let level = plan.engine_level(RULE, &rel);
                let Some(policy) = speller.policy(path).filter(|_| level != Severity::Off) else {
                    return Vec::new();
                };
                let mut diagnostics: Vec<Diagnostic> = file_name_typos(path, &policy)
                    .into_iter()
                    .map(|message| Diagnostic {
                        rule: RULE.to_owned(),
                        severity: level,
                        path: rel.clone(),
                        line: 1,
                        column: 1,
                        end_line: 1,
                        end_column: 1,
                        message,
                        source: None,
                        fixable: false,
                    })
                    .collect();
                let text = if policy.check_files {
                    engine::read_source(path, &rel)
                } else {
                    None
                };
                let Some(mut text) = text else {
                    return diagnostics;
                };
                let mut found = find(&text, &policy);
                if request.fix {
                    let edits: Vec<_> = found.iter().filter_map(|f| f.fix.clone()).collect();
                    let count = edits.len();
                    if let Some(updated) = engine::apply_fixes(&text, edits)
                        && std::fs::write(path, &updated).is_ok()
                    {
                        _ = fixed_files.fetch_add(1, Ordering::Relaxed);
                        _ = fixes_applied.fetch_add(count, Ordering::Relaxed);
                        text = updated;
                        found = find(&text, &policy);
                    }
                }
                let tagged = found
                    .into_iter()
                    .map(|finding| (RULE.to_owned(), level, finding))
                    .collect();
                diagnostics.extend(engine::to_diagnostics(&rel, &text, tagged));
                diagnostics
            })
            .collect();
        progress(files.len());
        engine::sort(&mut diagnostics);
        Ok(Outcome {
            diagnostics,
            files_checked: files.len(),
            files_fixed: fixed_files.into_inner(),
            fixes_applied: fixes_applied.into_inner(),
            duration: started.elapsed(),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::find;

        #[test]
        fn finds_and_fixes_typos() {
            let word = ["t", "eh"].concat();
            let policy = typos_cli::policy::Policy::new();
            let found = find(&format!("let {word} = 1;\nfn calculate() {{}}\n"), &policy);
            assert_eq!(found.len(), 1, "one typo");
            let fix = found.first().and_then(|f| f.fix.as_ref());
            assert_eq!(fix.map(|f| f.replacement.as_str()), Some("the"), "fix");
        }
    }
}
