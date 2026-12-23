use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::child::Stopped;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) path: PathBuf,
    pub(super) files: Vec<PathBuf>,
    pub(super) nested: Vec<PathBuf>,
    pub(super) whole: bool,
    pub(super) around: bool,
}

impl Target {
    pub(super) const fn new(path: PathBuf, whole: bool) -> Self {
        Self {
            path,
            files: Vec::new(),
            nested: Vec::new(),
            whole,
            around: false,
        }
    }

    fn reaches(&self, path: &Path) -> bool {
        !self.whole
            && path.strip_prefix(&self.path).is_ok_and(|rest| {
                !rest
                    .components()
                    .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."))
            })
    }
}

const PLUGINS: &str = "; the analyzer plugins that its analysis_options.yaml turns on need the whole folder in one run";

pub(super) struct Analyzed {
    pub(super) texts: Vec<String>,
    pub(super) stopped: Vec<(PathBuf, String)>,
}

pub(super) fn size(run: &[Target]) -> usize {
    run.iter().map(|target| target.files.len()).sum()
}

fn children(target: &Target) -> Option<Vec<Target>> {
    let mut folder = target.path.clone();
    loop {
        let mut parts: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for file in &target.files {
            let next = file.strip_prefix(&folder).ok()?.components().next()?;
            parts
                .entry(folder.join(next))
                .or_default()
                .push(file.clone());
        }
        if parts.len() > 1 {
            return Some(
                parts
                    .into_iter()
                    .map(|(path, files)| Target {
                        nested: target
                            .nested
                            .iter()
                            .filter(|nested| nested.starts_with(&path) && **nested != path)
                            .cloned()
                            .collect(),
                        path,
                        files,
                        whole: false,
                        around: false,
                    })
                    .collect(),
            );
        }
        folder = parts.into_keys().next()?;
    }
}

pub(super) fn merged(
    targets: BTreeMap<PathBuf, Target>,
    most: usize,
    mut hidden: impl FnMut(&Target) -> bool,
) -> Vec<Target> {
    let mut merged: Vec<Target> = Vec::new();
    for (path, target) in targets {
        let holder = merged
            .iter_mut()
            .rev()
            .find(|holder| !target.whole && holder.reaches(&path));
        match holder {
            Some(holder) if !hidden(&target) => {
                holder.files.extend(target.files);
                holder.nested.push(path);
            }
            holder => {
                if let Some(holder) = holder {
                    holder.around = true;
                }
                merged.push(target);
            }
        }
    }
    let mut kept = Vec::new();
    while let Some(target) = merged.pop() {
        let parts = Some(&target)
            .filter(|target| {
                target.around || target.files.len() > most && !target.nested.is_empty()
            })
            .and_then(children);
        if let Some(parts) = parts {
            merged.extend(parts);
            continue;
        }
        let only = target.files.first().filter(|_| target.around).cloned();
        kept.push(Target {
            path: only.unwrap_or(target.path),
            ..target
        });
    }
    kept.reverse();
    kept
}

fn halves(mut run: Vec<Target>) -> Result<[Vec<Target>; 2], Vec<Target>> {
    if let [target] = run.as_slice() {
        match children(target).filter(|_| !target.whole) {
            Some(parts) => run = parts,
            None => return Err(run),
        }
    }
    let half = size(&run).div_ceil(2);
    let mut taken = 0;
    let at = run
        .iter()
        .position(|target| {
            taken += target.files.len();
            taken >= half
        })
        .map_or(1, |at| at + 1)
        .min(run.len().saturating_sub(1));
    let rest = run.split_off(at);
    Ok([run, rest])
}

fn one_plugin_folder_each(runs: Vec<Vec<Target>>) -> VecDeque<Vec<Target>> {
    let mut apart = VecDeque::new();
    for run in runs {
        let (whole, mut free): (Vec<Target>, Vec<Target>) =
            run.into_iter().partition(|target| target.whole);
        let mut whole = whole.into_iter();
        free.extend(whole.next());
        apart.push_back(free);
        apart.extend(whole.map(|target| vec![target]));
    }
    apart
}

