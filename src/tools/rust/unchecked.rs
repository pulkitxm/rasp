use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

const ASKED_OFFLINE: [&str; 4] = ["offline mode", "--offline", "net.offline", "dns error"];

type Compiled = (String, String, String, bool);

#[derive(Default)]
pub(super) struct Built(BTreeSet<Compiled>);

#[derive(Deserialize)]
struct Artifact {
    package_id: String,
    target: Target,
    profile: Profile,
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
        }) = serde_json::from_str(line)
        {
            self.record(package_id, &target, profile.test);
        }
    }

    pub(super) fn refused(&mut self, line: &str) {
        if let Ok(Refused { package_id, target }) = serde_json::from_str(line) {
            self.record(package_id.clone(), &target, true);
            self.record(package_id, &target, false);
        }
    }

    fn record(&mut self, package: String, target: &Target, test: bool) {
        _ = self
            .0
            .insert((package, target.name.clone(), target.kind().to_owned(), test));
    }

    fn holds(&self, package: &Package, target: &Target, test: bool) -> bool {
        self.0.contains(&(
            package.id.clone(),
            target.name.clone(),
            target.kind().to_owned(),
            test,
        ))
    }

    fn covers(&self, package: &Package, needs: impl Fn(&Target) -> bool) -> bool {
        let on = package.default_features();
        package
            .targets
            .iter()
            .filter(|target| needs(target))
            .filter(|target| {
                let mut needed = target.required_features.iter();
                needed.all(|feature| on.contains(&**feature))
            })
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

pub(super) fn crates(
    cargo: &Path,
    workspace: &Path,
    online: bool,
    built: &Built,
    files: impl Iterator<Item = PathBuf>,
) -> Option<Left> {
    let output = super::cargo(cargo, online)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace)
        .output()
        .ok()?;
    let metadata: Metadata = serde_json::from_slice(&output.stdout).ok()?;
    let base = real(workspace);
    let packages: BTreeMap<PathBuf, &Package> = metadata
        .packages
        .iter()
        .map(|package| {
            let dir = package.manifest_path.parent().unwrap_or(&base);
            (real(dir), package)
        })
        .collect();
    let sources: BTreeSet<PathBuf> = metadata
        .packages
        .iter()
        .flat_map(|package| &package.targets)
        .map(|target| real(&target.src_path))
        .collect();
    let mut wanted = Asked::default();
    for file in files {
        let file = real(&file);
        let home = super::manifest(&file).and_then(|manifest| Some(manifest.parent()?.to_owned()));
        match home.filter(|home| *home != base || packages.contains_key(home)) {
            Some(home) => wanted.by_home.entry(home).or_default().push(file.clone()),
            None => wanted.loose |= !sources.contains(&file),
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
