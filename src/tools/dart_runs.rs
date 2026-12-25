use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::child::Stopped;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) path: PathBuf,
    pub(super) files: Vec<PathBuf>,
    pub(super) nested: Vec<PathBuf>,
    pub(super) whole: bool,
    pub(super) apart: Vec<PathBuf>,
}

impl Target {
    pub(super) const fn new(path: PathBuf, whole: bool) -> Self {
        Self {
            path,
            files: Vec::new(),
            nested: Vec::new(),
            whole,
            apart: Vec::new(),
        }
    }
}

fn is_dotted(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

pub(super) fn dot_folder(package: &Path, file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .take_while(|folder| *folder != package)
        .find(|folder| folder.file_name().is_some_and(is_dotted))
        .map(Path::to_path_buf)
}

const LONGEST: usize = if cfg!(windows) { 7_500 } else { 24_000 };

const GIVE_UP: usize = 8;

fn fits(run: &[Target]) -> bool {
    let long: usize = run
        .iter()
        .map(|target| target.path.as_os_str().len() + 3)
        .sum();
    run.len() < 2 || long <= LONGEST
}

const PLUGINS: &str = "; the analyzer plugins that its analysis_options.yaml turns on need the whole folder in one run";

pub(super) struct Analyzed {
    pub(super) texts: Vec<String>,
    pub(super) stopped: Vec<Unanalyzed>,
    pub(super) crash: Option<anyhow::Error>,
}

#[derive(Clone)]
pub(super) struct Unanalyzed {
    pub(super) path: PathBuf,
    pub(super) reason: String,
    pub(super) is_limit: bool,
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
                        apart: Vec::new(),
                    })
                    .collect(),
            );
        }
        let (path, files) = parts.into_iter().next()?;
        if files.len() == 1 && files.contains(&path) {
            return (path != target.path).then(|| {
                vec![Target {
                    files,
                    ..Target::new(path, false)
                }]
            });
        }
        folder = path;
    }
}

fn around(target: Target) -> Vec<Target> {
    if target.apart.is_empty() {
        return vec![target];
    }
    let mut kept = Vec::new();
    let mut open = vec![(target.path, target.files)];
    while let Some((folder, files)) = open.pop() {
        let mut parts: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for file in files {
            let rest = file.strip_prefix(&folder).ok();
            let next = rest.and_then(|rest| rest.components().next());
            let part = next.map_or_else(|| file.clone(), |next| folder.join(next));
            parts.entry(part).or_default().push(file);
        }
        for (path, files) in parts {
            if target.apart.iter().any(|apart| apart.starts_with(&path)) {
                open.push((path, files));
                continue;
            }
            let nested = target.nested.iter();
            kept.push(Target {
                nested: nested
                    .filter(|nested| nested.starts_with(&path) && **nested != path)
                    .cloned()
                    .collect(),
                files,
                ..Target::new(path, false)
            });
        }
    }
    kept
}

