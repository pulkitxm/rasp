use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;

use super::as_text;
use super::canonical;
use super::harness::{Lacking, has_tests};

#[derive(Deserialize)]
struct Artifact {
    package_id: String,
    target: Target,
    filenames: Vec<PathBuf>,
    #[serde(default)]
    profile: Profile,
}

#[derive(Default, Deserialize)]
struct Profile {
    #[serde(default)]
    test: bool,
}

enum Role {
    Tested,
    Program,
    Test,
    Other,
}

struct Package {
    folder: PathBuf,
    targets: Vec<(Role, PathBuf)>,
}

#[derive(Deserialize)]
struct Target {
    src_path: PathBuf,
}

#[derive(Deserialize)]
struct Told {
    target: Source,
}

#[derive(Deserialize)]
struct Source {
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    name: String,
    src_path: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Stop {
    Lint,
    Error,
}

#[derive(PartialEq, Eq, Hash)]
struct Stopped {
    source: PathBuf,
    name: String,
    is_build_script: bool,
    stop: Stop,
}

impl Stopped {
    fn holds(&self, file: &Path) -> bool {
        let is_other_program = file
            .file_name()
            .is_some_and(|name| name == "main.rs" || name == "lib.rs" || name == "build.rs");
        *file == *self.source
            || (!self.is_build_script
                && !is_other_program
                && self
                    .source
                    .parent()
                    .is_some_and(|folder| file.starts_with(folder)))
    }
}

pub(super) const NOT_COMPILED: &str = "in a package that does not compile";
pub(super) const NOT_REACHED: &str = "not reached, because clippy stopped at an error before";
pub(super) const NO_TESTS: &str =
    "without its test code, because clippy stopped at an error before";
pub(super) const NO_FEATURES: &str =
    "without every feature its workspace asks for, because clippy stopped at an error before";
pub(super) const NOT_STARTED: &str = "not linted, because cargo clippy could not start";
pub(super) const AS_TEXT: &str = "only read as text by an include_str! or include_bytes!";
pub(super) const NO_HARNESS: &str =
    "in no target that can be built here, where the test harness of Rust is missing";
pub(super) const NO_TARGET: &str = "not compiled by any target of its package here";

#[derive(Default)]
pub(super) struct Compiled {
    stopped: HashSet<Stopped>,
    refused: bool,
    idle: bool,
    files: HashSet<PathBuf>,
    roots: HashSet<PathBuf>,
    as_text: HashSet<PathBuf>,
    built: HashSet<PathBuf>,
    tested: HashSet<PathBuf>,
    read_by: HashMap<PathBuf, Vec<PathBuf>>,
    lacking: Lacking,
    packages: Vec<Package>,
    unsure: bool,
}

pub(super) fn is_foreign(package_id: &str) -> bool {
    ["registry+", "sparse+", "git+"]
        .iter()
        .any(|source| package_id.contains(source))
}

pub(super) fn sources(dep_info: &str) -> impl Iterator<Item = PathBuf> {
    dep_info
        .lines()
        .filter(|line| !line.starts_with("# "))
        .filter_map(|line| line.trim_end().strip_suffix(':'))
        .map(|path| PathBuf::from(path.replace("\\ ", " ")))
}

pub(super) fn dep_infos(artifact: &Path) -> Vec<PathBuf> {
    let (Some(folder), Some(stem)) = (artifact.parent(), artifact.file_stem()) else {
        return Vec::new();
    };
    let stem = stem.to_string_lossy();
    let own = folder.join(format!("{}.d", stem.strip_prefix("lib").unwrap_or(&stem)));
    if own.is_file() {
        return vec![own];
    }
    if ["deps", "examples"]
        .iter()
        .any(|shared| folder.ends_with(shared))
    {
        return Vec::new();
    }
    entries(folder)
        .filter(|path| path.extension().is_some_and(|extension| extension == "d"))
        .collect()
}

fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    rasp_write::own_folder(folder)
        .into_iter()
        .map(|entry| entry.path())
}

