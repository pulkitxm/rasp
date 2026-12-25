use std::path::{Path, PathBuf};

use super::{Formatter, Linter, dart, golang, kotlin, managed, needed, ruby, rust, swift};
use crate::engine::KeptOn;
use crate::fmt::LeftAlone;
use crate::style::plural;

pub(super) struct Program {
    pub(super) name: &'static str,
    pub(super) install: &'static str,
    available: fn() -> bool,
}

const JAVA: Program = Program {
    name: "Java",
    install: "install a JDK or set JAVA_HOME or RASP_JAVA",
    available: kotlin::available,
};

const DART: Program = Program {
    name: "the Dart SDK",
    install: "install it or set RASP_DART",
    available: dart::available,
};

const RUBOCOP: Program = Program {
    name: "RuboCop",
    install: "run `gem install rubocop` or set RASP_RUBOCOP",
    available: ruby::available,
};

const GO: Program = Program {
    name: "Go",
    install: "install Go or set RASP_GO",
    available: golang::available,
};

const CARGO: Program = Program {
    name: "cargo",
    install: "install Rust with rustup or set RASP_CARGO",
    available: rust::available,
};

const RUSTFMT: Program = Program {
    name: "rustfmt",
    install: "install Rust with rustup or set RASP_RUSTFMT",
    available: rust::can_format,
};

const SWIFT_FORMAT: Program = Program {
    name: "swift-format",
    install: "install Swift or set RASP_SWIFT_FORMAT",
    available: swift::can_format,
};

pub(super) fn for_linter(linter: Linter) -> Option<&'static Program> {
    let needed = match linter {
        Linter::Ktlint | Linter::Java => &JAVA,
        Linter::Rubocop => &RUBOCOP,
        Linter::Clippy => &CARGO,
        _ => return None,
    };
    (!(needed.available)()).then_some(needed)
}

#[derive(Debug)]
pub(crate) struct MissingFormatter {
    pub(crate) formatter: Formatter,
    pub(crate) program: &'static str,
    install: &'static str,
}

impl std::fmt::Display for MissingFormatter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            formatter,
            program,
            install,
        } = self;
        if matches!(formatter, Formatter::Ktlint | Formatter::GoogleJavaFormat) {
            let tool = name(*formatter);
            write!(f, "{tool} needs {program}, which is not installed")?;
        } else {
            write!(f, "{program} is not installed")?;
        }
        write!(f, "; {install}, or {}", off(*formatter))
    }
}

impl std::error::Error for MissingFormatter {}

pub(super) const fn rustfmt_component() -> MissingFormatter {
    MissingFormatter {
        formatter: Formatter::Rustfmt,
        program: RUSTFMT.name,
        install: "run `rustup component add rustfmt`",
    }
}

pub(super) const fn java_for_google_java_format() -> MissingFormatter {
    MissingFormatter {
        formatter: Formatter::GoogleJavaFormat,
        program: JAVA.name,
        install: JAVA.install,
    }
}

pub(crate) enum Unavailable {
    Missing(MissingFormatter),
    Owned(Formatter, LeftAlone),
    LeftAlone,
}

pub(crate) fn formatter(path: &Path, text: Option<&str>) -> Option<Unavailable> {
    let name = path.file_name()?.to_string_lossy();
    let name = name.as_ref();
    let (formatter, program) = if ruby::is_ruby(name) {
        if is_russian_document(name) {
            return None;
        }
        (Formatter::Rubocop, &RUBOCOP)
    } else if rust::is_rust(name) {
        (Formatter::Rustfmt, &RUSTFMT)
    } else if kotlin::is_kotlin(name) {
        (Formatter::Ktlint, &JAVA)
    } else if swift::is_swift(name) {
        (Formatter::SwiftFormat, &SWIFT_FORMAT)
    } else {
        return None;
    };
    if (program.available)() {
        return None;
    }
    if let Err(owner) = needed::formatted_here(formatter, path) {
        return Some(Unavailable::Owned(formatter, owner));
    }
    Some(if needed::is_left_alone(formatter, path, text) {
        Unavailable::LeftAlone
    } else {
        Unavailable::Missing(MissingFormatter {
            formatter,
            program: program.name,
            install: program.install,
        })
    })
}

fn is_russian_document(name: &str) -> bool {
    name.starts_with(char::is_uppercase)
        && Path::new(name).extension().is_some_and(|ext| ext == "ru")
}

pub(super) fn skipped_as(program: &str) -> String {
    format!("not linted without {program}")
}

pub(super) fn for_ecosystem(name: &str) -> Option<&'static Program> {
    let needed = match name {
        "go" => &GO,
        "swift" => &SWIFT_FORMAT,
        "kotlin" | "java" => &JAVA,
        "dart" => &DART,
        "rust" if (CARGO.available)() => &RUSTFMT,
        "rust" => &CARGO,
        "ruby" => &RUBOCOP,
        _ => return None,
    };
    (!(needed.available)()).then_some(needed)
}

