use std::collections::HashSet;
use std::path::{Path, PathBuf};

const READERS: [&str; 2] = ["include_str", "include_bytes"];
const LONGEST_CALL: usize = 300;

fn literals(call: &str) -> impl Iterator<Item = &str> {
    call.split('"').skip(1).step_by(2)
}

fn read_by(file: &Path, text: &str, package: Option<&Path>) -> Vec<PathBuf> {
    READERS
        .iter()
        .flat_map(|reader| text.match_indices(reader))
        .filter_map(|(at, reader)| {
            let rest = text.get(at + reader.len()..)?;
            rest.trim_start().starts_with('!').then_some(rest)
        })
        .flat_map(|rest| {
            let end = rest
                .char_indices()
                .map(|(at, _)| at)
                .find(|at| *at >= LONGEST_CALL)
                .unwrap_or(rest.len());
            let call = rest.get(..end).unwrap_or_default();
            literals(call.split(");").next().unwrap_or_default())
        })
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|extension| extension == "rs")
        })
        .flat_map(|name| {
            let beside = file.parent().map(|folder| folder.join(name));
            let in_package = package.map(|folder| folder.join(name.trim_start_matches('/')));
            beside.into_iter().chain(in_package)
        })
        .filter_map(|path| crate::canonical::simple(&path).ok())
        .collect()
}

fn module_name(file: &Path) -> Option<String> {
    let stem = file.file_stem()?.to_string_lossy().into_owned();
    if stem == "mod" {
        let folder = file.parent()?.file_name()?;
        return Some(folder.to_string_lossy().into_owned());
    }
    Some(stem)
}

fn may_declare(declaring: &Path, text: &str, name: &str, file: &Path) -> bool {
    let below = declaring.with_extension("");
    let folders = [declaring.parent().unwrap_or(&below), &below];
    let places: Vec<PathBuf> = folders
        .iter()
        .flat_map(|folder| {
            [
                folder.join(format!("{name}.rs")),
                folder.join(name).join("mod.rs"),
            ]
        })
        .filter_map(|place| crate::canonical::simple(&place).ok())
        .collect();
    let is_nested = || {
        let is_mod = file.file_stem().is_some_and(|stem| stem == "mod");
        let folder = file.ancestors().nth(if is_mod { 2 } else { 1 });
        folder.is_some_and(|folder| {
            folders
                .iter()
                .filter_map(|start| folder.strip_prefix(start).ok())
                .any(|between| {
                    between.components().all(|part| {
                        let part = part.as_os_str().to_string_lossy();
                        text.split("mod ").skip(1).any(|rest| {
                            rest.trim_start_matches("r#")
                                .strip_prefix(&*part)
                                .is_some_and(|rest| rest.trim_start().starts_with('{'))
                        })
                    })
                })
        })
    };
    places.is_empty() || places.iter().any(|place| place == file) || is_nested()
}

fn is_named_as_code(line: &str, at: usize) -> bool {
    let start = line.floor_char_boundary(at.saturating_sub(LONGEST_CALL));
    let before = line.get(start..at).unwrap_or_default();
    let is_followed_by = |word: &str, sign: char| {
        let mut parts = before.split(word).skip(1);
        parts.any(|rest| rest.trim_start().starts_with(sign))
    };
    is_followed_by("path", '=') || is_followed_by("include", '!')
}

fn is_module(file: &Path, texts: &[(&PathBuf, String)]) -> bool {
    let Some(name) = module_name(file) else {
        return true;
    };
    let named = file
        .file_name()
        .map_or_else(String::new, |name| format!("{}\"", name.to_string_lossy()));
    texts
        .iter()
        .filter(|(path, _)| *path != file)
        .flat_map(|(path, text)| text.lines().map(move |line| (*path, text, line)))
        .any(|(declaring, text, line)| {
            let declares = line.split("mod ").skip(1).any(|rest| {
                rest.trim_start()
                    .trim_start_matches("r#")
                    .strip_prefix(&*name)
                    .is_some_and(|rest| {
                        !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                    })
            });
            (declares && may_declare(declaring, text, &name, file))
                || line
                    .match_indices(&named)
                    .any(|(at, _)| is_named_as_code(line, at))
        })
}