fn fresh_dep_infos(target: &Path, names: &HashSet<&str>, since: SystemTime) -> Vec<PathBuf> {
    let is_wanted = |path: &PathBuf| {
        path.extension().is_some_and(|extension| extension == "d")
            && path.file_stem().is_some_and(|stem| {
                let stem = stem.to_string_lossy();
                names.contains(stem.rsplit_once('-').map_or(&*stem, |(name, _)| name))
            })
            && path
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|written| written >= since)
    };
    std::iter::once(target.to_path_buf())
        .chain(entries(target))
        .map(|folder| folder.join("debug"))
        .flat_map(|profile| {
            entries(&profile.join("build"))
                .flat_map(|package| entries(&package))
                .flat_map(|unit| [unit.join("out"), unit])
                .chain([profile.join("deps")])
        })
        .flat_map(|folder| entries(&folder))
        .filter(is_wanted)
        .collect()
}

impl Compiled {
    pub(super) fn add(&mut self, workspace: &Path, event: &str) {
        let Ok(artifact) = serde_json::from_str::<Artifact>(event) else {
            self.unsure = true;
            return;
        };
        if is_foreign(&artifact.package_id) {
            return;
        }
        self.insert(&artifact.target.src_path);
        let source = canonical(&artifact.target.src_path);
        let done = if artifact.profile.test {
            &mut self.tested
        } else {
            &mut self.built
        };
        _ = done.insert(source.clone());
        _ = self.roots.insert(source.clone());
        let infos: Vec<PathBuf> = artifact
            .filenames
            .iter()
            .flat_map(|file| dep_infos(file))
            .collect();
        self.unsure |= infos.is_empty();
        for info in infos {
            match rasp_write::read_to_string(&info) {
                Ok(text) => {
                    for file in sources(&text) {
                        let file = canonical(&workspace.join(file));
                        self.read_by
                            .entry(file.clone())
                            .or_default()
                            .push(source.clone());
                        _ = self.files.insert(file);
                    }
                }
                Err(_) => self.unsure = true,
            }
        }
    }

    fn insert(&mut self, file: &Path) {
        _ = self.files.insert(canonical(file));
    }

    pub(super) fn stop_at(&mut self, event: &str, stop: Stop) {
        if let Ok(Told { target }) = serde_json::from_str(event) {
            _ = self.stopped.insert(Stopped {
                is_build_script: target.kind.iter().any(|kind| kind == "custom-build"),
                source: canonical(&target.src_path),
                name: target.name.replace('-', "_"),
                stop,
            });
        }
    }

    fn stopped_by_a_lint(&self) -> Vec<&Stopped> {
        self.stopped
            .iter()
            .filter(|stopped| {
                stopped.stop == Stop::Lint
                    && !self
                        .stopped
                        .iter()
                        .any(|other| other.stop == Stop::Error && other.source == stopped.source)
            })
            .collect()
    }

    pub(super) fn needs_proof(&self) -> bool {
        !self.stopped_by_a_lint().is_empty()
    }

    pub(super) fn set_text_apart(
        &mut self,
        package_of: impl Fn(&Path) -> Option<PathBuf>,
        targets: impl FnOnce() -> Vec<PathBuf>,
    ) {
        self.roots
            .extend(self.stopped.iter().map(|stopped| stopped.source.clone()));
        let found = as_text::only_text(&self.files, &self.roots, package_of);
        if found.is_empty() {
            return;
        }
        let targets: HashSet<PathBuf> = targets().iter().map(|file| canonical(file)).collect();
        for file in found {
            _ = self.files.remove(&file);
            if !targets.contains(&file) {
                _ = self.as_text.insert(file);
            }
        }
    }

    fn package(&self, file: &Path) -> Option<&Package> {
        self.packages
            .iter()
            .filter(|package| file.starts_with(&package.folder))
            .max_by_key(|package| package.folder.components().count())
    }

    pub(super) fn is_excused(&self, target: &PathBuf) -> bool {
        self.lacking.has(target) || self.lacking.excuses_all()
    }

    fn awaits_tests(&self, targets: &[PathBuf]) -> bool {
        self.packages
            .iter()
            .flat_map(|package| &package.targets)
            .any(|(role, target)| matches!(role, Role::Tested) && targets.contains(target))
    }

    pub(super) fn misses_the_tests_of(&self, target: &PathBuf) -> bool {
        !self.tested.contains(target) && self.awaits_tests(std::slice::from_ref(target))
    }

    pub(super) fn add_stopped_tests(&mut self, packages: &[super::Package], stderr: &str) {
        let targets = super::harness::stopped_tests(packages, stderr);
        let only_by_a_lint: Vec<PathBuf> = targets
            .into_iter()
            .filter(|target| {
                let is_stopped = self
                    .stopped_by_a_lint()
                    .iter()
                    .any(|stopped| stopped.source == *target);
                is_stopped && !self.lacking.has(target)
            })
            .collect();
        self.tested.extend(only_by_a_lint);
    }

