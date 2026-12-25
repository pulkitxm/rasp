use std::collections::BTreeMap;
use std::fs::{create_dir_all, write};
use std::path::{Path, PathBuf};

use ruff_linter::fs::normalize_path;
use ruff_workspace::resolver::{
    ConfigurationOrigin, PyprojectDiscoveryStrategy, ResolvedFile, RootProject,
    project_files_in_path, resolve_root_settings,
};
use tempfile::TempDir;

use super::files_below;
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

type Seen = BTreeMap<PathBuf, (bool, String, Option<PathBuf>, String)>;

fn compare(folder: &Path, cwd: &str, paths: &[&str], strategy: PyprojectDiscoveryStrategy) -> Seen {
    let root = project(&folder.join("pyproject.toml"), strategy);
    let seen = compare_below(folder, cwd, paths, &root, 1);
    assert_eq!(compare_below(folder, cwd, paths, &root, 4), seen);
    seen
}

fn compare_below(
    folder: &Path,
    cwd: &str,
    paths: &[&str],
    root: &RootProject,
    threads: usize,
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
    )
    .unwrap();
    let names = |files: &[Result<ResolvedFile, ignore::Error>]| {
        files
            .iter()
            .map(|file| file.as_ref().unwrap().path().to_path_buf())
            .collect::<Vec<_>>()
    };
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
        compare_below(folder.path(), cwd, paths, &root, 1);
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
        let ours = files_below(paths, &root, &arguments, cwd, 1).unwrap_err();
        assert_eq!(format!("{ours:#}"), format!("{theirs:#}"));
    }
}
