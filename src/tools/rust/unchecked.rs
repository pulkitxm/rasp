use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

use serde::Deserialize;

const ASKED_OFFLINE: [&str; 4] = ["offline mode", "--offline", "net.offline", "dns error"];

type Compiled = (String, String, String, bool);

#[derive(Default)]
pub(super) struct Built {
    whole: BTreeSet<Compiled>,
    broken: BTreeSet<Compiled>,
    refused: BTreeSet<Compiled>,
    read: BTreeSet<(Compiled, PathBuf)>,
    failed: BTreeSet<(String, String)>,
    written: Vec<(Compiled, PathBuf)>,
    manifests: BTreeMap<String, PathBuf>,
}

#[derive(Deserialize)]
struct Artifact {
    package_id: String,
    target: Target,
    profile: Profile,
    manifest_path: PathBuf,
    #[serde(default)]
    filenames: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Profile {
    test: bool,
}

#[derive(Deserialize)]
struct Refused {
    package_id: String,
    target: Target,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    target_directory: PathBuf,
    #[serde(default)]
    build_directory: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Dependency {
    #[serde(default)]
    path: Option<PathBuf>,
    features: Vec<String>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    features: BTreeMap<String, Vec<String>>,
    dependencies: Vec<Dependency>,
}

impl Package {
    fn folder(&self) -> &Path {
        self.manifest_path.parent().unwrap_or_else(|| Path::new(""))
    }

    fn features_on<'a>(&'a self, all: &'a [Self]) -> BTreeSet<&'a str> {
        let users = all.iter().flat_map(|package| &package.dependencies);
        let mut next: Vec<&str> = users
            .filter(|user| user.path.as_deref() == Some(self.folder()))
            .flat_map(|user| user.features.iter().map(|feature| &**feature))
            .collect();
        next.push("default");
        let mut on = BTreeSet::new();
        while let Some(feature) = next.pop() {
            if on.insert(feature) {
                let more = self.features.get(feature).into_iter().flatten();
                next.extend(more.map(|on| &**on));
                next.extend(feature.split_once('/').map(|(dependency, _)| dependency));
            }
        }
        on
    }

    fn built_targets<'a>(
        &'a self,
        built: &Built,
        all: &'a [Self],
    ) -> impl Iterator<Item = &'a Target> {
        let on = self.features_on(all);
        self.targets.iter().filter(move |target| {
            let mut needed = target.required_features.iter();
            needed.all(|feature| on.contains(&**feature)) || built.knows(self, target)
        })
    }
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
    #[serde(default)]
    src_path: PathBuf,
}

impl Target {
    fn kind(&self) -> &str {
        match self.kind.first().map_or("", String::as_str) {
            kind @ ("bin" | "example" | "test" | "bench" | "custom-build") => kind,
            _ => "lib",
        }
    }

    fn unit(&self, test: bool) -> String {
        let variant = if test { " test" } else { "" };
        match self.kind() {
            "lib" => format!("lib{variant}"),
            "custom-build" => "build script".to_owned(),
            kind => format!("{kind} \"{}\"{variant}", self.name),
        }
    }

    fn is_built_twice(&self) -> bool {
        self.test && matches!(self.kind(), "lib" | "bin")
    }
}

impl Built {
    pub(super) fn artifact(&mut self, line: &str) {
        if let Ok(Artifact {
            package_id,
            target,
            profile,
            manifest_path,
            filenames,
        }) = serde_json::from_str(line)
        {
            drop(self.manifests.insert(package_id.clone(), manifest_path));
            let target = compiled(package_id, &target, profile.test);
            let written = filenames.into_iter().map(|file| (target.clone(), file));
            self.written.extend(written);
            _ = self.whole.insert(target);
        }
    }

    pub(super) fn refused(&mut self, line: &str, file: Option<PathBuf>) {
        if let Ok(Refused { package_id, target }) = serde_json::from_str(line) {
            let target = compiled(package_id, &target, false);
            self.read
                .extend(file.map(|file| (target.clone(), real(&file))));
            _ = self.refused.insert(target);
        }
    }

    pub(super) fn failed(&mut self, stderr: &str) {
        let mut last = None;
        for line in stderr.lines() {
            if let Some(unit) = failed_unit(line) {
                self.failed.extend(last.replace(unit));
            } else if line.contains("process didn't exit successfully")
                && !line.ends_with("(exit status: 1)")
                && !line.ends_with("(exit code: 1)")
            {
                last = None;
            } else if line.contains("error") {
                self.failed.extend(last.take());
            }
        }
        self.failed.extend(last);
    }

