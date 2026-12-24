use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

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

pub(crate) fn shared(chosen: &BTreeSet<PathBuf>) -> Option<&Path> {
    let last = chosen.last()?;
    chosen
        .first()?
        .ancestors()
        .find(|dir| last.starts_with(dir))
}

pub(crate) fn on_disk(top: &Path, extension: &str) -> BTreeSet<PathBuf> {
    ignore::WalkBuilder::new(top)
        .build()
        .filter_map(|entry| Some(entry.ok()?.into_path()))
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect()
}

pub(crate) fn covering(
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::{covering, on_disk, shared};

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
    fn files_beside_the_chosen_ones_are_found_on_disk() {
        let folder = tempfile::tempdir().unwrap();
        let at = |rel: &&str| folder.path().join(rel);
        for rel in ["a/x.rs", "a/b/y.rs", "a/c d/z.rs", "a/note.md", "other.rs"] {
            std::fs::create_dir_all(at(&rel).parent().unwrap()).unwrap();
            std::fs::write(at(&rel), "").unwrap();
        }
        let below = ["a/x.rs", "a/b/y.rs", "a/c d/z.rs"];
        let chosen = below.iter().map(at).collect();
        assert_eq!(shared(&chosen), Some(&*at(&"a")));
        assert_eq!(on_disk(&at(&"a"), "rs"), chosen);
        let one = BTreeSet::from([at(&"a/x.rs")]);
        assert_eq!(shared(&one), Some(&*at(&"a/x.rs")));
        assert_eq!(shared(&BTreeSet::new()), None);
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
}
