use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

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
    go_files: Vec<String>,
    cgo_files: Vec<String>,
    test_go_files: Vec<String>,
    x_test_go_files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Problem {
    pub(super) err: String,
}

impl Package {
    fn plain_name(&self) -> &str {
        plain(&self.import_path)
    }

    fn is_test_variant(&self) -> bool {
        self.import_path.contains(" [") || is_test_program(&self.import_path)
    }

    fn sources(&self) -> impl Iterator<Item = PathBuf> {
        self.go_files
            .iter()
            .chain(&self.cgo_files)
            .map(|name| self.dir.join(name))
    }

    fn tests(&self) -> impl Iterator<Item = PathBuf> {
        self.test_go_files
            .iter()
            .chain(&self.x_test_go_files)
            .map(|name| self.dir.join(name))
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
pub(super) const NOT_REACHED: &str = "not reached, because a package it imports does not compile";

fn is_test_program(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, end)| end == "test")
}

fn head(name: &str) -> &str {
    name.split_once(" [").map_or(name, |(head, _)| head)
}

fn plain(name: &str) -> &str {
    name.split_once(" [").map_or(name, |(_, tested)| {
        tested.trim_end_matches(']').trim_end_matches(".test")
    })
}

#[derive(Default)]
pub(super) struct Packages(Vec<Package>);

#[derive(Default)]
pub(super) struct WithoutTests<'a> {
    pub(super) names: Vec<&'a str>,
    pub(super) tests: Left,
}

pub(super) type Left = HashMap<PathBuf, &'static str>;

impl Packages {
    pub(super) fn of(module: &Module<'_>) -> Self {
        let output = module.list(
            &[],
            &["-test"],
            "ImportPath,Dir,Deps,Incomplete,Error,DepsErrors,GoFiles,CgoFiles,TestGoFiles,XTestGoFiles,EmbedFiles,TestEmbedFiles,XTestEmbedFiles",
            &["./..."],
        );
        output.map_or_else(|_| Self::default(), |output| Self::read(&output.stdout))
    }

    fn read(json: &[u8]) -> Self {
        Self(
            serde_json::Deserializer::from_slice(json)
                .into_iter::<Package>()
                .map_while(Result::ok)
                .filter(|package| {
                    let is_named =
                        package.is_unloadable() || !is_test_program(&package.import_path);
                    is_named && !package.dir.as_os_str().is_empty()
                })
                .collect(),
        )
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

    pub(super) fn that_lack_embeds(&self) -> BTreeSet<&Path> {
        let lacks_an_embed = |package: &&Package| {
            let error = package.error.as_ref();
            error.and_then(|error| Missing::of(&error.err)) == Some(Missing::Embedded)
        };
        let lacking = self.0.iter().filter(lacks_an_embed);
        lacking.map(|package| &*package.dir).collect()
    }

    pub(super) fn with_unloadable_tests(&self) -> WithoutTests<'_> {
        let unloadable: HashMap<&Path, &Package> = self
            .0
            .iter()
            .filter(|package| package.is_unloadable() && package.is_test_variant())
            .map(|package| (&*package.dir, package))
            .collect();
        let mut without = WithoutTests::default();
        for package in &self.0 {
            let has_code = !package.go_files.is_empty() || !package.cgo_files.is_empty();
            if package.is_unloadable() || package.is_test_variant() || !has_code {
                continue;
            }
            if let Some(tested) = unloadable.get(&*package.dir) {
                without.names.push(&package.import_path);
                let why = tested.why_unloadable();
                without
                    .tests
                    .extend(package.tests().map(|test| (test, why)));
            }
        }
        without
    }

    pub(super) fn folder(&self, name: &str) -> Option<&Path> {
        self.0
            .iter()
            .find(|package| package.import_path == name)
            .map(|package| &*package.dir)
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

    pub(super) fn not_compiled<'a>(&'a self, broken: &'a BTreeMap<String, Broken>) -> Vec<&'a str> {
        let mut names: Vec<&str> = broken
            .iter()
            .filter(|(_, broken)| broken.why == super::vet_output::NOT_COMPILED)
            .map(|(name, _)| {
                self.0
                    .iter()
                    .find(|package| head(name) == head(&package.import_path))
                    .map_or_else(|| head(name), Package::plain_name)
            })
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
                .find(|(name, _)| head(name) == head(&package.import_path))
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
                for file in package.sources() {
                    _ = left.entry(file).or_insert(why);
                }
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
    use super::super::vet_output::{Broken, NOT_COMPILED};
    use super::{NOT_REACHED, Packages, Path, PathBuf};
    use std::collections::BTreeMap;

    #[test]
    fn a_package_counts_as_reached_unless_it_or_an_import_is_broken() {
        let packages = Packages::read(
            br#"{"ImportPath":"m/x","Dir":"/m/x","GoFiles":["a.go"]}
{"ImportPath":"m/x_test [m/x.test]","Dir":"/m/x","GoFiles":["a_test.go"]}
{"ImportPath":"m/y","Dir":"/m/y","GoFiles":["a.go"],"Deps":["fmt","m/x"]}
{"ImportPath":"m/z","Dir":"/m/z","GoFiles":["a.go"],"Deps":["fmt"]}
{"ImportPath":"m/z [m/z.test]","Dir":"/m/z","GoFiles":["a.go"],"Deps":["fmt","m/t"]}
{"ImportPath":"m/z.test","Dir":"/m/z"}
{"ImportPath":"m/t","Dir":"/m/t","Error":{"Err":"pattern a.txt: no matching files found"}}
"#,
        );
        let broken = |name: &str, spreads| {
            BTreeMap::from([(
                name.to_owned(),
                Broken {
                    why: NOT_COMPILED,
                    spreads,
                },
            )])
        };
        let left = packages.behind(&broken("m/x", true));
        assert_eq!(left.len(), 2);
        assert_eq!(left[Path::new("/m/x/a.go")], NOT_COMPILED);
        assert_eq!(left[Path::new("/m/y/a.go")], NOT_REACHED);
        assert_eq!(packages.behind(&broken("m/x", false)).len(), 1);
        let left = packages.behind(&broken("m/x_test", false));
        let files: Vec<&PathBuf> = left.keys().collect();
        assert_eq!(files, [Path::new("/m/x/a_test.go")]);
        assert_eq!(packages.loadable(), ["m/x", "m/y", "m/z"]);
        assert_eq!(
            packages.unloadable()[Path::new("/m/t")],
            "waiting for the files that go:embed names"
        );
    }
}
