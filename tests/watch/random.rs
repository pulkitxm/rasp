use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::watching::{Project, Watch};

const STEPS: usize = 25;
const PATIENCE: Duration = Duration::from_secs(15);

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % 0xffff).unwrap() % limit
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

const SOURCES: &[(&str, &[&str])] = &[
    (
        "js",
        &[
            "export const x = 1;\n",
            "debugger;\n",
            "import { x } from './a.js';\nconsole.log(x);\n",
            "import { x } from './sub/b.js';\nexport const y = x;\n",
            "\n\ndebugger;\nexport const x = 2;\n",
            "",
        ],
    ),
    (
        "py",
        &[
            "x = 1\n",
            "import os\n",
            "from sub import c\n\nprint(c)\n",
            "def f(:\n",
            "import os\nimport sys\n\nprint(sys)\n",
        ],
    ),
];

const CONFIGS: &[(&str, &[&str])] = &[
    (
        "rasp.toml",
        &[
            "[rules]\ndebug-leftovers = \"off\"\n",
            "[rules]\ndebug-leftovers = \"error\"\n",
            "[files]\nexclude = [\"sub/**\"]\n",
            "[rules\n",
        ],
    ),
    (
        "ruff.toml",
        &[
            "lint.select = [\"F\"]\n",
            "lint.ignore = [\"F401\"]\n",
            "extend-exclude = [\"sub\"]\n",
        ],
    ),
    ("sub/ruff.toml", &["lint.ignore = [\"F401\"]\n"]),
    (
        ".oxlintrc.json",
        &[
            "{ \"rules\": { \"no-debugger\": \"off\" } }\n",
            "{ \"ignorePatterns\": [\"sub\"] }\n",
            "{ \"plugins\": [\"import\"], \"rules\": { \"import/no-cycle\": \"error\" } }\n",
        ],
    ),
    (".gitignore", &["sub/\n", "*.py\n", "a.js\n"]),
    (
        "package.json",
        &[
            "{ \"name\": \"p\", \"main\": \"a.js\" }\n",
            "{ \"name\": \"p\", \"main\": \"sub/b.js\" }\n",
        ],
    ),
];

fn step(project: &Project, random: &mut Random) -> String {
    let stem = random.pick(&["a", "b", "sub/b", "sub/c", "new/d"]);
    if random.below(4) == 0 {
        let (name, texts) = random.pick(CONFIGS);
        if project.path(name).exists() && random.below(2) == 0 {
            project.remove(name);
            return format!("remove {name}");
        }
        let text = random.pick(texts);
        project.write(name, text);
        return format!("write {name} {text:?}");
    }
    let (extension, texts) = random.pick(SOURCES);
    let name = format!("{stem}.{extension}");
    if project.path(&name).exists() {
        match random.below(5) {
            0 => {
                project.remove(&name);
                return format!("remove {name}");
            }
            1 => {
                let to = format!("{}.{extension}", random.pick(&["a", "b", "sub/z"]));
                std::fs::create_dir_all(project.path("sub")).unwrap();
                project.rename(&name, &to);
                return format!("rename {name} to {to}");
            }
            _ => {}
        }
    }
    let text = random.pick(texts);
    if random.below(2) == 0 {
        project.write(&name, text);
    } else {
        project.write_in_place(&name, text);
    }
    format!("write {name} {text:?}")
}

fn line(finding: &Value) -> String {
    let message = finding["message"].as_str().unwrap();
    format!(
        "{}:{}:{} {} {} {}",
        finding["path"].as_str().unwrap(),
        finding["line"],
        finding["column"],
        finding["severity"].as_str().unwrap(),
        message.lines().next().unwrap_or_default(),
        finding["rule"].as_str().unwrap()
    )
}

fn is_excluded(project: &Project, path: &str) -> bool {
    let read = |name: &str| std::fs::read_to_string(project.path(name)).unwrap_or_default();
    let by_git = match read(".gitignore").trim() {
        "sub/" => path.starts_with("sub/"),
        "*.py" => Path::new(path).extension() == Some("py".as_ref()),
        "a.js" => path == "a.js",
        _ => false,
    };
    by_git || (path.starts_with("sub/") && read("rasp.toml").contains("sub/**"))
}

struct Fresh {
    found: BTreeSet<String>,
    knows_unused: bool,
    skipped: Vec<String>,
}