pub(super) fn analyze(
    runs: Vec<Vec<Target>>,
    analyze: impl Fn(&[Target]) -> Result<String>,
) -> Result<Analyzed> {
    let mut queue = one_plugin_folder_each(runs);
    let mut analyzed = Analyzed {
        texts: Vec::new(),
        stopped: Vec::new(),
    };
    let mut most = usize::MAX;
    while let Some(mut run) = queue.pop_front() {
        let files = size(&run);
        let mut stopped = None;
        if files <= most {
            match analyze(&run) {
                Ok(text) => {
                    analyzed.texts.push(text);
                    continue;
                }
                Err(error) => stopped = Some(error.downcast::<Stopped>()?),
            }
            most = files.div_ceil(2);
        }
        match halves(run) {
            Ok([first, rest]) => {
                queue.push_front(rest);
                queue.push_front(first);
                continue;
            }
            Err(whole) => {
                run = whole;
                most = usize::MAX;
            }
        }
        let stopped = match stopped {
            Some(stopped) => stopped,
            None => match analyze(&run) {
                Ok(text) => {
                    analyzed.texts.push(text);
                    continue;
                }
                Err(error) => error.downcast::<Stopped>()?,
            },
        };
        analyzed.stopped.extend(run.into_iter().map(|target| {
            let whole = if target.whole { PLUGINS } else { "" };
            (target.path, format!("{stopped}{whole}"))
        }));
    }
    Ok(analyzed)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use super::{Target, analyze, size};
    use crate::child::Limits;

    fn target(path: &str, files: &[&str], whole: bool) -> Target {
        Target {
            path: PathBuf::from(path),
            files: files
                .iter()
                .map(|file| PathBuf::from(path).join(file))
                .collect(),
            nested: Vec::new(),
            whole,
            around: false,
        }
    }

    fn limited(runs: Vec<Vec<Target>>, most: usize) -> (Vec<Vec<String>>, Vec<String>) {
        let done = RefCell::new(Vec::new());
        let analyzed = analyze(runs, |run| {
            if size(run) > most {
                return Err(Limits::per_file(1).timed_out("dart".as_ref()));
            }
            done.borrow_mut().push(
                run.iter()
                    .map(|target| target.path.to_string_lossy().replace('\\', "/"))
                    .collect(),
            );
            Ok(String::new())
        })
        .unwrap();
        let stopped = analyzed
            .stopped
            .iter()
            .map(|(path, _)| path.to_string_lossy().replace('\\', "/"))
            .collect();
        (done.into_inner(), stopped)
    }

    #[test]
    fn a_run_that_stops_is_split_until_every_file_is_analyzed() {
        let deep = ["lib/src/a/1", "lib/src/a/2", "lib/src/b/3", "lib/src/4"];
        let (done, stopped) = limited(
            vec![
                vec![
                    target("one", &["1", "2"], false),
                    target("two", &deep, false),
                ],
                vec![target("three", &["5", "6"], false)],
            ],
            2,
        );
        assert_eq!(
            done,
            [
                vec!["one"],
                vec!["two/lib/src/4", "two/lib/src/a/1"],
                vec!["two/lib/src/a/2", "two/lib/src/b"],
                vec!["three"],
            ]
        );
        assert!(stopped.is_empty(), "{stopped:?}");
    }

    #[test]
    fn a_package_counts_the_files_of_the_packages_inside_it() {
        let targets = || {
            [
                target("app", &["main", "src/a"], false),
                target("app/.tool/gen", &["1"], false),
                target("app/packages/one", &["1", "2"], false),
                target("app/packages/two", &["1", "2"], false),
                target("app/packages/hidden", &["1"], false),
                target("app/plugins", &["1"], true),
                target("other", &["1"], false),
            ]
            .map(|target| (target.path.clone(), target))
            .into()
        };
        let sizes = |most| {
            super::merged(targets(), most, |target| target.path.ends_with("hidden"))
                .iter()
                .map(|target| {
                    let path = target.path.to_string_lossy().replace('\\', "/");
                    (path, target.files.len())
                })
                .collect::<Vec<_>>()
        };
        let expected = |sizes: &[(&str, usize)]| {
            sizes
                .iter()
                .map(|(path, files)| ((*path).to_owned(), *files))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            sizes(6),
            expected(&[
                ("app/main", 1),
                ("app/packages", 4),
                ("app/src", 1),
                ("app/.tool/gen", 1),
                ("app/packages/hidden", 1),
                ("app/plugins", 1),
                ("other", 1)
            ])
        );
        assert_eq!(
            sizes(3),
            expected(&[
                ("app/main", 1),
                ("app/packages/one", 2),
                ("app/packages/two", 2),
                ("app/src", 1),
                ("app/.tool/gen", 1),
                ("app/packages/hidden", 1),
                ("app/plugins", 1),
                ("other", 1)
            ])
        );
    }

    #[test]
    fn a_run_holds_one_folder_with_plugins() {
        let (done, stopped) = limited(
            vec![vec![
                target("one", &["1"], true),
                target("three", &["1"], false),
                target("two", &["1"], true),
            ]],
            9,
        );
        assert_eq!(done, [vec!["three", "one"], vec!["two"]]);
        assert!(stopped.is_empty(), "{stopped:?}");
    }

    #[test]
    fn one_file_that_never_fits_does_not_split_the_runs_after_it() {
        let names: Vec<String> = (0..1000).map(|at| format!("{at:04}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let tried = RefCell::new(0);
        let analyzed = analyze(
            vec![
                vec![target("one", &names, false)],
                vec![target("two", &names, false)],
            ],
            |run| {
                *tried.borrow_mut() += 1;
                let hungry = |file: &PathBuf| file.ends_with("one/0500");
                if run.iter().any(|target| target.files.iter().any(hungry)) {
                    return Err(Limits::per_file(1).timed_out("dart".as_ref()));
                }
                Ok(String::new())
            },
        )
        .unwrap();
        assert_eq!(analyzed.stopped.len(), 1);
        assert!(tried.into_inner() <= 24);
    }

    #[test]
    fn a_target_that_cannot_be_split_is_named_and_the_others_go_on() {
        let (done, stopped) = limited(
            vec![vec![
                target("plugins", &["a", "b", "c"], true),
                target("free", &["d"], false),
            ]],
            1,
        );
        assert_eq!(done, [["free"]]);
        assert_eq!(stopped, ["plugins"]);
    }
}
