use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Package {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) manifest_path: PathBuf,
    pub(crate) targets: Vec<Target>,
    pub(crate) dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
pub(crate) struct Dependency {
    pub(crate) name: String,
}

#[derive(Deserialize)]
pub(crate) struct Target {
    name: String,
    kind: Vec<String>,
    pub(crate) src_path: PathBuf,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    pub(crate) required_features: Vec<String>,
}

impl Target {
    fn is(&self, kind: &str) -> bool {
        self.kind.iter().any(|own| own == kind)
    }

    fn only_tests(&self) -> bool {
        self.is("test") || self.is("bench")
    }

    fn comes_first(&self) -> bool {
        self.is("custom-build")
            || !["bin", "example", "test", "bench"]
                .iter()
                .any(|kind| self.is(kind))
    }

    fn description(&self) -> String {
        if self.is("custom-build") {
            return "build script".to_owned();
        }
        ["bin", "example", "test", "bench"]
            .iter()
            .find(|kind| self.is(kind))
            .map_or_else(
                || "lib".to_owned(),
                |kind| format!("{kind} \"{}\"", self.name),
            )
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Unit<'a> {
    pub(crate) package: &'a Package,
    pub(crate) target: &'a Target,
    pub(crate) test: bool,
}

pub(crate) type UnitKey = (String, PathBuf, bool);

impl Unit<'_> {
    pub(crate) fn key(&self) -> UnitKey {
        (
            self.package.id.clone(),
            self.target.src_path.clone(),
            self.test,
        )
    }

    pub(crate) fn failure(&self) -> String {
        let suffix = if self.test && !self.target.only_tests() {
            " test"
        } else {
            ""
        };
        format!(
            "could not compile `{}` ({}{suffix})",
            self.package.name,
            self.target.description()
        )
    }

    pub(crate) fn waits_for(&self, target: &Target) -> bool {
        target.comes_first()
            && self
                .package
                .targets
                .iter()
                .any(|own| std::ptr::eq(own, target))
    }
}

pub(crate) fn units(package: &Package) -> impl Iterator<Item = Unit<'_>> {
    package.targets.iter().flat_map(move |target| {
        let modes: &[bool] = if target.only_tests() {
            &[true]
        } else if target.test {
            &[false, true]
        } else {
            &[false]
        };
        modes.iter().map(move |test| Unit {
            package,
            target,
            test: *test,
        })
    })
}

pub(crate) fn failed_units(stderr: &str) -> BTreeSet<String> {
    stderr
        .lines()
        .filter_map(|line| line.strip_prefix("error: ")?.split_once(')'))
        .filter(|(failure, _)| failure.starts_with("could not compile `"))
        .map(|(failure, _)| format!("{failure})"))
        .collect()
}

#[derive(Default, Clone, Copy)]
struct Checked {
    plain: bool,
    test: bool,
}

#[derive(Default)]
pub(crate) struct Coverage(BTreeMap<PathBuf, Checked>);

impl Coverage {
    pub(crate) fn add(&mut self, file: PathBuf, test: bool) {
        let checked = self.0.entry(file).or_default();
        if test {
            checked.test = true;
        } else {
            checked.plain = true;
        }
    }

    pub(crate) fn has(&self, file: &Path) -> bool {
        self.0.contains_key(file)
    }

    pub(crate) fn covers(&self, file: &Path, test: bool) -> bool {
        let Some(checked) = self.0.get(file) else {
            return false;
        };
        let same = if test { checked.test } else { checked.plain };
        same || !mentions_tests(file)
    }
}

fn mentions_tests(file: &Path) -> bool {
    std::fs::read(file).map_or(true, |text| memchr::memmem::find(&text, b"test").is_some())
}

pub(crate) fn sources(artifact: &Path) -> Vec<PathBuf> {
    let Some(stem) = artifact.file_stem().and_then(|stem| stem.to_str()) else {
        return Vec::new();
    };
    [Some(stem), stem.strip_prefix("lib")]
        .into_iter()
        .flatten()
        .find_map(|stem| {
            let listed = artifact.with_file_name(format!("{stem}.d"));
            std::fs::read_to_string(listed).ok()
        })
        .map(|text| listed_sources(&text))
        .unwrap_or_default()
}

fn listed_sources(text: &str) -> Vec<PathBuf> {
    let Some((_, listed)) = text.lines().next().and_then(|line| line.split_once(": ")) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    let mut file = String::new();
    for part in listed.split(' ') {
        if let Some(start) = part.strip_suffix('\\') {
            file.push_str(start);
            file.push(' ');
        } else {
            file.push_str(part);
            files.push(PathBuf::from(std::mem::take(&mut file)));
        }
    }
    files
}

pub(crate) fn holders<'a>(
    file: &Path,
    targets: impl Iterator<Item = &'a Target>,
) -> Vec<&'a Target> {
    let targets: Vec<&Target> = targets.collect();
    let roots: Vec<&Target> = targets
        .iter()
        .filter(|target| target.src_path == file)
        .copied()
        .collect();
    if !roots.is_empty() {
        return roots;
    }
    let depth = |target: &Target| {
        let dir = target.src_path.parent()?;
        (!target.is("custom-build") && file.starts_with(dir)).then(|| dir.components().count())
    };
    let nearest = targets.iter().filter_map(|target| depth(target)).max();
    targets
        .into_iter()
        .filter(|target| nearest.is_none() || depth(target) == nearest)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{failed_units, listed_sources};

    #[test]
    fn the_units_cargo_could_not_compile_are_read_from_its_errors() {
        let stderr = "error: could not compile `app` (lib) due to 1 previous error; 1 warning emitted\nwarning: build failed, waiting for other jobs to finish...\nerror: could not compile `app` (bin \"tool\" test) due to 2 previous errors\nerror: could not compile `other` (build script)\n\nCaused by:\n  no\nerror: something (else)\n";
        assert_eq!(
            failed_units(stderr),
            [
                "could not compile `app` (bin \"tool\" test)".to_owned(),
                "could not compile `app` (lib)".to_owned(),
                "could not compile `other` (build script)".to_owned(),
            ]
            .into()
        );
    }

    #[test]
    fn a_source_with_spaces_is_one_file_of_the_dependency_list() {
        assert_eq!(
            listed_sources(
                "/a/target/app\\ one.d: src/lib.rs src/my\\ big\\ file.rs C:\\x\\y.rs Cargo.toml\n\n/a/other: z.rs\n"
            ),
            [
                "src/lib.rs",
                "src/my big file.rs",
                "C:\\x\\y.rs",
                "Cargo.toml"
            ]
            .map(PathBuf::from)
        );
        assert_eq!(listed_sources(""), Vec::<PathBuf>::new());
    }
}