pub(super) fn merged(
    targets: BTreeMap<PathBuf, Target>,
    most: usize,
    mut hidden: impl FnMut(&Path, &Target) -> bool,
) -> Vec<Target> {
    let mut merged: Vec<Target> = Vec::new();
    let mut holders: HashMap<PathBuf, usize> = HashMap::new();
    for (path, target) in targets {
        let holder = path.ancestors().find_map(|folder| holders.get(folder));
        let holder = holder.and_then(|at| merged.get_mut(*at));
        let apart = target.whole
            || holder
                .as_ref()
                .is_some_and(|holder| dot_folder(&holder.path, &path.join("a")).is_some())
            || holder
                .as_ref()
                .is_some_and(|holder| hidden(&holder.path, &target));
        match holder {
            Some(holder) if !apart => {
                holder.files.extend(target.files);
                holder.nested.push(path);
            }
            holder => {
                if let Some(holder) = holder {
                    holder.apart.push(path);
                }
                if !target.whole {
                    _ = holders.insert(target.path.clone(), merged.len());
                }
                merged.push(target);
            }
        }
    }
    let mut merged: Vec<Target> = merged.into_iter().flat_map(around).collect();
    let mut kept = Vec::new();
    while let Some(target) = merged.pop() {
        let parts = Some(&target)
            .filter(|target| target.files.len() > most && !target.nested.is_empty())
            .and_then(children);
        match parts {
            Some(parts) => merged.extend(parts),
            None => kept.push(target),
        }
    }
    kept.sort_by(|one, other| one.path.cmp(&other.path));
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

pub(super) fn analyze(
    runs: Vec<Vec<Target>>,
    analyze: impl Fn(&[Target]) -> Result<String>,
) -> Analyzed {
    let mut queue = VecDeque::from(runs);
    let mut analyzed = Analyzed {
        texts: Vec::new(),
        stopped: Vec::new(),
        crash: None,
    };
    let mut most = usize::MAX;
    let mut failing = 0;
    while let Some(mut run) = queue.pop_front() {
        if let Some(last) = analyzed.stopped.last().filter(|_| failing >= GIVE_UP) {
            let reason = &last.reason;
            let last = Unanalyzed {
                reason: format!("rasp gave up after {GIVE_UP} runs in a row failed; {reason}"),
                ..last.clone()
            };
            let left = std::iter::once(run).chain(queue).flatten();
            analyzed.stopped.extend(left.map(|target| Unanalyzed {
                path: target.path,
                ..last.clone()
            }));
            break;
        }
        let files = size(&run);
        let mut stopped = None;
        if files <= most && fits(&run) {
            match analyze(&run) {
                Ok(text) => {
                    analyzed.texts.push(text);
                    failing = 0;
                    continue;
                }
                Err(error) => {
                    if error.is::<Stopped>() {
                        most = files.div_ceil(2);
                    }
                    stopped = Some(error);
                }
            }
        }
        match halves(run) {
            Ok(parts) => {
                let parts = parts.into_iter().rev().filter(|part| !part.is_empty());
                parts.for_each(|part| queue.push_front(part));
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
                    failing = 0;
                    continue;
                }
                Err(error) => error,
            },
        };
        failing += 1;
        let is_limit = stopped.is::<Stopped>();
        let reason = stopped
            .downcast_ref::<Stopped>()
            .map_or_else(|| format!("{stopped:#}"), ToString::to_string);
        analyzed.stopped.extend(run.into_iter().map(|target| {
            let whole = if target.whole { PLUGINS } else { "" };
            Unanalyzed {
                path: target.path,
                reason: format!("{reason}{whole}"),
                is_limit,
            }
        }));
        if !is_limit {
            _ = analyzed.crash.get_or_insert(stopped);
        }
    }
    analyzed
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
            apart: Vec::new(),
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
        });
        let stopped = analyzed
            .stopped
            .iter()
            .map(|failure| failure.path.to_string_lossy().replace('\\', "/"))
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
                vec!["two/lib/src/4"],
                vec!["two/lib/src/a"],
                vec!["two/lib/src/b"],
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
                target("other/in", &["1", "2"], false),
            ]
            .map(|target| (target.path.clone(), target))
            .into()
        };
        let sizes = |most| {
            super::merged(targets(), most, |_, target| target.path.ends_with("hidden"))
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
        let apart = [
            ("app/.tool/gen", 1),
            ("app/main", 1),
            ("app/packages/hidden", 1),
            ("app/packages/one", 2),
            ("app/packages/two", 2),
            ("app/plugins", 1),
            ("app/src", 1),
        ];
        let small = [&apart[..], &[("other", 3)]].concat();
        assert_eq!(sizes(6), expected(&small));
        let large = [&apart[..], &[("other/1", 1), ("other/in", 2)]].concat();
        assert_eq!(sizes(2), expected(&large));
    }

    #[test]
    fn a_folder_beside_a_package_apart_is_one_target() {
        let names: Vec<String> = (0..1500).map(|at| format!("lib/{at}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let targets = [
            target("app", &names, false),
            target("app/packages/hidden", &["1"], false),
        ]
        .map(|target| (target.path.clone(), target));
        let merged = super::merged(targets.into(), 2000, |_, target| {
            target.path.ends_with("hidden")
        });
        let paths: Vec<PathBuf> = merged.into_iter().map(|target| target.path).collect();
        let expected: [PathBuf; 2] = ["app/lib", "app/packages/hidden"].map(PathBuf::from);
        assert_eq!(paths, expected);
    }

    #[test]
    fn a_command_line_stays_short_enough_for_every_system() {
        let run: Vec<Target> = (0..2000)
            .map(|at| target(&format!("a/long/folder/name/{at}"), &["1"], false))
            .collect();
        let (done, stopped) = limited(vec![run], usize::MAX);
        assert_eq!(done.iter().map(Vec::len).sum::<usize>(), 2000);
        assert!(stopped.is_empty(), "{stopped:?}");
        for run in done {
            assert!(run.iter().map(|path| path.len() + 3).sum::<usize>() <= 24_000);
        }
    }

    #[test]
    fn a_dart_that_never_ends_is_given_up_and_the_rest_is_named() {
        let names: Vec<String> = (0..1024).map(|at| format!("{at:04}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let runs = RefCell::new(0);
        let targets = vec![target("app", &names, false), target("other", &["1"], false)];
        let analyzed = analyze(vec![targets], |_| {
            *runs.borrow_mut() += 1;
            Err(Limits::per_file(1).timed_out("dart".as_ref()))
        });
        assert!(runs.into_inner() < 30);
        let paths: std::collections::BTreeSet<&PathBuf> = analyzed
            .stopped
            .iter()
            .map(|failure| &failure.path)
            .collect();
        assert!(paths.len() > 8, "{paths:?}");
        let covered = |file: &str| {
            let file = PathBuf::from("app").join(file);
            paths.iter().any(|path| file.starts_with(path))
        };
        assert!(names.iter().all(|name| covered(name)));
        assert!(paths.contains(&PathBuf::from("other")));
        let last = analyzed.stopped.last().unwrap();
        assert!(last.is_limit);
        assert!(
            last.reason
                .starts_with("rasp gave up after 8 runs in a row failed; dart timed out")
        );
    }

    #[test]
    fn a_dot_folder_inside_a_package_is_found() {
        for (file, folder) in [
            (".all/app/lib/a", None),
            (".all/app/.one/lib/a", Some(".all/app/.one")),
            (".all/app/.one/.two/lib/a", Some(".all/app/.one/.two")),
            (".all/app/.a", None),
        ] {
            let found = super::dot_folder(".all/app".as_ref(), file.as_ref());
            assert_eq!(found, folder.map(PathBuf::from), "{file}");
        }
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
        );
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