#[derive(Debug)]
pub(crate) struct Absent {
    pub(crate) program: &'static str,
    what: String,
    done: &'static str,
    install: String,
    pub(super) skipped_as: String,
    pub(super) files: Vec<PathBuf>,
}

impl Absent {
    pub(super) fn new(program: &Program, files: Vec<PathBuf>) -> Self {
        Self {
            program: program.name,
            what: format!("{} is not installed", program.name),
            done: "did not lint",
            install: program.install.to_owned(),
            skipped_as: skipped_as(program.name),
            files,
        }
    }

    pub(super) fn go(files: Vec<PathBuf>) -> Self {
        if files.iter().all(|file| file.ends_with("go.mod")) {
            return Self::new(&GO, files);
        }
        Self {
            done: "only ran the checks that need no types on",
            skipped_as: "only partly linted without Go".to_owned(),
            ..Self::new(&GO, files)
        }
    }

    pub(super) fn dart(files: Vec<PathBuf>) -> Self {
        Self {
            done: "only ran the rules that need no types on",
            skipped_as: "only partly linted without the Dart SDK".to_owned(),
            ..Self::new(&DART, files)
        }
    }

    pub(super) fn newer_go(manifest: &str, line: &str, files: Vec<PathBuf>) -> Self {
        Self {
            program: "the Go version of the project",
            what: format!("{manifest} needs a newer Go than the one here ({line})"),
            install: "install that Go or pass --online".to_owned(),
            skipped_as: "not linted without a newer Go".to_owned(),
            ..Self::new(&GO, files)
        }
    }

    pub(super) fn part_of_rust(
        program: &'static str,
        what: String,
        install: &str,
        files: Vec<PathBuf>,
    ) -> Self {
        Self {
            program,
            what,
            install: install.to_owned(),
            skipped_as: skipped_as(program),
            ..Self::new(&CARGO, files)
        }
    }

    fn message(&self, tool: &str, way_out: &str) -> String {
        format!(
            "{}, so {} {} {}; {}, or {way_out}",
            self.what,
            tool,
            self.done,
            plural(self.files.len(), "file"),
            self.install
        )
    }
}

#[derive(Debug)]
pub(crate) struct MissingProgram {
    pub(crate) program: &'static str,
    message: String,
}

impl MissingProgram {
    pub(super) fn new(absent: &Absent, tool: &str, way_out: &str) -> Self {
        Self {
            program: absent.program,
            message: absent.message(tool, way_out),
        }
    }
}

impl std::fmt::Display for MissingProgram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for MissingProgram {}

pub(super) fn turn_off(kept_on: &KeptOn) -> String {
    let keys: Vec<String> = kept_on
        .by
        .iter()
        .map(|key| {
            if key.contains('/') {
                format!("`\"{key}\" = \"off\"`")
            } else {
                format!("`{key} = \"off\"`")
            }
        })
        .collect();
    let place = if kept_on.in_overrides {
        "[rules] and [[overrides]]"
    } else {
        "[rules]"
    };
    format!("turn it off with {} under {place}", keys.join(" and "))
}

pub(super) fn with_way_out(
    error: anyhow::Error,
    linter: Linter,
    way_out: impl FnOnce() -> String,
) -> anyhow::Error {
    let way_out = match error.downcast_ref::<managed::NotInstalled>() {
        None => return error,
        Some(missing) if linter == Linter::Actionlint && missing.tool != linter.tool() => {
            "turn it off with `\"actionlint/shellcheck\" = \"off\"` under [rules]".to_owned()
        }
        Some(_) => way_out(),
    };
    explained(&error, &way_out).unwrap_or(error)
}

pub(crate) fn without_swiftlint(error: anyhow::Error) -> anyhow::Error {
    explained(
        &error,
        "turn it off with `swiftlint = \"off\"` under [rules]",
    )
    .unwrap_or(error)
}

pub(crate) fn with_formatter_way_out(
    error: &anyhow::Error,
    formatter: Formatter,
) -> Option<anyhow::Error> {
    explained(error, &off(formatter))
}

fn explained(error: &anyhow::Error, way_out: &str) -> Option<anyhow::Error> {
    let &managed::NotInstalled { tool, version } = error.downcast_ref()?;
    let causes: Vec<String> = error.chain().skip(1).map(ToString::to_string).collect();
    Some(
        anyhow::anyhow!("{}; to do without it, {way_out}", causes.join(": "))
            .context(managed::NotInstalled { tool, version }),
    )
}

fn off(formatter: Formatter) -> String {
    format!("set `off = [\"{}\"]` under [fmt]", name(formatter))
}

fn name(formatter: Formatter) -> String {
    serde_json::to_value(formatter)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_default()
}
