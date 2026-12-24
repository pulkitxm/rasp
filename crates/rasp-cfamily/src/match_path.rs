/*! File name patterns and `.clang-format-ignore` files, ported from
`clang/lib/Format/MatchFilePath.cpp` and `clang/tools/clang-format/ClangFormat.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::path::{Component, Path, PathBuf};

#[must_use]
pub fn match_file_path(pattern: &[u8], file_path: &[u8]) -> bool {
    let (Some(&pattern_back), Some(&path_back)) = (pattern.last(), file_path.last()) else {
        return pattern.is_empty() && file_path.is_empty();
    };
    if !matches!(pattern_back, b'?' | b'*' | b']' | 0) && pattern_back != path_back {
        return false;
    }

    let end_of_pattern = pattern.len();
    let end = file_path.len();
    let mut i = 0;
    let mut j = 0;
    while j < end {
        if i == end_of_pattern {
            return false;
        }
        let current = file_path[j];
        match pattern[i] {
            b'\\' => {
                i += 1;
                if i == end_of_pattern || current != pattern[i] {
                    return false;
                }
            }
            b'?' => {
                if current == b'/' {
                    return false;
                }
            }
            b'*' => {
                let mut globstar = i == 0 || pattern[i - 1] == b'/';
                let first_star = i;
                while i < end_of_pattern && pattern[i] == b'*' {
                    i += 1;
                }
                if i - first_star != 2 {
                    globstar = false;
                }
                let next_separator = file_path[j..]
                    .iter()
                    .position(|&byte| byte == b'/')
                    .map(|position| j + position);
                if i == end_of_pattern {
                    return globstar || next_separator.is_none();
                }
                if pattern[i] != b'/' {
                    if pattern[i] == b'\\' {
                        i += 1;
                        if i == end_of_pattern {
                            return false;
                        }
                    }
                    globstar = false;
                }
                let mut skipped_to_separator = false;
                if pattern[i] == b'/' {
                    if globstar {
                        i += 1;
                        if i == end_of_pattern {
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
                    let rest = &pattern[i..];
                    while j < end && (globstar || file_path[j] != b'/') {
                        if match_file_path(rest, &file_path[j..]) {
                            return true;
                        }
                        j += 1;
                    }
                    return false;
                }
            }
            b'[' => {
                if let Some(close) = bracket_end(pattern, i) {
                    if current == b'/' || !matches_bracket(&pattern[i + 1..close], current) {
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

    pattern[i..].iter().all(|&byte| byte == b'*')
}

fn bracket_end(pattern: &[u8], open: usize) -> Option<usize> {
    let end = pattern.len();
    if !(open + 3 < end || (open + 3 == end && pattern[open + 1] != b'!')) {
        return None;
    }
    let close = pattern[open + 1..]
        .iter()
        .position(|byte| matches!(byte, b']' | b'/'))
        .map(|position| open + 1 + position)?;
    (pattern[close] == b']' && close > open + 1).then_some(close)
}

fn matches_bracket(set: &[u8], current: u8) -> bool {
    let (negated, set) = match set {
        [b'!', rest @ ..] => (true, rest),
        _ => (false, set),
    };
    let mut index = 0;
    let mut found = false;
    while !found && index < set.len() {
        if index + 2 < set.len() && set[index + 1] == b'-' {
            found = set[index].cast_signed() <= current.cast_signed()
                && current.cast_signed() <= set[index + 2].cast_signed();
            index += 3;
        } else {
            found = current == set[index];
            index += 1;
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

#[must_use]
pub fn is_ignored(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(absolute) = absolute_path(path) else {
        return false;
    };
    let Some(directory) = absolute
        .ancestors()
        .skip(1)
        .find(|directory| directory.join(".clang-format-ignore").is_file())
    else {
        return false;
    };
    let Ok(patterns) = std::fs::read(directory.join(".clang-format-ignore")) else {
        return false;
    };
    let directory = path_bytes(directory);
    let path_name = path_bytes(&absolute);
    let mut ignored = false;
    for line in patterns.split(|&byte| byte == b'\n') {
        let line = trim(line);
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let (is_negated, pattern) = match line {
            [b'!', rest @ ..] => (true, trim(rest)),
            _ => (false, line),
        };
        if pattern.is_empty() {
            continue;
        }
        let matched = if pattern[0] == b'/' {
            match_file_path(pattern, &path_name)
        } else {
            match_file_path(&anchored_pattern(&directory, pattern), &path_name)
        };
        if matched {
            ignored = !is_negated;
        }
    }
    ignored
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
