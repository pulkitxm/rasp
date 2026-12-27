use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Pubspec {
    name: String,
    dependencies: Option<serde_yaml_ng::Mapping>,
    dev_dependencies: Option<serde_yaml_ng::Mapping>,
    dependency_overrides: Option<serde_yaml_ng::Mapping>,
}

impl Pubspec {
    fn of(package: &Path) -> Option<Self> {
        let text = rasp_write::own_text(&package.join("pubspec.yaml"))?;
        serde_yaml_ng::from_str(&text).ok()
    }

    fn uses(&self, names: &BTreeSet<String>) -> bool {
        [
            &self.dependencies,
            &self.dev_dependencies,
            &self.dependency_overrides,
        ]
        .into_iter()
        .flatten()
        .any(|named| names.iter().any(|name| named.contains_key(name.as_str())))
    }
}

pub(super) struct Members(Vec<(PathBuf, Pubspec)>);

impl Members {
    pub(super) fn under(root: &Path) -> Self {
        let mut walk = rasp_grep::ignore::WalkBuilder::new(root);
        let pubspecs = walk
            .require_git(false)
            .own()
            .into_iter()
            .filter(|entry| entry.file_name() == "pubspec.yaml");
        let members = pubspecs.filter_map(|entry| {
            let package = dunce::simplified(entry.path().parent()?).to_path_buf();
            let pubspec = Pubspec::of(&package)?;
            Some((package, pubspec))
        });
        Self(members.collect())
    }

    pub(super) fn that_use<'a>(
        &self,
        packages: impl IntoIterator<Item = &'a PathBuf>,
    ) -> BTreeSet<PathBuf> {
        let packages: BTreeSet<&PathBuf> = packages.into_iter().collect();
        let mut names: BTreeSet<String> = packages
            .iter()
            .filter_map(|package| Some(Pubspec::of(package)?.name))
            .collect();
        let mut users = BTreeSet::new();
        loop {
            let before = users.len();
            for (package, pubspec) in &self.0 {
                if !packages.contains(package)
                    && pubspec.uses(&names)
                    && users.insert(package.clone())
                {
                    _ = names.insert(pubspec.name.clone());
                }
            }
            if users.len() == before {
                return users;
            }
        }
    }
}

#[derive(Deserialize)]
struct Resolved {
    packages: Vec<ResolvedPackage>,
}

#[derive(Deserialize)]
struct ResolvedPackage {
    name: String,
}

fn knows(dir: &Path, package: &str) -> bool {
    rasp_write::own_file(&dir.join(".dart_tool/package_config.json"))
        .and_then(|config| serde_json::from_slice::<Resolved>(&config).ok())
        .is_some_and(|config| config.packages.iter().any(|found| found.name == package))
}

fn knows_itself(package: &Path, pubspec: &Pubspec) -> bool {
    package.ancestors().any(|dir| knows(dir, &pubspec.name))
}

pub(super) fn is_installed(package: &Path) -> Option<bool> {
    Some(knows_itself(package, &Pubspec::of(package)?))
}

pub(super) fn missing(package: &Path) -> Option<&'static str> {
    let text = rasp_write::own_text(&package.join("pubspec.yaml"))?;
    let pubspec: Pubspec = serde_yaml_ng::from_str(&text).unwrap_or_default();
    if knows_itself(package, &pubspec) {
        return None;
    }
    let dependencies: serde_yaml_ng::Mapping = pubspec
        .dependencies
        .into_iter()
        .chain(pubspec.dev_dependencies)
        .flatten()
        .collect();
    if dependencies.contains_key("flutter") {
        return Some("flutter pub get");
    }
    (!dependencies.is_empty()).then_some("dart pub get")
}

pub(super) fn first_of(
    root: &Path,
    paths: impl IntoIterator<Item = impl AsRef<Path>>,
    kind: &str,
) -> String {
    let mut paths = paths.into_iter();
    let first = paths
        .next()
        .map(|path| crate::engine::relative(root, path.as_ref()))
        .filter(|first| !first.is_empty())
        .unwrap_or_else(|| ".".to_owned());
    match paths.count() {
        0 => first,
        1 => format!("{first} and 1 more {kind}"),
        more => format!("{first} and {more} more {kind}s"),
    }
}
