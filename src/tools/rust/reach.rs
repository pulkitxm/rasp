use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

const STARTS: [&str; 3] = ["crate::", "super::", "self::"];

fn is_in_a_name(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|letter: char| !is_in_a_name(letter));
    words.filter(|word| !word.is_empty())
}

struct File {
    path: PathBuf,
    is_root: bool,
    modules: BTreeSet<String>,
    words: BTreeSet<String>,
    paths: BTreeSet<String>,
    heads: BTreeSet<String>,
    macros: BTreeSet<String>,
    calls: BTreeSet<String>,
    included: BTreeSet<String>,
    gives_all: bool,
    is_below: bool,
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

fn inline_modules(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for at in places_of(text, "mod") {
        let rest = after(text, at + "mod".len()).trim_start();
        let rest = rest.trim_start_matches(is_in_a_name).trim_start();
        if !rest.starts_with('{') || found.last().is_some_and(|last| last.contains(&at)) {
            continue;
        }
        let mut depth = 0_usize;
        let length = rest.find(|letter: char| {
            match letter {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ => return false,
            }
            depth == 0
        });
        let start = text.len() - rest.len();
        found.push(at..length.map_or(start, |length| start + length));
    }
    found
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
    let modules = inline_modules(text);
    let is_inside = |at: usize| modules.iter().any(|module| module.contains(&at));
    let mut found = BTreeSet::new();
    for start in starts {
        for (at, _) in text.match_indices(start) {
            let before = text.get(..at).unwrap_or_default();
            let path = path_at(text.get(at + start.len()..).unwrap_or_default());
            let is_of_this_file = start == "self::"
                || start == "super::" && is_inside(at) && !path.starts_with("super::");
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

fn before(text: &str, at: usize) -> &str {
    text.get(..at).unwrap_or_default()
}

fn after(text: &str, at: usize) -> &str {
    text.get(at..).unwrap_or_default()
}

fn word_before(text: &str) -> &str {
    let rest = text.trim_end_matches(is_in_a_name);
    after(text, rest.len())
}

fn word_after(text: &str) -> &str {
    let text = text.trim_start();
    before(
        text,
        text.len() - text.trim_start_matches(is_in_a_name).len(),
    )
}

fn places_of<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.match_indices(name)
        .map(|(at, _)| at)
        .filter(|at| !before(text, *at).ends_with(is_in_a_name))
        .filter(|at| !after(text, at + name.len()).starts_with(is_in_a_name))
}

fn imports(text: &str) -> impl Iterator<Item = &str> {
    places_of(text, "use").map(|at| {
        let tree = after(text, at + "use".len());
        before(tree, tree.find(';').unwrap_or(tree.len()))
    })
}

fn is_of_rust(path: &str) -> bool {
    let first = path.trim_start().trim_start_matches("::");
    ["std::", "core::", "alloc::"]
        .iter()
        .any(|start| first.starts_with(start))
}

fn heads_in(text: &str) -> BTreeSet<String> {
    let steps = text
        .match_indices("::")
        .map(|(at, _)| word_before(before(text, at).trim_end()));
    imports(text)
        .filter(|tree| !is_of_rust(tree))
        .flat_map(words)
        .chain(steps)
        .map(ToOwned::to_owned)
        .collect()
}

fn has_a_glob(text: &str) -> bool {
    let modules = inline_modules(text);
    let start = text.as_ptr().addr();
    let mut globs = imports(text).filter(|tree| tree.contains('*') && !is_of_rust(tree));
    globs.any(|tree| {
        let at = tree.as_ptr().addr() - start;
        !(tree.trim_start().starts_with("super::")
            && modules.iter().any(|module| module.contains(&at)))
    })
}

fn included_in(text: &str) -> BTreeSet<String> {
    places_of(text, "include")
        .filter_map(|at| {
            let rest = after(text, at + "include".len()).trim_start();
            let rest = rest.strip_prefix('!')?;
            let name = before(rest, rest.find(')')?).rsplit('"').nth(1)?;
            Some(name.rsplit(['/', '\\']).next()?.to_owned())
        })
        .collect()
}

fn macros_in(text: &str) -> BTreeSet<String> {
    places_of(text, "macro_rules")
        .map(|at| {
            word_after(
                after(text, at + "macro_rules".len())
                    .trim_start()
                    .trim_start_matches('!'),
            )
        })
        .map(ToOwned::to_owned)
        .collect()
}

fn calls_in(text: &str) -> BTreeSet<String> {
    text.match_indices('!')
        .map(|(at, _)| word_before(before(text, at)).to_owned())
        .collect()
}

fn names_of_crates(text: &str) -> impl Iterator<Item = (bool, &str, &str)> {
    places_of(text, "extern").filter_map(move |at| {
        let item = after(text, at + "extern".len()).trim_start();
        let item = item.strip_prefix("crate ")?;
        let item = before(item, item.find(';')?);
        let attributes = before(text, at).rfind([';', '}']).map_or(0, |end| end + 1);
        let takes_macros = before(after(text, attributes), at - attributes).contains("macro_use");
        let name = word_after(item);
        let other = item
            .split_once(" as ")
            .map_or(name, |(_, other)| other.trim());
        Some((takes_macros, name, other))
    })
}

fn names_of_files(text: &str) -> impl Iterator<Item = (String, String)> {
    places_of(text, "path").filter_map(move |at| {
        let value = after(text, at + "path".len())
            .trim_start()
            .strip_prefix('=')?;
        let value = value.trim_start().strip_prefix('"')?;
        let (file, rest) = value.split_once('"')?;
        let name = after(rest, places_of(rest, "mod").next()? + "mod".len());
        Some((module_of(Path::new(file)), word_after(name).to_owned()))
    })
}

impl File {
    fn read(path: &Path, text: Option<&str>, root: &Path, library: Option<&str>) -> Self {
        Self {
            path: path.to_path_buf(),
            is_root: path == root,
            modules: BTreeSet::from([module_of(path)]),
            words: text.map_or_default(without_modules),
            paths: text.map_or_default(|text| paths_in(text, library)),
            heads: text.map_or_default(heads_in),
            macros: text.map_or_default(macros_in),
            calls: text.map_or_default(calls_in),
            included: text.map_or_default(included_in),
            gives_all: text.is_some_and(has_a_glob),
            is_below: text.is_some_and(|text| places_of(text, "super").next().is_some()),
        }
    }

    fn is_included_in(&self, used: &Self) -> bool {
        let name = self.path.file_name().unwrap_or_default();
        used.included.contains(&*name.to_string_lossy())
    }

    fn uses(&self, used: &Self) -> bool {
        let mut names = self.paths.iter();
        names.any(|name| name == "*" || used.modules.contains(name) || used.words.contains(name))
            || !self.heads.is_disjoint(&used.modules)
            || !self.calls.is_disjoint(&used.macros)
            || self.is_included_in(used)
            || used.gives_all && (self.is_below || used.is_root && !self.paths.is_empty())
    }
}

pub(super) fn reached(
    files: &BTreeSet<PathBuf>,
    root: &Path,
    library: Option<&str>,
    wanted: &BTreeSet<&str>,
) -> BTreeSet<PathBuf> {
    let texts: Vec<_> = files
        .iter()
        .map(|path| (path, rasp_write::own_text(path)))
        .collect();
    let all = || texts.iter().filter_map(|(_, text)| text.as_deref());
    let mut wanted = wanted.clone();
    if all().any(|text| text.contains("mod $")) {
        return files.clone();
    }
    let mut library = library;
    for (takes_macros, name, other) in all().flat_map(names_of_crates) {
        if name == "self" {
            library = library.or(Some(other));
        }
        if wanted.contains(name) {
            if takes_macros {
                return files.clone();
            }
            _ = wanted.insert(other);
        }
    }
    let mut left = Vec::new();
    let mut open = Vec::new();
    for (path, text) in &texts {
        let file = File::read(path, text.as_deref(), root, library);
        let is_reached = text
            .as_ref()
            .is_none_or(|text| words(text).any(|word| wanted.contains(word)));
        if is_reached { &mut open } else { &mut left }.push(file);
    }
    for (file, name) in all().flat_map(names_of_files) {
        for known in open.iter_mut().chain(&mut left) {
            if known.modules.contains(&file) {
                _ = known.modules.insert(name.clone());
            }
        }
    }
    let mut found = BTreeSet::new();
    while let Some(used) = open.pop() {
        open.extend(left.extract_if(.., |file| file.uses(&used)));
        _ = found.insert(used.path);
    }
    found
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::{path_at, paths_in, reached};

    fn reached_in(dir: &Path, root: &str, files: &[(&str, &str)]) -> Vec<String> {
        let paths = files.iter().map(|(name, text)| {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        });
        let found = reached(
            &paths.collect(),
            &dir.join(root),
            None,
            &BTreeSet::from(["tea"]),
        );
        let names = found.iter().filter_map(|path| path.strip_prefix(dir).ok());
        names
            .map(|name| name.to_string_lossy().replace('\\', "/"))
            .collect()
    }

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
                "use std::fmt;\nconst A: u8 = 1;\nmod tests {\n    use super::*;\n}\n",
            ),
            ("near.rs", "use crate::alone::A;\n"),
            (
                "pour.rs",
                "pub fn pour(cup: crate::Cup) -> u8 { cup.size }\n",
            ),
            ("serve.rs", "use crate::pour::pour;\n"),
        ];
        assert_eq!(
            reached_in(dir.path(), "lib.rs", &files),
            ["lib.rs", "pour.rs", "serve.rs"]
        );
    }

