#![cfg(unix)]

use std::path::Path;
use std::process::Command;

fn run(dir: &Path, name: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", name])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const FEW: [&str; 2] = ["run = \"sh app/change.sh\"\ncache = false\n", "2 cached"];
const MANY: [&str; 2] = [
    "run = \"cd .. && sh app/change.sh\"\ncache = true\ncwd = \"app\"\ninputs = [\"change.sh\"]\n",
    "3 cached",
];

const CONFIG: &str = r#"[pipelines.all]
tasks = ["early", "change", "late"]
parallel = 1

[tasks.early]
run = "git --version"
cache = true
cwd = "app"
inputs = ["src/**"]

[tasks.change]
CHANGE
[tasks.late]
run = "git --exec-path"
cache = true
cwd = "app"
inputs = ["src/**"]
"#;

const ALIASES: &str = r#"{ "compilerOptions": { "baseUrl": "..", "paths": {
  "@x/one": ["libs/one"], "@x/two": ["libs/two"], "@x/six": ["libs/six"]
} } }
"#;

const SHARED: &str = r#"{ "compilerOptions": { "baseUrl": ".", "paths": {
  "@x/one": ["libs/one"], "@x/two": ["libs/two"], "@x/six": ["libs/six"]
} } }
"#;

const EXTENDS: &str = "{ \"extends\": \"../tsconfig.base.json\" }\n";

const PACKAGE: &str = "{ \"name\": \"app\", \"dependencies\": { \"x\": \"file:../libs/one\" } }\n";

struct Case {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    before: &'static str,
    change: &'static str,
}

const CASES: &[Case] = &[
    Case {
        name: "a file of a shared folder now uses another folder",
        files: &[
            ("tsconfig.base.json", SHARED),
            ("app/tsconfig.json", EXTENDS),
            ("app/src/main.ts", "import \"@x/one\";\n"),
            ("libs/one/index.ts", "import \"@x/two\";\n"),
        ],
        before: "true",
        change: "echo 'import \"@x/six\";' > libs/one/index.ts",
    },
    Case {
        name: "a new file in a shared folder uses another folder",
        files: &[
            ("tsconfig.base.json", SHARED),
            ("app/tsconfig.json", EXTENDS),
            ("app/src/main.ts", "import \"@x/one\";\n"),
            ("libs/one/index.ts", "export {};\n"),
        ],
        before: "true",
        change: "echo 'import \"@x/six\";' > libs/one/more.ts",
    },
    Case {
        name: "a deleted file of a shared folder used another folder",
        files: &[
            ("tsconfig.base.json", SHARED),
            ("app/tsconfig.json", EXTENDS),
            ("app/src/main.ts", "import \"@x/one\";\n"),
            ("libs/one/index.ts", "export {};\n"),
            ("libs/one/more.ts", "import \"@x/six\";\n"),
        ],
        before: "true",
        change: "rm libs/one/more.ts",
    },
    Case {
        name: "a shared folder is made",
        files: &[(
            "app/package.json",
            "{ \"name\": \"app\", \"dependencies\": { \"x\": \"file:../made\" } }\n",
        )],
        before: "true",
        change: "mkdir -p made/src && echo 'export {};' > made/src/a.ts",
    },
    Case {
        name: "a package.json of the same length and time",
        files: &[("app/package.json", PACKAGE)],
        before: "true",
        change: "cp -p app/package.json kept && sed 's:libs/one:libs/two:' kept > app/package.json && touch -r kept app/package.json",
    },
    Case {
        name: "a tsconfig.json of the same length and time",
        files: &[
            ("app/tsconfig.json", ALIASES),
            ("app/src/main.ts", "import \"@x/one\";\n"),
        ],
        before: "true",
        change: "cp -p app/tsconfig.json kept && sed 's:\\[\"libs/one:[\"libs/two:' kept > app/tsconfig.json && touch -r kept app/tsconfig.json",
    },
    Case {
        name: "a symbolic link leads to another folder",
        files: &[(
            "app/package.json",
            "{ \"name\": \"app\", \"dependencies\": { \"x\": \"file:../link\" } }\n",
        )],
        before: "test -e link || ln -s libs/one link",
        change: "rm link && ln -s libs/two link",
    },
    Case {
        name: "a file behind a symbolic link uses another folder",
        files: &[
            ("tsconfig.base.json", SHARED),
            ("app/tsconfig.json", EXTENDS),
            ("app/src/main.ts", "import \"@x/one\";\n"),
            ("other/index.ts", "import \"@x/two\";\n"),
        ],
        before: "test -L libs/one || { rm -r libs/one && ln -s ../other libs/one; }",
        change: "echo 'import \"@x/six\";' > other/index.ts",
    },
];

fn project(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let init = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(init.success());
    write(dir.path(), "rasp.toml", config);
    write(dir.path(), "flags/.gitignore", "*\n");
    dir
}

