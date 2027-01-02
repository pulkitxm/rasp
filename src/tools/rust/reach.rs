use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const STARTS: [&str; 3] = ["crate::", "super::", "self::"];

fn is_in_a_name(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|letter: char| !is_in_a_name(letter));
    words.filter(|word| !word.is_empty())
}

struct File<'a> {
    path: &'a PathBuf,
    module: String,
    words: BTreeSet<String>,
    paths: BTreeSet<String>,
}

fn module_of(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default();
    let name = if name == "mod" {
        path.parent().and_then(Path::file_name).unwrap_or(name)
    } else {
        name
    };
    name.to_string_lossy().into_owned()
}

fn without_modules(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut is_named = false;
    for word in words(text) {
        if !is_named {
            _ = found.insert(word.to_owned());
        }
        is_named = word == "mod";
    }
    found
}

fn starts_a_module(text: &str) -> usize {
    let mut modules = text.match_indices("mod ").filter(|(at, name)| {
        let after = text.get(at + name.len()..).unwrap_or_default();
        after
            .trim_start()
            .trim_start_matches(is_in_a_name)
            .trim_start()
            .starts_with('{')
    });
    modules.next().map_or(text.len(), |(at, _)| at)
}

fn path_at(text: &str) -> &str {
    let mut depth = 0_usize;
    let end = text.find(|letter: char| {
        match letter {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            '*' | ':' => {}
            ',' => return depth == 0,
            _ if is_in_a_name(letter) => {}
            _ => return depth == 0 || !letter.is_whitespace(),
        }
        false
    });
    end.and_then(|end| text.get(..end)).unwrap_or(text)
}

fn paths_in(text: &str, library: Option<&str>) -> BTreeSet<String> {
    let library = library.map(|name| format!("{name}::"));
    let starts = STARTS.into_iter().chain(library.as_deref());
    let inner = starts_a_module(text);
    let mut found = BTreeSet::new();
    for start in starts {
        for (at, _) in text.match_indices(start) {
            let before = text.get(..at).unwrap_or_default();
            let path = path_at(text.get(at + start.len()..).unwrap_or_default());
            let is_of_this_file = start == "self::"
                || start == "super::" && at > inner && !path.starts_with("super::");
            if before.ends_with(is_in_a_name) || is_of_this_file {
                continue;
            }
            found.extend(words(path).map(ToOwned::to_owned));
            if path.contains('*') {
                _ = found.insert("*".to_owned());
            }
        }
    }
    found
}

pub(super) fn reached(
    files: &BTreeSet<PathBuf>,
    library: Option<&str>,
    is_wanted: impl Fn(&str) -> bool,
) -> BTreeSet<PathBuf> {
    let mut left = Vec::new();
    let mut open = Vec::new();
    for path in files {
        let text = rasp_write::own_text(path);
        let file = File {
            path,
            module: module_of(path),
            words: text.as_deref().map_or_default(without_modules),
            paths: text
                .as_deref()
                .map_or_default(|text| paths_in(text, library)),
        };
        let is_reached = text.is_none_or(|text| words(&text).any(&is_wanted));
        if is_reached { &mut open } else { &mut left }.push(file);
    }
    let mut found = BTreeSet::new();
    while let Some(used) = open.pop() {
        _ = found.insert(used.path.clone());
        let uses = |file: &mut File<'_>| {
            let mut names = file.paths.iter();
            names.any(|name| name == "*" || *name == used.module || used.words.contains(name))
        };
        open.extend(left.extract_if(.., uses));
    }
    found
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{path_at, paths_in, reached};

    #[test]
    fn a_path_ends_where_the_code_goes_on() {
        for (text, path) in [
            ("Tea) -> u8", "Tea"),
            ("{a, b::{c,\n d}};\nlet e", "{a, b::{c,\n d}}"),
            ("prelude::*;", "prelude::*"),
            ("Tea, other: u8", "Tea"),
        ] {
            assert_eq!(path_at(text), path, "{text}");
        }
    }

    #[test]
    fn the_paths_of_tests_inside_a_file_stay_in_it() {
        let text = "use super::pot;\nmod tests {\n    use super::*;\n    use super::super::cup;\n}";
        let wanted = ["cup", "pot", "super"].map(ToOwned::to_owned);
        assert_eq!(paths_in(text, None), BTreeSet::from(wanted));
    }

    #[test]
    fn a_file_reaches_a_crate_through_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            (
                "lib.rs",
                "mod alone;\nmod pour;\nmod serve;\npub use tea::Cup;\n",
            ),
            (
                "alone.rs",
                "const A: u8 = 1;\nmod tests {\n    use super::*;\n}\n",
            ),
            ("near.rs", "use crate::alone::A;\n"),
            (
                "pour.rs",
                "pub fn pour(cup: crate::Cup) -> u8 { cup.size }\n",
            ),
            ("serve.rs", "use crate::pour::pour;\n"),
        ]
        .map(|(name, text)| {
            let path = dir.path().join(name);
            std::fs::write(&path, text).unwrap();
            path
        });
        let found = reached(&BTreeSet::from(files), None, |word| word == "tea");
        let names = found.iter().filter_map(|path| path.file_name()?.to_str());
        assert_eq!(names.collect::<Vec<_>>(), ["lib.rs", "pour.rs", "serve.rs"]);
    }
}
