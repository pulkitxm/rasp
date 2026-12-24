use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Error, Result, anyhow};
use serde::Deserialize;

use super::{
    COMPILE, Found, Module, Vetted, is_ours, is_test, package_dirs, vet_with, vet_without_go,
};

const ARGUMENTS: usize = 24_000;
const FIELDS: &str = "-json=ImportPath,Dir,Error,Incomplete,ForTest,Deps,GoFiles,CgoFiles,TestGoFiles,XTestGoFiles,EmbedFiles";

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Package {
    import_path: String,
    dir: PathBuf,
    error: Option<serde::de::IgnoredAny>,
    incomplete: bool,
    for_test: String,
    deps: Vec<String>,
    go_files: Vec<String>,
    cgo_files: Vec<String>,
    test_go_files: Vec<String>,
    x_test_go_files: Vec<String>,
}

impl Package {
    const fn is_broken(&self) -> bool {
        self.incomplete || self.error.is_some()
    }

    fn is_rebuilt_for_others(&self) -> bool {
        let own = self.import_path.split(' ').next().unwrap_or_default();
        let own = own.strip_suffix(".test").unwrap_or(own);
        let of = &*self.for_test;
        !of.is_empty() && own != of && own.strip_suffix("_test") != Some(of)
    }
}

#[derive(Default)]
struct Loaded {
    broken: bool,
    code: bool,
    broken_tests: bool,
    tests: Vec<PathBuf>,
}

impl Loaded {
    const fn is_whole(&self) -> bool {
        !self.broken && !self.broken_tests
    }

    const fn is_typed(&self) -> bool {
        !self.broken && (self.code || (!self.broken_tests && !self.tests.is_empty()))
    }
}

#[derive(Default)]
struct Split {
    typed: Vec<String>,
    hidden: Vec<PathBuf>,
    without_types: BTreeSet<PathBuf>,
    without_test_types: BTreeSet<PathBuf>,
}

fn is_test_binary(import_path: &str) -> bool {
    import_path.strip_suffix(".test").is_some()
}

fn list(module: &Module<'_>, how: &[&str]) -> Vec<Package> {
    let Ok(output) = module.output(&[&["list", "-e", FIELDS], how, &["./..."]].concat()) else {
        return Vec::new();
    };
    serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter::<Package>()
        .map_while(Result::ok)
        .collect()
}

fn unbuilt(module: &Module<'_>, overlay: &[&str]) -> BTreeSet<PathBuf> {
    let packages = list(module, &[&["-export", "-deps", "-test"], overlay].concat());
    let broken: BTreeSet<&str> = packages
        .iter()
        .filter(|package| package.is_broken())
        .map(|package| &*package.import_path)
        .collect();
    packages
        .iter()
        .filter(|package| {
            broken.contains(&*package.import_path)
                || package.deps.iter().any(|dep| broken.contains(&**dep))
        })
        .filter(|package| !package.is_rebuilt_for_others())
        .filter_map(|package| dunce::canonicalize(&package.dir).ok())
        .collect()
}