fn with_many_folders(root: &Path, count: usize) {
    let names: Vec<String> = (0..count).map(|at| format!("f{at}")).collect();
    for name in &names {
        write(root, &format!("{name}/src/a.ts"), "export {};\n");
    }
    let listed = names.join("\", \"");
    write(
        root,
        "app/settings.gradle",
        &format!("includeFlat \"{listed}\"\n"),
    );
}

#[test]
fn a_task_runs_again_when_another_one_changes_what_it_reaches_in_the_same_run() {
    let mut stale = Vec::new();
    for ([change, all], case) in [FEW, MANY]
        .iter()
        .flat_map(|way| CASES.iter().map(move |case| (way, case)))
    {
        let dir = project(&CONFIG.replace("CHANGE", change));
        let root = dir.path();
        with_many_folders(root, 12);
        write(root, "app/src/main.ts", "export {};\n");
        for lib in ["one", "two", "six"] {
            write(root, &format!("libs/{lib}/src/a.ts"), "export {};\n");
        }
        for (path, text) in case.files {
            write(root, path, text);
        }
        write(root, "app/change.sh", case.before);
        drop(run(root, "all"));
        drop(run(root, "all"));
        let again = run(root, "all");
        assert!(
            again.contains(&format!("3 passed ({all})")),
            "{}: {again}",
            case.name
        );
        write(root, "app/change.sh", case.change);
        let said = run(root, "all");
        assert!(
            said.contains("3 passed") && !said.contains("change cached"),
            "{}: {said}",
            case.name
        );
        if !said.contains("3 passed (1 cached)") {
            stale.push((case.name, *all, said));
        }
    }
    assert!(
        stale.is_empty(),
        "cached after a change in the same run: {stale:#?}"
    );
}

const SHARED_FILE: &str = "libs/one/src/a.ts";

const READER: &str = r#"
[tasks.reader]
run = "sh ../reader.sh"
cache = true
cwd = "app"
inputs = ["src/**"]
"#;

fn shop(config: &str, folders: usize, scripts: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = project(&(config.to_owned() + READER));
    let root = dir.path();
    write(root, "app/package.json", PACKAGE);
    write(root, "app/src/main.ts", "export {};\n");
    write(root, SHARED_FILE, "old\n");
    with_many_folders(root, folders);
    for (name, text) in scripts {
        write(root, name, text);
    }
    dir
}

fn never_shows_the_other_state(root: &Path, first: &str) {
    write(root, SHARED_FILE, "old\n");
    let said = run(root, "reader");
    assert!(
        said.contains("1 passed") && said.contains("old") && !said.contains("new"),
        "{first}\n{said}"
    );
}

#[test]
fn a_task_that_ends_together_with_the_one_that_changed_its_file_is_not_kept() {
    const CONFIG: &str = r#"[pipelines.all]
tasks = ["writer", "reader"]
parallel = 2

[tasks.writer]
run = "sh writer.sh"
cache = false
"#;
    for folders in [1, 12, 40] {
        let dir = shop(
            CONFIG,
            folders,
            &[
                (
                    "writer.sh",
                    "until test -e flags/reader; do sleep 0.01; done\necho new > libs/one/src/a.ts\n: > flags/writer\n",
                ),
                (
                    "reader.sh",
                    ": > ../flags/reader\nuntil test -e ../flags/writer; do sleep 0.01; done\ncat ../libs/one/src/a.ts\n",
                ),
            ],
        );
        let first = run(dir.path(), "all");
        assert!(first.contains("2 passed (0 cached)"), "{first}");
        never_shows_the_other_state(dir.path(), &first);
    }
}

#[test]
fn a_task_that_starts_right_after_others_sees_what_a_running_one_writes() {
    const CONFIG: &str = r#"[pipelines.all]
tasks = ["one", "two", "writer", "reader"]
parallel = 3

[tasks.one]
run = "git --version"
cache = true
cwd = "app"
inputs = ["src/**"]

[tasks.two]
run = "git --exec-path"
cache = true
cwd = "app"
inputs = ["src/**"]

[tasks.writer]
run = "sh writer.sh"
cache = false
"#;
    for folders in [1, 12, 40] {
        let dir = shop(
            CONFIG,
            folders,
            &[
                (
                    "writer.sh",
                    "until test -e flags/reader; do sleep 0.01; done\necho new > libs/one/src/a.ts\n: > flags/writer\n",
                ),
                (
                    "reader.sh",
                    ": > ../flags/reader\nuntil test -e ../flags/writer; do sleep 0.01; done\ncat ../libs/one/src/a.ts\n",
                ),
            ],
        );
        let first = run(dir.path(), "all");
        assert!(first.contains("4 passed (0 cached)"), "{first}");
        never_shows_the_other_state(dir.path(), &first);
    }
}

