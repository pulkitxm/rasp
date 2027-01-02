use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;

const LONGEST_FIRST_LINE: u64 = 256;
const WRAPPERS: [&str; 2] = ["gradlew", "mvnw"];
const OTHER_LANGUAGES: [&str; 5] = [
    "containerfile",
    "dockerfile",
    "gnumakefile",
    "justfile",
    "makefile",
];
const RUBY_PROGRAMS: [&str; 2] = ["ruby", "rake"];

#[must_use]
pub fn is_stream(path: &Path) -> bool {
    path == Path::new("/dev/stdin")
        || path.starts_with("/dev/fd")
        || path.starts_with("/proc") && path.parent().is_some_and(|folder| folder.ends_with("fd"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptKind {
    Shell,
    Python,
    Ruby,
    JavaScript,
    Php,
}

impl ScriptKind {
    #[must_use]
    pub fn may_be(path: &Path) -> bool {
        !ends_with_an_extension(path)
            && path.extension().is_none()
            && path
                .file_name()
                .is_some_and(|name| WRAPPERS.iter().all(|wrapper| name != *wrapper))
            && !is_named_after_another_language(path)
    }

    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        if !Self::may_be(path) {
            return Ok(None);
        }
        let mut start = Vec::new();
        _ = crate::once_let_go(path, || {
            start.clear();
            File::open(path)?
                .take(LONGEST_FIRST_LINE)
                .read_to_end(&mut start)
        })?;
        Ok(Self::of_text(path, &start))
    }

    #[must_use]
    pub fn of_file(path: &Path) -> Option<Self> {
        if !Self::may_be(path) || !path.is_file() || is_stream(path) {
            return None;
        }
        Self::read(path).ok().flatten()
    }

    #[must_use]
    pub fn of_text(path: &Path, text: &[u8]) -> Option<Self> {
        if !Self::may_be(path) {
            return None;
        }
        let line = text.split(|byte| *byte == b'\n').next()?;
        let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        let command = String::from_utf8_lossy(line.strip_prefix(b"#!")?);
        let is_hidden = path
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
        Self::run_by(&command).filter(|script| *script != Self::Ruby || !is_hidden)
    }

    #[must_use]
    pub fn program(command: &str) -> Option<&str> {
        words(command).find(|word| *word != "env" && !word.starts_with('-') && !word.contains('='))
    }

    fn run_by(command: &str) -> Option<Self> {
        let program = Self::program(command)?;
        let is_python_2 = ["python2", "pypy2"]
            .iter()
            .any(|name| program.starts_with(name));
        if is_python_2 || program == "deno" && asks_for_typescript(command) {
            return None;
        }
        match program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.') {
            "sh" | "bash" | "dash" | "ash" | "ksh" | "mksh" | "bats" => Some(Self::Shell),
            "python" | "pypy" | "uv" => Some(Self::Python),
            "node" | "nodejs" | "deno" => Some(Self::JavaScript),
            "php" => Some(Self::Php),
            _ => words(command)
                .any(|word| RUBY_PROGRAMS.iter().any(|name| word.contains(name)))
                .then_some(Self::Ruby),
        }
    }
}

fn is_named_after_another_language(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        OTHER_LANGUAGES
            .iter()
            .any(|other| name.eq_ignore_ascii_case(other))
    })
}

fn ends_with_an_extension(path: &Path) -> bool {
    let mut before = path.as_os_str().as_encoded_bytes().iter().rev();
    before
        .by_ref()
        .take_while(|byte| !matches!(byte, b'/' | b'\\'))
        .any(|byte| *byte == b'.')
        && before
            .next()
            .is_some_and(|byte| !matches!(byte, b'/' | b'\\' | b':'))
}

fn asks_for_typescript(command: &str) -> bool {
    let kind = command.split_once("--ext").map_or("", |(_, kind)| kind);
    let kind = kind.split([' ', '\t', '=']).find(|word| !word.is_empty());
    kind.is_some_and(|kind| ["ts", "tsx", "mts", "cts"].contains(&kind))
}

fn words(command: &str) -> impl Iterator<Item = &str> {
    command
        .split_whitespace()
        .map(|word| word.rsplit('/').next().unwrap_or(word))
}

