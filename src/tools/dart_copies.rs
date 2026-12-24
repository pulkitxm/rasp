use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::dart::{BATCH, Source, language_version, together};

pub(super) fn format_all(files: Vec<(usize, Source<'_>)>) -> HashMap<usize, String> {
    let mut folders: HashMap<&Path, (bool, Option<String>)> = HashMap::new();
    let mut groups: BTreeMap<Option<String>, Vec<(usize, &str)>> = BTreeMap::new();
    for (at, (path, text)) in files {
        let folder = path.parent().unwrap_or_else(|| Path::new("."));
        let (plain, version) = folders
            .entry(folder)
            .or_insert_with(|| (uses_default_style(folder), language_version(path)));
        if *plain {
            groups.entry(version.clone()).or_default().push((at, text));
        }
    }
    groups
        .iter()
        .flat_map(|(version, group)| {
            let share = group.len().div_ceil(rayon::current_num_threads());
            group
                .chunks(share.clamp(1, BATCH))
                .map(move |chunk| (version.as_deref(), chunk))
        })
        .collect::<Vec<_>>()
        .into_par_iter()
        .flat_map_iter(|(version, chunk)| copied(version, chunk).unwrap_or_default())
        .collect()
}

fn copied(version: Option<&str>, texts: &[(usize, &str)]) -> Option<Vec<(usize, String)>> {
    let copies = crate::child::private_temp_folder().ok()?;
    if texts.len() < 2 || !uses_default_style(copies.path()) {
        return None;
    }
    let mut places: HashMap<PathBuf, usize> = HashMap::new();
    for (at, text) in texts {
        let path = copies.path().join(format!("{at}.dart"));
        std::fs::write(&path, text).ok()?;
        _ = places.insert(path, *at);
    }
    let paths: Vec<&Path> = places.keys().map(PathBuf::as_path).collect();
    let formatted = together(version, &paths);
    Some(
        formatted
            .into_iter()
            .filter_map(|(path, text)| Some((*places.get(&path)?, text)))
            .collect(),
    )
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::super::dart::{available, format, format_all};
    use super::uses_default_style;

    const LONG: &str =
        "void main() { print(\"aaaaaaaaaaaaaaaaaaaaaa\", \"bbbbbbbbbbbbbbbbbbbb\"); }\n";

    fn write(root: &Path, name: &str, text: &str) -> PathBuf {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn texts_that_are_not_on_disk_print_what_each_prints_alone() {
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
        for (name, text) in [
            ("pubspec.yaml", "name: a\nenvironment:\n  sdk: ^3.7.0\n"),
            (
                "older/pubspec.yaml",
                "name: b\nenvironment:\n  sdk: ^3.0.0\n",
            ),
            (
                "narrow/analysis_options.yaml",
                "formatter:\n  page_width: 40\n",
            ),
        ] {
            drop(write(root, name, text));
        }
        let paths = sources.map(|(name, _)| write(root, name, "void  edited() {}\n"));
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .zip(sources)
            .map(|(path, (_, text))| (path.as_path(), text))
            .collect();
        let known = |result: anyhow::Result<String>| result.map_err(|error| error.to_string());
        let alone: Vec<_> = files
            .iter()
            .map(|(path, text)| known(format(path, text)))
            .collect();
        let batched: Vec<_> = format_all(&files).into_iter().map(known).collect();
        assert_eq!(batched, alone);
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
