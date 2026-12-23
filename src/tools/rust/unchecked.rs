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
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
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

    fn covers(&self, package: &Package) -> bool {
        package
            .targets
            .iter()
            .filter(|target| target.kind() != "custom-build" && target.required_features.is_empty())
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

pub(super) fn crates(
    cargo: &Path,
    workspace: &Path,
    online: bool,
    built: &Built,
    files: impl Iterator<Item = PathBuf>,
) -> Option<Vec<String>> {
    let output = super::cargo(cargo, online)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace)
        .output()
        .ok()?;
    let metadata: Metadata = serde_json::from_slice(&output.stdout).ok()?;
    let real = |path: &Path| dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let base = real(workspace);
    let packages: BTreeMap<PathBuf, &Package> = metadata
        .packages
        .iter()
        .map(|package| {
            let dir = package.manifest_path.parent().unwrap_or(&base);
            (real(dir), package)
        })
        .collect();
    let folders: BTreeSet<PathBuf> = files
        .filter_map(|file| file.parent().map(Path::to_path_buf))
        .collect();
    let asked: BTreeSet<&Path> = folders
        .iter()
        .map(|folder| real(folder))
        .filter_map(|folder| {
            let above = folder.ancestors().find(|dir| packages.contains_key(*dir))?;
            packages.get_key_value(above).map(|(dir, _)| dir.as_path())
        })
        .collect();
    let mut names: Vec<String> = packages
        .iter()
        .filter(|(dir, _)| asked.is_empty() || asked.contains(dir.as_path()))
        .filter(|(_, package)| !built.covers(package))
        .map(|(dir, package)| match dir.strip_prefix(&base) {
            Ok(rel) if !rel.as_os_str().is_empty() && !rel.ends_with(&package.name) => {
                let rel = rel.to_string_lossy().replace('\\', "/");
                format!("{} ({rel})", package.name)
            }
            _ => package.name.clone(),
        })
        .collect();
    names.sort_unstable();
    Some(names)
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
