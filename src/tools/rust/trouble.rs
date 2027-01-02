use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Output;

use super::{Event, Message};

pub(super) enum Trouble {
    NotDownloaded,
    NoClippy,
    NoToolchain,
    NoTarget(String),
    NoBuild(NoBuild),
    Failed(String),
    Crashed(String),
}

pub(super) struct NoBuild {
    why: &'static str,
    package: Option<PathBuf>,
    said: String,
}

fn manifest_in(said: &str) -> Option<PathBuf> {
    let (_, rest) = said.split_once("manifest at `")?;
    let (path, _) = rest.split_once('`')?;
    Some(PathBuf::from(path))
}

pub(super) const UNLISTED: &str = "in a package that its workspace does not list";
pub(super) const TEMPLATE: &str = "in the template of a package";
const NO_BUILD: [(&str, &str); 3] = [
    ("believes it's in a workspace when it's not", UNLISTED),
    (
        "no targets specified in the manifest",
        "in a package without a target",
    ),
    ("{{", TEMPLATE),
];
const OFFLINE: [&str; 4] = [
    "without `--offline`",
    "via `--offline`",
    "--offline was specified",
    "offline mode (--offline)",
];
const NO_CLIPPY: [&str; 2] = [
    "'cargo-clippy' is not installed",
    "no such command: `clippy`",
];
const NO_TOOLCHAIN: [&str; 3] = [
    "could not download file from ",
    "could not download nonexistent rust version",
    "' is not installed",
];
const NO_TARGET: &str = "consider downloading the target with `rustup target add ";
const UNRESOLVED: [&str; 2] = ["no matching package", "failed to select a version for "];
const CAUSES: [&str; 5] = [
    "candidate versions found which didn't match: ",
    "location searched: ",
    "required by package `",
    "package `",
    "the package `",
];
const BUILD_SCRIPT: &str = "failed to run custom build command for";
const ECHO: &str = "running: ";
const CMAKE_ERROR: &str = "CMake Error";
const STOPPED: &str = "process didn't exit successfully: ";
const REPEATED_BY_A_WRAPPER: &str = "error: process didn't exit successfully: ";
const REPORTED_ERRORS: [&str; 2] = ["(exit status: 1)", "(exit code: 1)"];

fn crashed(said: &str) -> bool {
    said.lines().any(|line| {
        let is_repeated = line.starts_with(REPEATED_BY_A_WRAPPER)
            && REPORTED_ERRORS
                .iter()
                .any(|end| line.trim_end().ends_with(end));
        line.contains(STOPPED) && !is_repeated
    })
}

fn killed_compiles(stderr: &str) -> BTreeSet<String> {
    let mut lines = stderr.lines().filter(|line| !line.is_empty()).peekable();
    let mut killed = BTreeSet::new();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("error: could not compile ") else {
            continue;
        };
        let (name, has_errors) = rest
            .split_once(" due to ")
            .map_or((rest, false), |(name, _)| (name, true));
        if !has_errors || lines.peek() == Some(&"Caused by:") {
            let name = name.split("; ").next().unwrap_or(name);
            _ = killed.insert(name.to_owned());
        }
    }
    killed
}

fn reason_of_a_crash(output: &Output, said: &str) -> String {
    let killed: Vec<String> = killed_compiles(said).into_iter().collect();
    if !killed.is_empty() {
        return format!("error: could not compile {}", killed.join(", "));
    }
    match sections(said).as_slice() {
        [first, _, ..] => super::super::message::message(&format!("error: {first}")),
        _ => super::super::reason(output),
    }
}

fn before_the_build(said: &str, online: bool) -> Option<Trouble> {
    let has = |signs: &[&str]| signs.iter().any(|sign| said.contains(sign));
    if has(&NO_CLIPPY) {
        return Some(Trouble::NoClippy);
    }
    if said
        .lines()
        .any(|line| line.starts_with("error: ") && has_any(line, &NO_TOOLCHAIN))
    {
        return Some(Trouble::NoToolchain);
    }
    if let Some((_, why)) = NO_BUILD.iter().find(|(sign, _)| said.contains(sign)) {
        return Some(Trouble::NoBuild(NoBuild {
            why,
            package: manifest_in(said),
            said: super::super::message::message(said),
        }));
    }
    let is_missing_here = said
        .lines()
        .filter_map(|line| line.trim().strip_prefix("location searched: "))
        .any(|place| Path::new(place).is_absolute());
    (!online && !is_missing_here && has(&OFFLINE)).then_some(Trouble::NotDownloaded)
}

fn has_any(text: &str, signs: &[&str]) -> bool {
    signs.iter().any(|sign| text.contains(sign))
}

