use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::parser::Lang;

static SHEBANG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^#![ \t]*/(?:usr/)?bin/",
        r"(?:env[ \t]+(?:(?:-S|--split-string=)[ \t]*",
        r"(?:[A-Za-z_][0-9A-Za-z_]*=[^\t\n\x0c\r ]*[ \t]+)*)?)?",
        r"(sh|dash|bash|mksh|bats|zsh)(?:[\t\n\x0c\r ]|$)"
    ))
    .ok()
});

pub(crate) fn shebang(text: &str) -> Option<&str> {
    if !text.starts_with("#!") {
        return None;
    }
    let line = text.split_inclusive('\n').next()?;
    let found = SHEBANG.as_ref()?.captures(line)?;
    found.get(1).map(|shell| shell.as_str())
}

impl Lang {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "bash" => Some(Self::Bash),
            "posix" | "sh" | "dash" => Some(Self::Posix),
            "mksh" => Some(Self::Mksh),
            "bats" => Some(Self::Bats),
            "zsh" => Some(Self::Zsh),
            _ => None,
        }
    }

    #[must_use]
    pub fn detect(path: &Path, text: &str) -> Self {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match name.strip_prefix('.').unwrap_or(&name) {
            "bash_profile" | "bashrc" | "bash_logout" => return Self::Bash,
            "zshenv" | "zprofile" | "zshrc" | "zlogin" | "zlogout" => return Self::Zsh,
            _ => {}
        }
        name.rsplit_once('.')
            .map(|(_, extension)| extension)
            .filter(|extension| *extension != "sh")
            .and_then(Self::from_name)
            .or_else(|| shebang(text).and_then(Self::from_name))
            .unwrap_or_default()
    }

    pub(crate) const fn section_names(self) -> &'static [&'static str] {
        match self {
            Self::Bash | Self::Bats => &["shell", "bash"],
            Self::Zsh => &["shell", "zsh"],
            Self::Posix | Self::Mksh => &["shell"],
        }
    }
}