pub(super) fn only_text(
    files: &HashSet<PathBuf>,
    roots: &HashSet<PathBuf>,
    package_of: impl Fn(&Path) -> Option<PathBuf>,
) -> Vec<PathBuf> {
    let texts: Vec<(&PathBuf, String)> = files
        .iter()
        .filter(|file| file.extension().is_none_or(|extension| extension != "toml"))
        .filter_map(|file| Some((file, rasp_write::own_utf8(file)?)))
        .collect();
    let read: HashSet<PathBuf> = texts
        .iter()
        .filter(|(_, text)| READERS.iter().any(|reader| text.contains(reader)))
        .flat_map(|(file, text)| read_by(file, text, package_of(file).as_deref()))
        .collect();
    read.into_iter()
        .filter(|file| files.contains(file) && !roots.contains(file) && !is_module(file, &texts))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::only_text;

    #[test]
    fn a_file_that_generated_code_reads_as_text_is_not_compiled() {
        let folder = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(folder.path()).unwrap();
        let path = |name: &str| format!("{:?}", root.join(name));
        let first = "# [path = \"parts/named.rs\"] mod n ; pub static ALL : & [& [u8]] = & [";
        let generated = format!(
            "{first}{} include_bytes ! ({}) , include_bytes ! ({}) , include_str ! ({})] ;",
            " ".repeat(300),
            path("exercises/one.rs"),
            path("exercises/two.rs"),
            path("parts/named.rs"),
        );
        let files: HashSet<_> = [
            ("src/lib.rs", "pub mod parts;\n"),
            ("src/parts.rs", ""),
            ("out/made.rs", &generated),
            (
                "dev/Cargo.toml",
                "bin = [{ path = \"../exercises/one.rs\" }]\n",
            ),
            ("exercises/one.rs", ""),
            ("exercises/two.rs", ""),
            ("parts/named.rs", ""),
        ]
        .into_iter()
        .map(|(name, text)| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        })
        .collect();
        let roots = HashSet::from([root.join("src/lib.rs")]);
        let mut read = only_text(&files, &roots, |_| Some(root.clone()));
        read.sort();
        assert_eq!(
            read,
            ["exercises/one.rs", "exercises/two.rs"].map(|name| root.join(name))
        );
    }

    #[test]
    fn a_file_that_is_only_read_as_text_is_not_compiled() {
        let folder = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(folder.path()).unwrap();
        let files: HashSet<_> = [
            (
                "src/lib.rs",
                "#![doc = include_str!(\"snip.rs\")]\npub mod both;\n#[path = \"named.rs\"]\nmod other;\nconst A: &str = include_str!(\"both.rs\");\nconst B: &str = include_str!(\n    \"named.rs\"\n);\nconst C: &[u8] = include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/tpl/é.rs\"));\nconst D: &str = include_str!(\"main.rs\");\n",
            ),
            ("src/snip.rs", "pub mod kept;\nconst A: &str = include_str!(\"tpl/kept.rs\");\nmod deep {\n    mod inner;\n}\nconst B: &str = include_str!(\"snip/deep/inner.rs\");\n"),
            ("src/snip/deep/inner.rs", ""),
            ("src/tpl/kept.rs", ""),
            ("src/kept.rs", ""),
            ("src/both.rs", ""),
            ("src/named.rs", ""),
            ("src/main.rs", ""),
            ("tpl/é.rs", ""),
        ]
        .into_iter()
        .map(|(name, text)| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        })
        .collect();
        let roots = ["src/lib.rs", "src/main.rs"].map(|name| root.join(name));
        let mut read = only_text(&files, &HashSet::from(roots), |_| Some(root.clone()));
        read.sort();
        assert_eq!(
            read,
            ["src/snip.rs", "src/tpl/kept.rs", "tpl/é.rs"].map(|name| root.join(name))
        );
    }
}