fn is_progress(line: &str) -> bool {
    line.starts_with(' ')
        && line.trim_start().split_once(' ').is_some_and(|(verb, _)| {
            matches!(verb, "Checking" | "Compiling" | "Finished" | "Blocking")
        })
}

pub(super) fn sections(stderr: &str) -> Vec<String> {
    let mut sections: Vec<String> = Vec::new();
    for line in stderr
        .lines()
        .filter(|line| !line.starts_with("warning: ") && !is_progress(line))
    {
        if let Some(first) = line.strip_prefix("error: ") {
            sections.push(first.to_owned());
        } else if let Some(section) = sections.last_mut() {
            section.push('\n');
            section.push_str(line);
        }
    }
    sections.sort_by_cached_key(|section| (!is_no_lint(section), section.clone()));
    sections
}

pub(super) fn first_about<'a>(
    sections: &'a [String],
    mut names: impl Iterator<Item = &'a str>,
) -> Option<&'a String> {
    names.find_map(|name| {
        let spelled = [format!("`{name}`"), format!("`{name} v")];
        sections.iter().find(|section| {
            let first = section.lines().next().unwrap_or_default();
            spelled.iter().any(|name| first.contains(name))
        })
    })
}

pub(super) fn is_no_lint(section: &str) -> bool {
    section.contains(BUILD_SCRIPT) || section.contains(STOPPED)
}

pub(super) fn told(section: &str) -> String {
    build_script(section).unwrap_or_else(|| section.trim().to_owned())
}

fn build_script(said: &str) -> Option<String> {
    let first = said
        .lines()
        .find(|line| line.contains(BUILD_SCRIPT))?
        .trim_start_matches("error: ")
        .trim_end();
    let lines = || {
        said.split_once("--- stderr")
            .into_iter()
            .flat_map(|(_, stderr)| stderr.lines())
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with(ECHO))
    };
    let mut of_cmake = lines().skip_while(|line| !line.starts_with(CMAKE_ERROR));
    let cause = of_cmake
        .next()
        .map(|line| match of_cmake.next() {
            Some(reason) if line.ends_with(':') => format!("{line} {reason}"),
            _ => line.to_owned(),
        })
        .or_else(|| {
            let first = lines().find(|line| !line.starts_with("thread '"));
            first.map(ToOwned::to_owned)
        });
    Some(cause.map_or_else(|| first.to_owned(), |cause| format!("{first}: {cause}")))
}

fn unresolved(said: &str) -> Option<String> {
    let mut lines = said.lines().map(str::trim);
    let first = lines.find(|line| line.starts_with("error: ") && has_any(line, &UNRESOLVED))?;
    let causes = lines.filter(|line| CAUSES.iter().any(|cause| line.starts_with(cause)));
    let told: Vec<&str> = std::iter::once(first)
        .chain(causes)
        .map(|line| line.trim_end_matches('.'))
        .collect();
    Some(told.join("; "))
}

pub(super) fn missing_target(message: &Message) -> Option<&str> {
    let mut notes = message.children.iter();
    notes.find_map(|note| note.message.strip_prefix(NO_TARGET)?.split('`').next())
}

pub(super) fn no_target(output: &Output) -> Option<Trouble> {
    if output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(NO_TARGET))
        .filter_map(|line| serde_json::from_str::<Event>(line).ok()?.message)
        .find_map(|message| missing_target(&message).map(str::to_owned))
        .map(Trouble::NoTarget)
}

pub(super) fn of(output: &Output, has_error: bool, online: bool) -> Option<Trouble> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    if output.status.success() {
        return (!stdout.contains("\"build-finished\""))
            .then(|| Trouble::Failed("it printed no report".to_owned()));
    }
    let said = String::from_utf8_lossy(&output.stderr);
    if !stdout.contains("{\"reason\"") {
        return Some(before_the_build(&said, online).unwrap_or_else(|| {
            Trouble::Failed(unresolved(&said).unwrap_or_else(|| super::super::reason(output)))
        }));
    }
    let has_script = said.contains(BUILD_SCRIPT);
    let has_crashed = said
        .split("\nerror: ")
        .filter(|section| !section.contains(BUILD_SCRIPT))
        .any(|section| crashed(&format!("error: {}", section.trim_start_matches("error: "))));
    let is_unexplained = !has_error && !has_script;
    (is_unexplained || has_crashed).then(|| Trouble::Crashed(reason_of_a_crash(output, &said)))
}

