use std::path::Path;
use std::process::Command;

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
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

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.email=dev@example.com", "-c", "user.name=Dev"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn write(root: &Path, path: &str, text: &str) {
    let (up, path) = path
        .strip_prefix("../")
        .map_or((root, path), |path| (root.parent().unwrap(), path));
    let path = up.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("shop");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    for (path, text) in files {
        write(&root, path, text);
    }
    dir
}

fn is_cached(root: &Path) -> bool {
    let said = run(root, &["run", "test"]);
    assert!(
        said.contains("1 passed") || said.contains("1 cached"),
        "{said}"
    );
    said.contains("1 cached")
}

const IN_APP: &str = "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"app\"\n";
const FOR_APP: &str =
    "[tasks.test]\nrun = \"git --version\"\ncache = true\nworkspaces = [\"app\"]\n";
const IN_APPS: &str = "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"apps/app\"\n";
const TYPES_OF_APP: &str =
    "[tasks.test]\nrun = \"true node\"\ncwd = \"app\"\ninputs = [\"src/**\"]\n";
const TYPES_AT_THE_TOP: &str = "[tasks.test]\nrun = \"true node\"\ninputs = [\"src/**\"]\n";
const PYRIGHT_OF_APP: &str =
    "[tasks.test]\nrun = \"true pyright\"\ncwd = \"app\"\ninputs = [\"src/**\"]\n";
const AT_THE_TOP: &str = "[tasks.test]\nrun = \"git --version\"\ncache = true\n";

struct Case {
    name: &'static str,
    config: &'static str,
    files: &'static [(&'static str, &'static str)],
    far: &'static str,
}

fn all_count(cases: &[Case]) {
    let mut stale = Vec::new();
    for case in cases {
        let dir = project(case.files);
        let root = dir.path().join("shop");
        let known = case.files.iter().find(|(path, _)| *path == case.far);
        let text = known.map_or("", |(_, text)| *text);
        write(&root, "rasp.toml", case.config);
        write(&root, case.far, text);
        assert!(!is_cached(&root), "{}", case.name);
        assert!(is_cached(&root), "{}", case.name);
        write(&root, case.far, &format!("{text}\n"));
        if is_cached(&root) {
            stale.push(case.name);
        }
        assert!(is_cached(&root), "{}", case.name);
    }
    assert!(
        stale.is_empty(),
        "shown as cached after a change: {stale:?}"
    );
}

const CARGO: &[Case] = &[
    Case {
        name: "cargo path alone",
        config: IN_APP,
        files: &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nleft = { path = \"../left\" }\n",
            ),
            ("left/Cargo.toml", "[package]\nname=\"left\"\n"),
        ],
        far: "left/src/lib.rs",
    },
    Case {
        name: "cargo path root task outside",
        config: AT_THE_TOP,
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nleft = { path = \"../left\" }\n",
            ),
            ("../left/Cargo.toml", "[package]\nname=\"left\"\n"),
        ],
        far: "../left/src/lib.rs",
    },
    Case {
        name: "cargo path of path",
        config: IN_APP,
        files: &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nleft = { path = \"../left\" }\n",
            ),
            (
                "left/Cargo.toml",
                "[package]\nname=\"left\"\n[dependencies]\nfar={path=\"../far\"}\n",
            ),
            ("far/Cargo.toml", "[package]\nname=\"far\"\n"),
        ],
        far: "far/src/lib.rs",
    },
    Case {
        name: "cargo patch alone",
        config: IN_APP,
        files: &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nserde=\"1\"\n[patch.crates-io]\nserde = { path = \"../vendor/serde\" }\n",
            ),
            ("vendor/serde/Cargo.toml", "[package]\nname=\"serde\"\n"),
        ],
        far: "vendor/serde/src/lib.rs",
    },
    Case {
        name: "cargo patch workspace",
        config: FOR_APP,
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nmembers=[\"app\"]\n[patch.crates-io]\nserde = { path = \"vendor/serde\" }\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nserde=\"1\"\n",
            ),
            ("vendor/serde/Cargo.toml", "[package]\nname=\"serde\"\n"),
        ],
        far: "vendor/serde/src/lib.rs",
    },
    Case {
        name: "cargo workspace dep outside",
        config: FOR_APP,
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nmembers=[\"app\"]\n[workspace.dependencies]\nleft = { path = \"../left\" }\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nleft.workspace=true\n",
            ),
            ("../left/Cargo.toml", "[package]\nname=\"left\"\n"),
        ],
        far: "../left/src/lib.rs",
    },
    Case {
        name: "cargo excluded crate",
        config: FOR_APP,
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nmembers=[\"app\"]\nexclude=[\"vendor\"]\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nleft = { path = \"../vendor/left\" }\n",
            ),
            ("vendor/left/Cargo.toml", "[package]\nname=\"left\"\n"),
        ],
        far: "vendor/left/src/lib.rs",
    },
    Case {
        name: "cargo other workspace",
        config: FOR_APP,
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nmembers=[\"app\"]\nexclude=[\"vendor\"]\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nb = { path = \"../vendor/own/b\" }\n",
            ),
            (
                "vendor/own/Cargo.toml",
                "[workspace]\nmembers=[\"b\",\"c\"]\n[workspace.dependencies]\nc={path=\"c\"}\n",
            ),
            (
                "vendor/own/b/Cargo.toml",
                "[package]\nname=\"b\"\n[dependencies]\nc.workspace=true\n",
            ),
            ("vendor/own/c/Cargo.toml", "[package]\nname=\"c\"\n"),
        ],
        far: "vendor/own/c/src/lib.rs",
    },
    Case {
        name: "cargo fuzz (..)",
        config: IN_APP,
        files: &[
            ("Cargo.toml", "[package]\nname=\"lib\"\n"),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[workspace]\n[dependencies]\nlib = { path = \"..\" }\n",
            ),
        ],
        far: "src/lib.rs",
    },
    Case {
        name: "cargo config paths",
        config: IN_APP,
        files: &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nleft=\"1\"\n",
            ),
            ("app/.cargo/config.toml", "paths = [\"../left\"]\n"),
            ("left/Cargo.toml", "[package]\nname=\"left\"\n"),
        ],
        far: "left/src/lib.rs",
    },
    Case {
        name: "cargo config patch",
        config: IN_APP,
        files: &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nleft=\"1\"\n",
            ),
            (
                "app/.cargo/config.toml",
                "[patch.crates-io]\nleft = { path = \"../left\" }\n",
            ),
            ("left/Cargo.toml", "[package]\nname=\"left\"\n"),
        ],
        far: "left/src/lib.rs",
    },
    Case {
        name: "cargo sub crate below root task",
        config: AT_THE_TOP,
        files: &[
            ("Cargo.toml", "[workspace]\nmembers=[\"crates/a\"]\n"),
            (
                "crates/a/Cargo.toml",
                "[package]\nname=\"a\"\n[dependencies]\nleft = { path = \"../../../left\" }\n",
            ),
            ("../left/Cargo.toml", "[package]\nname=\"left\"\n"),
        ],
        far: "../left/src/lib.rs",
    },
    Case {
        name: "cargo workspace with cwd",
        config: IN_APP,
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nmembers=[\"app\",\"ui\"]\n[workspace.dependencies]\nui={path=\"ui\"}\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n[dependencies]\nui.workspace=true\n",
            ),
            ("ui/Cargo.toml", "[package]\nname=\"ui\"\n"),
        ],
        far: "ui/src/lib.rs",
    },
];

