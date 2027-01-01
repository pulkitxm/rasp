use std::collections::BTreeMap;
use std::fs::{create_dir_all, write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use ruff_linter::fs::normalize_path;
use ruff_workspace::resolver::{
    ConfigurationOrigin, PyprojectDiscoveryStrategy, ResolvedFile, RootProject,
    project_files_in_path, resolve_root_settings,
};
use tempfile::TempDir;

use super::{Listing, files_below, first_folders};
use crate::args::ConfigArguments;

const ROOT: &str = "[tool.ruff]\nline-length = 90\nextend-exclude = [\"skipped\", \"*_pb2.py\"]\n";

fn tree(files: &[(&str, &str)]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for (name, text) in files {
        let path = folder.path().join(name);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    folder
}

fn project(config: &Path, strategy: PyprojectDiscoveryStrategy) -> RootProject {
    let arguments = ConfigArguments::default();
    let origin = match strategy {
        PyprojectDiscoveryStrategy::Fixed => ConfigurationOrigin::UserSpecified,
        PyprojectDiscoveryStrategy::Hierarchical => ConfigurationOrigin::Ancestor,
    };
    RootProject {
        strategy,
        project: resolve_root_settings(config, &arguments, origin).unwrap(),
    }
}

#[derive(Debug)]
struct Walked {
    top: PathBuf,
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
    unentered: Vec<PathBuf>,
    is_used: AtomicBool,
    is_old: bool,
}

impl Walked {
    fn of(top: &Path, unentered: &'static [&'static str]) -> Self {
        let mut walked = Self {
            top: top.to_path_buf(),
            folders: Vec::new(),
            files: Vec::new(),
            unentered: Vec::new(),
            is_used: AtomicBool::new(false),
            is_old: false,
        };
        let skips = |path: &Path| unentered.iter().any(|name| path.ends_with(name));
        let mut skipped: Vec<PathBuf> = Vec::new();
        for entry in rasp_grep::ignore::WalkBuilder::new(top)
            .hidden(false)
            .build()
            .skip(1)
        {
            let entry = entry.unwrap();
            let path = entry.path().to_path_buf();
            if skipped.iter().any(|above| path.starts_with(above)) {
                continue;
            }
            if skips(&path) {
                skipped.push(path);
            } else if entry.file_type().unwrap().is_dir() {
                walked.folders.push(path);
            } else {
                walked.files.push(path);
            }
        }
        walked.folders.reverse();
        walked.unentered = skipped;
        walked
    }
}

impl Listing for Walked {
    fn top(&self) -> Option<&Path> {
        (!self.is_old).then_some(&*self.top)
    }

    fn top_at_any_age(&self) -> Option<&Path> {
        Some(&self.top)
    }

    fn folders(&self) -> Vec<&Path> {
        self.folders.iter().map(PathBuf::as_path).collect()
    }

    fn paths(&self) -> Vec<&Path> {
        self.is_used.store(true, Ordering::Relaxed);
        self.files.iter().map(PathBuf::as_path).collect()
    }

    fn unentered(&self) -> Vec<&Path> {
        self.unentered.iter().map(PathBuf::as_path).collect()
    }
}

type Seen = BTreeMap<PathBuf, (bool, String, Option<PathBuf>, String)>;

fn compare(folder: &Path, cwd: &str, paths: &[&str], strategy: PyprojectDiscoveryStrategy) -> Seen {
    let root = project(&folder.join("pyproject.toml"), strategy);
    let seen = compare_below(folder, cwd, paths, &root, 1, None);
    assert_eq!(compare_below(folder, cwd, paths, &root, 4, None), seen);
    if let [top] = paths {
        let top = normalize_path(folder.join(top));
        for unentered in [&[".git"][..], &[".git", "pkg/plain"], &[".git", "skipped"]] {
            let listing = Walked::of(&top, unentered);
            let listed = compare_below(folder, cwd, paths, &root, 1, Some(&listing));
            assert_eq!(listed, seen);
        }
    }
    seen
}

fn names<E: std::fmt::Debug>(files: &[Result<ResolvedFile, E>]) -> Vec<PathBuf> {
    files
        .iter()
        .map(|file| file.as_ref().unwrap().path().to_path_buf())
        .collect()
}

fn compare_below(
    folder: &Path,
    cwd: &str,
    paths: &[&str],
    root: &RootProject,
    threads: usize,
    listing: Option<&dyn Listing>,
) -> Seen {
    let arguments = ConfigArguments::default();
    let paths: Vec<PathBuf> = paths
        .iter()
        .map(|path| normalize_path(folder.join(path)))
        .collect();
    let (theirs, their_resolver) = project_files_in_path(&paths, root, &arguments).unwrap();
    let (ours, our_resolver) = files_below(
        paths,
        root,
        &arguments,
        Some(normalize_path(folder.join(cwd))),
        threads,
        listing,
    )
    .unwrap();
    let (our_names, their_names) = (names(&ours), names(&theirs));
    let our_paths: Vec<&Path> = our_names.iter().map(PathBuf::as_path).collect();
    let their_paths: Vec<&Path> = their_names.iter().map(PathBuf::as_path).collect();
    let our_roots = our_resolver.package_roots(&our_paths);
    let their_roots = their_resolver.package_roots(&their_paths);
    let ours: Seen = ours
        .into_iter()
        .flatten()
        .map(|file| {
            let project = our_resolver.resolve_with_path(file.path());
            let package = our_roots[file.path().parent().unwrap()];
            let seen = (
                file.is_root(),
                project.settings.to_string(),
                project.config_path().map(Path::to_path_buf),
                format!("{package:?}"),
            );
            (file.path().to_path_buf(), seen)
        })
        .collect();
    let theirs: Seen = theirs
        .into_iter()
        .flatten()
        .map(|file| {
            let project = their_resolver.resolve_with_path(file.path());
            let package = their_roots[file.path().parent().unwrap()];
            let seen = (
                file.is_root(),
                project.settings.to_string(),
                project.config_path().map(Path::to_path_buf),
                format!("{package:?}"),
            );
            (file.path().to_path_buf(), seen)
        })
        .collect();
    assert_eq!(our_names, their_names);
    assert_eq!(ours, theirs);
    ours
}

fn nested() -> TempDir {
    tree(&[
        ("pyproject.toml", ROOT),
        (".gitignore", "ignored/\n"),
        (".git/HEAD", ""),
        ("top.py", ""),
        ("notes.txt", ""),
        ("wire_pb2.py", ""),
        ("ignored/a.py", ""),
        ("skipped/a.py", ""),
        ("pkg/__init__.py", ""),
        ("pkg/a.py", ""),
        ("pkg/skipped.py", ""),
        ("pkg/inner/__init__.py", ""),
        ("pkg/inner/b.pyi", ""),
        ("pkg/plain/c.py", ""),
        ("pkg/plain/deep/__init__.py", ""),
        ("pkg/plain/deep/d.py", ""),
        ("with space/ünï.py", ""),
        ("sub/ruff.toml", "line-length = 40\n"),
        ("sub/a.py", ""),
        ("sub/wire_pb2.py", ""),
        (
            "sub/deeper/.ruff.toml",
            "extend = \"../ruff.toml\"\nexclude = [\"no.py\"]\n",
        ),
        ("sub/deeper/no.py", ""),
        ("sub/deeper/yes.py", ""),
        (
            "other/pyproject.toml",
            "[project]\nname = \"x\"\nrequires-python = \">=3.9\"\n",
        ),
        ("other/a.py", ""),
        ("stub/pyproject.toml", "[tool.black]\nline-length = 1\n"),
        ("stub/a.ipynb", "{}"),
        (
            "spaces/ruff.toml",
            "namespace-packages = [\"names\"]\ninclude = [\"*.pyx\"]\n",
        ),
        ("spaces/names/one/__init__.py", ""),
        ("spaces/names/one/a.pyx", ""),
        ("spaces/names/one/a.py", ""),
        ("{{slug}}/__init__.py", ""),
        ("{{slug}}/plain/deep/__init__.py", ""),
        ("{{slug}}/plain/deep/d.py", ""),
        ("pkg/plain/{part}/__init__.py", ""),
        ("pkg/plain/{part}/e.py", ""),
        ("{set}/ruff.toml", "line-length = 50\n"),
        ("{set}/a.py", ""),
    ])
}

#[test]
fn files_settings_and_packages_match_the_resolver_of_ruff() {
    let folder = nested();
    let hierarchical = PyprojectDiscoveryStrategy::Hierarchical;
    let seen = compare(folder.path(), "", &["."], hierarchical);
    assert!(seen.len() > 12, "{seen:?}");
    assert!(seen.keys().any(|path| path.ends_with("sub/wire_pb2.py")));
    assert!(!seen.keys().any(|path| path.ends_with("sub/deeper/no.py")));
    for (cwd, paths) in [
        ("sub", &["."][..]),
        ("sub/deeper", &["."]),
        ("pkg", &["pkg"]),
        ("", &["pkg", "sub", "pkg/inner"]),
        ("", &["sub/deeper"]),
        ("", &["sub/deeper/no.py", "ignored/a.py", "skipped/a.py"]),
        ("", &["ignored", "skipped", "notes.txt", "wire_pb2.py"]),
        ("", &["spaces/names", "with space/ünï.py", "other", "stub"]),
        ("..", &["sub", "top.py"]),
    ] {
        compare(folder.path(), cwd, paths, hierarchical);
    }
}

#[test]
fn the_config_of_the_user_is_read_again_inside_its_own_folder() {
    let folder = nested();
    let config = folder.path().join("sub/ruff.toml");
    let arguments = ConfigArguments::default();
    let origin = ConfigurationOrigin::UserSettings {
        fallback_directory: folder.path(),
    };
    let root = RootProject {
        strategy: PyprojectDiscoveryStrategy::Hierarchical,
        project: resolve_root_settings(&config, &arguments, origin).unwrap(),
    };
    for (cwd, paths) in [("other", &["other", "sub"][..]), ("", &["."])] {
        compare_below(folder.path(), cwd, paths, &root, 1, None);
    }
}

#[test]
fn one_named_config_holds_for_nested_projects_too() {
    let folder = nested();
    let seen = compare(folder.path(), "", &["."], PyprojectDiscoveryStrategy::Fixed);
    assert!(!seen.keys().any(|path| path.ends_with("sub/wire_pb2.py")));
    compare(
        folder.path(),
        "sub",
        &["sub"],
        PyprojectDiscoveryStrategy::Fixed,
    );
}

#[test]
fn forced_excludes_and_unread_gitignores_match_the_resolver_of_ruff() {
    for rules in ["force-exclude = true\n", "respect-gitignore = false\n"] {
        let folder = nested();
        write(
            folder.path().join("pyproject.toml"),
            format!("{ROOT}{rules}"),
        )
        .unwrap();
        for paths in [
            &["."][..],
            &["skipped/a.py", "pkg/a.py", "sub/deeper/no.py"],
            &["skipped", "ignored", "sub"],
            &["wire_pb2.py", "sub/wire_pb2.py", "top.py"],
        ] {
            compare(
                folder.path(),
                "",
                paths,
                PyprojectDiscoveryStrategy::Hierarchical,
            );
        }
    }
}

#[test]
fn a_broken_nested_config_is_an_error_like_in_ruff() {
    let folder = nested();
    write(
        folder.path().join("sub/ruff.toml"),
        "line-length = \"wide\"\n",
    )
    .unwrap();
    let arguments = ConfigArguments::default();
    let config = folder.path().join("pyproject.toml");
    let root = project(&config, PyprojectDiscoveryStrategy::Hierarchical);
    for path in [".", "sub/a.py"] {
        let paths = vec![normalize_path(folder.path().join(path))];
        let theirs = project_files_in_path(&paths, &root, &arguments).unwrap_err();
        let cwd = Some(folder.path().to_path_buf());
        let listing = Walked::of(folder.path(), &[".git"]);
        for listing in [None, Some(&listing as &dyn Listing)] {
            let (paths, cwd) = (paths.clone(), cwd.clone());
            let ours = files_below(paths, &root, &arguments, cwd, 1, listing).unwrap_err();
            assert_eq!(format!("{ours:#}"), format!("{theirs:#}"));
        }
    }
}

fn listed(folder: &Path, unentered: &'static [&'static str]) -> (Seen, bool) {
    let root = project(
        &folder.join("ruff.toml"),
        PyprojectDiscoveryStrategy::Hierarchical,
    );
    let listing = Walked::of(&normalize_path(folder), unentered);
    let seen = compare_below(folder, "", &["."], &root, 1, Some(&listing));
    (seen, listing.is_used.into_inner())
}