    const SERVED: &str = "pub fn cups(tea: &crate::Tea) -> u8 { tea.cups }\n";

    fn assert_reached(what: &str, files: &[(&str, &str)]) {
        let dir = tempfile::tempdir().unwrap();
        let found = reached_in(dir.path(), "lib.rs", files);
        let missed = files
            .iter()
            .filter(|(name, _)| {
                *name != "lib.rs" || !["another file name", "glob above"].contains(&what)
            })
            .find(|(name, _)| !found.iter().any(|path| path == name));
        assert!(missed.is_none(), "{what}: {missed:?}");
    }

    #[test]
    fn every_way_from_one_file_to_another_is_followed() {
        for (what, files) in [
            (
                "glob",
                vec![
                    ("lib.rs", "mod served;\npub use tea::*;\n"),
                    ("served.rs", SERVED),
                ],
            ),
            (
                "prelude",
                vec![
                    (
                        "lib.rs",
                        "mod served;\npub mod prelude { pub use tea::{pot::*, cup}; }\n",
                    ),
                    ("served.rs", "use crate::prelude::Tea;\n"),
                ],
            ),
            (
                "glob of a glob",
                vec![
                    ("lib.rs", "mod inner;\nmod served;\npub use inner::*;\n"),
                    ("inner.rs", "pub use tea::*;\n"),
                    ("served.rs", SERVED),
                ],
            ),
            (
                "relative path",
                vec![
                    ("lib.rs", "mod pour;\nfn a() -> u8 { pour::pour().cups }\n"),
                    ("pour.rs", "pub fn pour() -> tea::Tea { tea::tea() }\n"),
                ],
            ),
            (
                "relative import",
                vec![
                    ("lib.rs", "mod pour;\nuse pour::{\n    cup, pour\n};\n"),
                    ("pour.rs", "pub fn pour() -> tea::Tea { tea::tea() }\n"),
                ],
            ),
            (
                "another name",
                vec![
                    ("lib.rs", "extern crate tea as leaf;\nmod served;\n"),
                    ("served.rs", "pub fn cups(tea: &leaf::Tea) {}\n"),
                ],
            ),
            (
                "macros of the crate",
                vec![
                    ("lib.rs", "#[macro_use]\nextern crate tea;\nmod served;\n"),
                    ("served.rs", "pub fn cups() -> u8 { brew!() }\n"),
                ],
            ),
            (
                "own macro",
                vec![
                    (
                        "lib.rs",
                        "macro_rules! brew { () => { tea::tea() }; }\nmod served;\n",
                    ),
                    ("served.rs", "pub fn cups() -> u8 { brew!().cups }\n"),
                ],
            ),
            (
                "another file name",
                vec![
                    ("lib.rs", "#[path = \"imp.rs\"]\nmod pour;\nmod served;\n"),
                    ("imp.rs", "pub use tea::*;\n"),
                    ("served.rs", "pub fn cups(tea: &crate::pour::Tea) {}\n"),
                ],
            ),
        ] {
            assert_reached(what, &files);
        }
    }