    pub(super) fn broken(&mut self, line: &str) {
        if let Ok(Refused { package_id, target }) = serde_json::from_str(line) {
            _ = self.broken.insert(compiled(package_id, &target, false));
        }
    }

    pub(super) fn reach(&self, workspace: &Path) -> Reach {
        let mut read: BTreeMap<&Compiled, BTreeSet<PathBuf>> = BTreeMap::new();
        let own = |package: &str| package.contains("path+file:");
        for (target, file) in self.written.iter().filter(|((id, ..), _)| own(id)) {
            let infos = dep_infos(file, &target.2);
            let files = infos.iter().flat_map(|info| sources(workspace, info));
            read.entry(target).or_default().extend(files);
        }
        if read.values().any(BTreeSet::is_empty) {
            return Reach::Unknown;
        }
        let mut crates: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        for ((package, ..), files) in read {
            let manifest = self.manifests.get(package).cloned().unwrap_or_default();
            crates.entry(manifest).or_default().extend(files);
        }
        Reach::Read(crates)
    }

    fn holds(&self, package: &Package, target: &Target, test: bool) -> bool {
        let plain = compiled(package.id.clone(), target, false);
        let was_refused = self.refused.contains(&plain)
            && self
                .failed
                .contains(&(package.name.clone(), target.unit(test)));
        let is_whole = self
            .whole
            .contains(&compiled(package.id.clone(), target, test));
        (is_whole || was_refused) && !self.broken.contains(&plain)
    }

    fn knows(&self, package: &Package, target: &Target) -> bool {
        let plain = compiled(package.id.clone(), target, false);
        self.broken.contains(&plain) || self.refused.contains(&plain) || self.whole.contains(&plain)
    }

    fn read(&self, workspace: &Path, metadata: &Metadata, run: &Run) -> BTreeSet<PathBuf> {
        let packages = &metadata.packages;
        let mut finished = BTreeSet::new();
        for package in packages {
            let targets = package.targets.iter();
            for target in targets.filter(|target| self.finished(package, target)) {
                _ = finished.insert(compiled(package.id.clone(), target, false));
                _ = finished.insert(compiled(package.id.clone(), target, true));
            }
        }
        let told = self
            .read
            .iter()
            .filter(|(target, _)| finished.contains(target))
            .map(|(_, file)| file.clone());
        let mut roots = Vec::new();
        for package in packages {
            for target in &package.targets {
                let plain = compiled(package.id.clone(), target, false);
                if finished.contains(&plain) {
                    let root = real(&target.src_path);
                    if self.refused.contains(&plain) {
                        let written = metadata.dep_infos(package, target, run);
                        let read = written.iter().map(|file| sources(workspace, file));
                        roots.extend(read.filter(|read| read.first() == Some(&root)).flatten());
                    }
                    roots.push(root);
                }
            }
        }
        self.written
            .iter()
            .filter(|(target, _)| finished.contains(target))
            .flat_map(|((_, _, kind, _), file)| dep_infos(file, kind))
            .flat_map(|file| sources(workspace, &file))
            .chain(told)
            .chain(roots)
            .collect()
    }

    fn finished(&self, package: &Package, target: &Target) -> bool {
        let plain = self.holds(package, target, false);
        let tests = self.holds(package, target, true);
        if target.is_built_twice() {
            plain && tests
        } else {
            plain || tests
        }
    }

    fn covers(&self, package: &Package, all: &[Package]) -> bool {
        package
            .built_targets(self, all)
            .all(|target| self.finished(package, target))
    }
}

fn failed_unit(line: &str) -> Option<(String, String)> {
    let (_, unit) = line.split_once("could not compile `")?;
    let (package, unit) = unit.split_once("` (")?;
    let (unit, _) = unit.split_once(')')?;
    Some((package.to_owned(), unit.to_owned()))
}

fn sources(workspace: &Path, dep_info: &Path) -> Vec<PathBuf> {
    let text = std::fs::read(dep_info).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let sources = text.lines().filter_map(|line| line.strip_suffix(':'));
    sources
        .map(|path| real(&workspace.join(path.replace("\\ ", " "))))
        .collect()
}

fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path())
}

fn rewritten(folder: &Path, name: &str, since: SystemTime) -> Vec<PathBuf> {
    let is_new = |path: &PathBuf| {
        let written = path.metadata().and_then(|of| of.modified());
        written.is_ok_and(|written| written >= since)
    };
    let is_named = |path: &PathBuf| {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let hash = stem.strip_prefix(name);
        path.extension().is_some_and(|ext| ext == "d")
            && hash.is_some_and(|hash| hash.is_empty() || hash.starts_with('-'))
    };
    entries(folder).filter(is_named).filter(is_new).collect()
}