fn loaded(module: &Module<'_>) -> BTreeMap<PathBuf, Loaded> {
    let base = dunce::canonicalize(module.dir).unwrap_or_else(|_| module.dir.to_path_buf());
    let mut dirs: BTreeMap<PathBuf, Loaded> = BTreeMap::new();
    let packages = list(module, &["-test"]);
    let refused: Vec<&str> = packages
        .iter()
        .filter(|package| package.dir.as_os_str().is_empty())
        .map(|package| &*package.import_path)
        .collect();
    for path in refused {
        let mut rel = path;
        while let Some((_, below)) = rel.split_once('/') {
            rel = below;
            if base.join(rel).is_dir() {
                dirs.entry(base.join(rel)).or_default().broken = true;
                break;
            }
        }
    }
    for package in &packages {
        let Ok(dir) = dunce::canonicalize(&package.dir) else {
            continue;
        };
        let broken = package.is_broken();
        let entry = dirs.entry(dir).or_default();
        if !package.for_test.is_empty() || is_test_binary(&package.import_path) {
            entry.broken_tests |= broken;
            continue;
        }
        entry.broken = broken;
        entry.code = !package.go_files.is_empty() || !package.cgo_files.is_empty();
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
    let wanted: BTreeSet<PathBuf> = dirs
        .iter()
        .filter_map(|dir| Some(base.join(dir.strip_prefix(module).ok()?)))
        .collect();
    for (dir, package) in loaded {
        let Ok(rel) = dir.strip_prefix(&base) else {
            continue;
        };
        if package.is_typed() && wanted.contains(dir) {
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
            Some(package) if package.is_typed() && package.broken_tests => {
                _ = split.without_test_types.insert(dir.to_path_buf());
            }
            Some(package) if package.is_typed() => {}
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

struct Overlay(Option<(tempfile::NamedTempFile, String)>);

impl Overlay {
    fn hiding(files: &[PathBuf]) -> Result<Self> {
        if files.is_empty() {
            return Ok(Self(None));
        }
        let file = tempfile::NamedTempFile::new()?;
        let replaced: BTreeMap<&Path, &str> =
            files.iter().map(|path| (path.as_path(), "")).collect();
        serde_json::to_writer(&file, &serde_json::json!({ "Replace": replaced }))?;
        let path = file.path().to_string_lossy().into_owned();
        Ok(Self(Some((file, path))))
    }

    fn arguments(&self) -> Vec<&str> {
        self.0
            .iter()
            .flat_map(|(_, path)| ["-overlay", path])
            .collect()
    }
}

fn vet_typed(module: &Module<'_>, overlay: &[&str], typed: &mut Vec<String>) -> Vetted {
    let mut vetted = Vetted::default();
    let mut left = Vec::new();
    for chunk in chunks(typed) {
        let part = vet_with(module, &[overlay, &chunk].concat()).unwrap_or_else(|error| {
            left.extend(chunk.into_iter().map(str::to_owned));
            Vetted {
                found: Vec::new(),
                broken: Some(error),
            }
        });
        vetted.found.extend(part.found);
        vetted.broken = vetted.broken.or(part.broken);
    }
    *typed = left;
    vetted
}

fn above<'a>(module: &'a Path, dir: &'a Path) -> impl Iterator<Item = &'a Path> {
    dir.ancestors()
        .take_while(move |above| above.starts_with(module))
}

fn below<'a>(module: &'a Path, dirs: impl Iterator<Item = &'a Path>) -> BTreeMap<&'a Path, usize> {
    let mut counts = BTreeMap::new();
    for folder in dirs.flat_map(|dir| above(module, dir)) {
        *counts.entry(folder).or_default() += 1;
    }
    counts
}

pub(super) fn covering(
    root: &Path,
    module: &Path,
    chosen: &BTreeSet<PathBuf>,
    all: &BTreeSet<&Path>,
) -> Vec<String> {
    let every = below(module, all.iter().copied());
    let picked = below(module, chosen.iter().map(PathBuf::as_path));
    let mut names: Vec<String> = Vec::new();
    let mut covered: Option<&Path> = None;
    for dir in chosen {
        if covered.is_some_and(|above| dir.starts_with(above)) {
            continue;
        }
        let folder = above(module, dir)
            .take_while(|above| picked.get(above) == every.get(above))
            .last()
            .filter(|above| every.get(above).is_some_and(|count| *count > 1));
        let name = crate::engine::relative(root, folder.unwrap_or(dir));
        let name = if name.is_empty() { "." } else { &name };
        let dots = if folder.is_some() { "/..." } else { "" };
        names.push(format!("{name}{dots}"));
        covered = folder.or(covered);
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
    let base = dunce::canonicalize(module).unwrap_or_else(|_| module.to_path_buf());
    let mut loaded = loaded(target);
    let mut packages = split(module, &all, &loaded);
    let mut vetted = Vetted::default();
    if loaded.values().all(Loaded::is_whole) && packages.without_types.is_empty() {
        packages.typed.clear();
        packages.without_types = all.iter().map(|dir| dir.to_path_buf()).collect();
    } else if !packages.typed.is_empty() {
        let mut left = std::mem::take(&mut packages.typed);
        let overlay = Overlay::hiding(&packages.hidden);
        let arguments = overlay.as_ref().map_or_default(Overlay::arguments);
        if let Err(error) = &overlay {
            vetted.broken = Some(anyhow!("cannot write a temporary file: {error:#}"));
        } else {
            vetted = vet_typed(target, &arguments, &mut left);
        }
        if !vetted.is_whole() {
            let mut unbuilt = unbuilt(target, &arguments);
            left.retain(|name| !unbuilt.contains(&base.join(name)));
            if overlay.is_ok() && !left.is_empty() && !unbuilt.is_empty() {
                let again = vet_typed(target, &arguments, &mut left);
                vetted.found.extend(again.found);
            }
            unbuilt.extend(left.iter().map(|name| base.join(name)));
            for (dir, package) in &mut loaded {
                package.broken |= unbuilt.contains(dir);
            }
            packages = split(module, &all, &loaded);
        }
    }
    let code = vet_without_go(
        target.platform(),
        root,
        packages.without_types.iter().map(PathBuf::as_path),
    );
    let tests = vet_without_go(
        target.platform(),
        root,
        packages.without_test_types.iter().map(PathBuf::as_path),
    );
    let known: BTreeSet<_> = vetted.found.iter().map(place).collect();
    let untyped: Vec<Found> = code
        .found
        .into_iter()
        .chain(tests.found.into_iter().filter(|found| is_test(&found.path)))
        .filter(|found| !known.contains(&place(found)))
        .collect();
    vetted.found.extend(untyped);
    let unread: BTreeSet<PathBuf> = code.unread.into_iter().chain(tests.unread).collect();
    for dir in &unread {
        _ = packages.without_types.remove(dir);
        _ = packages.without_test_types.remove(dir);
    }
    let listed: Vec<PathBuf> = loaded
        .keys()
        .filter_map(|dir| Some(module.join(dir.strip_prefix(&base).ok()?)))
        .collect();
    let every = all.iter().copied().chain(listed.iter().map(|dir| &**dir));
    let every = every.collect();
    let names = named(root, module, &packages, &every);
    let unread = covering(root, module, &unread, &every).join(", ");
    let error = format!("{error:#}");
    let mut told = vec![error.clone()];
    if let Some(broken) = vetted.broken.take() {
        let failed = format!("go vet failed in {}: ", module.display());
        let broken = format!("{broken:#}").replacen(&failed, "", 1);
        if !error.contains(&broken) {
            told.push(broken);
        }
    } else if names.is_empty() && unread.is_empty() {
        return vetted;
    }
    for (what, names) in [
        ("only checked without types", names),
        ("not checked", unread),
    ] {
        if !names.is_empty() {
            told.push(format!("{what}: {names}"));
        }
    }
    vetted.broken = Some(Error::msg(told.join("; ")));
    vetted
}

pub(super) fn vet_importers(target: &Module<'_>, files: &[PathBuf], vetted: Vetted) -> Vetted {
    let Module {
        root, dir: module, ..
    } = *target;
    let unbuilt = unbuilt(target, &[]);
    let base = dunce::canonicalize(module).unwrap_or_else(|_| module.to_path_buf());
    let refused: BTreeSet<PathBuf> = vetted
        .found
        .iter()
        .filter(|found| {
            found.rule == COMPILE && is_ours(target, &found.path) && !is_test(&found.path)
        })
        .filter_map(|found| Some(root.join(&found.path).parent()?.to_path_buf()))
        .collect();
    let importers: BTreeSet<PathBuf> = package_dirs(files)
        .into_iter()
        .filter(|(home, dir)| *home == module && !refused.contains(*dir))
        .map(|(_, dir)| dir)
        .filter(|dir| {
            dir.strip_prefix(module)
                .is_ok_and(|rel| unbuilt.contains(&base.join(rel)))
        })
        .map(Path::to_path_buf)
        .collect();
    let asked = package_dirs(files);
    let refused = refused
        .iter()
        .map(PathBuf::as_path)
        .filter(|dir| asked.contains(&(module, *dir)));
    let without_types = importers.iter().map(PathBuf::as_path).chain(refused);
    let untyped = vet_without_go(target.platform(), root, without_types);
    let (unread, importers): (BTreeSet<_>, BTreeSet<_>) = importers
        .iter()
        .partition(|dir| untyped.unread.contains(dir));
    let told: Vec<String> = [
        (
            "only checked without types, because their tests or a package they import do not compile",
            importers,
        ),
        ("not checked", unread),
    ]
    .into_iter()
    .filter(|(_, dirs)| !dirs.is_empty())
    .map(|(what, dirs)| {
        let names = dirs.into_iter().map(|dir| shown(root, dir));
        format!("{what}: {}", names.collect::<Vec<_>>().join(", "))
    })
    .collect();
    let Vetted { mut found, broken } = vetted;
    let outside = found
        .iter()
        .find(|found| found.rule == COMPILE && !is_ours(target, &found.path))
        .map(|found| {
            let Found {
                path,
                line,
                column,
                message,
                ..
            } = found;
            format!("{path}:{line}:{column}: {message}")
        });
    let importing = (!told.is_empty()).then(|| {
        let parts = outside.into_iter().chain(told);
        parts.collect::<Vec<_>>().join("; ")
    });
    let known: BTreeSet<_> = found.iter().map(place).collect();
    let more = untyped.found.into_iter();
    found.extend(more.filter(|found| !known.contains(&place(found))));
    let broken = match (broken, importing) {
        (Some(error), Some(importing)) => Some(Error::msg(format!("{error:#}; {importing}"))),
        (broken, importing) => broken.or_else(|| importing.map(Error::msg)),
    };
    Vetted { found, broken }
}

pub(super) fn shown(root: &Path, dir: &Path) -> String {
    match crate::engine::relative(root, dir) {
        name if name.is_empty() => ".".to_owned(),
        name => name,
    }
}

fn place(found: &Found) -> (String, String, usize, usize) {
    (
        found.rule.clone(),
        found.path.clone(),
        found.line,
        found.column,
    )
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
    fn naming_the_packages_of_a_large_module_takes_no_time() {
        let all: Vec<String> = (0..20_000).map(|n| format!("mod/part{n}/deep")).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let chosen: Vec<&str> = all.iter().copied().step_by(2).collect();
        let start = std::time::Instant::now();
        assert_eq!(names(&chosen, &all).len(), chosen.len());
        assert!(start.elapsed().as_secs() < 10);
    }

    #[test]
    fn packages_are_split_before_a_command_line_gets_too_long() {
        assert_eq!(chunks(&[]), Vec::<Vec<&str>>::new());
        let packages: Vec<String> = (0..3000).map(|n| format!("./internal/part{n}")).collect();
        let split = chunks(&packages);
        assert!(split.len() > 1);
        assert_eq!(split.concat(), packages);
        for chunk in split {
            assert!(chunk.iter().map(|name| name.len() + 1).sum::<usize>() <= ARGUMENTS + 32);
        }
    }
}
