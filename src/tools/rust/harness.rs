use std::collections::HashSet;
use std::path::PathBuf;

use super::compiled::resolved;
use super::{Event, Message, Metadata, Package, Target};

const MISSING: [&str; 2] = ["can't find crate for `test`", "can't find crate for `std`"];
const THROUGH_TEST: &str = "(which `test` depends on)";

#[derive(Default)]
pub(super) struct Lacking {
    targets: HashSet<PathBuf>,
    excuses_all: bool,
}

fn needs_what_the_target_lacks(message: &Message) -> bool {
    match message.code.as_ref().map(|code| code.code.as_str()) {
        Some("E0463") => MISSING.contains(&message.text.as_str()),
        Some("E0152") => message
            .children
            .iter()
            .map(|note| &note.message)
            .chain([&message.text])
            .any(|said| said.contains(THROUGH_TEST)),
        _ => false,
    }
}

impl Lacking {
    pub(super) fn of(stdout: &str, known: Option<&Metadata>) -> Self {
        let mut lacking = Self::default();
        for event in stdout
            .lines()
            .filter(|line| line.contains("E0463") || line.contains("E0152"))
            .filter_map(|line| serde_json::from_str::<Event>(line).ok())
        {
            if event
                .message
                .as_ref()
                .is_some_and(needs_what_the_target_lacks)
            {
                lacking
                    .targets
                    .extend(event.target.map(|target| resolved(&target.src_path)));
            }
        }
        let members: HashSet<PathBuf> = known
            .iter()
            .flat_map(|known| &known.packages)
            .flat_map(|package| &package.targets)
            .map(|target| resolved(&target.src_path))
            .collect();
        lacking.excuses_all = !lacking.targets.is_subset(&members);
        lacking
    }

    pub(super) const fn excuse_every_test(&mut self) {
        self.excuses_all = true;
    }

    pub(super) const fn excuses_all(&self) -> bool {
        self.excuses_all
    }

    pub(super) fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    pub(super) fn has(&self, source: &PathBuf) -> bool {
        self.targets.contains(source)
    }

    pub(super) fn holds(&self, event: &Event) -> bool {
        event
            .target
            .as_ref()
            .is_some_and(|target| self.has(&resolved(&target.src_path)))
    }

    pub(super) fn supersedes(&self, event: &Event) -> bool {
        event
            .message
            .as_ref()
            .is_some_and(|message| message.level == "error")
            && self.holds(event)
    }
}

pub(super) fn with_benches(mut known: Metadata) -> Metadata {
    let without_tests = |target: &Target| target.is_program() && !target.test;
    for package in &mut known.packages {
        if !package.targets.iter().any(without_tests) {
            continue;
        }
        let manifest: toml::Table = std::fs::read_to_string(&package.manifest_path)
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or_default();
        for target in &mut package.targets {
            if without_tests(target) {
                let table = if target.is_library() {
                    manifest.get("lib")
                } else {
                    let programs = manifest.get("bin").and_then(toml::Value::as_array);
                    programs.into_iter().flatten().find(|program| {
                        program.get("name").and_then(toml::Value::as_str) == Some(&target.name)
                    })
                };
                let bench = table.and_then(|table| table.get("bench")?.as_bool());
                target.test = bench != Some(false);
            }
        }
    }
    known
}

pub(super) fn stopped_tests(packages: &[Package], stderr: &str) -> Vec<PathBuf> {
    let mut stopped = Vec::new();
    for said in stderr
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("error: could not compile `"))
    {
        let Some((name, rest)) = said.split_once('`') else {
            continue;
        };
        let unit = rest
            .trim_start()
            .strip_prefix('(')
            .and_then(|rest| Some(rest.split_once(')')?.0));
        stopped.extend(
            packages
                .iter()
                .filter(|package| package.name == name)
                .flat_map(|package| &package.targets)
                .filter(|target| {
                    unit.is_none_or(|unit| {
                        if target.is_library() {
                            unit == "lib test"
                        } else if target.is(&["test"]) {
                            unit == format!("test \"{}\"", target.name)
                        } else {
                            target.is(&["bin"]) && unit == format!("bin \"{}\" test", target.name)
                        }
                    })
                })
                .map(|target| resolved(&target.src_path)),
        );
    }
    stopped
}

pub(super) fn selection(known: &Metadata) -> Vec<&'static str> {
    let has = |wanted: fn(&Target) -> bool| {
        known
            .packages
            .iter()
            .flat_map(|package| &package.targets)
            .any(wanted)
    };
    let library = has(Target::is_library).then_some("--lib");
    let examples = has(|target| target.is(&["example"])).then_some("--examples");
    ["--workspace", "--bins"]
        .into_iter()
        .chain(library)
        .chain(examples)
        .collect()
}

pub(super) fn has_tests(text: &str) -> bool {
    text.lines().any(|line| {
        line.contains("#[test]")
            || (line.contains("cfg")
                && line
                    .replace("not(test)", "")
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .any(|word| word == "test"))
    })
}

#[cfg(test)]
mod tests {
    use super::has_tests;

    #[test]
    fn test_code_is_seen_however_it_is_marked() {
        for text in [
            "#[test]\n",
            "#[cfg(test)]\n",
            "#[cfg(all(not(feature = \"std\"), test))]\n",
        ] {
            assert!(has_tests(text), "{text}");
        }
        for text in ["#![cfg_attr(not(test), no_std)]\n", "fn test_it() {}\n"] {
            assert!(!has_tests(text), "{text}");
        }
    }
}
