use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

const ASKED_OFFLINE: [&str; 4] = ["offline mode", "--offline", "net.offline", "dns error"];

type Compiled = (String, String, String, bool);

#[derive(Default)]
pub(super) struct Built {
    whole: BTreeSet<Compiled>,
    broken: BTreeSet<Compiled>,
    refused: BTreeSet<String>,
    written: Vec<(String, PathBuf)>,
}

#[derive(Deserialize)]
struct Artifact {
    package_id: String,
    target: Target,
    profile: Profile,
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
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    features: BTreeMap<String, Vec<String>>,
}

impl Package {
    fn default_features(&self) -> BTreeSet<&str> {
        let mut on = BTreeSet::new();
        let mut next = vec!["default"];
        while let Some(feature) = next.pop() {
            if on.insert(feature) {
                next.extend(
                    self.features
                        .get(feature)
                        .into_iter()
                        .flatten()
                        .map(|on| &**on),
                );
            }
        }
        on
    }

    fn built_targets(&self) -> impl Iterator<Item = &Target> {
        let on = self.default_features();
        self.targets.iter().filter(move |target| {
            let mut needed = target.required_features.iter();
            needed.all(|feature| on.contains(&**feature))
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
            filenames,
        }) = serde_json::from_str(line)
        {
            let written = filenames.into_iter().map(|file| (package_id.clone(), file));
            self.written.extend(written);
            _ = self
                .whole
                .insert(compiled(package_id, &target, profile.test));
        }
    }

    pub(super) fn refused(&mut self, line: &str) {
        if let Ok(Refused { package_id, target }) = serde_json::from_str(line) {
            _ = self.refused.insert(package_id.clone());
            for test in [true, false] {
                _ = self
                    .whole
                    .insert(compiled(package_id.clone(), &target, test));
            }
        }
    }

    pub(super) fn broken(&mut self, line: &str) {
        if let Ok(Refused { package_id, target }) = serde_json::from_str(line) {
            _ = self.broken.insert(compiled(package_id, &target, false));
        }
    }

    fn holds(&self, package: &Package, target: &Target, test: bool) -> bool {
        self.whole
            .contains(&compiled(package.id.clone(), target, test))
            && !self
                .broken
                .contains(&compiled(package.id.clone(), target, false))
    }

    fn read(&self, workspace: &Path, metadata: &Metadata) -> BTreeSet<PathBuf> {
        let members: BTreeSet<&str> = metadata.packages.iter().map(|of| &*of.id).collect();
        self.written
            .iter()
            .filter(|(package, _)| members.contains(&**package))
            .flat_map(|(_, file)| dep_infos(file))
            .filter_map(|file| std::fs::read_to_string(file).ok())
            .flat_map(|text| {
                let sources = text.lines().filter_map(|line| line.strip_suffix(':'));
                let paths = sources.map(|path| real(&workspace.join(path.replace("\\ ", " "))));
                paths.collect::<Vec<_>>()
            })
            .collect()
    }

    fn covers(&self, package: &Package, needs: impl Fn(&Target) -> bool) -> bool {
        package
            .built_targets()
            .filter(|target| needs(target))
            .all(|target| {
                let plain = self.holds(package, target, false);
                let tests = self.holds(package, target, true);
                if target.is_built_twice() {
                    plain && tests
                } else {
                    plain || tests
                }
            })
    }
}

fn compiled(package: String, target: &Target, test: bool) -> Compiled {
    let kind = target.kind().to_owned();
    (package, target.name.clone(), kind, test)
}

fn dep_infos(written: &Path) -> Vec<PathBuf> {
    let Some(folder) = written.parent() else {
        return Vec::new();
    };
    if folder.ends_with("deps") {
        let stem = written.file_stem().unwrap_or_default().to_string_lossy();
        let name = stem.strip_prefix("lib").unwrap_or(&stem);
        return vec![folder.join(format!("{name}.d"))];
    }
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let paths = entries.map(|entry| entry.path());
    paths
        .filter(|path| path.extension().is_some_and(|ext| ext == "d"))
        .collect()
}

pub(super) struct Left {
    pub(super) asked: Vec<String>,
    pub(super) others: bool,
}

#[derive(Default)]
struct Asked {
    loose: bool,
    files: BTreeSet<PathBuf>,
    by_home: BTreeMap<PathBuf, Vec<PathBuf>>,
}

fn real(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn needs(dir: &Path, package: &Package, asked: &Asked) -> Vec<bool> {
    let homely = asked.by_home.get(dir).map_or(&[][..], Vec::as_slice);
    let mut held = vec![false; homely.len()];
    let mut needed = Vec::with_capacity(package.targets.len());
    for target in &package.targets {
        let source = real(&target.src_path);
        let folder = source.parent().unwrap_or(&source);
        let mut is_needed = asked.loose || asked.files.contains(&source);
        for (file, held) in homely.iter().zip(&mut held) {
            let is_module = target.kind() != "custom-build" && file.starts_with(folder);
            if is_module || *file == source {
                is_needed = true;
                *held = true;
            }
        }
        needed.push(is_needed);
    }
    if held.contains(&false) {
        needed.fill(true);
    }
    needed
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
    let sources = metadata.packages.iter().flat_map(Package::built_targets);
    let mut known: BTreeSet<PathBuf> = sources.map(|target| real(&target.src_path)).collect();
    known.extend(built.read(workspace, &metadata));
    let mut wanted = Asked::default();
    for file in files {
        let file = real(&file);
        let home = super::manifest(&file).and_then(|manifest| Some(manifest.parent()?.to_owned()));
        let member = home.as_ref().and_then(|home| packages.get(home));
        let is_member = member.is_some();
        let is_told = member.is_some_and(|package| {
            built.refused.contains(&package.id) && built.covers(package, |_| true)
        });
        let is_ours = is_member || home.as_ref().is_none_or(|home| *home == base);
        wanted.loose |= is_ours && !is_told && !known.contains(&file);
        if let Some(home) = home.filter(|_| is_member) {
            wanted.by_home.entry(home).or_default().push(file.clone());
        }
        _ = wanted.files.insert(file);
    }
    let mut asked = Vec::new();
    let mut others = false;
    for (dir, package) in &packages {
        let needed = needs(dir, package, &wanted);
        let is_needed = |target: &Target| {
            let mut targets = package.targets.iter().zip(&needed);
            targets.any(|(known, needed)| *needed && std::ptr::eq(known, target))
        };
        if built.covers(package, is_needed) {
            others |= !built.covers(package, |_| true);
            continue;
        }
        asked.push(match dir.strip_prefix(&base) {
            Ok(rel) if !rel.as_os_str().is_empty() && !rel.ends_with(&package.name) => {
                let rel = rel.to_string_lossy().replace('\\', "/");
                format!("{} ({rel})", package.name)
            }
            _ => package.name.clone(),
        });
    }
    asked.sort_unstable();
    Some(Left { asked, others })
}

pub(super) fn cargo_offline(command: &mut Command) {
    _ = command
        .env("CARGO_NET_OFFLINE", "true")
        .env("RUSTUP_AUTO_INSTALL", "0");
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