    #[test]
    fn a_way_that_is_hard_to_read_is_followed_too() {
        for (what, files) in [
            (
                "below a module",
                vec![
                    ("lib.rs", "mod served;\npub use tea::Tea;\n"),
                    (
                        "served.rs",
                        "mod sealed { pub trait A {} }\npub fn cups(tea: &super::Tea) {}\n",
                    ),
                ],
            ),
            (
                "included",
                vec![
                    ("lib.rs", "use tea::Tea;\ninclude!(\"part.rs\");\n"),
                    ("part.rs", "pub fn cups(tea: &Tea) {}\n"),
                ],
            ),
            (
                "own name",
                vec![
                    (
                        "lib.rs",
                        "extern crate self as kit;\nmod served;\npub use tea::Tea;\n",
                    ),
                    ("served.rs", "pub fn cups(tea: &kit::Tea) {}\n"),
                ],
            ),
            (
                "glob of an import",
                vec![
                    (
                        "lib.rs",
                        "mod served;\nuse tea::prelude;\npub use prelude::*;\n",
                    ),
                    ("served.rs", SERVED),
                ],
            ),
            (
                "modules of a macro",
                vec![
                    (
                        "lib.rs",
                        "macro_rules! all { ($name:ident) => { mod $name; pub use $name::*; }; }\nall!(pour);\nall!(served);\n",
                    ),
                    ("pour.rs", "pub use tea::*;\n"),
                    ("served.rs", SERVED),
                ],
            ),
            (
                "glob above",
                vec![
                    ("lib.rs", "mod pot;\n"),
                    ("pot/mod.rs", "mod served;\nuse tea::*;\n"),
                    ("pot/served.rs", "pub fn cups(tea: &super::Tea) {}\n"),
                ],
            ),
        ] {
            assert_reached(what, &files);
        }
    }

    #[test]
    fn a_glob_of_something_else_leads_nowhere() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            (
                "lib.rs",
                "mod served;\nuse std::io::prelude::*;\npub fn a() -> u8 { tea::tea() }\n",
            ),
            ("served.rs", "use crate::other::B;\nuse std::{io, lib};\n"),
        ];
        assert_eq!(reached_in(dir.path(), "lib.rs", &files), ["lib.rs"]);
    }
}