    fn untested(&self, file: &PathBuf) -> Option<bool> {
        let targets = self.read_by.get(file)?;
        if targets.iter().any(|target| self.tested.contains(target)) {
            return None;
        }
        let is_excused = targets.iter().any(|target| self.is_excused(target));
        let is_missed = is_excused || self.awaits_tests(targets);
        (is_missed && rasp_write::own_text(file).is_some_and(|text| has_tests(&text)))
            .then_some(is_excused)
    }

    pub(super) fn is_untested(&self, file: &Path) -> bool {
        self.untested(&canonical(file)) == Some(true)
    }

    fn is_complete(&self, package: &Package) -> bool {
        package.targets.iter().all(|(role, target)| {
            let is_tested = self.tested.contains(target) || self.is_excused(target);
            let is_done = match role {
                Role::Tested => is_tested && self.built.contains(target),
                Role::Program => self.built.contains(target),
                Role::Test => is_tested,
                Role::Other => true,
            };
            is_done && !self.stopped.iter().any(|stopped| stopped.source == *target)
        })
    }

    fn is_stopped(&self, file: &Path, by: Stop) -> bool {
        self.stopped
            .iter()
            .any(|stopped| stopped.stop == by && stopped.holds(file))
    }

    pub(super) fn prove(&mut self, workspace: &Path, targets: &[PathBuf], since: SystemTime) {
        let stopped = self.stopped_by_a_lint();
        let names: HashSet<&str> = stopped.iter().map(|stopped| &*stopped.name).collect();
        let roots: HashSet<&PathBuf> = stopped.iter().map(|stopped| &stopped.source).collect();
        let mut proven = Vec::new();
        for info in targets
            .iter()
            .flat_map(|target| fresh_dep_infos(target, &names, since))
            .filter_map(|info| rasp_write::own_text(&info))
        {
            let files: Vec<PathBuf> = sources(&info)
                .map(|file| canonical(&workspace.join(file)))
                .collect();
            if let Some(root) = files.iter().find(|file| roots.contains(file)).cloned() {
                proven.extend(files.into_iter().map(|file| (file, root.clone())));
            }
        }
        for (file, root) in proven {
            self.read_by.entry(file.clone()).or_default().push(root);
            _ = self.files.insert(file);
        }
    }

    pub(super) const fn had_nothing_to_do(&mut self) {
        self.idle = true;
    }

    pub(super) fn has(&self, file: &Path) -> bool {
        self.files.contains(file)
    }

    pub(super) fn refuse(&mut self, packages: &[super::Package], lacking: Lacking) {
        self.refused = true;
        self.lacking = lacking;
        self.packages = packages
            .iter()
            .filter_map(|package| {
                let role = |target: &super::Target| {
                    if !package.enables(target) || target.is(&["custom-build", "bench"]) {
                        Role::Other
                    } else if target.is(&["test"]) {
                        if target.test { Role::Test } else { Role::Other }
                    } else if target.is_program() && target.test {
                        Role::Tested
                    } else {
                        Role::Program
                    }
                };
                Some(Package {
                    folder: canonical(package.manifest_path.parent()?),
                    targets: package
                        .targets
                        .iter()
                        .map(|target| (role(target), canonical(&target.src_path)))
                        .collect(),
                })
            })
            .collect();
    }