pub(super) fn of_manifest(said: &str, reason: &str, manifest: PathBuf, online: bool) -> Trouble {
    let mut trouble =
        before_the_build(said, online).unwrap_or_else(|| Trouble::Failed(reason.to_owned()));
    let is_member = said.contains("failed to load manifest for workspace member");
    if let Trouble::NoBuild(no_build) = &mut trouble
        && !is_member
    {
        _ = no_build.package.get_or_insert_with(|| manifest.clone());
    }
    trouble.of_every(std::iter::once(manifest))
}

impl Trouble {
    pub(super) fn of_every(self, mut manifests: impl Iterator<Item = PathBuf>) -> Self {
        match self {
            Self::NoBuild(NoBuild { package, said, .. })
                if !manifests.all(|manifest| {
                    package.as_ref().is_some_and(|package| {
                        dunce::canonicalize(package).ok() == dunce::canonicalize(manifest).ok()
                    })
                }) =>
            {
                Self::Failed(match package {
                    Some(package)
                        if !package
                            .parent()
                            .is_some_and(|folder| said.contains(&*folder.to_string_lossy())) =>
                    {
                        format!("{}: {said}", package.display())
                    }
                    _ => said,
                })
            }
            other => other,
        }
    }

    pub(super) fn reason(self) -> String {
        match self {
            Self::NotDownloaded => "its crates are not downloaded".to_owned(),
            Self::NoClippy => "its toolchain has no clippy".to_owned(),
            Self::NoToolchain => "its Rust toolchain is not installed".to_owned(),
            Self::NoTarget(target) => format!("the Rust target {target} is not installed"),
            Self::NoBuild(NoBuild { said, .. }) | Self::Failed(said) | Self::Crashed(said) => said,
        }
    }