#[test]
fn a_change_in_a_crate_that_cargo_takes_from_a_folder_runs_the_task_again() {
    all_count(CARGO);
}

const NODE: &[Case] = &[
    Case {
        name: "npm file",
        config: IN_APP,
        files: &[
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"file:../left"}}"#,
            ),
            ("left/package.json", r#"{"name":"left"}"#),
        ],
        far: "left/index.js",
    },
    Case {
        name: "npm overrides alone",
        config: IN_APP,
        files: &[
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"x":"1"},"overrides":{"left":"file:../left"}}"#,
            ),
            ("left/package.json", r#"{"name":"left"}"#),
        ],
        far: "left/index.js",
    },
    Case {
        name: "npm overrides workspace",
        config: FOR_APP,
        files: &[
            (
                "package.json",
                r#"{"name":"shop","workspaces":["app"],"overrides":{"left":"file:./vendor/left"}}"#,
            ),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"x":"1"}}"#,
            ),
            ("vendor/left/package.json", r#"{"name":"left"}"#),
        ],
        far: "vendor/left/index.js",
    },
    Case {
        name: "yarn resolutions",
        config: FOR_APP,
        files: &[
            (
                "package.json",
                r#"{"name":"shop","workspaces":["app"],"resolutions":{"left":"link:./vendor/left"}}"#,
            ),
            ("yarn.lock", ""),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"1"}}"#,
            ),
        ],
        far: "vendor/left/index.js",
    },
    Case {
        name: "yarn portal",
        config: IN_APP,
        files: &[(
            "app/package.json",
            r#"{"name":"app","dependencies":{"left":"portal:../left"}}"#,
        )],
        far: "left/index.js",
    },
    Case {
        name: "pnpm link",
        config: IN_APP,
        files: &[(
            "app/package.json",
            r#"{"name":"app","dependencies":{"left":"link:../left"}}"#,
        )],
        far: "left/index.js",
    },
    Case {
        name: "pnpm overrides package.json",
        config: FOR_APP,
        files: &[
            ("pnpm-workspace.yaml", "packages:\n  - app\n"),
            (
                "package.json",
                r#"{"name":"shop","pnpm":{"overrides":{"left":"link:./vendor/left"}}}"#,
            ),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"1"}}"#,
            ),
        ],
        far: "vendor/left/index.js",
    },
    Case {
        name: "pnpm overrides yaml",
        config: FOR_APP,
        files: &[
            (
                "pnpm-workspace.yaml",
                "packages:\n  - app\noverrides:\n  left: link:./vendor/left\n",
            ),
            ("package.json", r#"{"name":"shop"}"#),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"1"}}"#,
            ),
        ],
        far: "vendor/left/index.js",
    },
    Case {
        name: "pnpm catalog",
        config: FOR_APP,
        files: &[
            (
                "pnpm-workspace.yaml",
                "packages:\n  - app\ncatalog:\n  left: link:./vendor/left\n",
            ),
            ("package.json", r#"{"name":"shop"}"#),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"catalog:"}}"#,
            ),
        ],
        far: "vendor/left/index.js",
    },
    Case {
        name: "pnpm patched",
        config: FOR_APP,
        files: &[
            (
                "pnpm-workspace.yaml",
                "packages:\n  - app\npatchedDependencies:\n  left@1: patches/left.patch\n",
            ),
            ("package.json", r#"{"name":"shop"}"#),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"1"}}"#,
            ),
        ],
        far: "patches/left.patch",
    },
    Case {
        name: "npm folder with package inside",
        config: FOR_APP,
        files: &[
            (
                "package.json",
                r#"{"name":"shop","workspaces":["app","vendor/x"]}"#,
            ),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"b":"file:../vendor"}}"#,
            ),
            ("vendor/x/package.json", r#"{"name":"x"}"#),
        ],
        far: "vendor/x/index.js",
    },
    Case {
        name: "workspace package with cwd",
        config: IN_APP,
        files: &[
            (
                "package.json",
                r#"{"name":"shop","workspaces":["app","ui"]}"#,
            ),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"ui":"*"}}"#,
            ),
            ("ui/package.json", r#"{"name":"ui"}"#),
        ],
        far: "ui/index.js",
    },
    Case {
        name: "workspace lockfile with cwd",
        config: IN_APP,
        files: &[
            (
                "package.json",
                r#"{"name":"shop","workspaces":["app","ui"]}"#,
            ),
            ("package-lock.json", "{}"),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"ui":"*"}}"#,
            ),
            ("ui/package.json", r#"{"name":"ui"}"#),
        ],
        far: "package-lock.json",
    },
    Case {
        name: "pnpm member outside",
        config: FOR_APP,
        files: &[
            ("pnpm-workspace.yaml", "packages:\n  - app\n  - ../left\n"),
            ("package.json", r#"{"name":"shop"}"#),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"workspace:*"}}"#,
            ),
            ("../left/package.json", r#"{"name":"left"}"#),
        ],
        far: "../left/index.js",
    },
    Case {
        name: "pnpm members outside by glob",
        config: FOR_APP,
        files: &[
            ("pnpm-workspace.yaml", "packages:\n  - app\n  - ../libs/*\n"),
            ("package.json", r#"{"name":"shop"}"#),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"workspace:*"}}"#,
            ),
            ("../libs/left/package.json", r#"{"name":"left"}"#),
        ],
        far: "../libs/left/index.js",
    },
    Case {
        name: "nx package without package.json",
        config: IN_APP,
        files: &[
            ("nx.json", "{}"),
            (
                "app/project.json",
                r#"{"name":"app","implicitDependencies":["left"]}"#,
            ),
            ("left/project.json", r#"{"name":"left"}"#),
        ],
        far: "left/a.ts",
    },
];

#[test]
fn a_change_in_a_folder_that_a_package_json_names_runs_the_task_again() {
    all_count(NODE);
}

const GO_AND_PYTHON: &[Case] = &[
    Case {
        name: "go replace alone",
        config: IN_APP,
        files: &[
            (
                "app/go.mod",
                "module app\n\nrequire left v0.0.0\n\nreplace left => ../left\n",
            ),
            ("left/go.mod", "module left\n"),
        ],
        far: "left/a.go",
    },
    Case {
        name: "go replace block",
        config: IN_APP,
        files: &[
            (
                "app/go.mod",
                "module app\n\nrequire left v0.0.0\n\nreplace (\n\tleft v0.0.0 => ../left\n)\n",
            ),
            ("left/go.mod", "module left\n"),
        ],
        far: "left/a.go",
    },
    Case {
        name: "go.work replace",
        config: FOR_APP,
        files: &[
            ("go.work", "go 1.22\nuse ./app\nreplace left => ./left\n"),
            ("app/go.mod", "module app\n\nrequire left v0.0.0\n"),
            ("left/go.mod", "module left\n"),
        ],
        far: "left/a.go",
    },
    Case {
        name: "go.work with cwd",
        config: IN_APP,
        files: &[
            ("go.work", "go 1.22\nuse (\n./app\n./left\n)\n"),
            ("app/go.mod", "module app\n\nrequire left v0.0.0\n"),
            ("left/go.mod", "module left\n"),
        ],
        far: "left/a.go",
    },
    Case {
        name: "uv source alone",
        config: IN_APP,
        files: &[
            (
                "app/pyproject.toml",
                "[project]\nname=\"app\"\ndependencies=[\"left\"]\n[tool.uv.sources]\nleft={path=\"../left\", editable=true}\n",
            ),
            ("left/pyproject.toml", "[project]\nname=\"left\"\n"),
        ],
        far: "left/left.py",
    },
    Case {
        name: "uv source workspace",
        config: FOR_APP,
        files: &[
            (
                "pyproject.toml",
                "[tool.uv.workspace]\nmembers=[\"app\"]\n[tool.uv.sources]\nleft={path=\"vendor/left\"}\n",
            ),
            (
                "app/pyproject.toml",
                "[project]\nname=\"app\"\ndependencies=[\"left\"]\n",
            ),
            ("vendor/left/pyproject.toml", "[project]\nname=\"left\"\n"),
        ],
        far: "vendor/left/left.py",
    },
    Case {
        name: "poetry path",
        config: IN_APP,
        files: &[(
            "app/pyproject.toml",
            "[tool.poetry]\nname=\"app\"\n[tool.poetry.dependencies]\nleft={path=\"../left\", develop=true}\n",
        )],
        far: "left/left.py",
    },
    Case {
        name: "requirements -e",
        config: IN_APP,
        files: &[("app/requirements.txt", "-e ../left\n")],
        far: "left/left.py",
    },
    Case {
        name: "requirements -r",
        config: IN_APP,
        files: &[("app/requirements.txt", "-r ../base.txt\n")],
        far: "base.txt",
    },
    Case {
        name: "go.work use outside",
        config: FOR_APP,
        files: &[
            ("go.work", "go 1.22\nuse (\n./app\n../left\n)\n"),
            ("app/go.mod", "module app\n\nrequire left v0.0.0\n"),
            ("../left/go.mod", "module left\n"),
        ],
        far: "../left/a.go",
    },
    Case {
        name: "uv member outside",
        config: FOR_APP,
        files: &[
            (
                "pyproject.toml",
                "[tool.uv.workspace]\nmembers=[\"app\",\"../left\"]\n",
            ),
            (
                "app/pyproject.toml",
                "[project]\nname=\"app\"\ndependencies=[\"left\"]\n[tool.uv.sources]\nleft={workspace=true}\n",
            ),
            ("../left/pyproject.toml", "[project]\nname=\"left\"\n"),
        ],
        far: "../left/left.py",
    },
];

#[test]
fn a_change_in_a_folder_that_go_or_python_reads_runs_the_task_again() {
    all_count(GO_AND_PYTHON);
}

const TYPESCRIPT: &[Case] = &[
    Case {
        name: "tsconfig extends",
        config: IN_APP,
        files: &[(
            "app/tsconfig.json",
            r#"{"extends":"../base/tsconfig.json"}"#,
        )],
        far: "base/tsconfig.json",
    },
    Case {
        name: "tsconfig extends no ending",
        config: IN_APP,
        files: &[("app/tsconfig.json", r#"{"extends":["../base/shared"]}"#)],
        far: "base/shared.json",
    },
    Case {
        name: "tsconfig extends twice",
        config: IN_APP,
        files: &[
            ("app/tsconfig.json", r#"{"extends":"../base/a.json"}"#),
            ("base/a.json", r#"{"extends":"./b.json"}"#),
        ],
        far: "base/b.json",
    },
    Case {
        name: "tsconfig references",
        config: IN_APP,
        files: &[
            (
                "app/tsconfig.json",
                r#"{ /* built first */ "references":[{"path":"../left"},]}"#,
            ),
            ("left/tsconfig.json", "{}"),
        ],
        far: "left/a.ts",
    },
    Case {
        name: "tsconfig references in workspace",
        config: FOR_APP,
        files: &[
            (
                "package.json",
                r#"{"name":"shop","workspaces":["app","left"]}"#,
            ),
            ("app/package.json", r#"{"name":"app"}"#),
            ("left/package.json", r#"{"name":"left"}"#),
            (
                "app/tsconfig.json",
                r#"{"references":[{"path":"../left"}]}"#,
            ),
            ("left/tsconfig.json", "{}"),
        ],
        far: "left/a.ts",
    },
    Case {
        name: "tsconfig include",
        config: IN_APP,
        files: &[(
            "app/tsconfig.json",
            r#"{"include":["src","../shared/**/*.ts"]}"#,
        )],
        far: "shared/a.ts",
    },
    Case {
        name: "tsconfig paths",
        config: IN_APP,
        files: &[(
            "app/tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@left/*":["../left/src/*"]}}}"#,
        )],
        far: "left/src/a.ts",
    },
    Case {
        name: "own tsconfig outside of the inputs",
        config: TYPES_OF_APP,
        files: &[("app/src/a.ts", "1\n"), ("app/tsconfig.json", "{}")],
        far: "app/tsconfig.json",
    },
    Case {
        name: "own tsconfig outside of the inputs extends",
        config: TYPES_OF_APP,
        files: &[
            ("app/src/a.ts", "1\n"),
            ("app/tsconfig.json", r#"{"extends":"./config/base.json"}"#),
            ("app/config/base.json", "{}"),
        ],
        far: "app/config/base.json",
    },
    Case {
        name: "own tsconfig outside of the inputs extends above",
        config: TYPES_OF_APP,
        files: &[
            ("app/src/a.ts", "1\n"),
            (
                "app/tsconfig.json",
                r#"{"extends":"../tsconfig.options.json"}"#,
            ),
        ],
        far: "tsconfig.options.json",
    },
    Case {
        name: "tsconfig of a reference outside of the inputs",
        config: TYPES_OF_APP,
        files: &[
            ("app/src/a.ts", "1\n"),
            (
                "app/tsconfig.json",
                r#"{"references":[{"path":"../left"}]}"#,
            ),
            ("left/tsconfig.json", "{}"),
        ],
        far: "left/tsconfig.json",
    },
    Case {
        name: "tsconfig of a reference below",
        config: TYPES_AT_THE_TOP,
        files: &[
            ("src/a.ts", "1\n"),
            ("tsconfig.json", r#"{"references":[{"path":"./left"}]}"#),
            ("left/tsconfig.json", r#"{"extends":"./base.json"}"#),
        ],
        far: "left/base.json",
    },
    Case {
        name: "tsconfig extends below and then above",
        config: IN_APP,
        files: &[
            ("app/tsconfig.json", r#"{"extends":"./config/base"}"#),
            (
                "app/config/base.json",
                r#"{"extends":"../../settings.json"}"#,
            ),
        ],
        far: "settings.json",
    },
    Case {
        name: "tsconfig extends beside a folder of the same name",
        config: IN_APP,
        files: &[
            ("app/tsconfig.json", r#"{"extends":"../base/strict"}"#),
            ("base/strict/readme.txt", ""),
        ],
        far: "base/strict.json",
    },
    Case {
        name: "tsconfig extends one with files",
        config: IN_APP,
        files: &[
            ("app/tsconfig.json", r#"{"extends":"../base/all.json"}"#),
            ("base/all.json", r#"{"files":["./reset.d.ts"]}"#),
        ],
        far: "base/reset.d.ts",
    },
    Case {
        name: "tsconfig extends one with a folder of types",
        config: IN_APP,
        files: &[
            ("app/tsconfig.json", r#"{"extends":"../base/all.json"}"#),
            (
                "base/all.json",
                r#"{"compilerOptions":{"typeRoots":["./types"]}}"#,
            ),
        ],
        far: "base/types/left/index.d.ts",
    },
];

#[test]
fn a_change_in_what_a_tsconfig_names_runs_the_task_again() {
    all_count(TYPESCRIPT);
}

#[cfg(unix)]
#[test]
fn a_change_in_a_tsconfig_that_is_extended_by_the_name_of_its_package_runs_the_task_again() {
    for (name, extends, far) in [
        ("a file", "@repo/tsconfig/base.json", "base.json"),
        ("no ending", "@repo/tsconfig/base", "base.json"),
        ("only the package", "@repo/tsconfig", "tsconfig.json"),
        ("exports", "@repo/tsconfig/strict", "settings/strict.json"),
        (
            "one of two",
            "@repo/tsconfig/base.json\", \"./own.json",
            "base.json",
        ),
        ("twice", "@repo/tsconfig/first.json", "second.json"),
    ] {
        let dir = project(&[
            ("rasp.toml", IN_APPS),
            (".gitignore", "node_modules\n"),
            (
                "apps/app/tsconfig.json",
                &format!("{{\n  // shared\n  \"extends\": [\"{extends}\"],\n}}\n"),
            ),
            ("packages/tsconfig/first.json", r#"{"extends":"./second"}"#),
            (&format!("packages/tsconfig/{far}"), "{}"),
            ("packages/tea/tsconfig.json", "{}"),
        ]);
        let root = dir.path().join("shop");
        std::fs::create_dir_all(root.join("node_modules/@repo")).unwrap();
        let link = root.join("node_modules/@repo/tsconfig");
        std::os::unix::fs::symlink("../../packages/tsconfig", link).unwrap();
        assert!(!is_cached(&root), "{name}");
        assert!(is_cached(&root), "{name}");
        write(
            &root,
            &format!("packages/tsconfig/{far}"),
            r#"{"compilerOptions":{"strict":true}}"#,
        );
        assert!(!is_cached(&root), "{name}");
        assert!(is_cached(&root), "{name}");
        write(&root, "packages/tea/tsconfig.json", "{ }");
        assert!(is_cached(&root), "{name}");
    }
}

#[test]
fn a_tsconfig_outside_of_the_inputs_counts_only_for_a_task_that_can_start_node() {
    for (run_it, expected) in [("true", true), ("true node", false)] {
        let config = format!("[tasks.test]\nrun = \"{run_it}\"\ninputs = [\"src/**\"]\n");
        let dir = project(&[
            ("rasp.toml", config.as_str()),
            ("src/a.ts", "1\n"),
            ("tsconfig.json", "{}"),
        ]);
        let root = dir.path().join("shop");
        assert!(!is_cached(&root), "{run_it}");
        write(&root, "left/tsconfig.json", "{}");
        assert!(is_cached(&root), "{run_it}");
        write(&root, "tsconfig.json", "{}\n");
        assert_eq!(is_cached(&root), expected, "{run_it}");
    }
}

#[cfg(unix)]
fn linked(root: &Path, name: &str, target: &str) {
    let link = root.join("node_modules").join(name);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(unix)]
const PACKAGE_OF_CONFIGS: [(&str, &str, &str); 10] = [
    ("@repo/tsconfig/base.json", "", "base.json"),
    ("@repo/tsconfig/base", "", "base.json"),
    ("@repo/tsconfig", "", "tsconfig.json"),
    ("@repo/tsconfig/web", "", "web/tsconfig.json"),
    (
        "@repo/tsconfig",
        r#","tsconfig":"./base.json""#,
        "base.json",
    ),
    (
        "@repo/tsconfig",
        r#","tsconfig":"no.json","exports":"./base.json""#,
        "base.json",
    ),
    (
        "@repo/tsconfig",
        r#","exports":{"types":"./a.d.ts","default":"./base.json"}"#,
        "base.json",
    ),
    (
        "@repo/tsconfig/web",
        r#","exports":{".":"./no.json","./web":{"default":["./on/web.json"]}}"#,
        "on/web.json",
    ),
    (
        "@repo/tsconfig/web/strict",
        r#","exports":{"./*/strict":"./on/*.json"}"#,
        "on/web.json",
    ),
    ("./own.json\", \"@repo/tsconfig/base.json", "", "base.json"),
];

#[cfg(unix)]
fn project_with_a_package_of_configs(task: &str, case: (&str, &str, &str)) -> tempfile::TempDir {
    let (extends, more, far) = case;
    project(&[
        (
            "rasp.toml",
            &format!("[tasks.test]\nrun = \"true node\"\n{task}\n"),
        ),
        (".gitignore", "node_modules\n"),
        (
            "package.json",
            r#"{"name":"shop","workspaces":["apps/*","packages/*"]}"#,
        ),
        ("apps/app/package.json", r#"{"name":"app"}"#),
        ("apps/app/src/a.ts", "1\n"),
        ("apps/app/own.json", "{}"),
        (
            "apps/app/tsconfig.json",
            &format!("{{\"extends\": [\"{extends}\"]}}"),
        ),
        (
            "packages/tsconfig/package.json",
            &format!("{{\"name\":\"@repo/tsconfig\"{more}}}"),
        ),
        (&format!("packages/tsconfig/{far}"), "{}"),
        ("packages/tsconfig/notes/a.md", "1\n"),
    ])
}

#[cfg(unix)]
#[test]
fn a_config_in_an_installed_package_counts_whatever_the_inputs_say() {
    let mut stale = Vec::new();
    for case in PACKAGE_OF_CONFIGS {
        let task = "cwd = \"apps/app\"\ninputs = [\"src/**\"]";
        let dir = project_with_a_package_of_configs(task, case);
        let root = dir.path().join("shop");
        linked(&root, "@repo/tsconfig", "../../packages/tsconfig");
        assert!(!is_cached(&root), "{case:?}");
        assert!(is_cached(&root), "{case:?}");
        write(&root, &format!("packages/tsconfig/{}", case.2), "{ }");
        if is_cached(&root) {
            stale.push(case);
        }
        write(&root, "packages/tsconfig/notes/a.md", "2\n");
        assert!(is_cached(&root), "{case:?}");
    }
    assert!(stale.is_empty(), "{stale:#?}");
}

const OTHERS: &[Case] = &[
    Case {
        name: "pyright in pyproject extends",
        config: IN_APP,
        files: &[
            (
                "app/pyproject.toml",
                "[tool.pyright]\nextends = \"../settings/pyproject.toml\"\n",
            ),
            (
                "settings/pyproject.toml",
                "[tool.pyright]\nextends = \"all.json\"\n",
            ),
        ],
        far: "settings/all.json",
    },
    Case {
        name: "pyright extends below and then above",
        config: IN_APP,
        files: &[
            (
                "app/pyrightconfig.json",
                r#"{"extends":"config/base.json"}"#,
            ),
            (
                "app/config/base.json",
                r#"{"extends":"../../settings.json"}"#,
            ),
        ],
        far: "settings.json",
    },
    Case {
        name: "own pyrightconfig outside of the inputs",
        config: PYRIGHT_OF_APP,
        files: &[("app/src/a.py", "1\n")],
        far: "app/pyrightconfig.json",
    },
    Case {
        name: "own pyrightconfig outside of the inputs extends",
        config: PYRIGHT_OF_APP,
        files: &[
            ("app/src/a.py", "1\n"),
            ("app/pyrightconfig.json", r#"{"extends":"base.json"}"#),
            ("app/base.json", "{}"),
        ],
        far: "app/base.json",
    },
    Case {
        name: "pyright extends",
        config: IN_APP,
        files: &[
            (
                "app/pyrightconfig.json",
                "{\n  // shared\n  \"extends\": \"../settings/strict.json\",\n}\n",
            ),
            ("settings/strict.json", r#"{"extends":"all.json"}"#),
        ],
        far: "settings/all.json",
    },
    Case {
        name: "phpstan includes",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "includes:\n  - ../settings/all.neon # shared\nparameters:\n  level: 5\n",
            ),
            (
                "settings/all.neon",
                "parameters:\n\tlevel: 5\nincludes: [far.neon, 'php.neon']\n",
            ),
        ],
        far: "settings/far.neon",
    },
    Case {
        name: "phpstan includes from the working directory",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "includes:\n  - %currentWorkingDirectory%/../settings/all.neon\n",
            ),
            ("settings/all.neon", "parameters:\n  level: 5\n"),
        ],
        far: "settings/all.neon",
    },
    Case {
        name: "phpstan includes from its own folder",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "includes: [\n  '%rootDir%/../../../../settings/my all.neon',\n]\n",
            ),
            ("settings/my all.neon", "parameters:\n  level: 5\n"),
        ],
        far: "settings/my all.neon",
    },
    Case {
        name: "phpstan bootstrapFiles",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "parameters:\n  level: 5\n  bootstrapFiles:\n    - src\n    - ../settings/start.php\n",
            ),
            ("settings/start.php", "<?php\n"),
        ],
        far: "settings/start.php",
    },
    Case {
        name: "phpstan stubFiles",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "parameters:\n  level: 5\n  stubFiles:\n    - src\n    - ../settings/tea.stub\n",
            ),
            ("settings/tea.stub", "<?php\n"),
        ],
        far: "settings/tea.stub",
    },
    Case {
        name: "phpstan scanFiles",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "parameters:\n  level: 5\n  scanFiles:\n    - src\n    - ../settings/tea.php\n",
            ),
            ("settings/tea.php", "<?php\n"),
        ],
        far: "settings/tea.php",
    },
    Case {
        name: "phpstan scanDirectories",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "parameters:\n  level: 5\n  scanDirectories:\n    - src\n    - ../settings\n",
            ),
            ("settings/deep/tea.php", "<?php\n"),
        ],
        far: "settings/deep/tea.php",
    },
    Case {
        name: "phpstan paths",
        config: IN_APP,
        files: &[
            (
                "app/phpstan.neon",
                "parameters:\n  level: 5\n  paths:\n    - src\n    - ../settings\n",
            ),
            ("settings/deep/tea.php", "<?php\n"),
        ],
        far: "settings/deep/tea.php",
    },
    Case {
        name: "composer path",
        config: IN_APP,
        files: &[
            (
                "app/composer.json",
                r#"{"name":"a/app","repositories":[{"type":"path","url":"../left"}],"require":{"a/left":"*"}}"#,
            ),
            ("left/composer.json", r#"{"name":"a/left"}"#),
        ],
        far: "left/src/A.php",
    },
    Case {
        name: "composer path glob",
        config: IN_APP,
        files: &[
            (
                "app/composer.json",
                r#"{"name":"a/app","repositories":[{"type":"path","url":"../packages/*"}],"require":{"a/left":"*"}}"#,
            ),
            ("packages/left/composer.json", r#"{"name":"a/left"}"#),
        ],
        far: "packages/left/src/A.php",
    },
    Case {
        name: "gradle includeBuild",
        config: IN_APP,
        files: &[("app/settings.gradle", "includeBuild '../left'\n")],
        far: "left/src/A.java",
    },
    Case {
        name: "gradle kts includeBuild",
        config: IN_APP,
        files: &[("app/settings.gradle.kts", "includeBuild(\"../left\")\n")],
        far: "left/src/A.java",
    },
    Case {
        name: "gradle projectDir",
        config: IN_APP,
        files: &[(
            "app/settings.gradle",
            "include ':left'\nproject(':left').projectDir = new File(settingsDir, '../left')\n",
        )],
        far: "left/src/A.java",
    },
    Case {
        name: "gradle includeFlat",
        config: IN_APP,
        files: &[("app/settings.gradle", "includeFlat 'left'\n")],
        far: "left/src/A.java",
    },
    Case {
        name: "gradle apply from",
        config: IN_APP,
        files: &[("app/build.gradle", "apply from: '../common.gradle'\n")],
        far: "common.gradle",
    },
    Case {
        name: "maven parent",
        config: IN_APP,
        files: &[
            ("pom.xml", "<project/>"),
            (
                "app/pom.xml",
                "<project><parent><groupId>g</groupId><artifactId>p</artifactId><version>1</version></parent></project>",
            ),
        ],
        far: "pom.xml",
    },
    Case {
        name: "maven module",
        config: IN_APP,
        files: &[(
            "app/pom.xml",
            "<project><modules><module>../left</module></modules></project>",
        )],
        far: "left/src/A.java",
    },
    Case {
        name: "dotnet reference",
        config: IN_APP,
        files: &[
            (
                "app/app.csproj",
                r#"<Project><ItemGroup><ProjectReference Include="..\left\left.csproj" /></ItemGroup></Project>"#,
            ),
            ("left/left.csproj", "<Project/>"),
        ],
        far: "left/A.cs",
    },
    Case {
        name: "pubspec path",
        config: IN_APP,
        files: &[(
            "app/pubspec.yaml",
            "name: app\ndependencies:\n  left:\n    path: ../left\n",
        )],
        far: "left/lib/a.dart",
    },
    Case {
        name: "swift package path",
        config: IN_APP,
        files: &[(
            "app/Package.swift",
            "let package = Package(name: \"app\", dependencies: [.package(path: \"../left\")])\n",
        )],
        far: "left/Sources/a.swift",
    },
    Case {
        name: "gemfile path",
        config: IN_APP,
        files: &[("app/Gemfile", "gem 'left', path: '../left'\n")],
        far: "left/lib/a.rb",
    },
    Case {
        name: "mix path",
        config: IN_APP,
        files: &[(
            "app/mix.exs",
            "defp deps, do: [{:left, path: \"../left\"}]\n",
        )],
        far: "left/lib/a.ex",
    },
    Case {
        name: "cmake subdirectory",
        config: IN_APP,
        files: &[("app/CMakeLists.txt", "add_subdirectory(../left left)\n")],
        far: "left/a.c",
    },
    Case {
        name: "deno links",
        config: IN_APP,
        files: &[("app/deno.json", r#"{"links":["../left"]}"#)],
        far: "left/a.ts",
    },
    Case {
        name: "deno imports",
        config: IN_APP,
        files: &[("app/deno.json", r#"{"imports":{"left/":"../left/"}}"#)],
        far: "left/a.ts",
    },
    Case {
        name: "make include",
        config: IN_APP,
        files: &[("app/Makefile", "include ../common.mk\n")],
        far: "common.mk",
    },
    Case {
        name: "mix umbrella",
        config: IN_APPS,
        files: &[
            (
                "apps/app/mix.exs",
                "defp deps, do: [{:left, in_umbrella: true}]\n",
            ),
            ("apps/left/mix.exs", ""),
        ],
        far: "apps/left/lib/a.ex",
    },
];

#[test]
fn a_change_in_a_folder_that_another_build_tool_names_runs_the_task_again() {
    all_count(OTHERS);
}

#[cfg(unix)]
#[test]
fn a_change_behind_a_link_that_is_behind_a_link_runs_the_task_again() {
    let dir = project(&[
        ("rasp.toml", IN_APP),
        ("app/a.js", "1\n"),
        ("left/a.js", "1\n"),
        ("far/a.js", "1\n"),
    ]);
    let root = dir.path().join("shop");
    std::os::unix::fs::symlink("../left", root.join("app/left")).unwrap();
    std::os::unix::fs::symlink("../far", root.join("left/far")).unwrap();
    std::os::unix::fs::symlink("../app", root.join("far/app")).unwrap();
    assert!(!is_cached(&root));
    assert!(is_cached(&root));
    for path in ["left/a.js", "far/a.js"] {
        write(&root, path, "2\n");
        assert!(!is_cached(&root), "{path}");
        assert!(is_cached(&root), "{path}");
    }
}

#[test]
fn what_no_manifest_names_leaves_the_task_cached() {
    let dir = project(&[
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"true\"\ncache = true\nworkspaces = true\n",
        ),
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\n[patch.crates-io]\nserde = { path = \"vendor/serde\" }\n",
        ),
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nserde = \"1\"\n",
        ),
        (
            "b/Cargo.toml",
            "[package]\nname = \"b\"\n[dependencies]\nc = { path = \"../c\" }\n",
        ),
        ("c/Cargo.toml", "[package]\nname = \"c\"\n"),
        ("vendor/serde/Cargo.toml", "[package]\nname = \"serde\"\n"),
        ("notes/a.md", "1\n"),
    ]);
    let root = dir.path().join("shop");
    let cached = || {
        let said = run(&root, &["run", "test"]);
        let lines = said.lines().filter(|line| line.ends_with("cached"));
        let names = lines.filter_map(|line| line.split('#').nth(1)?.chars().next());
        names.collect::<String>()
    };
    assert_eq!(cached(), "");
    assert_eq!(cached(), "abc");
    write(&root, "notes/a.md", "2\n");
    assert_eq!(cached(), "abc");
    write(&root, "vendor/serde/src/lib.rs", "2\n");
    assert_eq!(cached(), "bc");
}

#[test]
fn the_outputs_of_a_task_inside_the_folder_that_it_reads_do_not_count() {
    let dir = project(&[
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"git init -q made\"\ncache = true\ncwd = \"fuzz\"\noutputs = [\"made/**\"]\n",
        ),
        ("Cargo.toml", "[package]\nname = \"lib\"\n"),
        (
            "fuzz/Cargo.toml",
            "[package]\nname = \"fuzz\"\n[workspace]\n[dependencies]\nlib = { path = \"..\" }\n",
        ),
    ]);
    let root = dir.path().join("shop");
    assert!(!is_cached(&root));
    assert!(is_cached(&root));
    write(&root, "src/lib.rs", "2\n");
    assert!(!is_cached(&root));
    assert!(is_cached(&root));
}

#[test]
fn named_inputs_choose_the_files_of_a_far_folder_too() {
    let dir = project(&[
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"true\"\ncwd = \"app\"\ninputs = [\"src/**\"]\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\n[dependencies]\nleft = { path = \"../left\" }\n",
        ),
        ("app/src/main.rs", "1\n"),
        ("left/Cargo.toml", "[package]\nname = \"left\"\n"),
    ]);
    let root = dir.path().join("shop");
    assert!(!is_cached(&root));
    write(&root, "left/readme.txt", "2\n");
    assert!(is_cached(&root));
    write(&root, "left/src/lib.rs", "2\n");
    assert!(!is_cached(&root));
}

#[test]
fn affected_names_the_packages_that_use_a_changed_folder() {
    let dir = project(&[
        (
            "shop/Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\n[patch.crates-io]\nserde = { path = \"vendor/serde\" }\n",
        ),
        (
            "shop/a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nserde = \"1\"\n",
        ),
        (
            "shop/b/Cargo.toml",
            "[package]\nname = \"b\"\n[dependencies]\na = { path = \"../a\" }\n",
        ),
        (
            "shop/c/Cargo.toml",
            "[package]\nname = \"c\"\n[dependencies]\nleft = { path = \"../../left\" }\n",
        ),
        (
            "shop/vendor/serde/Cargo.toml",
            "[package]\nname = \"serde\"\n",
        ),
        ("left/Cargo.toml", "[package]\nname = \"left\"\n"),
        ("notes/a.md", "1\n"),
    ]);
    let root = dir.path().join("shop/shop");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "start"]);
    for (path, expected) in [
        ("shop/vendor/serde/src/lib.rs", vec!["a", "b"]),
        ("left/src/lib.rs", vec!["c"]),
        ("notes/b.md", vec![]),
    ] {
        write(&dir.path().join("shop"), path, "2\n");
        let said = run(&root, &["workspaces", "--affected", "--json"]);
        let found: serde_json::Value = serde_json::from_str(&said).unwrap();
        let packages = found["affected"]["packages"].as_array().unwrap();
        let names: Vec<&str> = packages.iter().filter_map(|name| name.as_str()).collect();
        assert_eq!(names, expected, "{path}");
        std::fs::remove_file(dir.path().join("shop").join(path)).unwrap();
    }
}

#[test]
fn what_phpstan_names_inside_of_the_package_or_from_composer_adds_nothing() {
    let inside = "includes:\n  - ../vendor/tea/rules.neon\n  - ci/own.neon\nparameters:\n  scanFiles:\n    - %currentWorkingDirectory%/src/a.php\n";
    let dir = project(&[
        ("rasp.toml", IN_APP),
        (".gitignore", "vendor\nci\nsrc\n"),
        ("app/phpstan.neon", inside),
    ]);
    let root = dir.path().join("shop");
    assert!(!is_cached(&root));
    for path in ["vendor/tea/rules.neon", "app/ci/own.neon", "app/src/a.php"] {
        write(&root, path, "a\n");
        assert!(is_cached(&root), "{path}");
    }
}
