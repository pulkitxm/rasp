use std::collections::{BTreeMap, BTreeSet};

use super::risk::{self, Project, Root};
use super::script::{Lang, Step};
use super::shell::{assignment, program};
use super::{Found, Job};

const BUILDS_NOTHING: &[&str] = &[
    "lint", "fmt", "format", "tidy", "cppcheck", "style", "docs", "doc", "help", "version", "spell",
];

const COMPILERS: &[&str] = &[
    "CC",
    "CXX",
    "CFLAGS",
    "CXXFLAGS",
    "CPPFLAGS",
    "LDFLAGS",
    "CMAKE_GENERATOR",
];

const COMPILES: &[&str] = &[
    "$(CC)", "${CC}", "$(CXX)", "${CXX}", ".o", "gcc", "g++", "clang", "cc ",
];

const CMAKE: Tool = Tool {
    keeps: &["CMakeCache.txt", "CMakeFiles"],
    leaves: Some("_deps/*-subbuild"),
};

const MESON: Tool = Tool {
    keeps: &["meson-private", "meson-info"],
    leaves: None,
};

const MESON_VALUES: &[&str] = &[
    "-D",
    "--backend",
    "--buildtype",
    "--cross-file",
    "--default-library",
    "--layout",
    "--libdir",
    "--native-file",
    "--optimization",
    "--pkg-config-path",
    "--prefix",
    "--unity",
    "--warnlevel",
    "--wrap-mode",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tool {
    keeps: &'static [&'static str],
    leaves: Option<&'static str>,
}

#[derive(Debug, Default)]
struct Use {
    tool: Option<Tool>,
    setup: Vec<String>,
    env: BTreeMap<String, String>,
    is_cleaned: bool,
}

type Uses = BTreeMap<String, Use>;

fn value_of<'a>(rest: &[&'a str], flag: &str) -> Option<&'a str> {
    rest.iter().enumerate().find_map(|(at, word)| {
        let value = word.strip_prefix(flag)?;
        if value.is_empty() {
            return rest.get(at + 1).copied();
        }
        Some(value.trim_start_matches('='))
    })
}

fn targets<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    rest.iter()
        .copied()
        .filter(|word| !word.starts_with('-') && !word.contains('='))
        .collect()
}

fn builds_nothing(rest: &[&str]) -> bool {
    let targets = targets(rest);
    !targets.is_empty()
        && targets.iter().all(|target| {
            target
                .split(['-', '_', ':'])
                .any(|part| BUILDS_NOTHING.contains(&part))
        })
}

fn folder_of_preset(name: &str, project: &Project) -> Option<String> {
    let presets: Vec<serde_json::Value> = ["CMakePresets.json", "CMakeUserPresets.json"]
        .iter()
        .filter_map(|file| serde_json::from_str(&project.script(file)?).ok())
        .collect();
    let named = |name: &str| {
        presets
            .iter()
            .filter_map(|file| file.get("configurePresets")?.as_array())
            .flatten()
            .find(|preset| preset.get("name").and_then(|found| found.as_str()) == Some(name))
    };
    let mut open = vec![name.to_owned()];
    let mut seen = BTreeSet::new();
    while let Some(next) = open.pop() {
        let Some(preset) = named(&next).filter(|_| seen.insert(next.clone())) else {
            continue;
        };
        if let Some(folder) = preset.get("binaryDir").and_then(|folder| folder.as_str()) {
            let folder = folder.replace("${presetName}", name);
            let inside = folder.strip_prefix("${sourceDir}").unwrap_or(&folder);
            return Some(inside.trim_start_matches('/').to_owned());
        }
        match preset.get("inherits") {
            Some(serde_json::Value::String(parent)) => open.push(parent.clone()),
            Some(serde_json::Value::Array(parents)) => open.extend(
                parents
                    .iter()
                    .rev()
                    .filter_map(|parent| parent.as_str().map(str::to_owned)),
            ),
            _ => {}
        }
    }
    None
}

fn configures(name: &str, rest: &[&str], project: &Project) -> Option<(String, Tool)> {
    let has = |flags: &[&str]| rest.iter().any(|word| flags.contains(word));
    match name {
        "cmake" if has(&["--build", "--install", "-E", "-P", "--version", "--help"]) => None,
        "cmake" => {
            let folder = value_of(rest, "-B").map(str::to_owned);
            let preset = value_of(rest, "--preset");
            let folder = folder.or_else(|| {
                let of_preset = folder_of_preset(preset?, project);
                Some(of_preset.unwrap_or_else(|| "$the_folder_of_a_preset".to_owned()))
            });
            Some((folder.unwrap_or_else(|| ".".to_owned()), CMAKE))
        }
        "meson" if has(&["test", "compile", "install", "--version", "dist"]) => None,
        "meson" => {
            let mut words = rest.iter().filter(|word| **word != "setup");
            while let Some(word) = words.next() {
                if MESON_VALUES.contains(word) {
                    _ = words.next();
                } else if !word.starts_with('-') {
                    return Some(((*word).to_owned(), MESON));
                }
            }
            None
        }
        _ => None,
    }
}

fn read_by(makefile: Option<&str>, name: &str) -> bool {
    makefile.is_none_or(|text| {
        COMPILERS.contains(&name) || text.contains("include ") || text.contains(name)
    })
}

