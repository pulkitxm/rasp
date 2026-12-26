use std::fmt::Write as _;

use crate::areas::{Area, Command, Subject};
use crate::configs;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reason {
    NotInstalled,
    CannotStart,
    Fails,
    Killed,
    Hangs,
    NoResult,
    HalfAResult,
    LeavesOut,
    NoDownload,
    BrokenConfig,
    OtherVersion,
    Unreadable,
    Folder,
    BrokenLink,
    Pipe,
    Empty,
    NotUtf8,
    Bom,
    Nul,
    TooLarge,
    Syntax,
    Changes,
    NoThread,
    NoOpenFile,
    NoMemory,
    BrokenCache,
    Ignored,
}

impl Reason {
    pub(crate) const ALL: [Self; 27] = [
        Self::NotInstalled,
        Self::CannotStart,
        Self::Fails,
        Self::Killed,
        Self::Hangs,
        Self::NoResult,
        Self::HalfAResult,
        Self::LeavesOut,
        Self::NoDownload,
        Self::BrokenConfig,
        Self::OtherVersion,
        Self::Unreadable,
        Self::Folder,
        Self::BrokenLink,
        Self::Pipe,
        Self::Empty,
        Self::NotUtf8,
        Self::Bom,
        Self::Nul,
        Self::TooLarge,
        Self::Syntax,
        Self::Changes,
        Self::NoThread,
        Self::NoOpenFile,
        Self::NoMemory,
        Self::BrokenCache,
        Self::Ignored,
    ];

    pub(crate) const fn is_of_a_tool(self) -> bool {
        matches!(
            self,
            Self::NotInstalled
                | Self::CannotStart
                | Self::Fails
                | Self::Killed
                | Self::Hangs
                | Self::NoResult
                | Self::HalfAResult
                | Self::LeavesOut
                | Self::NoDownload
                | Self::Changes
        )
    }

    pub(crate) const fn is_of_a_file(self) -> bool {
        matches!(
            self,
            Self::Unreadable
                | Self::Folder
                | Self::BrokenLink
                | Self::Pipe
                | Self::Empty
                | Self::NotUtf8
                | Self::Bom
                | Self::Nul
                | Self::TooLarge
                | Self::Syntax
        )
    }
}

const LINTERS: [&str; 11] = [
    "shellcheck",
    "go vet",
    "clippy",
    "checkstyle",
    "ktlint",
    "clang-tidy",
    "mago",
    "dart",
    "tflint",
    "lychee",
    "pmd",
];
const FORMATTERS: [&str; 3] = ["shfmt", "ktlint", "google-java-format"];

pub(crate) fn is_a_tool(command: Command, engine: &str) -> bool {
    match command {
        Command::Lint => LINTERS.contains(&engine),
        Command::Fmt | Command::FmtCheck => FORMATTERS.contains(&engine),
        Command::Ci => {
            LINTERS.contains(&engine) && engine != "mago" || FORMATTERS.contains(&engine)
        }
        Command::Browser => true,
        _ => false,
    }
}

pub(crate) const SILENT: [&str; 3] = ["clang-tidy", "dart", "google-java-format"];

pub(crate) const BUILT_IN: &str = "the engine is a part of rasp";
const ONCE: &str = "the engine is a part of rasp and reads the file once";

const NO_TEXT: &str = "a walk passes over a link to nowhere, which has no text";
const NOTHING: &str = "an empty file holds nothing that could be wrong";
const NO_FILE: &str = "a walk reads only regular files, and a pipe has no text of its own";

