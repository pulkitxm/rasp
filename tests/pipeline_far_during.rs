#![cfg(unix)]

use std::path::Path;
use std::process::Command;

fn run(dir: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "all"])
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

const CONFIG: &str = r#"[pipelines.all]
tasks = ["early", "change", "late"]
parallel = 1

[tasks.early]
run = "git --version"
cache = true
cwd = "app"
inputs = ["src/**"]

[tasks.change]
run = "sh change.sh"
cache = false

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

#[test]
fn a_task_runs_again_when_another_one_changes_what_it_reaches_in_the_same_run() {
    let mut stale = Vec::new();
    for case in CASES {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let init = Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status()
            .unwrap();
        assert!(init.success());
        write(root, "rasp.toml", CONFIG);
        write(root, "app/src/main.ts", "export {};\n");
        for lib in ["one", "two", "six"] {
            write(root, &format!("libs/{lib}/src/a.ts"), "export {};\n");
        }
        for (path, text) in case.files {
            write(root, path, text);
        }
        write(root, "change.sh", case.before);
        drop(run(root));
        drop(run(root));
        let again = run(root);
        assert!(
            again.contains("3 passed (2 cached)"),
            "{}: {again}",
            case.name
        );
        write(root, "change.sh", case.change);
        let said = run(root);
        assert!(
            said.contains("3 passed") && said.contains("✓ change"),
            "{}: {said}",
            case.name
        );
        if !said.contains("3 passed (1 cached)") {
            stale.push((case.name, said));
        }
    }
    assert!(
        stale.is_empty(),
        "cached after a change in the same run: {stale:#?}"
    );
}