#[test]
fn a_config_below_a_folder_that_only_the_root_excludes_is_read() {
    let folder = tree(&[
        ("ruff.toml", "extend-exclude = [\"skipped\"]\n"),
        ("pkg/ruff.toml", "line-length = 50\n"),
        ("pkg/skipped/a.py", ""),
        ("pkg/skipped/sub/ruff.toml", "line-length = 30\n"),
        ("pkg/skipped/sub/a.py", ""),
    ]);
    let (seen, is_used) = listed(folder.path(), &[".git"]);
    assert!(is_used);
    assert!(seen.keys().any(|path| path.ends_with("skipped/sub/a.py")));
}

#[test]
fn a_listing_that_lacks_a_folder_ruff_enters_leaves_no_trace() {
    let folder = tree(&[
        ("ruff.toml", "exclude = [\"docs\"]\n"),
        (".git/hook.py", ""),
        ("dist/ruff.toml", "line-length = 50\n"),
        ("dist/a.py", ""),
    ]);
    let (seen, is_used) = listed(folder.path(), &[".git"]);
    assert!(!is_used);
    assert!(seen.keys().any(|path| path.ends_with("dist/a.py")));
}

#[test]
fn random_trees_give_the_files_of_ruff_with_every_listing() {
    let mut state = 7_u32;
    let mut pick = |count: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 16) as usize % count
    };
    let names = ["a", "b", "dist", "vendor", ".git"];
    let rules = [
        "",
        "line-length = 50\n",
        "exclude = [\"a\"]\n",
        "exclude = [\"b\", \".git\"]\n",
        "extend-exclude = [\"b\"]\n",
        "extend-exclude = [\"a/b\", \"y.py\"]\n",
        "include = [\"y.py\"]\n",
    ];
    let mut used = 0;
    for _ in 0..300 {
        let folder = tree(&[("ruff.toml", rules[pick(rules.len())])]);
        for _ in 0..8 {
            let mut place = folder.path().to_path_buf();
            for _ in 0..=pick(3) {
                place.push(names[pick(names.len())]);
            }
            create_dir_all(&place).unwrap();
            write(place.join("x.py"), "").unwrap();
            write(place.join("y.py"), "").unwrap();
            if pick(2) == 0 {
                write(place.join("ruff.toml"), rules[pick(rules.len())]).unwrap();
            }
        }
        for unentered in [&[".git"][..], &[".git", "vendor"]] {
            used += usize::from(listed(folder.path(), unentered).1);
        }
    }
    assert!((100..600).contains(&used), "{used}");
}