pub(crate) fn impossible(
    command: Command,
    subject: &Subject,
    reason: Reason,
    is_named: bool,
) -> Option<&'static str> {
    if is_named && !command.takes_files() {
        return Some("the command takes no names of files");
    }
    if reason.is_of_a_tool() && !is_a_tool(command, subject.engine) {
        return Some(if reason == Reason::Changes {
            ONCE
        } else {
            BUILT_IN
        });
    }
    let is_hidden = subject.file.starts_with('.');
    let is_formatter = FORMATTERS.contains(&subject.engine) && command != Command::Lint;
    let is_audit = command == Command::Audit;
    let is_shear = subject.engine == "shear";
    if is_shear
        && matches!(
            reason,
            Reason::Unreadable | Reason::NotUtf8 | Reason::Bom | Reason::Nul | Reason::Syntax
        )
    {
        return Some("a source that is not read adds findings and hides none");
    }
    if command == Command::Browser && (reason.is_of_a_file() || reason == Reason::Changes) {
        return Some(
            "the static audit, which has a row of its own, reads the file before the browser loads it once",
        );
    }
    match reason {
        Reason::BrokenLink if !is_named && !is_audit => Some(NO_TEXT),
        Reason::Pipe if !is_named && !is_audit => Some(NO_FILE),
        _ if is_hidden && !is_named && command == Command::Spell => {
            Some("a walk of typos leaves out folders with a dot")
        }
        Reason::Folder if matches!(subject.engine, "actionlint" | "clippy") => {
            Some("a folder of this name is no source of the tool")
        }
        Reason::Folder if command == Command::I18n => Some("a folder of this name is no catalog"),
        Reason::LeavesOut if is_formatter => {
            Some("a formatter says nothing of a file that it leaves as it is")
        }
        Reason::Changes if command == Command::FmtCheck => Some(ONCE),
        Reason::TooLarge if !has_a_limit(command, subject.engine) => {
            Some("the engine reads files of every size")
        }
        Reason::Empty => nothing(command, subject),
        Reason::Syntax => syntax(command, subject),
        Reason::Hangs if matches!(subject.engine, "go vet" | "clippy") => {
            Some("a build has no time limit, so rasp waits for it")
        }
        Reason::OtherVersion if command == Command::Ci && subject.engine == "rustfmt" => {
            Some("rustfmt formats the whole file whatever version is asked for")
        }
        Reason::OtherVersion if configs::version(command, subject).is_none() => {
            Some("no setting of a project asks this engine for a version")
        }
        Reason::Ignored if !is_named => Some("only a named file is left out against a wish"),
        _ => None,
    }
}

fn has_a_limit(command: Command, engine: &str) -> bool {
    match command {
        Command::Check | Command::Security => true,
        Command::Lint => matches!(engine, "oxlint" | "sqruff"),
        Command::Ci => matches!(engine, "oxlint" | "sqruff" | "oxc"),
        Command::Fmt | Command::FmtCheck => engine != "ruff",
        _ => false,
    }
}

fn nothing(command: Command, subject: &Subject) -> Option<&'static str> {
    let has_rule = match command {
        Command::Schema => subject.language != "YAML",
        Command::I18n => true,
        Command::Audit | Command::Deadcode => false,
        _ => return Some(NOTHING),
    };
    (!has_rule).then_some(NOTHING)
}

fn syntax(command: Command, subject: &Subject) -> Option<&'static str> {
    if matches!(command, Command::Check | Command::Security | Command::Spell) {
        return None;
    }
    if subject.engine == "lychee" {
        return Some("a checker of links takes every text");
    }
    if is_a_tool(command, subject.engine) {
        return Some("the tool reads the syntax, and its findings are tested by its own reasons");
    }
    match subject.language {
        "Markdown" | "MDX" | "HTML" => Some("the formatter takes every text of this language"),
        "C" | "C++" => Some("clang-format takes every run of tokens"),
        _ => None,
    }
}

pub(crate) fn shown() -> String {
    let mut notes: Vec<&str> = Vec::new();
    let mut rows = String::new();
    for command in Command::ALL {
        let rest = " |".repeat(Reason::ALL.len());
        writeln!(rows, "| **{}** |{rest}", command.name()).unwrap();
        for subject in Area::of(command).subjects {
            write!(rows, "| {}, {} |", subject.language, subject.engine).unwrap();
            for reason in Reason::ALL {
                let reasons = [true, false].map(|it| impossible(command, &subject, reason, it));
                let cell = match reasons {
                    [Some(named), Some(walked)] => {
                        let note = if reason == Reason::Ignored {
                            named
                        } else {
                            walked
                        };
                        let at = notes.iter().position(|it| *it == note).unwrap_or_else(|| {
                            notes.push(note);
                            notes.len() - 1
                        });
                        (at + 1).to_string()
                    }
                    _ => "t".to_owned(),
                };
                write!(rows, " {cell} |").unwrap();
            }
            rows.push('\n');
        }
    }
    let heads: Vec<String> = Reason::ALL.iter().map(|it| format!("{it:?}")).collect();
    let notes = (1..).zip(notes).map(|(at, note)| format!("{at}. {note}\n"));
    format!(
        "| Command, language, engine | {} |\n|---|{}\n{rows}\n{}",
        heads.join(" | "),
        "---|".repeat(heads.len()),
        notes.collect::<String>()
    )
}