    pub(super) const fn waiting_for(&self) -> Option<&'static str> {
        match self {
            Self::NotDownloaded => Some("waiting for `cargo fetch`"),
            Self::NoBuild(NoBuild { why, .. }) => Some(why),
            Self::NoClippy
            | Self::NoToolchain
            | Self::NoTarget(_)
            | Self::Failed(_)
            | Self::Crashed(_) => None,
        }
    }

    pub(super) fn missing(&self, manifest: &str) -> Option<(&'static str, String, String)> {
        match self {
            Self::NoClippy => Some((
                "clippy",
                format!("the toolchain of {manifest} has no clippy"),
                "run `rustup component add clippy`".to_owned(),
            )),
            Self::NoToolchain => Some((
                "the Rust toolchain",
                format!("the Rust toolchain of {manifest} is not installed"),
                "run `rustup toolchain install` in its folder".to_owned(),
            )),
            Self::NoTarget(target) => Some((
                "the Rust target",
                format!("the Rust target {target} of {manifest} is not installed"),
                format!("run `rustup target add {target}` in its folder"),
            )),
            _ => None,
        }
    }

    pub(super) fn note(&self, manifest: &str) -> Option<String> {
        match self {
            Self::NotDownloaded => Some(format!(
                "cargo clippy could not load the crates that {manifest} needs, so its Rust files were not fully linted; rasp lint runs cargo offline, so run `cargo fetch` first or pass --online"
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Trouble, before_the_build, build_script, crashed, killed_compiles};

    fn kind(said: &str) -> &'static str {
        match before_the_build(said, false) {
            Some(Trouble::NotDownloaded) => "fetch",
            Some(Trouble::NoClippy) => "clippy",
            Some(Trouble::NoToolchain) => "toolchain",
            Some(Trouble::NoBuild(super::NoBuild { why, .. })) => why,
            Some(Trouble::NoTarget(_) | Trouble::Failed(_) | Trouble::Crashed(_)) | None => {
                "failed"
            }
        }
    }

    #[test]
    fn a_wrapper_that_repeats_exit_status_one_is_not_a_crash() {
        for (said, wanted) in [
            (
                "error: process didn't exit successfully: `clippy-driver rustc src/lib.rs` (exit status: 1)\n",
                false,
            ),
            (
                "error: process didn't exit successfully: `clippy-driver.exe rustc src\\lib.rs` (exit code: 1)\r\n",
                false,
            ),
            (
                "error: could not compile `a` (lib) due to 1 previous error\n",
                false,
            ),
            (
                "Caused by:\n  process didn't exit successfully: `clippy-driver rustc src/lib.rs` (signal: 9, SIGKILL: kill)\n",
                true,
            ),
            (
                "error: process didn't exit successfully: `clippy-driver rustc src/lib.rs` (exit status: 101)\n",
                true,
            ),
            (
                "error: could not compile `b` (lib test)\n\nCaused by:\n  process didn't exit successfully: `clippy-driver rustc src/lib.rs` (exit status: 1)\n",
                true,
            ),
            (
                "Caused by:\n  process didn't exit successfully: `clippy-driver /a (exit status: 1)\n/b` (signal: 9, SIGKILL: kill)\n",
                true,
            ),
            (
                "error: process didn't exit successfully: `a` (exit status: 1)\n  process didn't exit successfully: `b` (exit code: 0xc0000005, STATUS_ACCESS_VIOLATION)\n",
                true,
            ),
        ] {
            assert_eq!(crashed(said), wanted, "{said}");
        }
    }

    #[test]
    fn only_what_a_download_brings_is_waited_for() {
        let hint = "note: offline mode (via `--offline`) can sometimes cause surprising resolution failures\nhelp: if this error is too confusing you may wish to retry without `--offline`\n";
        let place = std::env::temp_dir();
        for (said, wanted) in [
            (
                format!(
                    "error: no matching package named `itoa` found\nlocation searched: crates.io index\n{hint}"
                ),
                "fetch",
            ),
            (
                "error: failed to get `b` as a dependency\n\nCaused by:\n  can't checkout from 'https://example.com/b': you are in the offline mode (--offline)\n"
                    .to_owned(),
                "fetch",
            ),
            (
                format!(
                    "error: no matching package named `lib2` found\nlocation searched: {}\n{hint}",
                    place.display()
                ),
                "failed",
            ),
            (
                "error: 'cargo-clippy' is not installed for the toolchain 'stable-x86_64-unknown-linux-gnu'.\nTo install, run `rustup component add clippy`\n".to_owned(),
                "clippy",
            ),
            (
                "error: could not download file from 'https://static.rust-lang.org/dist/a' to '/b'\n".to_owned(),
                "toolchain",
            ),
            (
                "error: failed to parse manifest at `/work/cargo-clippy-extra/Cargo.toml`\n".to_owned(),
                "failed",
            ),
        ] {
            assert_eq!(kind(&said), wanted, "{said}");
        }
    }

    #[test]
    fn a_compiler_was_killed_when_cargo_counts_no_error_or_names_a_cause() {
        let told = "error: could not compile `a` (lib) due to 2 previous errors; 1 warning emitted\nwarning: build failed, waiting for other jobs to finish...\nerror: could not compile `b` (lib test); 1 warning emitted\nerror: could not compile `c` (test \"t\") due to 1 previous error\n\nCaused by:\n  process didn't exit successfully: `rustc` (signal: 9, SIGKILL: kill)\nerror: could not compile `d` (lib)\n";
        let killed: Vec<String> = killed_compiles(told).into_iter().collect();
        assert_eq!(killed, ["`b` (lib test)", "`c` (test \"t\")", "`d` (lib)"]);
        assert!(
            killed_compiles("error: could not compile `a` (lib) due to 1 previous error\n")
                .is_empty()
        );
    }

    #[test]
    fn the_command_of_a_build_script_is_not_told_as_its_error() {
        let told = |stderr: &str| {
            build_script(&format!(
                "error: failed to run custom build command for `a v0.1.0 (/a)`\n\nCaused by:\n  process didn't exit successfully: `/a/build` (exit status: 101)\n  --- stderr\n  running: cd \"/a/out\" && \"cmake\" \"-DTESTS=OFF\"\n{stderr}\n\n  thread 'main' (7) panicked at lib.rs:1:5:\n\n  command did not execute successfully, got: exit status: 1\n"
            ))
            .unwrap()
        };
        let start = "failed to run custom build command for `a v0.1.0 (/a)`: ";
        for (stderr, cause) in [
            (
                "  TYPE=Release\n  CMake Error at Find.cmake:230 (message):\n    Could NOT find Vulkan (missing: glslc)\n  Call Stack (most recent call first):",
                "CMake Error at Find.cmake:230 (message): Could NOT find Vulkan (missing: glslc)",
            ),
            (
                "  gmake: Makefile: No such file or directory",
                "gmake: Makefile: No such file or directory",
            ),
            (
                "",
                "command did not execute successfully, got: exit status: 1",
            ),
        ] {
            assert_eq!(told(stderr), format!("{start}{cause}"));
        }
    }

    #[test]
    fn a_failing_build_script_says_why() {
        let said = "   Compiling a v0.1.0 (/a)\nerror: failed to run custom build command for `a v0.1.0 (/a)`\n\nCaused by:\n  process didn't exit successfully: `/a/target/build-script-build` (exit status: 101)\n  --- stderr\n\n  thread 'main' panicked at build.rs:1:13:\n  unclosed {{ in page.hbs, run npm ci --offline\n  note: run with `RUST_BACKTRACE=1`\n";
        assert_eq!(
            build_script(said).unwrap(),
            "failed to run custom build command for `a v0.1.0 (/a)`: unclosed {{ in page.hbs, run npm ci --offline"
        );
    }
}