fn note(uses: &mut Uses, words: &[String], given: &BTreeMap<String, String>, project: &Project) {
    let Some((first, rest)) = words.split_first() else {
        return;
    };
    let name = program(first);
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    let placed = |folder: &str| project.folder(folder).unwrap_or_else(|| folder.to_owned());
    if let Some((folder, tool)) = configures(name, &rest, project) {
        let place = uses.entry(placed(&folder)).or_default();
        let is_ours = project
            .folder(&folder)
            .is_some_and(|folder| project.can_start_afresh(&folder, tool.keeps));
        place.tool = is_ours.then_some(tool);
        place.setup.push(rest.join(" "));
        place.env.extend(given.clone());
        return;
    }
    let is_make = matches!(name, "make" | "gmake");
    if !is_make && !matches!(name, "ninja" | "configure") || builds_nothing(&rest) {
        return;
    }
    let folder = value_of(&rest, "-C").unwrap_or(".");
    let folder = if name == "configure" { "." } else { folder };
    let mut there = project.clone();
    there.enter(folder);
    let makefile = ["GNUmakefile", "makefile", "Makefile"]
        .iter()
        .find_map(|file| there.script(file))
        .filter(|_| is_make);
    let compiles = makefile
        .as_deref()
        .is_none_or(|text| COMPILES.iter().any(|sign| text.contains(sign)));
    let place = uses.entry(placed(folder)).or_default();
    if place.tool.is_some() {
        return;
    }
    let is_first = place.setup.is_empty();
    if is_first
        && targets(&rest)
            .first()
            .is_some_and(|target| matches!(*target, "clean" | "distclean" | "mrproper"))
    {
        place.is_cleaned = true;
    }
    let counts = |name: &str| COMPILERS.contains(&name) || compiles;
    place.setup.extend(
        rest.iter()
            .filter(|word| assignment(word).is_some_and(|(name, _)| counts(name)))
            .map(|word| (*word).to_owned()),
    );
    place.env.extend(
        given
            .iter()
            .filter(|(name, _)| counts(name) && read_by(makefile.as_deref(), name))
            .map(|(name, value)| (name.clone(), value.clone())),
    );
}

fn uses_of(job: &Job, root: &Root) -> Uses {
    let mut uses = Uses::new();
    for step in job.steps.iter().filter(|step| step.lang != Lang::Pwsh) {
        let mut env = job.env.clone();
        env.extend(step.env.clone());
        let project = Project::at(root, step.dir.as_deref()).with_values(&env);
        risk::walk(&step.run, &project, |command, project| {
            let mut given = env.clone();
            given.extend(command.sets.iter().cloned());
            note(&mut uses, &project.words(command), &given, project);
        });
    }
    uses
}

fn afresh(folder: &str, tool: Tool) -> Step {
    let within = |name: &str| {
        if folder.is_empty() {
            name.to_owned()
        } else {
            format!("{folder}/{name}")
        }
    };
    let mut paths: Vec<String> = tool
        .keeps
        .iter()
        .map(|name| format!("\"{}\"", within(name)))
        .collect();
    paths.extend(tool.leaves.map(|name| {
        if folder.is_empty() {
            name.to_owned()
        } else {
            format!("\"{folder}\"/{name}")
        }
    }));
    Step {
        name: Some(format!("start {} afresh", shown(folder))),
        ..Step::plain(format!("rm -rf {}", paths.join(" ")))
    }
}

const fn shown(folder: &str) -> &str {
    if folder.is_empty() { "." } else { folder }
}

pub(super) fn keep_builds_apart(found: &mut Found, root: &Root) {
    let mut order: Vec<usize> = (0..found.jobs.len()).collect();
    order.sort_by_key(|index| {
        let job = found.jobs.get(*index);
        job.is_some_and(|job| job.outside.is_some())
    });
    let mut used: BTreeMap<String, Vec<(usize, Use)>> = BTreeMap::new();
    let mut dropped: BTreeMap<usize, (String, String)> = BTreeMap::new();
    for index in order {
        let Some(job) = found.jobs.get(index) else {
            continue;
        };
        let here = uses_of(job, root);
        let clash = here.iter().find_map(|(folder, mine)| {
            let (other, _) = used.get(folder)?.iter().find(|(_, other)| {
                let is_same = other.setup == mine.setup && other.env == mine.env;
                let is_afresh = other.tool.is_some() && mine.tool.is_some()
                    || other.is_cleaned && mine.is_cleaned;
                !is_same && !is_afresh
            })?;
            Some((folder.clone(), found.jobs.get(*other)?.name.clone()))
        });
        if let Some(clash) = clash {
            drop(dropped.insert(index, clash));
            continue;
        }
        for (folder, mine) in here {
            used.entry(folder).or_default().push((index, mine));
        }
    }
    for (folder, users) in used {
        let Some(((_, first), others)) = users.split_first() else {
            continue;
        };
        let differ = others
            .iter()
            .any(|(_, other)| other.setup != first.setup || other.env != first.env);
        let Some(tool) = first.tool.filter(|_| differ) else {
            continue;
        };
        let mut names = Vec::new();
        for (index, _) in &users {
            if let Some(job) = found.jobs.get_mut(*index) {
                names.push(job.name.clone());
                job.steps.insert(0, afresh(&folder, tool));
            }
        }
        found.note(format!(
            "{} set up the build folder {} in different ways, so each sets it up afresh",
            names.join(", "),
            shown(&folder)
        ));
    }
    let mut left = Vec::new();
    for (index, clash) in dropped.into_iter().rev() {
        left.push((found.jobs.remove(index).name, clash));
    }
    for (job, (folder, first)) in left.into_iter().rev() {
        found.leave_out(
            &job,
            "",
            format!(
                "builds in the folder {} that {first} builds in with another compiler or other flags, so it would test what {first} built",
                shown(&folder)
            ),
        );
    }
}
