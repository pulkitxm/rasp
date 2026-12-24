use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use rayon::prelude::*;

use super::mirror::Mirror;
use super::rust::{
    CONFIGS, config_of, edition, file_dir, finished, format, ignored_by_config, resolve,
    without_nightly_options,
};

const BATCH: usize = 32;

const CANARY: &str = "fn  canary( ){}\n";

type Source<'a> = (&'a Path, &'a str);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Group {
    rustfmt: PathBuf,
    edition: Option<String>,
    config: Option<PathBuf>,
}

pub(crate) fn format_all(files: &[Source<'_>]) -> Vec<Result<String>> {
    let formatted = together(files).unwrap_or_default();
    files
        .par_iter()
        .enumerate()
        .map(|(at, (path, text))| {
            formatted.get(&at).map_or_else(
                || format(path, text),
                |(rustfmt, formatted)| finished(rustfmt, path, text, formatted.clone()),
            )
        })
        .collect()
}

fn together(files: &[Source<'_>]) -> Option<HashMap<usize, (PathBuf, String)>> {
    let groups = groups(files);
    let members: Vec<usize> = groups.values().flatten().copied().collect();
    let texts: Vec<Cow<'_, str>> = members
        .iter()
        .filter_map(|at| files.get(*at))
        .map(|(_, text)| as_rustc_reads(text))
        .collect();
    let sources: Vec<Source<'_>> = members
        .iter()
        .filter_map(|at| files.get(*at))
        .zip(&texts)
        .map(|((path, _), text)| (*path, &**text))
        .collect();
    let mirror = mirror(&sources)?;
    let mut start = 0;
    let mut batches: Vec<(&Group, Vec<usize>)> = Vec::new();
    for (group, members) in &groups {
        let places: Vec<usize> = (start..start + members.len()).collect();
        batches.extend(places.chunks(BATCH).map(|batch| (group, batch.to_vec())));
        start += members.len();
    }
    let formatted: Vec<(usize, PathBuf, String)> = batches
        .into_par_iter()
        .flat_map_iter(|(group, batch)| {
            run(&mirror, &sources, group, &batch)
                .into_iter()
                .map(|(place, text)| (place, group.rustfmt.clone(), text))
        })
        .collect();
    Some(
        formatted
            .into_iter()
            .filter_map(|(place, rustfmt, text)| Some((*members.get(place)?, (rustfmt, text))))
            .collect(),
    )
}

fn groups(files: &[Source<'_>]) -> BTreeMap<Group, Vec<usize>> {
    let found: Vec<(usize, Group)> = files
        .par_iter()
        .enumerate()
        .filter(|(_, (path, text))| !names_a_module_file(text) && !ignored_by_config(path))
        .filter_map(|(at, (path, _))| {
            let rustfmt = resolve(&file_dir(path)).ok()?;
            let group = Group {
                rustfmt,
                edition: edition(path),
                config: config_of(path),
            };
            Some((at, group))
        })
        .collect();
    let mut groups: BTreeMap<Group, Vec<usize>> = BTreeMap::new();
    for (at, group) in found {
        groups.entry(group).or_default().push(at);
    }
    groups.retain(|_, members| members.len() > 1);
    groups
}

fn as_rustc_reads(text: &str) -> Cow<'_, str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains("\r\n") {
        Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

fn names_a_module_file(text: &str) -> bool {
    let word = |c: char| c == '_' || c.is_alphanumeric();
    text.match_indices("mod").any(|(at, found)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text.get(at + found.len()..).unwrap_or_default();
        if before.is_some_and(word) || after.starts_with(word) {
            return false;
        }
        let name = after.trim_start();
        let name = name.strip_prefix("r#").unwrap_or(name);
        let body = name.trim_start_matches(word);
        body.len() == name.len() || !body.trim_start().starts_with('{')
    })
}

fn mirror(files: &[Source<'_>]) -> Option<Mirror> {
    if files.is_empty() {
        return None;
    }
    let mirror = Mirror::new(files).ok()?;
    let named = |dir: &Path| CONFIGS.map(|name| dir.join(name));
    if mirror
        .root()
        .ancestors()
        .flat_map(named)
        .any(|config| config.exists())
    {
        return None;
    }
    let mut folders = BTreeSet::new();
    for (path, _) in files {
        for dir in std::path::absolute(path).ok()?.ancestors().skip(1) {
            if !folders.insert(dir.to_path_buf()) {
                break;
            }
        }
    }
    for config in folders.iter().flat_map(|dir| named(dir)) {
        if config.is_file() {
            mirror.copy(&config).ok()?;
        }
    }
    Some(mirror)
}

fn run(
    mirror: &Mirror,
    sources: &[Source<'_>],
    group: &Group,
    batch: &[usize],
) -> Vec<(usize, String)> {
    if batch.len() < 2 {
        return Vec::new();
    }
    match run_once(mirror, sources, group, batch) {
        Ok(Some(formatted)) => return formatted,
        Ok(None) => {}
        Err(_) => return Vec::new(),
    }
    let (left, right) = batch.split_at(batch.len().div_euclid(2));
    let (mut formatted, rest) = rayon::join(
        || run(mirror, sources, group, left),
        || run(mirror, sources, group, right),
    );
    formatted.extend(rest);
    formatted
}

fn run_once(
    mirror: &Mirror,
    sources: &[Source<'_>],
    group: &Group,
    batch: &[usize],
) -> Result<Option<Vec<(usize, String)>>> {
    let targets: Vec<(usize, PathBuf)> = batch
        .iter()
        .filter_map(|place| Some((*place, mirror.root().join(mirror.targets.get(*place)?))))
        .collect();
    for (place, target) in &targets {
        if let Some((_, text)) = sources.get(*place) {
            std::fs::write(target, text)?;
        }
    }
    let canary = tempfile::Builder::new()
        .prefix("canary")
        .suffix(".rs")
        .tempfile_in(mirror.root())?
        .into_temp_path();
    std::fs::write(&canary, CANARY)?;
    let first = batch.first().and_then(|place| sources.get(*place));
    let mut command = Command::new(&group.rustfmt);
    _ = command
        .args(["--emit=files", "--quiet"])
        .args(
            group
                .edition
                .iter()
                .map(|edition| format!("--edition={edition}")),
        )
        .args(targets.iter().map(|(_, target)| target))
        .arg(&canary)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .current_dir(first.map_or_else(|| mirror.cwd(), |(path, _)| file_dir(path)));
    let limits = crate::child::Limits::per_batch(batch.len());
    let output = crate::child::output(&mut command, None, limits)?;
    if !output.status.success() || std::fs::read_to_string(&canary)? == CANARY {
        return Ok(None);
    }
    drop(without_nightly_options(&String::from_utf8_lossy(
        &output.stderr,
    )));
    targets
        .into_iter()
        .map(|(place, target)| Ok((place, std::fs::read_to_string(target)?)))
        .collect::<Result<_>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::rust::{can_format, format};
    use super::{format_all, names_a_module_file, together};

    #[test]
    fn a_batch_prints_what_each_file_prints_alone() {
        if !can_format() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (name, text) in [
            (
                "Cargo.toml",
                "[package]\nname = \"a\"\nedition = \"2024\"\n",
            ),
            (
                "old/Cargo.toml",
                "[package]\nname = \"b\"\nedition = \"2015\"\n",
            ),
            ("wide/rustfmt.toml", "tab_spaces = 8\n"),
            ("skips/.rustfmt.toml", "ignore = [\"a.rs\"]\n"),
            ("off/rustfmt.toml", "disable_all_formatting = true\n"),
            ("windows/rustfmt.toml", "newline_style = \"Windows\"\n"),
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let good = "use b::{c,a};\nfn  f( ){\nlet x=1 ;\n}";
        let sources = [
            ("a.rs", good),
            ("b.rs", "fn  a( ) {}\n"),
            ("broken.rs", "fn {{{ let\n"),
            ("lib.rs", "mod a;\nmod missing;\nfn  g( ){}\n"),
            ("inline.rs", "mod  a{ fn  g( ){} }\n"),
            ("old/async.rs", "fn async( ) { }\n"),
            ("old/other.rs", "fn  other( ) { }\n"),
            ("new_async.rs", "fn async( ) { }\n"),
            ("wide/b c.rs", good),
            ("skips/a.rs", good),
            ("skips/b.rs", good),
            ("off/a.rs", good),
            ("off/b.rs", good),
            ("windows/a.rs", good),
            ("generated.rs", "// @generated\nfn  h( ){}\n"),
            ("empty.rs", ""),
            ("crlf.rs", "fn  a( ){}\r\nfn b( ) {}\r\n"),
            ("kept.rs", "#![rustfmt::skip]\nfn  k( ){}\n"),
            ("bom.rs", "\u{feff}fn  m( ){}\n"),
            ("formatted_crlf.rs", "fn a() {}\r\n"),
            ("formatted_bom.rs", "\u{feff}fn m() {}\n"),
            (
                "letters.rs",
                "const A:&str=\"h\u{e9}llo \u{4e16}\u{754c}\";",
            ),
            (
                "comment.rs",
                "trait A<T>\nwhere\n    T: Copy, // one\n    // two\n{\n}\n",
            ),
        ];
        let paths = sources.map(|(name, _)| root.join(name));
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .zip(sources)
            .map(|(path, (_, text))| (path.as_path(), text))
            .collect();
        let known = |result: anyhow::Result<String>| result.map_err(|error| error.to_string());
        let batched: Vec<_> = format_all(&files).into_iter().map(known).collect();
        for ((path, text), batched) in files.iter().zip(&batched) {
            assert_eq!(batched, &known(format(path, text)), "{}", path.display());
        }
        let failed: Vec<&str> = sources
            .iter()
            .zip(&batched)
            .filter(|(_, result)| result.is_err())
            .map(|((name, _), _)| *name)
            .collect();
        assert_eq!(
            failed,
            ["broken.rs", "new_async.rs", "skips/a.rs", "comment.rs"]
        );
        let ignored = crate::skipped::RUSTFMT_IGNORE;
        assert_eq!(
            batched
                .iter()
                .filter(|result| result.as_ref().is_err_and(|reason| reason == ignored))
                .count(),
            1
        );
        let shared = together(&files).unwrap();
        let off = sources.iter().position(|(name, _)| *name == "off/b.rs");
        let crlf = sources.iter().position(|(name, _)| *name == "crlf.rs");
        assert!(crlf.is_some_and(|crlf| shared.contains_key(&crlf)));
        assert!(!shared.contains_key(&3));
        assert!(off.is_some_and(|off| shared.contains_key(&off)));
    }

    #[test]
    fn a_file_that_names_another_file_as_its_module_is_seen() {
        for text in [
            "mod a;",
            "pub(crate) mod  r#type ;",
            "x! { mod a; }",
            "mod $name;",
            "mod /* b */ a;",
            "mod",
        ] {
            assert!(names_a_module_file(text), "{text}");
        }
        for text in [
            "mod tests {\n}",
            "mod r#type{}",
            "let model = modify(a_mod);",
            "",
        ] {
            assert!(!names_a_module_file(text), "{text}");
        }
    }
}