#[cfg(test)]
mod tests {
    use super::ScriptKind;
    use std::path::Path;

    fn of(name: &str, line: &str) -> Option<ScriptKind> {
        ScriptKind::of_text(Path::new(name), format!("{line}\nrest\n").as_bytes())
    }

    #[test]
    fn the_first_line_names_the_language() {
        for (line, script) in [
            ("#!/bin/sh", ScriptKind::Shell),
            ("#! /bin/bash -eu", ScriptKind::Shell),
            ("#!/usr/bin/env bash\r", ScriptKind::Shell),
            ("#!/usr/bin/env -S bash -eu", ScriptKind::Shell),
            ("#!/usr/bin/ksh93", ScriptKind::Shell),
            ("#!/usr/bin/env bats", ScriptKind::Shell),
            ("#!/usr/bin/python3.12", ScriptKind::Python),
            ("#!/usr/bin/env -S uv run --script", ScriptKind::Python),
            ("#!/usr/bin/env -S A=1 python3 -u", ScriptKind::Python),
            ("#!/usr/bin/env ruby", ScriptKind::Ruby),
            ("#!/usr/bin/env jruby", ScriptKind::Ruby),
            ("#!/usr/bin/env -S bundle exec ruby", ScriptKind::Ruby),
            ("\u{feff}#!/usr/bin/env node", ScriptKind::JavaScript),
            (
                "#!/usr/bin/env -S deno run --allow-net",
                ScriptKind::JavaScript,
            ),
            ("#!/usr/bin/php8.4", ScriptKind::Php),
        ] {
            assert_eq!(of("tool", line), Some(script), "{line}");
        }
    }

    #[test]
    fn other_files_are_no_scripts() {
        for line in [
            "",
            "#!",
            "#!/usr/bin/env",
            "#!/usr/bin/env zsh",
            "#!/usr/bin/perl",
            "#!/usr/bin/env python2",
            "#!/usr/bin/python2.7",
            "#!/usr/bin/env pypy2",
            "#!/usr/bin/env -S deno run --ext=ts",
            "#!/usr/bin/env -S deno run --ext tsx --allow-net",
            "# /bin/sh",
            " #!/bin/sh",
        ] {
            assert_eq!(of("tool", line), None, "{line}");
        }
        for name in ["tool.txt", "gradlew", "mvnw"] {
            assert_eq!(of(name, "#!/bin/sh"), None, "{name}");
        }
        for name in [
            "Dockerfile",
            "dockerfile",
            "Containerfile",
            "Makefile",
            "GNUmakefile",
            "justfile",
        ] {
            assert_eq!(of(name, "#!/usr/bin/env python3"), None, "{name}");
        }
        assert_eq!(of(".tool", "#!/usr/bin/env ruby"), None);
        assert_eq!(of(".tool", "#!/bin/sh"), Some(ScriptKind::Shell));
    }

    #[test]
    fn a_name_with_an_extension_is_no_script_however_the_path_is_written() {
        for folder in [
            "", "/", "a/", "a.b/", "./", "../", "/a.b//", "a\\", "a.b\\", "C:",
        ] {
            for name in [
                "", ".", "..", "...", "tool", "tool.", "tool.sh", ".tool", ".tool.sh", "..tool",
                "tool/", "tool.sh/", "tool/.", "tool/..", "gradlew", "mvnw", ".gradlew", "né",
                "né.x",
            ] {
                let path = format!("{folder}{name}");
                let path = Path::new(&path);
                let wanted = path.extension().is_none()
                    && path
                        .file_name()
                        .is_some_and(|name| name != "gradlew" && name != "mvnw");
                assert_eq!(ScriptKind::may_be(path), wanted, "{path:?}");
            }
        }
    }

    #[test]
    fn a_folder_and_a_missing_file_are_no_scripts() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(ScriptKind::of_file(folder.path()), None);
        assert_eq!(ScriptKind::of_file(&folder.path().join("tool")), None);
        std::fs::write(folder.path().join("tool"), "#!/bin/sh\n").unwrap();
        assert_eq!(
            ScriptKind::of_file(&folder.path().join("tool")),
            Some(ScriptKind::Shell)
        );
    }
}