fn compiled(package: String, target: &Target, test: bool) -> Compiled {
    let kind = target.kind().to_owned();
    (package, target.name.clone(), kind, test)
}

fn dep_infos(written: &Path, kind: &str) -> Vec<PathBuf> {
    let stem = written.file_stem().unwrap_or_default().to_string_lossy();
    let name = stem.strip_prefix("lib").unwrap_or(&stem);
    let exact = written.with_file_name(format!("{name}.d"));
    if exact.is_file() || kind != "custom-build" {
        return vec![exact];
    }
    let entries = written.parent().and_then(|dir| std::fs::read_dir(dir).ok());
    let paths = entries.into_iter().flatten().flatten();
    paths
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "d"))
        .collect()
}

#[derive(Default)]
pub(super) enum Reach {
    #[default]
    Unknown,
    Read(BTreeMap<PathBuf, BTreeSet<PathBuf>>),
    Part {
        read: BTreeSet<PathBuf>,
        unread: BTreeSet<PathBuf>,
    },
}

pub(super) struct Left {
    pub(super) asked: Vec<String>,
    pub(super) others: bool,
    pub(super) whole: BTreeSet<String>,
    pub(super) borrowed: BTreeSet<PathBuf>,
    read: BTreeSet<PathBuf>,
    unread: BTreeSet<PathBuf>,
}

impl Left {
    pub(super) fn reach(&mut self) -> Reach {
        Reach::Part {
            read: std::mem::take(&mut self.read),
            unread: std::mem::take(&mut self.unread),
        }
    }
}