fn fresh(project: &Project) -> Option<Fresh> {
    let mut found = BTreeSet::new();
    for args in [
        &["check", "--format=json"],
        &["lint", "--output-format=json"],
    ] {
        let output = project.rasp(args).output().unwrap();
        if output.stdout.is_empty() && output.status.success() {
            continue;
        }
        let report: Value = serde_json::from_slice(&output.stdout).ok()?;
        let findings = report["diagnostics"].as_array()?.iter();
        found.extend(
            findings
                .filter(|finding| !is_excluded(project, finding["path"].as_str().unwrap()))
                .map(line),
        );
    }
    let output = project
        .rasp(&["deadcode", "--reporter=codeclimate"])
        .output()
        .unwrap();
    if output.status.code()? > 1 {
        return Some(Fresh {
            found,
            knows_unused: false,
            skipped: Vec::new(),
        });
    }
    let skipped = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("warning: skipped "))
        .filter_map(|line| Some(line.split_once(": ")?.0.to_owned()))
        .collect();
    let unused: Value = serde_json::from_slice(&output.stdout).ok()?;
    for unused in unused.as_array()? {
        if is_excluded(project, unused["location"]["path"].as_str()?) {
            continue;
        }
        let level = if unused["severity"] == "major" {
            "error"
        } else {
            "warn"
        };
        _ = found.insert(format!(
            "{}:{}:1 {level} {} deadcode/{}",
            unused["location"]["path"].as_str()?,
            unused["location"]["lines"]["begin"],
            unused["description"].as_str()?,
            unused["check_name"].as_str()?
        ));
    }
    Some(Fresh {
        found,
        knows_unused: true,
        skipped,
    })
}

fn known(state: &BTreeSet<String>, fresh: &Fresh) -> BTreeSet<String> {
    state
        .iter()
        .filter(|line| {
            let is_skipped = |file: &String| line.starts_with(&format!("{file}:"));
            !line.contains(" deadcode/")
                || (fresh.knows_unused && !fresh.skipped.iter().any(is_skipped))
        })
        .cloned()
        .collect()
}

fn follow(watch: &mut Watch, state: &mut BTreeSet<String>, fresh: &Fresh) -> bool {
    let end = Instant::now() + PATIENCE;
    while known(state, fresh) != fresh.found {
        let Some(summary) = watch.within(end.saturating_duration_since(Instant::now())) else {
            return false;
        };
        let listed = summary.listed();
        if !listed.is_empty() || summary.has(" 0 remaining") {
            *state = listed;
        }
    }
    true
}

fn agrees_with_fresh_runs(seed: u64) -> u64 {
    let project = Project::new(&[
        ("package.json", "{ \"name\": \"p\", \"main\": \"a.js\" }\n"),
        ("a.js", "export const x = 1;\n"),
        ("sub/b.js", "debugger;\n"),
        ("sub/c.py", "import os\n"),
    ]);
    let mut random = Random(seed);
    let mut watch = project.watch(&[]);
    let mut state = BTreeSet::new();
    let mut steps = Vec::new();
    let mut compared = 0;
    for _ in 0..STEPS {
        if let Some(wanted) = fresh(&project)
            && wanted.found.len() <= 7
        {
            compared += 1;
            assert!(
                follow(&mut watch, &mut state, &wanted),
                "seed {seed}\n{}\n\nmissing {:#?}\n\nextra {:#?}\n\n{}",
                steps.join("\n"),
                wanted.found.difference(&state).collect::<Vec<_>>(),
                state.difference(&wanted.found).collect::<Vec<_>>(),
                watch.seen.join("\n")
            );
        }
        for _ in 0..=random.below(3) {
            steps.push(step(&project, &mut random));
        }
    }
    compared
}

#[test]
#[ignore = "takes minutes, set RASP_WATCH_SEEDS to how many seeds to try"]
fn random_changes_end_in_what_fresh_runs_find_for_many_seeds() {
    let seeds: u64 = std::env::var("RASP_WATCH_SEEDS").unwrap().parse().unwrap();
    let compared: u64 = (1..=seeds)
        .map(|seed| agrees_with_fresh_runs(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)))
        .sum();
    assert!(
        compared >= seeds * 8,
        "{seeds} seeds compared {compared} times"
    );
}

#[test]
fn random_changes_end_in_what_fresh_runs_find_1() {
    assert!(agrees_with_fresh_runs(0x9e37_79b9) >= 8);
}

#[test]
fn random_changes_end_in_what_fresh_runs_find_2() {
    assert!(agrees_with_fresh_runs(0x7f4a_7c15) >= 8);
}

#[test]
fn random_changes_end_in_what_fresh_runs_find_3() {
    assert!(agrees_with_fresh_runs(0x1ce4_e5b9) >= 8);
}
