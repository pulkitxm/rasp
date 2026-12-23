use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Error, Result};
use serde::Deserialize;

use super::{Module, Vetted, is_test, package_dirs, vet_with, vet_without_go};

const ARGUMENTS: usize = 24_000;
const FIELDS: &str = "-json=ImportPath,Dir,Error,Incomplete,ForTest,GoFiles,CgoFiles,TestGoFiles,XTestGoFiles,EmbedFiles";

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Package {
    import_path: String,
    dir: PathBuf,
    error: Option<serde::de::IgnoredAny>,
    incomplete: bool,
    for_test: String,
    go_files: Vec<String>,
    cgo_files: Vec<String>,
    test_go_files: Vec<String>,
    x_test_go_files: Vec<String>,
}

#[derive(Default)]
struct Loaded {
    code: bool,
    broken_tests: bool,
    tests: Vec<PathBuf>,
}

#[derive(Default)]
struct Split {
    typed: Vec<String>,
    hidden: Vec<PathBuf>,
    without_types: BTreeSet<PathBuf>,
    without_test_types: BTreeSet<PathBuf>,
}

fn loaded(module: &Module<'_>) -> BTreeMap<PathBuf, Loaded> {
    let mut dirs: BTreeMap<PathBuf, Loaded> = BTreeMap::new();
    let Ok(output) = module.output(&["list", "-e", "-test", FIELDS, "./..."]) else {
        return dirs;
    };
    let packages = serde_json::Deserializer::from_slice(&output.stdout).into_iter::<Package>();
    for package in packages.map_while(Result::ok) {
        let Ok(dir) = dunce::canonicalize(&package.dir) else {
            continue;
        };
        let broken = package.incomplete || package.error.is_some();
        let entry = dirs.entry(dir).or_default();
        if !package.for_test.is_empty() || package.import_path.ends_with(".test") {
            entry.broken_tests |= broken;
            continue;
        }
        let empty = package.go_files.is_empty() && package.cgo_files.is_empty();
        entry.code = !broken && !empty;
        entry.tests = package
            .test_go_files
            .iter()
            .chain(&package.x_test_go_files)
            .map(|name| package.dir.join(name))
            .collect();
    }
    dirs
}

fn split(module: &Path, dirs: &BTreeSet<&Path>, loaded: &BTreeMap<PathBuf, Loaded>) -> Split {
    let mut split = Split::default();
    let base = dunce::canonicalize(module).unwrap_or_else(|_| module.to_path_buf());
    for (dir, package) in loaded {
        let Ok(rel) = dir.strip_prefix(&base) else {
            continue;
        };
        if package.code {
            split.typed.push(format!(
                "./{}",
                rel.to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/")
            ));
            if package.broken_tests {
                split.hidden.extend(package.tests.iter().cloned());
            }
        }
    }
    for dir in dirs {
        let known = dir
            .strip_prefix(module)
            .ok()
            .and_then(|rel| loaded.get(&base.join(rel)));
        match known {
            Some(package) if package.code && package.broken_tests => {
                _ = split.without_test_types.insert(dir.to_path_buf());
            }
            Some(package) if package.code => {}
            None if !loaded.is_empty() && is_importable(dir.strip_prefix(module)) => {}
            _ => _ = split.without_types.insert(dir.to_path_buf()),
        }
    }
    split
}

fn is_importable(rel: Result<&Path, std::path::StripPrefixError>) -> bool {
    rel.is_ok_and(|rel| {
        rel.components().all(|part| {
            part.as_os_str()
                .to_string_lossy()
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._~+".contains(c))
        })
    })
}

fn chunks(typed: &[String]) -> Vec<Vec<&str>> {
    let mut chunks: Vec<Vec<&str>> = Vec::new();
    let mut length = ARGUMENTS;
    for package in typed {
        length += package.len() + 1;
        if length > ARGUMENTS {
            chunks.push(Vec::new());
            length = package.len();
        }
        if let Some(chunk) = chunks.last_mut() {
            chunk.push(package);
        }
    }
    chunks
}

fn vet_typed(module: &Module<'_>, split: &Split) -> Result<Vetted> {
    let overlay = tempfile::NamedTempFile::new()?;
    let hidden: BTreeMap<&Path, &str> = split
        .hidden
        .iter()
        .map(|path| (path.as_path(), ""))
        .collect();
    serde_json::to_writer(&overlay, &serde_json::json!({ "Replace": hidden }))?;
    let overlay = overlay.path().to_string_lossy();
    let mut vetted = Vetted::default();
    for chunk in chunks(&split.typed) {
        let mut args: Vec<&str> = Vec::with_capacity(chunk.len() + 2);
        if !split.hidden.is_empty() {
            args.extend(["-overlay", &overlay]);
        }
        args.extend(chunk);
        let part = vet_with(module, &args)?;
        vetted.found.extend(part.found);
        vetted.broken = vetted.broken.or(part.broken);
    }
    Ok(vetted)
}