pub(super) fn real(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(super) struct Run {
    pub(super) target: Option<PathBuf>,
    pub(super) since: SystemTime,
}

impl Metadata {
    fn dep_infos(&self, package: &Package, target: &Target, run: &Run) -> Vec<PathBuf> {
        let name = target.name.replace('-', "_");
        let mut found = Vec::new();
        let moved = self.build_directory.as_ref();
        let moved = moved.filter(|build| **build != self.target_directory);
        let target = run.target.as_ref().unwrap_or(&self.target_directory);
        let roots = std::iter::once(target).chain(moved);
        for root in roots {
            for base in std::iter::once(root.clone()).chain(entries(root)) {
                let debug = base.join("debug");
                for folder in ["deps", "examples"] {
                    found.extend(rewritten(&debug.join(folder), &name, run.since));
                }
                for unit in entries(&debug.join("build").join(&package.name)) {
                    found.extend(rewritten(&unit.join("out"), &name, run.since));
                }
            }
        }
        found
    }
}

fn metadata(cargo: &Path, workspace: &Path, online: bool) -> Option<Metadata> {
    let output = super::cargo(cargo, online)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace)
        .output()
        .ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

pub(super) fn folders(cargo: &Path, workspace: &Path, online: bool) -> Option<BTreeSet<PathBuf>> {
    let packages = metadata(cargo, workspace, online)?.packages;
    let folder = |package: &Package| package.manifest_path.parent().map(real);
    Some(packages.iter().filter_map(folder).collect())
}

pub(super) fn crates(
    cargo: &Path,
    workspace: &Path,
    online: bool,
    built: &Built,
    run: &Run,
    files: impl Iterator<Item = PathBuf>,
) -> Option<Left> {
    let metadata = metadata(cargo, workspace, online)?;
    let base = real(workspace);
    let packages: BTreeMap<PathBuf, &Package> = metadata
        .packages
        .iter()
        .map(|package| {
            let dir = package.manifest_path.parent().unwrap_or(&base);
            (real(dir), package)
        })
        .collect();
    let read = built.read(workspace, &metadata, run);
    let left: BTreeSet<&Path> = packages
        .iter()
        .filter(|(_, package)| !built.covers(package, &metadata.packages))
        .map(|(dir, _)| &**dir)
        .collect();
    let whole = packages.iter().filter(|(dir, _)| !left.contains(&***dir));
    let whole = whole.map(|(_, package)| package.id.clone()).collect();
    let borrowed = packages
        .iter()
        .filter(|(dir, _)| left.contains(&***dir))
        .flat_map(|(dir, package)| {
            let roots = package.targets.iter().map(|target| real(&target.src_path));
            let owners = roots.filter_map(|root| super::manifest(&root));
            owners.filter(move |owner| owner.parent() != Some(dir))
        })
        .collect();
    let mut asked: BTreeSet<&Path> = BTreeSet::new();
    let mut unread = BTreeSet::new();
    for path in files {
        let file = real(&path);
        let home = super::manifest(&file).and_then(|manifest| Some(manifest.parent()?.to_owned()));
        let member = home.as_ref().and_then(|home| packages.get_key_value(home));
        let is_foreign = member.is_none() && home.is_some_and(|home| home != base);
        if is_foreign || read.contains(&file) {
            continue;
        }
        let is_root = |package: &Package| {
            let mut targets = package.targets.iter();
            targets.any(|target| real(&target.src_path) == file)
        };
        let owner = packages
            .iter()
            .find(|(dir, package)| left.contains(&***dir) && is_root(package));
        let owner = owner.or(member);
        if let Some((dir, _)) = owner.filter(|(dir, _)| left.contains(&***dir)) {
            _ = asked.insert(dir);
        } else {
            _ = unread.insert(path);
            asked.extend(&left);
        }
    }
    let others = asked.len() < left.len();
    let mut names: Vec<String> = packages
        .iter()
        .filter(|(dir, _)| asked.contains(&***dir))
        .map(|(dir, package)| match dir.strip_prefix(&base) {
            Ok(rel) if !rel.as_os_str().is_empty() && !rel.ends_with(&package.name) => {
                let rel = rel.to_string_lossy().replace('\\', "/");
                format!("{} ({rel})", package.name)
            }
            _ => package.name.clone(),
        })
        .collect();
    names.sort_unstable();
    Some(Left {
        asked: names,
        others,
        whole,
        borrowed,
        read,
        unread,
    })
}

pub(super) fn cargo_offline(command: &mut Command) {
    _ = command
        .env("CARGO_NET_OFFLINE", "true")
        .env("RUSTUP_AUTO_INSTALL", "0");
}

pub(super) fn reason(output: &Output) -> String {
    let told = crate::tools::reason(output);
    if crate::tools::is_verbose() {
        return told;
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let is_error = |line: &&str| line.starts_with("error");
    let mut lines = stderr.lines().skip_while(|line| !is_error(line));
    _ = lines.next();
    let mut lines = lines.take_while(|line| !is_error(line));
    let mut told = vec![told.trim_end_matches('.')];
    while lines.any(|line| line == "Caused by:") {
        told.extend(lines.next().map(str::trim));
    }
    told.retain(|line| !line.starts_with("process didn't exit successfully"));
    told.join(": ")
}

pub(super) fn hint(online: bool, stderr: &str) -> String {
    let advice = stderr
        .lines()
        .find_map(|line| line.strip_prefix("help: run `rustup "));
    advice.map_or_else(
        || {
            if !online && ASKED_OFFLINE.iter().any(|told| stderr.contains(told)) {
                "; rasp lint runs cargo offline, so run `cargo fetch` first or pass --online"
                    .to_owned()
            } else {
                String::new()
            }
        },
        |line| format!("; run `rustup {line}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compiler_that_crashed_did_not_finish() {
        let mut built = Built::default();
        built.failed(
            "error: could not compile `a` (lib) due to 1 previous error\n\
             error: could not compile `b` (lib)\n\nCaused by:\n  \
             process didn't exit successfully: `rustc` (signal: 9, SIGKILL: kill)\n\
             error: could not compile `v` (lib)\n\nCaused by:\n  \
             process didn't exit successfully: `rustc` (exit status: 1)\n\
             error: could not compile `c` (bin \"c\" test) due to 1 previous error\n\
             error: failed to run custom build command for `d v0.1.0`\n\nCaused by:\n  \
             process didn't exit successfully: `build-script-build` (exit status: 3)\n",
        );
        let units = [("a", "lib"), ("v", "lib"), ("c", "bin \"c\" test")];
        let units = units.map(|(package, unit)| (package.to_owned(), unit.to_owned()));
        assert_eq!(built.failed, units.into());
    }

    #[test]
    fn a_target_is_asked_for_its_own_dependency_file() {
        let dir = tempfile::tempdir().unwrap();
        let place = |rel: &str| {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path
        };
        let good = place("examples/good-1.d");
        drop(place("examples/bad-2.d"));
        assert_eq!(
            dep_infos(&dir.path().join("examples/libgood-1.rmeta"), "example"),
            [good]
        );
        let script = place("build/app-3/build_script_build-3.d");
        assert_eq!(
            dep_infos(
                &dir.path().join("build/app-3/build-script-build"),
                "custom-build"
            ),
            [script]
        );
        let missing = dir.path().join("examples/libgone-4.rmeta");
        assert_eq!(
            dep_infos(&missing, "example"),
            [dir.path().join("examples/gone-4.d")]
        );
    }
}
