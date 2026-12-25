use std::collections::HashSet;
use std::path::PathBuf;

use super::compiled::resolved;
use super::{Event, Message, Package, Target};

const MISSING: [&str; 2] = ["can't find crate for `test`", "can't find crate for `std`"];
const THROUGH_TEST: &str = "(which `test` depends on)";

#[derive(Default)]
pub(super) struct Lacking {
    targets: HashSet<PathBuf>,
    without_std: HashSet<PathBuf>,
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
    pub(super) fn of(stdout: &str, packages: &[Package]) -> Self {
        let mut lacking = Self::default();
        for event in stdout
            .lines()
            .filter(|line| line.contains("E0463") || line.contains("E0152"))
            .filter_map(|line| serde_json::from_str::<Event>(line).ok())
        {
            let (Some(message), Some(target)) = (&event.message, &event.target) else {
                continue;
            };
            if needs_what_the_target_lacks(message) {
                let source = resolved(&target.src_path);
                if message.code() == "E0463" {
                    _ = lacking.without_std.insert(source.clone());
                }
                _ = lacking.targets.insert(source);
            }
        }
        let members: HashSet<PathBuf> = packages
            .iter()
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

    pub(super) fn supersedes(&self, event: &Event) -> bool {
        let (Some(message), Some(target)) = (&event.message, &event.target) else {
            return false;
        };
        let source = resolved(&target.src_path);
        let is_about_the_harness = self.without_std.contains(&source)
            || needs_what_the_target_lacks(message)
            || message.primary().is_none();
        message.level == "error" && self.has(&source) && is_about_the_harness
    }
}

pub(super) fn with_benches(packages: &mut [Package]) {
    let without_tests =
        |target: &Target| !target.test && (target.is_program() || target.is(&["bench"]));
    for package in packages {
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
                    let kind = if target.is(&["bench"]) {
                        "bench"
                    } else {
                        "bin"
                    };
                    let programs = manifest.get(kind).and_then(toml::Value::as_array);
                    programs.into_iter().flatten().find(|program| {
                        program.get("name").and_then(toml::Value::as_str) == Some(&target.name)
                    })
                };
                let bench = table.and_then(|table| table.get("bench")?.as_bool());
                target.test = bench != Some(false);
            }
        }
    }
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
        if unit.is_some() && !rest.contains(" due to ") {
            continue;
        }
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

pub(super) fn selection(packages: &[Package]) -> Vec<&'static str> {
    let has = |wanted: fn(&Target) -> bool| {
        packages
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
    let names_tests = |condition: &str| {
        let outside_strings = condition.split('"').step_by(2);
        let condition: String = outside_strings.flat_map(str::split_whitespace).collect();
        condition
            .replace("not(test)", "")
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word == "test")
    };
    text.contains("#[test]")
        || text
            .match_indices("cfg")
            .filter_map(|(at, _)| text.get(at..))
            .any(|text| names_tests(condition(text)))
}

fn condition(text: &str) -> &str {
    let mut depth = 0_usize;
    let end = text.find(|c: char| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && matches!(c, ')' | ']' | '\n' | ';')
    });
    text.get(..end.unwrap_or(text.len())).unwrap_or(text)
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
            "#[cfg(\r\n    all(\r\n        not(feature = \"x\"),\r\n        test\r\n    )\r\n)]\r\nmod tests {}",
        ] {
            assert!(has_tests(text), "{text}");
        }
        for text in [
            "#![cfg_attr(not(test), no_std)]\n",
            "#[cfg(\n    not( test )\n)]\nfn a() {}\n",
            "fn test_it() {}\n",
            "#[cfg(feature = \"test-utils\")]\nfn a() {}\n",
            "let cfg = 1;\nlet test = (2);\n",
        ] {
            assert!(!has_tests(text), "{text}");
        }
    }
}
