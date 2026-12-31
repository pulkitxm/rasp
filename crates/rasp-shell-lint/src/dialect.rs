#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dialect {
    Sh,
    Bash,
    Dash,
    Ksh,
    Busybox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shebang<'a> {
    pub line: &'a str,
    pub start: usize,
    pub program: &'a str,
    pub dialect: Option<Dialect>,
}

impl Shebang<'_> {
    #[must_use]
    pub fn is_unsupported(&self) -> bool {
        let language = self
            .program
            .trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '.');
        matches!(
            language,
            "zsh" | "fish" | "csh" | "tcsh" | "perl" | "python" | "ruby" | "awk" | "expect"
        )
    }
}

impl Dialect {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "sh" => Some(Self::Sh),
            "bash" | "bats" => Some(Self::Bash),
            "dash" | "ash" => Some(Self::Dash),
            "ksh" | "ksh88" | "ksh93" | "mksh" | "oksh" | "pdksh" | "loksh" => Some(Self::Ksh),
            "busybox" => Some(Self::Busybox),
            _ => None,
        }
    }

    #[must_use]
    pub fn of_program(name: &str) -> Option<Self> {
        if name.starts_with("bash") {
            return Some(Self::Bash);
        }
        if name.starts_with("ksh") || name == "oksh" {
            return Some(Self::Ksh);
        }
        if name.starts_with("sh") {
            return Some(Self::Sh);
        }
        Self::from_name(name).filter(|dialect| *dialect != Self::Ksh)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sh => "sh",
            Self::Bash => "bash",
            Self::Dash => "dash",
            Self::Ksh => "ksh",
            Self::Busybox => "busybox",
        }
    }

    #[must_use]
    pub const fn is_posix(self) -> bool {
        matches!(self, Self::Sh | Self::Dash | Self::Busybox)
    }

    #[must_use]
    pub fn of_file(path: &str) -> Option<Self> {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        match extension {
            "bash" | "bats" => Some(Self::Bash),
            "dash" => Some(Self::Dash),
            "ksh" => Some(Self::Ksh),
            _ => matches!(
                name.trim_start_matches('.'),
                "bashrc" | "bash_profile" | "bash_login" | "bash_logout" | "bash_aliases"
            )
            .then_some(Self::Bash),
        }
    }
}

#[must_use]
pub fn shebang(text: &str) -> Shebang<'_> {
    let (start, line) = shebang_line(text).unwrap_or_default();
    let program = line.strip_prefix("#!").map_or("", interpreter);
    Shebang {
        line,
        start,
        program,
        dialect: Dialect::of_program(program),
    }
}

fn shebang_line(text: &str) -> Option<(usize, &str)> {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let code = line.trim_start();
        if code.starts_with("#!") {
            let code = code.trim_end_matches(['\n', '\r']);
            return Some((start + line.len() - line.trim_start().len(), code));
        }
        if !code.is_empty() && !code.starts_with('#') {
            return None;
        }
        start += line.len();
    }
    None
}

fn interpreter(line: &str) -> &str {
    let mut words = line.split_ascii_whitespace();
    let base = |word: &'_ str| word.rsplit('/').next().map_or(0, str::len);
    let name = |word| -> &str {
        let word: &str = word;
        word.get(word.len() - base(word)..).unwrap_or(word)
    };
    let first = words.next().map_or("", name);
    if first == "env" {
        return words
            .find(|word| !word.starts_with('-') && !word.contains('='))
            .map_or("", name);
    }
    if first == "busybox" {
        return words
            .next()
            .map_or(first, |applet| if applet == "sh" { first } else { applet });
    }
    first
}

#[cfg(test)]
mod tests {
    use super::{Dialect, shebang};

    #[test]
    fn the_first_line_names_the_dialect() {
        for (line, dialect) in [
            ("#!/bin/sh", Dialect::Sh),
            ("#! /usr/bin/env bash", Dialect::Bash),
            ("#!/usr/bin/env -S FOO=1 bash -eu", Dialect::Bash),
            ("#!/usr/bin/env bats", Dialect::Bash),
            ("#!/bin/dash", Dialect::Dash),
            ("#!/usr/bin/ksh93", Dialect::Ksh),
            ("#!/usr/bin/env bash_unit", Dialect::Bash),
            ("#!/bin/busybox sh", Dialect::Busybox),
            ("#!/bin/ash", Dialect::Dash),
        ] {
            assert_eq!(shebang(line).dialect, Some(dialect), "{line}");
        }
        assert_eq!(shebang("#!/bin/mksh\n").dialect, None);
        assert_eq!(shebang("#!/bin/zsh -f\n").program, "zsh");
        assert_eq!(shebang("# a\n\n #!/bin/sh\n").start, 6);
        assert_eq!(shebang("a\n#!/bin/sh\n").program, "");
        assert!(shebang("#!/bin/zsh -f\n").is_unsupported());
        assert!(shebang("#!/usr/bin/env python3.12\n").is_unsupported());
        assert!(!shebang("#!/usr/bin/env nix-shell\n").is_unsupported());
        assert!(!shebang("echo").is_unsupported());
    }
}