#[test]
fn a_task_that_writes_while_the_folders_are_looked_at_again_leaves_nothing_wrong() {
    const CONFIG: &str = r#"[pipelines.all]
tasks = ["one", "writer", "reader"]
parallel = 2

[tasks.one]
run = "sh ../one.sh"
cache = true
cwd = "app"
inputs = ["src/**"]

[tasks.writer]
run = "sh writer.sh"
cache = false
"#;
    for (folders, wait) in [1, 150]
        .into_iter()
        .flat_map(|many| (0..12).map(move |at| (many, at)))
    {
        let writer = format!(
            "until test -e flags/one; do :; done\nsleep 0.0{wait:02}\necho new > libs/one/src/a.ts\n"
        );
        let dir = shop(
            CONFIG,
            folders,
            &[
                ("one.sh", ": > ../flags/one\n"),
                ("writer.sh", &writer),
                ("reader.sh", "sleep 0.03\ncat ../libs/one/src/a.ts\n"),
            ],
        );
        let first = run(dir.path(), "all");
        assert!(first.contains("3 passed"), "{first}");
        never_shows_the_other_state(dir.path(), &first);
    }
}

#[test]
fn a_task_at_the_top_that_ends_with_many_packages_changes_no_other_key() {
    const CONFIG: &str = r#"[pipelines.all]
tasks = ["gate", "first", "second"]
parallel = 13

[tasks.gate]
run = "sh wait.sh ."
cache = true
inputs = []

[tasks.first]
run = "sh ../../wait.sh ../.."
workspaces = true
inputs = ["a"]

[tasks.second]
run = "git --version"
workspaces = true
inputs = ["a"]
deps = ["gate"]
"#;
    const WAIT: &str = ": > $1/flags/$$\nfor _ in $(seq 500); do\n  test $(ls $1/flags | wc -l) -ge 13 && exit 0\n  sleep 0.01\ndone\nexit 1\n";
    for round in 0..6 {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in [".git", "flags"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        write(root, "rasp.toml", CONFIG);
        write(root, "wait.sh", WAIT);
        write(root, "package-lock.json", "{}\n");
        write(
            root,
            "package.json",
            "{ \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
        );
        for at in 0..12 {
            let manifest = format!("{{ \"name\": \"p{at}\" }}\n");
            write(root, &format!("packages/p{at}/package.json"), &manifest);
            write(root, &format!("packages/p{at}/a"), "a\n");
        }
        let first = run(root, "all");
        assert!(
            first.contains("25 passed (0 cached)"),
            "round {round}: {first}"
        );
        let second = run(root, "all");
        assert!(
            second.contains("25 passed (25 cached)"),
            "round {round}: {first}{second}"
        );
    }
}

const IGNORED: &[(&str, &str)] = &[
    ("g/package.json", "{ \"name\": \"g\" }\n"),
    ("gen/.gitignore", "*\n"),
    (
        "gen/package.json",
        "{ \"name\": \"gen\", \"dependencies\": { \"g\": \"file:../g\" } }\n",
    ),
    (
        "app/package.json",
        "{ \"name\": \"app\", \"dependencies\": { \"gen\": \"file:../gen\" } }\n",
    ),
];
const LINKED: &[(&str, &str)] = &[
    ("g/package.json", "{ \"name\": \"g\" }\n"),
    (
        "shared-src/package.json",
        "{ \"name\": \"s\", \"dependencies\": { \"g\": \"file:../g\" } }\n",
    ),
    ("app/package.json", "{\n  \"name\": \"app\"\n}\n"),
];

#[test]
fn tasks_that_end_together_do_not_hide_from_each_other_what_they_reach() {
    let app = "[tasks.app]\nrun = \"sleep 0.1\"\ncwd = \"app\"\ncache = true\n";
    let others = [
        (
            IGNORED,
            "[tasks.other]\nrun = \"sleep 0.1\"\ncwd = \"gen\"\ncache = true\n",
        ),
        (LINKED, "[tasks.other]\nstep = \"fmt\"\ncwd = \"app\"\n"),
        (
            LINKED,
            "[tasks.other]\nrun = \"sleep 0.1\"\ncwd = \"app\"\ninputs = []\ncache = true\n",
        ),
    ];
    for (files, other) in others {
        for (order, tasks) in [
            ("\"other\", \"app\"", [other, app]),
            ("\"app\", \"other\"", [app, other]),
        ] {
            let config = format!(
                "[pipelines.all]\ntasks = [{order}]\nparallel = 2\n\n{}",
                tasks.join("\n")
            );
            let dir = project(&config);
            let root = dir.path();
            for (name, text) in files {
                write(root, name, text);
            }
            if files == LINKED {
                std::os::unix::fs::symlink("../shared-src", root.join("app/shared")).unwrap();
            }
            let first = run(root, "all");
            assert!(first.contains("2 passed (0 cached)"), "{config}: {first}");
            let second = run(root, "all");
            assert!(second.contains("2 passed (2 cached)"), "{config}: {second}");
            write(root, "g/index.js", "export {};\n");
            let third = run(root, "all");
            assert!(third.contains("2 passed (1 cached)"), "{config}: {third}");
            assert!(!third.contains("app cached"), "{config}: {third}");
        }
    }
}
