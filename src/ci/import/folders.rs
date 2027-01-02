use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::risk::{Project, Root};
use super::script::{Lang, Step};
use super::shell::{SHELLS, assignment, program};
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

fn compiles(makefile: &str) -> bool {
    makefile
        .lines()
        .map(|line| line.split_once('#').map_or(line, |(code, _)| code))
        .any(|line| {
            COMPILES.as_ref().is_some_and(|signs| signs.is_match(line))
                || CALLS_MAKE.as_ref().is_some_and(|calls| {
                    calls.is_match(line)
                        && (line.contains("cd ")
                            || line.contains(" -C")
                            || line.contains(" -f")
                            || line.contains("--directory"))
                })
        })
}

static CALLS_MAKE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\$[({]MAKE[)}]|(?:^|[\s@=(/-])make\s").ok());

static COMPILES: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"\$[({](?:CC|CXX)[)}]|\.o(?:[^A-Za-z0-9_]|$)|(?:^|[\s@=(/-])(?:gcc|g\+\+|clang|clang\+\+|cc|c\+\+)\s",
    )
    .ok()
});

const CMAKE: Tool = Tool {
    keeps: &["CMakeCache.txt", "CMakeFiles"],
    leaves: &["_deps/*-subbuild", "*-prefix"],
};

const MESON: Tool = Tool {
    keeps: &["meson-private", "meson-info"],
    leaves: &[],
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
    leaves: &'static [&'static str],
}

#[derive(Debug, Default)]
struct Use {
    tool: Option<Tool>,
    setup: Vec<String>,
    env: BTreeMap<String, String>,
    is_cleaned: bool,
    is_configured: bool,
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

fn presets_in(project: &Project) -> Vec<Value> {
    let mut open = vec![
        "CMakeUserPresets.json".to_owned(),
        "CMakePresets.json".to_owned(),
    ];
    let mut seen = BTreeSet::new();
    let mut presets = Vec::new();
    while let Some(file) = open.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        let text = project.script(&file);
        let Some(found) = text.and_then(|text| serde_json::from_str::<Value>(&text).ok()) else {
            continue;
        };
        let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
        for name in named_in(found.get("include")) {
            open.push(if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            });
        }
        presets.push(found);
    }
    presets
}

fn named_in(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(name)) => vec![name.clone()],
        Some(Value::Array(names)) => names
            .iter()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn folder_of_preset(name: &str, is_workflow: bool, project: &Project) -> Option<String> {
    let presets = presets_in(project);
    let named = |list: &str, name: &str| {
        presets
            .iter()
            .filter_map(|file| file.get(list)?.as_array())
            .flatten()
            .find(|preset| preset.get("name").and_then(Value::as_str) == Some(name))
    };
    let first_step = |workflow: &Value| {
        let step = workflow.get("steps")?.as_array()?.first()?;
        step.get("name")?.as_str().map(str::to_owned)
    };
    let name = if is_workflow {
        named("workflowPresets", name).and_then(first_step)?
    } else {
        name.to_owned()
    };
    let mut open = vec![name.clone()];
    let mut seen = BTreeSet::new();
    while let Some(next) = open.pop() {
        let Some(preset) = named("configurePresets", &next).filter(|_| seen.insert(next.clone()))
        else {
            continue;
        };
        if let Some(folder) = preset.get("binaryDir").and_then(Value::as_str) {
            let folder = folder.replace("${presetName}", &name);
            let inside = folder.strip_prefix("${sourceDir}").unwrap_or(&folder);
            return Some(inside.trim_start_matches('/').to_owned());
        }
        open.extend(named_in(preset.get("inherits")).into_iter().rev());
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
                let of_preset = folder_of_preset(preset?, has(&["--workflow"]), project);
                Some(of_preset.unwrap_or_else(|| "$the_folder_of_a_preset".to_owned()))
            });
            Some((folder.unwrap_or_else(|| ".".to_owned()), CMAKE))
        }
        "meson" if has(&["test", "compile", "install", "--version", "dist"]) => None,
        "meson" => {
            let mut words = rest
                .iter()
                .filter(|word| !matches!(**word, "setup" | "configure"));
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
    COMPILERS.contains(&name)
        || makefile.is_some_and(|text| {
            let is_shared = text.contains("include ") || text.contains("$(MAKE)");
            is_shared || text.contains(name)
        })
}

fn note(uses: &mut Uses, words: &[String], given: &BTreeMap<String, String>, project: &Project) {
    let is_shell = words
        .first()
        .is_some_and(|word| SHELLS.contains(&program(word)));
    let words = words.get(usize::from(is_shell)..).unwrap_or_default();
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
        place.is_configured = true;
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
    let compiles = makefile.as_deref().is_none_or(compiles);
    let place = uses.entry(placed(folder)).or_default();
    if place.is_configured {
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
            .filter(|word| {
                name == "configure" || assignment(word).is_some_and(|(name, _)| counts(name))
            })
            .map(|word| (*word).to_owned()),
    );
    place.env.extend(
        given
            .iter()
            .filter(|(name, _)| counts(name) && read_by(makefile.as_deref(), name))
            .map(|(name, value)| (name.clone(), value.clone())),
    );
}

fn uses_of(job: &Job, project: &Project) -> Uses {
    let mut uses = Uses::new();
    let mut given = BTreeMap::new();
    for step in job.steps.iter().filter(|step| step.lang != Lang::Pwsh) {
        let mut env = job.env.clone();
        env.extend(step.env.clone());
        let project = project.beside(step.dir.as_deref(), &env);
        for run in project.runs_of(&step.run) {
            let sets = run.words.iter().filter_map(|word| assignment(word));
            given.extend(sets.map(|(name, value)| (name.to_owned(), value.to_owned())));
            note(&mut uses, &run.words, &run.env, &run.project);
        }
    }
    for place in uses.values_mut().filter(|place| place.is_configured) {
        place.env.extend(given.clone());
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
    let leaves = tool.leaves.iter().filter(|_| !folder.is_empty());
    paths.extend(leaves.map(|name| format!("\"{folder}\"/{name}")));
    Step {
        name: Some(format!("start {} afresh", shown(folder))),
        ..Step::plain(format!("rm -rf {}", paths.join(" ")))
    }
}

const fn shown(folder: &str) -> &str {
    if folder.is_empty() { "." } else { folder }
}

pub(super) fn keep_builds_apart(found: &mut Found, root: &Root) {
    let project = Project::at(root, None);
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
        let here = uses_of(job, &project);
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