#[cfg(target_os = "linux")]
#[test]
fn an_old_listing_is_used_when_no_thread_can_look_for_files() {
    const NAME: &str = "discover::tests::an_old_listing_is_used_when_no_thread_can_look_for_files";
    const LARGER_THAN_MEMORY: &str = "281474976710656";
    let is_refused =
        std::env::var_os("RUST_MIN_STACK").is_some_and(|size| size == LARGER_THAN_MEMORY);
    let folder = nested();
    let config = folder.path().join("pyproject.toml");
    let root = project(&config, PyprojectDiscoveryStrategy::Hierarchical);
    let arguments = ConfigArguments::default();
    let top = normalize_path(folder.path());
    let find = |listing: Option<&dyn Listing>| {
        let found = files_below(
            vec![top.clone()],
            &root,
            &arguments,
            Some(top.clone()),
            1,
            listing,
        );
        found.map(|(files, _)| files.len())
    };
    let mut listing = Walked::of(&top, &[".git"]);
    listing.is_old = true;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .stack_size(16 << 20)
        .build()
        .unwrap();
    let (alone, listed) = pool.install(|| (find(None), find(Some(&listing))));
    let listed = listed.unwrap();
    assert!(listed > 1);
    assert_eq!(listing.is_used.into_inner(), is_refused);
    assert_eq!(alone.unwrap(), listed);
    if !is_refused {
        use rasp_write::Start as _;
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--test-threads=1", "--nocapture"])
            .env("RUST_MIN_STACK", LARGER_THAN_MEMORY)
            .capture()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && text.contains("1 passed"),
            "{text}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn named_files_ask_for_no_threads_that_look_for_them() {
    const MORE_THAN_CAN_START: usize = usize::MAX;
    let folder = nested();
    let config = folder.path().join("pyproject.toml");
    let root = project(&config, PyprojectDiscoveryStrategy::Hierarchical);
    let top = normalize_path(folder.path());
    let named = ["other.py", "top.py"].map(|name| top.join(name));
    for path in &named {
        write(path, "").unwrap();
    }
    let arguments = ConfigArguments::default();
    let found = files_below(
        named.to_vec(),
        &root,
        &arguments,
        Some(top),
        MORE_THAN_CAN_START,
        None,
    );
    let (files, _) = found.unwrap();
    let files = files.into_iter().map(|file| file.unwrap().into_path());
    assert_eq!(files.collect::<Vec<_>>(), named);
}

#[test]
fn settings_are_looked_for_from_the_folder_of_a_named_file_on() {
    let paths = ["a/b.py", "a/c.py", "d", "d/e.py", "a/f.py"].map(PathBuf::from);
    let folders = first_folders(&paths, &[true, true, false, true, true]);
    assert_eq!(folders, ["a", "d", "a"].map(Path::new));
}

#[test]
fn many_named_files_get_the_settings_that_ruff_gives_them() {
    let folder = nested();
    let mut paths = vec!["sub".to_owned(), "top.py".to_owned()];
    for at in 0..90 {
        let below = if at % 3 == 0 { "sub/deeper/" } else { "" };
        let name = format!("{below}many{at}/inner/a.py");
        let path = folder.path().join(&name);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, "").unwrap();
        if at % 7 == 0 {
            let config = path.parent().unwrap().parent().unwrap().join("ruff.toml");
            write(config, format!("line-length = {}\n", 60 + at)).unwrap();
        }
        paths.push(name);
    }
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build();
    let pool = pool.unwrap();
    for paths in [&paths[..], &paths[1..]] {
        let compared = || {
            let strategy = PyprojectDiscoveryStrategy::Hierarchical;
            compare(folder.path(), "", paths, strategy)
        };
        assert_eq!(pool.install(compared), compared());
    }
}
