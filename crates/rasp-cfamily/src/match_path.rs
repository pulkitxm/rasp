/*! File name patterns and `.clang-format-ignore` files, ported from
`clang/lib/Format/MatchFilePath.cpp` and `clang/tools/clang-format/ClangFormat.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use rustc_hash::FxHashSet;
use std::path::{Component, Path, PathBuf};

#[must_use]
pub fn match_file_path(pattern: &[u8], file_path: &[u8]) -> bool {
    matches_rest(pattern, file_path, &mut FxHashSet::default())
}

fn matches_rest(pattern: &[u8], file_path: &[u8], failed: &mut FxHashSet<(usize, usize)>) -> bool {
    let (Some(&pattern_back), Some(&path_back)) = (pattern.last(), file_path.last()) else {
        return pattern.is_empty() && file_path.is_empty();
    };
    if !matches!(pattern_back, b'?' | b'*' | b']' | 0) && pattern_back != path_back {
        return false;
    }

    let mut i = 0;
    let mut j = 0;
    while let Some(&current) = file_path.get(j) {
        let Some(&symbol) = pattern.get(i) else {
            return false;
        };
        match symbol {
            b'\\' => {
                i += 1;
                if pattern.get(i) != Some(&current) {
                    return false;
                }
            }
            b'?' => {
                if current == b'/' {
                    return false;
                }
            }
            b'*' => {
                let starts_component = i
                    .checked_sub(1)
                    .is_none_or(|before| pattern.get(before) == Some(&b'/'));
                let stars = pattern.iter().skip(i).take_while(|&&byte| byte == b'*');
                let stars = stars.count();
                i += stars;
                let mut globstar = starts_component && stars == 2;
                let next_separator = file_path
                    .iter()
                    .skip(j)
                    .position(|&byte| byte == b'/')
                    .map(|position| j + position);
                let Some(mut after) = pattern.get(i) else {
                    return globstar || next_separator.is_none();
                };
                if *after != b'/' {
                    if *after == b'\\' {
                        i += 1;
                        let Some(escaped) = pattern.get(i) else {
                            return false;
                        };
                        after = escaped;
                    }
                    globstar = false;
                }
                let mut skipped_to_separator = false;
                if *after == b'/' {
                    if globstar {
                        i += 1;
                        if i == pattern.len() {
                            return path_back == b'/';
                        }
                    } else {
                        let Some(separator) = next_separator else {
                            return false;
                        };
                        j = separator;
                        skipped_to_separator = true;
                    }
                }
                if !skipped_to_separator {
                    let rest = pattern.get(i..).unwrap_or_default();
                    let mut path = file_path.get(j..).unwrap_or_default();
                    while let [first, after @ ..] = path
                        && (globstar || *first != b'/')
                    {
                        let place = (rest.len(), path.len());
                        if !failed.contains(&place) {
                            if matches_rest(rest, path, failed) {
                                return true;
                            }
                            failed.insert(place);
                        }
                        path = after;
                    }
                    return false;
                }
            }
            b'[' => {
                if let Some(close) = bracket_end(pattern, i) {
                    let set = pattern.get(i + 1..close).unwrap_or_default();
                    if current == b'/' || !matches_bracket(set, current) {
                        return false;
                    }
                    i = close + 1;
                    j += 1;
                    continue;
                }
                if current != b'[' {
                    return false;
                }
            }
            literal => {
                if current != literal {
                    return false;
                }
            }
        }
        i += 1;
        j += 1;
    }

    pattern.iter().skip(i).all(|&byte| byte == b'*')
}

fn bracket_end(pattern: &[u8], open: usize) -> Option<usize> {
    let set = pattern.get(open + 1..)?;
    if matches!(set, [] | [_] | [b'!', _]) {
        return None;
    }
    let length = set.iter().position(|byte| matches!(byte, b']' | b'/'))?;
    (set.get(length) == Some(&b']') && length > 0).then_some(open + 1 + length)
}

fn matches_bracket(set: &[u8], current: u8) -> bool {
    let (negated, mut set) = match set {
        [b'!', rest @ ..] => (true, rest),
        _ => (false, set),
    };
    let mut found = false;
    while !found && let [low, after @ ..] = set {
        if let [b'-', high, after @ ..] = after {
            found = low.cast_signed() <= current.cast_signed()
                && current.cast_signed() <= high.cast_signed();
            set = after;
        } else {
            found = current == *low;
            set = after;
        }
    }
    found != negated
}

fn is_same_directory(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(first), Ok(second)) = (std::fs::metadata(path), std::fs::metadata(".")) {
            return first.dev() == second.dev() && first.ino() == second.ino();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    false
}

pub fn current_directory() -> std::io::Result<PathBuf> {
    if let Some(pwd) = std::env::var_os("PWD").map(PathBuf::from)
        && pwd.is_absolute()
        && is_same_directory(&pwd)
    {
        return Ok(pwd);
    }
    std::env::current_dir()
}

#[must_use]
pub fn remove_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other),
        }
    }
    out
}

pub fn absolute_path(path: &Path) -> std::io::Result<PathBuf> {
    if path.is_absolute() {
        return Ok(remove_dots(path));
    }
    Ok(remove_dots(&current_directory()?.join(path)))
}

fn path_bytes(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        path.to_string_lossy().replace('\\', "/").into_bytes()
    }
}

fn anchored_pattern(directory: &[u8], pattern: &[u8]) -> Vec<u8> {
    let mut components: Vec<&[u8]> = Vec::new();
    for component in directory
        .split(|&byte| byte == b'/')
        .chain(pattern.split(|&byte| byte == b'/'))
    {
        match component {
            b"" | b"." => {}
            b".." => {
                components.pop();
            }
            _ => components.push(component),
        }
    }
    let root = directory.iter().take_while(|&&byte| byte == b'/').count();
    let mut out = vec![b'/'; root];
    out.extend_from_slice(&components.join(&b'/'));
    out
}

const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

fn trim(mut line: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = line
        && is_space(*first)
    {
        line = rest;
    }
    while let [rest @ .., last] = line
        && is_space(*last)
    {
        line = rest;
    }
    line
}

pub fn is_ignored(path: &Path) -> Result<bool, String> {
    if !path.is_file() {
        return Ok(false);
    }
    let Ok(absolute) = absolute_path(path) else {
        return Ok(false);
    };
    let Some(directory) = absolute
        .ancestors()
        .skip(1)
        .find(|directory| rasp_write::is_there(&directory.join(".clang-format-ignore")))
    else {
        return Ok(false);
    };
    let list = directory.join(".clang-format-ignore");
    let Some(patterns) = rasp_write::own_file(&list) else {
        return if rasp_write::is_there(&list) {
            Err(format!("cannot read {}", list.display()))
        } else {
            Ok(false)
        };
    };
    let directory = path_bytes(directory);
    let path_name = path_bytes(&absolute);
    let mut ignored = false;
    for line in patterns.split(|&byte| byte == b'\n') {
        let line = trim(line);
        if line.starts_with(b"#") {
            continue;
        }
        let (is_negated, pattern) = match line {
            [b'!', rest @ ..] => (true, trim(rest)),
            _ => (false, line),
        };
        if pattern.is_empty() {
            continue;
        }
        let matched = if pattern.starts_with(b"/") {
            match_file_path(pattern, &path_name)
        } else {
            match_file_path(&anchored_pattern(&directory, pattern), &path_name)
        };
        if matched {
            ignored = !is_negated;
        }
    }
    Ok(ignored)
}

#[cfg(test)]
mod tests {
    use super::{anchored_pattern, match_file_path};

    const MATCHING: &[(&str, &str)] = &[
        ("abc", "?*?"),
        ("abc", "???*"),
        ("abc", "*???"),
        ("abc", "???"),
        ("abc", "*"),
        ("abc", "ab[cd]"),
        ("abc", "ab[!de]"),
        ("a?", "a\\?"),
        ("\\", "[\\]"),
        ("a", "[!\\]"),
        (
            "foo
bar", "foo*",
        ),
        (
            "foo
bar
", "foo*",
        ),
        (
            "
", "*",
        ),
        ("abc", "abc"),
        ("AbC", "AbC"),
        ("usr/bin", "usr/bin"),
        ("usr\\bin", "usr\\\\bin"),
        ("test", "te*"),
        ("testÿ", "te*ÿ"),
        (
            "foo
bar", "foo*",
        ),
        ("z", "[az]"),
        ("a", "[aa]"),
        ("^", "[^az]"),
        ("[", "[[az]"),
        ("[", "["),
        ("[]", "[]"),
        ("[!", "[!"),
        ("[!]", "[!]"),
        ("c", "[b-d]"),
        ("y", "[b-dx-z]"),
        ("_", "[^-`]"),
        ("]", "[[-^]"),
        ("]", "[\\-^]"),
        ("-", "[b-]"),
        ("-", "[-b]"),
        ("-", "[-]"),
        ("c", "[!d-b]"),
        ("y", "[d-bx-z]"),
        ("_", "[d-b^-`]"),
        ("]", "[d-b[-^]"),
        ("b", "[b-b]"),
        ("\\", "[\\]"),
        ("[/]", "[/]"),
        ("\\", "[\\t]"),
        ("t", "[\\t]"),
        ("a\\b", "a[Z-^]b"),
        ("a[/-0]b", "a[/-0]b"),
        ("a[.-/]b", "a[.-/]b"),
        ("a\\b", "a[\\-^]b"),
        ("a\\b", "a[Z-\\]b"),
        ("[", "[[]"),
        ("&", "[a&&b]"),
        ("|", "[a||b]"),
        ("~", "[a~~b]"),
        (",", "[a-z+--A-Z]"),
        (".clang-format", "*"),
        (".git", "*git*"),
        (".gitignore", "*git*"),
        ("foo/bar", "foo*/*bar"),
        ("foo/bar", "*/*"),
        ("foo/bar", "*foo*\\/*bar*"),
        ("/", "**"),
        ("foo", "**"),
        ("/foo", "**"),
        ("foo/", "**"),
        ("foo/bar", "**"),
        ("/", "**/"),
        ("foo/", "**/"),
        ("/foo/", "**/"),
        ("foo/bar/", "**/"),
        ("/", "/**"),
        ("/foo", "/**"),
        ("/foo/", "/**"),
        ("/foo/bar", "/**"),
        ("foo", "**/foo"),
        ("/foo", "**/foo"),
        ("foo/bar", "**/bar"),
        ("/foo/bar", "**/foo/bar"),
        ("foo/bar/baz", "**/bar/baz"),
        ("abc/foo", "abc/**"),
        ("abc/foo/", "abc/**"),
        ("abc/foo/bar", "abc/**"),
        ("a/b", "a/**/b"),
        ("a/x/b", "a/**/b"),
        ("a/x/y/b", "a/**/b"),
    ];

    const DIFFERENT: &[(&str, &str)] = &[
        ("abc", "ab[de]"),
        ("a", "??"),
        ("a", "b"),
        ("a\\", "a\\"),
        ("\\", "[!\\]"),
        (
            "
foo", "foo*",
        ),
        ("AbC", "abc"),
        ("abc", "AbC"),
        ("z", "[!az]"),
        ("]", "[!]]"),
        ("c", "[!b-d]"),
        ("y", "[!b-dx-z]"),
        ("#", "[!-#]"),
        ("-", "[!--.]"),
        ("-", "[!b-]"),
        ("-", "[!-b]"),
        ("-", "[!-]"),
        ("c", "[d-b]"),
        ("y", "[!d-bx-z]"),
        ("/", "[/]"),
        ("	", "[\\t]"),
        ("a/b", "a[.-0]b"),
        ("a/b", "a[/-0]b"),
        ("a/b", "a[.-/]b"),
        (".", "[a-z--/A-Z]"),
        ("foo/bar", "foo*"),
        ("foo/bar", "foo?bar"),
        ("foo/bar", "foo*bar"),
        ("foobar", "foo*/*"),
        ("foo\\", "foo*\\"),
        ("a/x/b", "a**/b"),
        ("a/x/b", "a/**b"),
    ];

    #[test]
    fn many_stars_take_no_longer_than_one() {
        let pattern = format!("{}*b*c", "*a".repeat(30));
        let path = format!("{}.c", "a".repeat(200));
        assert!(!match_file_path(pattern.as_bytes(), path.as_bytes()));
        let path = format!("{}b.c", "a".repeat(200));
        assert!(match_file_path(pattern.as_bytes(), path.as_bytes()));
    }

    #[test]
    fn a_pattern_keeps_the_root_of_its_folder() {
        for folder in ["/work", "C:/work", "//?/C:/work", "//server/share/work"] {
            let pattern = anchored_pattern(folder.as_bytes(), b"gen/../out/*.c");
            let inside = format!("{folder}/out/a.c");
            let outside = format!("{folder}/gen/a.c");
            assert!(match_file_path(&pattern, inside.as_bytes()), "{inside}");
            assert!(!match_file_path(&pattern, outside.as_bytes()), "{outside}");
        }
    }

    #[test]
    fn matches_file_paths() {
        for (path, pattern) in MATCHING {
            assert!(
                match_file_path(pattern.as_bytes(), path.as_bytes()),
                "{path} {pattern}"
            );
        }
        for (path, pattern) in DIFFERENT {
            assert!(
                !match_file_path(pattern.as_bytes(), path.as_bytes()),
                "{path} {pattern}"
            );
        }
    }
}
