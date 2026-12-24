use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use rayon::prelude::*;
use serde::Deserialize;

use super::dart::{format, language_version, run};

const BATCH: usize = if cfg!(windows) { 32 } else { 256 };

const VERSION_FILES: [&str; 3] = [".tool-versions", "mise.toml", ".mise.toml"];

type Source<'a> = (&'a Path, &'a str);

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
struct Group {
    language: Option<String>,
    folder: Option<PathBuf>,
}

enum Place {
    Disk(Group),
    Copy(Group),
    Alone,
}

pub(crate) fn format_all(files: &[Source<'_>]) -> Vec<Result<String>> {
    let folders: HashMap<&Path, bool> = files
        .iter()
        .map(|(path, _)| folder(path))
        .collect::<std::collections::BTreeSet<_>>()
        .into_par_iter()
        .map(|dir| (dir, uses_default_style(dir)))
        .collect();
    let places: Vec<Place> = files
        .par_iter()
        .map(|(path, text)| {
            let group = Group {
                language: language_version(path),
                folder: pinned_folder(path),
            };
            if std::fs::read(path).is_ok_and(|disk| disk == text.as_bytes()) {
                Place::Disk(group)
            } else if folders.get(folder(path)) == Some(&true) {
                Place::Copy(group)
            } else {
                Place::Alone
            }
        })
        .collect();
    let mut groups: BTreeMap<(bool, &Group), Vec<usize>> = BTreeMap::new();
    for (at, place) in places.iter().enumerate() {
        match place {
            Place::Disk(group) => groups.entry((true, group)).or_default().push(at),
            Place::Copy(group) => groups.entry((false, group)).or_default().push(at),
            Place::Alone => {}
        }
    }
    let batches: Vec<(bool, &Group, &[usize])> = groups
        .iter()
        .flat_map(|((on_disk, group), members)| {
            let share = members.len().div_ceil(rayon::current_num_threads());
            members
                .chunks(share.clamp(1, BATCH))
                .map(|batch| (*on_disk, *group, batch))
        })
        .collect();
    let formatted: HashMap<usize, String> = batches
        .into_par_iter()
        .flat_map_iter(|(on_disk, group, batch)| {
            let sources: Vec<(usize, Source<'_>)> = batch
                .iter()
                .filter_map(|at| Some((*at, *files.get(*at)?)))
                .collect();
            if on_disk {
                on_disk_together(&sources, group)
            } else {
                copied_together(&sources, group)
            }
            .unwrap_or_default()
        })
        .collect();
    files
        .par_iter()
        .enumerate()
        .map(|(at, (path, text))| {
            formatted
                .get(&at)
                .map_or_else(|| format(path, text), |formatted| Ok(formatted.clone()))
        })
        .collect()
}

fn folder(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new("."))
}

fn pinned_folder(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .find(|dir| VERSION_FILES.iter().any(|name| dir.join(name).is_file()))
        .map(Path::to_path_buf)
}

fn uses_default_style(dir: &Path) -> bool {
    let Ok(dir) = std::path::absolute(dir) else {
        return false;
    };
    let resolved = dir
        .ancestors()
        .any(|dir| dir.join(".dart_tool/package_config.json").is_file());
    let options = dir
        .ancestors()
        .map(|dir| dir.join("analysis_options.yaml"))
        .find(|file| file.is_file());
    !resolved
        && options.is_none_or(|file| {
            crate::engine::read_text(file).is_ok_and(|text| {
                !text.contains("formatter")
                    && text
                        .lines()
                        .filter(|line| line.contains("include"))
                        .all(|line| line.contains("package:"))
            })
        })
}

#[derive(Deserialize)]
struct Formatted {
    path: PathBuf,
    source: String,
}

fn on_disk_together(
    sources: &[(usize, Source<'_>)],
    group: &Group,
) -> Option<Vec<(usize, String)>> {
    let paths: Option<Vec<&str>> = sources.iter().map(|(_, (path, _))| path.to_str()).collect();
    let dir = folder(sources.first()?.1.0);
    let formatted = together(&paths?, group.folder.as_deref().unwrap_or(dir), group)?;
    Some(
        sources
            .iter()
            .filter(|(_, (path, text))| {
                std::fs::read(path).is_ok_and(|disk| disk == text.as_bytes())
            })
            .filter_map(|(at, (path, _))| Some((*at, formatted.get(*path)?.clone())))
            .collect(),
    )
}

fn copied_together(sources: &[(usize, Source<'_>)], group: &Group) -> Option<Vec<(usize, String)>> {
    let copies = tempfile::tempdir().ok()?;
    if !uses_default_style(copies.path()) {
        return None;
    }
    let mut paths = Vec::with_capacity(sources.len());
    for (at, (_, text)) in sources {
        let path = copies.path().join(format!("{at}.dart"));
        std::fs::write(&path, text).ok()?;
        paths.push(path);
    }
    let names: Option<Vec<&str>> = paths.iter().map(|path| path.to_str()).collect();
    let formatted = together(
        &names?,
        group.folder.as_deref().unwrap_or_else(|| copies.path()),
        group,
    )?;
    Some(
        sources
            .iter()
            .zip(&paths)
            .filter_map(|((at, _), path)| Some((*at, formatted.get(path)?.clone())))
            .collect(),
    )
}

fn together(paths: &[&str], dir: &Path, group: &Group) -> Option<HashMap<PathBuf, String>> {
    if paths.len() < 2 {
        return None;
    }
    let language = group
        .language
        .as_ref()
        .map(|version| format!("--language-version={version}"));
    let mut args = vec!["format", "--output=json"];
    args.extend(language.as_deref());
    args.extend(paths);
    let limits = crate::child::Limits::per_batch(paths.len());
    let output = run(&args, None, dir, limits).ok()?;
    Some(
        output
            .stdout
            .split(|byte| *byte == b'\n')
            .filter_map(|line| serde_json::from_slice::<Formatted>(line).ok())
            .map(|formatted| (formatted.path, formatted.source))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::super::dart::{available, format};
    use super::{folder, format_all, uses_default_style};

    const LONG: &str =
        "void main() { print(\"aaaaaaaaaaaaaaaaaaaaaa\", \"bbbbbbbbbbbbbbbbbbbb\"); }\n";

    fn known(result: anyhow::Result<String>) -> Result<String, String> {
        result.map_err(|error| error.to_string())
    }

    fn write(root: &Path, name: &str, text: &str) -> PathBuf {
        let path = root.join(name);
        std::fs::create_dir_all(folder(&path)).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_batch_prints_what_each_file_prints_alone() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let sources = [
            ("a.dart", "void  main( ) { }\n"),
            ("broken.dart", "void (((\n"),
            ("empty.dart", ""),
            ("crlf.dart", "void  main() {}\r\n"),
            ("formatted_crlf.dart", "void main() {}\r\n"),
            ("bom.dart", "\u{feff}void main() {}\n"),
            ("wide_text.dart", "var  a = 'héllo 世界 🎉';"),
            ("old.dart", "// @dart=2.9\nvoid  main() {}\n"),
            ("off.dart", "// dart format off\nvoid  main() {}\n"),
            ("wide.dart", LONG),
            ("narrow/deep/a b.dart", LONG),
            ("older/a.dart", LONG),
            ("older/b.dart", "void  main() {}\n"),
        ];
        drop(write(
            root,
            "pubspec.yaml",
            "name: a\nenvironment:\n  sdk: ^3.7.0\n",
        ));
        drop(write(
            root,
            "older/pubspec.yaml",
            "name: b\nenvironment:\n  sdk: ^3.0.0\n",
        ));
        drop(write(
            root,
            "narrow/analysis_options.yaml",
            "formatter:\n  page_width: 40\n",
        ));
        let paths = sources.map(|(name, text)| write(root, name, text));
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .zip(sources)
            .map(|(path, (_, text))| (path.as_path(), text))
            .collect();
        let alone: Vec<_> = files
            .iter()
            .map(|(path, text)| known(format(path, text)))
            .collect();
        let batched: Vec<_> = format_all(&files).into_iter().map(known).collect();
        assert_eq!(batched, alone);
        for (path, (_, text)) in paths.iter().zip(sources) {
            assert_eq!(std::fs::read_to_string(path).unwrap(), text);
            std::fs::write(path, "void  edited() {}\n").unwrap();
        }
        let from_text: Vec<_> = format_all(&files).into_iter().map(known).collect();
        assert_eq!(from_text, alone);
        assert!(alone[1].as_ref().unwrap_err().contains("broken.dart"));
        assert_ne!(alone[9], alone[10]);
    }

    #[test]
    fn text_is_copied_away_only_from_a_folder_without_its_own_style() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (name, text, plain) in [
            ("a", "include: package:lints/core.yaml\n", true),
            ("b", "include: ../shared.yaml\n", false),
            ("c", "formatter:\n  page_width: 100\n", false),
            ("d", "linter:\n  rules: []\n", true),
        ] {
            drop(write(root, &format!("{name}/analysis_options.yaml"), text));
            assert_eq!(
                uses_default_style(&root.join(name).join("lib")),
                plain,
                "{name}"
            );
        }
        drop(write(root, "a/.dart_tool/package_config.json", "{}"));
        assert!(!uses_default_style(&root.join("a/lib")));
    }
}
