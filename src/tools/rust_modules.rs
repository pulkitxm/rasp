use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

static PART: LazyLock<Regex> = LazyLock::new(part);

#[expect(clippy::expect_used, reason = "the pattern is a literal")]
fn part() -> Regex {
    Regex::new(
        r#"//[^\n]*|\bmod\s+(?:r#)?(\w+)\s*([;{])|#\s*\[[^\]]*\bpath\s*=\s*"([^"]+)"|\binclude!\s*[(\[{]\s*(?:r#*)?"([^"]+)"|\binclude!\s*[(\[{]\s*concat!\s*[(\[{]\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*,?\s*\)\s*,\s*(?:r#*)?"([^"]+)""#,
    )
    .expect("the pattern is valid")
}

pub(super) fn may_hold(start: &Path) -> BTreeSet<PathBuf> {
    let mut seen = BTreeSet::new();
    let package = start
        .ancestors()
        .skip(1)
        .find(|folder| folder.join("Cargo.toml").is_file());
    let mut open = vec![(start.to_path_buf(), true)];
    while let Some((file, owns_folder)) = open.pop() {
        if !file.is_file() {
            continue;
        }
        let folder = file.parent().map(dunce::canonicalize);
        let (Some(Ok(folder)), Some(name)) = (folder, file.file_name()) else {
            continue;
        };
        let file = folder.join(name);
        if !seen.insert((file.clone(), owns_folder)) {
            continue;
        }
        let text = crate::engine::read_text(&file).unwrap_or_default();
        let mut files = BTreeSet::new();
        let mut inline = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for part in PART.captures_iter(&text) {
            let get = |group| part.get(group).map(|found| found.as_str());
            if let (Some(name), Some(end)) = (get(1), get(2)) {
                _ = if end == ";" { &mut files } else { &mut inline }.insert(name);
            } else if let Some(path) = get(3).or_else(|| get(4)) {
                _ = paths.insert(path);
            } else if let (Some(path), Some(package)) = (get(5), &package) {
                open.push((package.join(path.trim_start_matches('/')), true));
            }
        }
        let below = folders(&file, owns_folder, &inline);
        for folder in &below {
            for name in &files {
                open.push((folder.join(format!("{name}.rs")), false));
                open.push((folder.join(name).join("mod.rs"), true));
            }
        }
        for folder in below.iter().map(PathBuf::as_path).chain(file.parent()) {
            for path in &paths {
                open.push((folder.join(path), true));
                open.push((folder.join(path), false));
            }
        }
    }
    seen.into_iter()
        .filter_map(|(file, _)| dunce::canonicalize(file).ok())
        .collect()
}

fn folders(file: &Path, owns_folder: bool, inline: &BTreeSet<&str>) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let mut open = if owns_folder {
        file.parent().map(Path::to_path_buf).into_iter().collect()
    } else {
        vec![file.with_extension("")]
    };
    while let Some(folder) = open.pop() {
        if let Ok(folder) = dunce::canonicalize(folder)
            && folder.is_dir()
            && found.insert(folder.clone())
        {
            open.extend(inline.iter().map(|name| folder.join(name)));
        }
    }
    found
}

pub(super) fn listed_by_rustc(artifact: &Path, root: &Path) -> Option<BTreeSet<PathBuf>> {
    let name = artifact.file_stem()?.to_str()?;
    let list = artifact.with_file_name(format!("{}.d", name.strip_prefix("lib").unwrap_or(name)));
    let list = std::fs::read_to_string(list).ok()?;
    Some(
        list.lines()
            .filter_map(|line| line.strip_suffix(':'))
            .filter_map(|path| dunce::canonicalize(root.join(path.replace("\\ ", " "))).ok())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::may_hold;

    #[cfg(unix)]
    #[test]
    fn modules_of_a_linked_file_are_beside_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("src/one")).unwrap();
        std::fs::create_dir_all(root.join("shared")).unwrap();
        std::fs::write(root.join("shared/first.rs"), "mod one;\n").unwrap();
        std::fs::write(root.join("shared/linked.rs"), "mod two;\n").unwrap();
        std::fs::write(root.join("src/one/two.rs"), "").unwrap();
        std::os::unix::fs::symlink("../shared/first.rs", root.join("src/main.rs")).unwrap();
        std::os::unix::fs::symlink("../shared/linked.rs", root.join("src/one.rs")).unwrap();
        let found: Vec<String> = may_hold(&root.join("src/main.rs"))
            .iter()
            .map(|path| crate::engine::relative(&root, path))
            .collect();
        assert_eq!(
            found,
            ["shared/first.rs", "shared/linked.rs", "src/one/two.rs"]
        );
    }

    #[test]
    fn modules_are_followed_from_the_first_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        for (rel, text) in [
            (
                "src/lib.rs",
                "pub mod one;\nmod two;\n#[path = \"../shared/x.rs\"]\nmod x;\ninclude!(\"parts.rs\");\nmod lost;\nmod outer { pub mod deep; }\n// mod cli;\nlet path = \"main.rs\";\n",
            ),
            ("src/one.rs", "pub(crate) mod inner;\r\nmod one;\r\n"),
            ("src/one/inner.rs", ""),
            ("src/two/mod.rs", "mod r#type;\n"),
            ("src/two/type.rs", "mod inner { }\n"),
            ("shared/x.rs", "mod below;\n"),
            ("shared/below.rs", ""),
            ("src/parts.rs", ""),
            ("src/outer/deep.rs", ""),
            ("src/inner.rs", ""),
            ("src/main.rs", "mod cli;\n"),
            ("src/cli.rs", ""),
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let found: Vec<String> = may_hold(&root.join("src/lib.rs"))
            .iter()
            .map(|path| crate::engine::relative(&root, path))
            .collect();
        assert_eq!(
            found,
            [
                "shared/below.rs",
                "shared/x.rs",
                "src/lib.rs",
                "src/one/inner.rs",
                "src/one.rs",
                "src/outer/deep.rs",
                "src/parts.rs",
                "src/two/mod.rs",
                "src/two/type.rs",
            ]
        );
    }
}