fn covering(
    root: &Path,
    module: &Path,
    chosen: &BTreeSet<PathBuf>,
    all: &BTreeSet<&Path>,
) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut covered: Option<PathBuf> = None;
    for dir in chosen {
        if covered.as_ref().is_some_and(|above| dir.starts_with(above)) {
            continue;
        }
        let whole = |above: &Path| {
            all.iter()
                .filter(|dir| dir.starts_with(above))
                .all(|dir| chosen.contains(*dir))
        };
        let folder = dir
            .ancestors()
            .take_while(|above| above.starts_with(module) && whole(above))
            .last()
            .filter(|above| {
                all.iter()
                    .any(|other| other != dir && other.starts_with(above))
            });
        let name = crate::engine::relative(root, folder.unwrap_or(dir));
        let name = if name.is_empty() { "." } else { &name };
        names.push(match folder {
            Some(folder) => {
                covered = Some(folder.to_path_buf());
                format!("{name}/...")
            }
            None => name.to_owned(),
        });
    }
    names
}

fn named(root: &Path, module: &Path, split: &Split, all: &BTreeSet<&Path>) -> String {
    let code = covering(root, module, &split.without_types, all);
    let tests = covering(root, module, &split.without_test_types, all)
        .into_iter()
        .map(|name| format!("{name} (tests)"));
    code.into_iter().chain(tests).collect::<Vec<_>>().join(", ")
}

pub(super) fn vet(target: &Module<'_>, files: &[PathBuf], error: &Error) -> Vetted {
    let Module {
        root, dir: module, ..
    } = *target;
    let all: BTreeSet<&Path> = package_dirs(files)
        .into_iter()
        .filter(|(home, _)| *home == module)
        .map(|(_, dir)| dir)
        .collect();
    let mut packages = split(module, &all, &loaded(target));
    let mut vetted = Vetted::default();
    if !packages.typed.is_empty()
        && !(packages.hidden.is_empty() && packages.without_types.is_empty())
    {
        match vet_typed(target, &packages) {
            Ok(typed) => vetted = typed,
            Err(_) => packages.typed.clear(),
        }
    } else {
        packages.typed.clear();
    }
    if packages.typed.is_empty() {
        packages.without_types = all.iter().map(|dir| dir.to_path_buf()).collect();
        packages.without_test_types.clear();
    }
    vetted.found.extend(vet_without_go(
        root,
        packages.without_types.iter().map(PathBuf::as_path),
    ));
    vetted.found.extend(
        vet_without_go(
            root,
            packages.without_test_types.iter().map(PathBuf::as_path),
        )
        .into_iter()
        .filter(|found| is_test(&found.path)),
    );
    let names = named(root, module, &packages, &all);
    vetted.broken = Some(Error::msg(if names.is_empty() {
        format!("{error:#}")
    } else {
        format!("{error:#}; only checked without types: {names}")
    }));
    vetted
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::{ARGUMENTS, chunks, covering};

    fn names(chosen: &[&str], all: &[&str]) -> Vec<String> {
        let root = Path::new("/repo");
        let at = |dir: &&str| root.join(dir);
        let all: BTreeSet<PathBuf> = all.iter().map(at).collect();
        covering(
            root,
            &root.join("mod"),
            &chosen.iter().map(at).collect(),
            &all.iter().map(PathBuf::as_path).collect(),
        )
    }

    #[test]
    fn packages_are_named_by_the_highest_folder_that_holds_no_other() {
        let all = ["mod", "mod/a", "mod/a/b", "mod/a/c", "mod/d", "mod/de"];
        assert_eq!(names(&all, &all), ["mod/..."]);
        assert_eq!(
            names(&["mod", "mod/a/b", "mod/a/c", "mod/d"], &all),
            ["mod", "mod/a/b", "mod/a/c", "mod/d"]
        );
        assert_eq!(
            names(&["mod/a", "mod/a/b", "mod/a/c", "mod/de"], &all),
            ["mod/a/...", "mod/de"]
        );
        assert_eq!(names(&["mod/x/y"], &["mod", "mod/x/y"]), ["mod/x/y"]);
    }

    #[test]
    fn packages_are_split_before_a_command_line_gets_too_long() {
        assert!(chunks(&[]).is_empty());
        let packages: Vec<String> = (0..3000).map(|n| format!("./internal/part{n}")).collect();
        let split = chunks(&packages);
        assert!(split.len() > 1);
        assert_eq!(split.concat(), packages);
        for chunk in split {
            assert!(chunk.iter().map(|name| name.len() + 1).sum::<usize>() <= ARGUMENTS + 32);
        }
    }
}
