use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shell {
    Sh,
    Bash,
    Dash,
    Ksh,
    Busybox,
}

pub(super) enum Shebang {
    Missing,
    Unsupported,
    Unknown,
    Known(Shell),
}

const FOREIGN: &[&str] = &[
    "awk", "csh", "expect", "fish", "perl", "python", "ruby", "tcsh", "zsh",
];

impl Shell {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name {
            "sh" => Some(Self::Sh),
            "bash" | "bats" => Some(Self::Bash),
            "dash" | "ash" => Some(Self::Dash),
            "ksh" | "ksh88" | "ksh93" | "oksh" => Some(Self::Ksh),
            "busybox" => Some(Self::Busybox),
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

fn versioned(program: &str) -> &str {
    if program.starts_with("ksh") {
        return program;
    }
    program.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-'))
}

pub(super) fn shebang(line: &str) -> Shebang {
    let mut words = line.split_ascii_whitespace();
    let Some(first) = words.next() else {
        return Shebang::Missing;
    };
    let base = |path: &str| path.rsplit('/').next().unwrap_or_default().to_owned();
    let program = if base(first) == "env" {
        words
            .by_ref()
            .find(|word| !word.starts_with('-') && !word.contains('='))
            .unwrap_or_default()
    } else {
        first
    };
    let mut name = base(program);
    if name == "busybox" {
        name = words.next().map_or(name, |applet| {
            if matches!(applet, "sh" | "ash") {
                "busybox".to_owned()
            } else {
                applet.to_owned()
            }
        });
    }
    let name = versioned(&name);
    if let Some(shell) = Shell::from_name(name) {
        return Shebang::Known(shell);
    }
    if FOREIGN.iter().any(|other| name.starts_with(other)) {
        Shebang::Unsupported
    } else {
        Shebang::Unknown
    }
}