    pub(super) fn why_not(&self, file: &Path) -> Option<&'static str> {
        let file = canonical(file);
        if self.as_text.contains(&file) {
            return Some(AS_TEXT);
        }
        if self.files.contains(&file) {
            return (self.untested(&file) == Some(false)).then_some(NO_TESTS);
        }
        if !self.refused && !self.idle && (self.unsure || self.files.is_empty()) {
            return None;
        }
        if !self.refused {
            return Some(NO_TARGET);
        }
        if self.files.is_empty() && self.stopped.is_empty() && self.lacking.is_empty() {
            return Some(NOT_STARTED);
        }
        if self.is_stopped(&file, Stop::Error) {
            return Some(NOT_COMPILED);
        }
        Some(match self.package(&file) {
            Some(package) if self.is_complete(package) => {
                if package
                    .targets
                    .iter()
                    .any(|(_, target)| self.is_excused(target))
                {
                    NO_HARNESS
                } else {
                    NO_TARGET
                }
            }
            _ => NOT_REACHED,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::harness::Lacking;
    use super::{Compiled, NOT_COMPILED, NOT_REACHED, Stop, dep_infos, sources};

    #[test]
    fn a_target_is_asked_for_its_own_dependency_file() {
        let dir = tempfile::tempdir().unwrap();
        let place = |rel: &str| {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path
        };
        let script = place("build/app-3/build_script_build-3.d");
        for folder in ["deps", "examples"] {
            let good = place(&format!("{folder}/good-1.d"));
            drop(place(&format!("{folder}/bad-2.d")));
            let named = |name: &str| dep_infos(&dir.path().join(folder).join(name));
            assert_eq!(named("libgood-1.rmeta"), [good]);
            assert_eq!(named("libgone-4.rmeta"), Vec::<PathBuf>::new());
        }
        let built = dir.path().join("build/app-3/build-script-build");
        assert_eq!(dep_infos(&built), [script]);
    }

    #[test]
    fn an_error_covers_the_files_below_its_target_and_no_other_program() {
        let event = |source: &str, kind: &str| {
            format!(r#"{{"target":{{"kind":["{kind}"],"src_path":"{source}"}}}}"#)
        };
        let mut compiled = Compiled::default();
        compiled.refuse(&[], Lacking::default());
        compiled.stop_at(&event("/w/a/src/lib.rs", "lib"), Stop::Lint);
        compiled.stop_at(&event("/w/b/src/lib.rs", "lib"), Stop::Error);
        compiled.stop_at(&event("/w/c/build.rs", "custom-build"), Stop::Error);
        for (file, why) in [
            ("/w/a/src/deep/x.rs", Some(NOT_REACHED)),
            ("/w/a/src/main.rs", Some(NOT_REACHED)),
            ("/w/a/tests/t.rs", Some(NOT_REACHED)),
            ("/w/b/src/x.rs", Some(NOT_COMPILED)),
            ("/w/c/build.rs", Some(NOT_COMPILED)),
            ("/w/c/src/lib.rs", Some(NOT_REACHED)),
        ] {
            assert_eq!(compiled.why_not(&PathBuf::from(file)), why, "{file}");
        }
    }

    #[test]
    fn a_denied_lint_covers_only_the_files_that_the_compiler_read() {
        let folder = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(folder.path()).unwrap();
        let start = std::time::SystemTime::now() - std::time::Duration::from_secs(5);
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        for name in ["src/lib.rs", "src/a.rs", "src/bin/x.rs", "src/orphan.rs"] {
            write(name, "");
        }
        write(
            "target/debug/deps/my_crate-12.d",
            "/t/libmy_crate.rmeta: src/lib.rs src/a.rs\n\nsrc/lib.rs:\nsrc/a.rs:\n",
        );
        write(
            "target/debug/deps/x-12.d",
            "/t/x: src/bin/x.rs\n\nsrc/bin/x.rs:\n",
        );
        let mut compiled = Compiled::default();
        compiled.refuse(&[], Lacking::default());
        let source = serde_json::to_string(&root.join("src/lib.rs")).unwrap();
        compiled.stop_at(
            &format!(r#"{{"target":{{"kind":["lib"],"name":"my-crate","src_path":{source}}}}}"#),
            Stop::Lint,
        );
        assert!(compiled.needs_proof());
        compiled.prove(&root, &[root.join("target")], start);
        for (name, why) in [
            ("src/lib.rs", None),
            ("src/a.rs", None),
            ("src/bin/x.rs", Some(NOT_REACHED)),
            ("src/orphan.rs", Some(NOT_REACHED)),
        ] {
            assert_eq!(compiled.why_not(&root.join(name)), why, "{name}");
        }
    }

    #[test]
    fn dep_info_names_each_source_once() {
        let text = "/t/a-1.d: src/lib.rs src/x\\ y/z.rs\n\n/t/liba-1.rmeta: src/lib.rs src/x\\ y/z.rs\n\nsrc/lib.rs:\nsrc/x\\ y/z.rs:\nC:\\work\\a.rs:\n\n# env-dep:CLIPPY_ARGS=\n# env-dep:X:\n#m.rs:\n";
        assert_eq!(
            sources(text).collect::<Vec<_>>(),
            ["src/lib.rs", "src/x y/z.rs", "C:\\work\\a.rs", "#m.rs"].map(PathBuf::from)
        );
    }
}
