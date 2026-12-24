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

pub(crate) fn holds_only(folder: &Path, extension: &str, is_known: impl Fn(&Path) -> bool) -> bool {
    ignore::WalkBuilder::new(folder)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build()
        .all(|entry| {
            entry.is_ok_and(|entry| {
                let path = entry.path();
                path.extension().is_none_or(|found| found != extension) || is_known(path)
            })
        })
}

pub(crate) fn covering(
    root: &Path,
    module: &Path,
    chosen: &BTreeSet<PathBuf>,
    all: &BTreeSet<&Path>,
    is_whole: impl Fn(&Path) -> bool,
) -> Vec<String> {
    let every = below(module, all.iter().copied());
    let picked = below(module, chosen.iter().map(PathBuf::as_path));
    let mut names: Vec<String> = Vec::new();
    let mut covered: Option<&Path> = None;
    let mut whole: BTreeMap<&Path, bool> = BTreeMap::new();
    for dir in chosen {
        if covered.is_some_and(|above| dir.starts_with(above)) {
            continue;
        }
        let folder = above(module, dir)
            .take_while(|above| picked.get(above) == every.get(above))
            .filter(|above| every.get(above).is_some_and(|count| *count > 1))
            .take_while(|folder| *whole.entry(folder).or_insert_with(|| is_whole(folder)))
            .last();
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

    use super::{covering, holds_only};

    fn names(chosen: &[&str], all: &[&str]) -> Vec<String> {
        let root = Path::new("/repo");
        let at = |dir: &&str| root.join(dir);
        let all: BTreeSet<PathBuf> = all.iter().map(at).collect();
        covering(
            root,
            &root.join("mod"),
            &chosen.iter().map(at).collect(),
            &all.iter().map(PathBuf::as_path).collect(),
            |_| true,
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
    fn a_folder_is_whole_when_it_holds_no_other_file() {
        let folder = tempfile::tempdir().unwrap();
        let at = |rel: &&str| folder.path().join(rel);
        for rel in ["a/x.rs", "a/b/y.rs", "a/.c d/z.rs", "a/note.md", "other.rs"] {
            std::fs::create_dir_all(at(&rel).parent().unwrap()).unwrap();
            std::fs::write(at(&rel), "").unwrap();
        }
        let known = [at(&"a/x.rs"), at(&"a/b/y.rs")];
        let is_known = |path: &Path| known.iter().any(|known| known == path);
        assert!(holds_only(&at(&"a/b"), "rs", is_known));
        assert!(!holds_only(&at(&"a"), "rs", is_known));
        assert!(holds_only(&at(&"a"), "md", |_| true));
    }

    #[test]
    fn a_folder_with_other_files_is_not_named_and_each_is_asked_once() {
        let asked = std::cell::RefCell::new(Vec::new());
        let all: BTreeSet<PathBuf> = ["a/x", "a/b/y", "a/b/z", "a/w"].map(PathBuf::from).into();
        let every = all.iter().map(PathBuf::as_path).collect();
        let names = covering(Path::new(""), Path::new("a"), &all, &every, |folder| {
            asked.borrow_mut().push(folder.to_path_buf());
            folder.ends_with("b")
        });
        assert_eq!(names, ["a/b/...", "a/w", "a/x"]);
        assert_eq!(asked.into_inner(), ["a/b", "a"].map(PathBuf::from));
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
