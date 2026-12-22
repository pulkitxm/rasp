use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shell {
    Sh,
    Bash,
    Dash,
    Ksh,
    Busybox,
}

pub(super) enum Program {
    Missing,
    Unsupported,
    Unknown,
    Known(Shell),
}

pub(super) struct Shebang<'a> {
    pub(super) start: usize,
    pub(super) stop: usize,
    pub(super) line: &'a str,
}

const FOREIGN: &[&str] = &[
    "awk", "csh", "expect", "fish", "perl", "python", "ruby", "tcsh", "zsh",
];

const FAMILIES: &[&str] = &["sh", "ash", "bash", "bats", "dash", "ksh", "oksh"];

impl Shell {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name {
            "sh" => Some(Self::Sh),
            "bash" | "bats" => Some(Self::Bash),
            "dash" | "ash" => Some(Self::Dash),
            "ksh" | "ksh88" | "ksh93" | "oksh" => Some(Self::Ksh),
            "busybox" | "busybox sh" => Some(Self::Busybox),
            _ => None,
        }
    }

    pub(super) fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        match name.rsplit_once('.')?.1 {
            "bash" | "bats" | "envrc" => Some(Self::Bash),
            "ksh" => Some(Self::Ksh),
            "dash" => Some(Self::Dash),
            _ => None,
        }
    }
}

fn after_path(rest: &str) -> Option<&str> {
    let path = rest.trim_start_matches([' ', '\t']);
    path.starts_with('/').then_some(path)
}

fn shebang_text(line: &str) -> Option<&str> {
    let text = line.trim_start_matches([' ', '\t']);
    if let Some(comment) = text.strip_prefix('#') {
        return comment.strip_prefix('!').or_else(|| {
            after_path(
                comment
                    .strip_prefix([' ', '\t'])?
                    .trim_start_matches([' ', '\t'])
                    .strip_prefix('!')?,
            )
        });
    }
    let bang = line.strip_prefix('!')?;
    bang.strip_prefix('#').or_else(|| after_path(bang))
}

pub(super) fn find(text: &str) -> Option<Shebang<'_>> {
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut at = start;
    for whole in text.get(start..)?.split_inclusive('\n') {
        let line = whole.trim_end_matches(['\n', '\r']);
        if let Some(found) = shebang_text(line) {
            return Some(Shebang {
                start,
                stop: at + line.len(),
                line: found,
            });
        }
        let blank = line.trim_start();
        if !blank.is_empty() && !blank.starts_with('#') {
            return None;
        }
        at += whole.len();
    }
    None
}

pub(super) fn header_comments(text: &str, at: usize) -> impl Iterator<Item = &str> {
    text.get(at..)
        .unwrap_or_default()
        .lines()
        .map(str::trim_start)
        .take_while(|line| line.is_empty() || line.starts_with('#'))
        .filter_map(|line| line.strip_prefix('#'))
}

fn env_program<'a>(words: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut last = Some("env");
    for (at, word) in words.enumerate() {
        let word = if at == 0 {
            word.strip_prefix("--split-string=")
                .or_else(|| word.strip_prefix("-S"))
                .unwrap_or(word)
        } else {
            word
        };
        if !word.is_empty() && !word.starts_with('-') && !word.contains('=') {
            return Some(word);
        }
        last = None;
    }
    last
}

fn splits_words(words: &[&str]) -> bool {
    matches!(words, [program, flag, ..]
        if program.ends_with("/env") && (flag.starts_with("-S") || flag.starts_with("--split-string")))
}

pub(super) fn too_many_words(line: &str) -> bool {
    let words: Vec<&str> = line.split_ascii_whitespace().take(3).collect();
    words.len() > 2 && !splits_words(&words)
}

fn program_name(line: &str) -> Option<String> {
    let mut words = line.split_ascii_whitespace();
    let first = words.next().unwrap_or_default();
    Some(match first.rsplit('/').next().unwrap_or_default() {
        "env" => env_program(words)?.to_owned(),
        "busybox" => format!("busybox {}", words.next().unwrap_or_default()),
        base => base.to_owned(),
    })
}

pub(super) fn is_ash(line: &str) -> bool {
    program_name(line).is_some_and(|name| name == "ash")
}

pub(super) fn program(line: &str) -> Program {
    if line.trim().is_empty() {
        return Program::Missing;
    }
    let name = program_name(line).unwrap_or_default();
    if name != "busybox"
        && let Some(shell) = Shell::from_name(&name)
    {
        return Program::Known(shell);
    }
    let starts = |known: &&str| name.starts_with(*known);
    if name.is_empty() || FAMILIES.iter().any(starts) || name.starts_with("busybox sh") {
        Program::Known(Shell::Bash)
    } else if FOREIGN.iter().any(starts) {
        Program::Unsupported
    } else {
        Program::Unknown
    }
}
