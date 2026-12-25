use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::Deserialize;

use super::module::Module;
use super::vet_output::{Broken, Missing};

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Package {
    import_path: String,
    dir: PathBuf,
    deps: Vec<String>,
    incomplete: bool,
    error: Option<Problem>,
    deps_errors: Vec<Problem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Problem {
    err: String,
}

impl Package {
    fn plain_name(&self) -> &str {
        plain(&self.import_path)
    }

    const fn is_unloadable(&self) -> bool {
        self.incomplete || self.error.is_some()
    }

    fn why_unloadable(&self) -> &'static str {
        self.error
            .iter()
            .chain(&self.deps_errors)
            .find_map(|problem| Missing::of(&problem.err))
            .map_or(NOT_LOADED, Missing::reason)
    }
}

pub(super) const NOT_LOADED: &str = "in a package that go could not load";
const NOT_REACHED: &str = "not reached, because a package it imports does not compile";

fn is_test_program(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, end)| end == "test")
}

fn plain(name: &str) -> &str {
    name.split_once(" [").map_or(name, |(_, tested)| {
        tested.trim_end_matches(']').trim_end_matches(".test")
    })
}

#[derive(Default)]
pub(super) struct Packages(Vec<Package>);

pub(super) type Left = HashMap<PathBuf, &'static str>;

impl Packages {
    pub(super) fn of(module: &Module<'_>) -> Self {
        let output = module.run(&[
            "list",
            "-e",
            "-test",
            "-json=ImportPath,Dir,Deps,Incomplete,Error,DepsErrors,EmbedFiles,TestEmbedFiles,XTestEmbedFiles",
            "./...",
        ]);
        output.map_or_else(|_| Self::default(), |output| Self::read(&output.stdout))
    }

    fn read(json: &[u8]) -> Self {
        let (programs, mut packages): (Vec<Package>, Vec<Package>) =
            serde_json::Deserializer::from_slice(json)
                .into_iter::<Package>()
                .map_while(Result::ok)
                .partition(|package| is_test_program(&package.import_path));
        packages.retain(|package| !package.dir.as_os_str().is_empty());
        for program in programs {
            let tested = program.import_path.trim_end_matches(".test");
            let package = packages
                .iter_mut()
                .find(|package| package.import_path == tested);
            if let Some(package) = package
                && package.error.is_none()
            {
                package.error = program.error;
            }
        }
        Self(packages)
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn unloadable(&self) -> Left {
        self.0
            .iter()
            .filter(|package| package.is_unloadable())
            .map(|package| (package.dir.clone(), package.why_unloadable()))
            .collect()
    }

    pub(super) fn loadable(&self) -> Vec<&str> {
        let unloadable = self.unloadable();
        let mut names: Vec<&str> = self
            .0
            .iter()
            .filter(|package| !unloadable.contains_key(&package.dir))
            .map(Package::plain_name)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    pub(super) fn behind(&self, broken: &BTreeMap<String, Broken>) -> Left {
        let mut left = Left::new();
        for package in &self.0 {
            let own = broken
                .iter()
                .find(|(name, _)| plain(name) == package.plain_name())
                .map(|(_, broken)| broken.why);
            let imported = || {
                package
                    .deps
                    .iter()
                    .filter_map(|name| broken.get(name))
                    .find(|broken| broken.spreads)
                    .map(|broken| {
                        if broken.why == super::vet_output::NOT_COMPILED {
                            NOT_REACHED
                        } else {
                            broken.why
                        }
                    })
            };
            if let Some(why) = own.or_else(imported) {
                _ = left.entry(package.dir.clone()).or_insert(why);
            }
        }
        left
    }

    pub(super) fn named(&self, names: &[&str], why: &'static str) -> Left {
        self.0
            .iter()
            .filter(|package| names.contains(&package.plain_name()))
            .map(|package| (package.dir.clone(), why))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::super::vet_output::{Broken, NOT_COMPILED};
    use super::{NOT_LOADED, NOT_REACHED, Packages};

    #[test]
    fn a_package_counts_as_reached_unless_it_or_an_import_is_broken() {
        let packages = Packages::read(
            br#"{"ImportPath":"m/x","Dir":"/m/x"}
{"ImportPath":"m/y","Dir":"/m/y","Deps":["fmt","m/x"]}
{"ImportPath":"m/z","Dir":"/m/z","Deps":["fmt"]}
{"ImportPath":"m/z [m/z.test]","Dir":"/m/z","Deps":["fmt","m/t"]}
{"ImportPath":"m/z.test","Dir":"/m/z"}
{"ImportPath":"m/t","Dir":"/m/t","Error":{"Err":"pattern a.txt: no matching files found"}}
"#,
        );
        let broken = |spreads| {
            BTreeMap::from([(
                "m/x".to_owned(),
                Broken {
                    why: NOT_COMPILED,
                    spreads,
                },
            )])
        };
        let left = packages.behind(&broken(true));
        assert_eq!(left.len(), 2);
        assert_eq!(left[Path::new("/m/x")], NOT_COMPILED);
        assert_eq!(left[Path::new("/m/y")], NOT_REACHED);
        assert_eq!(packages.behind(&broken(false)).len(), 1);
        assert_eq!(packages.loadable(), ["m/x", "m/y", "m/z"]);
        assert_eq!(
            packages.unloadable()[Path::new("/m/t")],
            "waiting for the files that go:embed names"
        );
    }

    #[test]
    fn a_package_whose_test_file_does_not_parse_counts_as_not_loaded() {
        let packages = Packages::read(
            br#"{"ImportPath":"m/s","Dir":"/m/s"}
{"ImportPath":"m/s.test","Incomplete":true,"Error":{"Err":"expected ')', found '{'"}}
{"ImportPath":"m/s [m/s.test]","Dir":"/m/s"}
{"ImportPath":"m/k","Dir":"/m/k"}
{"ImportPath":"m/k.test","Dir":"/m/k"}
"#,
        );
        assert_eq!(packages.loadable(), ["m/k"]);
        assert_eq!(packages.unloadable()[Path::new("/m/s")], NOT_LOADED);
    }
}
