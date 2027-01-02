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

const OTHERS: &[Case] = &[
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

const DOT_NET: &[Case] = &[
    Case {
        name: ".NET NuGet.Config",
        config: IN_APP,
        files: &[("app/a.csproj", "<Project></Project>")],
        far: "NuGet.Config",
    },
    Case {
        name: ".NET editorconfig",
        config: IN_APP,
        files: &[("app/a.csproj", "<Project></Project>")],
        far: ".editorconfig",
    },
    Case {
        name: ".NET single quotes",
        config: IN_APP,
        files: &[
            (
                "app/a.csproj",
                "<Project><ProjectReference Include='..\\lib\\lib.csproj' /></Project>",
            ),
            ("lib/lib.csproj", "<Project></Project>"),
        ],
        far: "lib/a.cs",
    },
    Case {
        name: ".NET file above",
        config: IN_APP,
        files: &[(
            "app/a.csproj",
            r#"<Project><Import Project="$([MSBuild]::GetPathOfFileAbove('x.props', '$(MSBuildThisFileDirectory)../'))" /></Project>"#,
        )],
        far: "x.props",
    },
    Case {
        name: ".NET key and rules",
        config: IN_APP,
        files: &[(
            "app/a.csproj",
            "<Project><AssemblyOriginatorKeyFile>..\\key.snk</AssemblyOriginatorKeyFile></Project>",
        )],
        far: "key.snk",
    },
];

#[test]
fn a_change_in_what_dot_net_reads_above_a_project_runs_the_task_again() {
    all_count(DOT_NET);
}

const CMAKE: &[Case] = &[
    Case {
        name: "cmake absolute",
        config: IN_APP,
        files: &[(
            "app/CMakeLists.txt",
            "get_filename_component(ROOT ${CMAKE_CURRENT_SOURCE_DIR}/.. ABSOLUTE)\nadd_subdirectory(${ROOT}/lib lib)\n",
        )],
        far: "lib/a.c",
    },
    Case {
        name: "cmake folder of a file",
        config: IN_APP,
        files: &[(
            "app/CMakeLists.txt",
            "get_filename_component(ROOT ${CMAKE_CURRENT_SOURCE_DIR} DIRECTORY)\nadd_subdirectory(${ROOT}/lib lib)\n",
        )],
        far: "lib/a.c",
    },
    Case {
        name: "cmake modules",
        config: IN_APP,
        files: &[(
            "app/CMakeLists.txt",
            "list(APPEND CMAKE_MODULE_PATH \"${CMAKE_SOURCE_DIR}/../cmake\")\ninclude(Foo)\n",
        )],
        far: "cmake/Foo.cmake",
    },
    Case {
        name: "cmake top from below",
        config: IN_APP,
        files: &[
            ("app/CMakeLists.txt", "add_subdirectory(src)\n"),
            (
                "app/src/CMakeLists.txt",
                "add_executable(a ${CMAKE_SOURCE_DIR}/../shared/a.c)\n",
            ),
        ],
        far: "shared/a.c",
    },
    Case {
        name: "cmake variable of the top",
        config: IN_APP,
        files: &[
            (
                "app/CMakeLists.txt",
                "get_filename_component(MORE ${CMAKE_SOURCE_DIR}/../more REALPATH)\nadd_subdirectory(src)\n",
            ),
            ("app/src/CMakeLists.txt", "add_executable(a ${MORE}/a.c)\n"),
        ],
        far: "more/a.c",
    },
];

#[test]
fn a_change_behind_a_variable_of_cmake_runs_the_task_again() {
    all_count(CMAKE);
}

const PYTHON: &[Case] = &[
    Case {
        name: "hatch parent",
        config: IN_APP,
        files: &[(
            "app/pyproject.toml",
            "[project]\nname = \"app\"\ndependencies = [\"lib @ {root:parent:uri}/lib\"]\n",
        )],
        far: "lib/a.py",
    },
    Case {
        name: "hatch uri",
        config: IN_APP,
        files: &[(
            "app/pyproject.toml",
            "[project]\nname = \"app\"\ndependencies = [\"lib @ {root:uri}/../lib\"]\n",
        )],
        far: "lib/a.py",
    },
    Case {
        name: "ruff extend",
        config: IN_APP,
        files: &[(
            "app/pyproject.toml",
            "[tool.ruff]\nextend = \"../base.toml\"\n",
        )],
        far: "base.toml",
    },
    Case {
        name: "poetry from",
        config: IN_APP,
        files: &[(
            "app/pyproject.toml",
            "[tool.poetry]\nname = \"app\"\npackages = [{ include = \"lib\", from = \"../src\" }]\n",
        )],
        far: "src/lib/a.py",
    },
    Case {
        name: "hatch force-include",
        config: IN_APP,
        files: &[(
            "app/pyproject.toml",
            "[tool.hatch.build.targets.wheel.force-include]\n\"../shared\" = \"shared\"\n",
        )],
        far: "shared/a.py",
    },
    Case {
        name: "setuptools where",
        config: IN_APP,
        files: &[(
            "app/pyproject.toml",
            "[tool.setuptools.packages.find]\nwhere = [\"../lib\"]\n",
        )],
        far: "lib/a.py",
    },
    Case {
        name: "folder of requirements",
        config: IN_APP,
        files: &[("app/requirements/dev.txt", "-e ../../lib\n")],
        far: "lib/a.py",
    },
    Case {
        name: "requirements in",
        config: IN_APP,
        files: &[("app/requirements.in", "-r ../base.in\n")],
        far: "base.in",
    },
];

#[test]
fn a_change_in_a_folder_that_a_python_project_names_runs_the_task_again() {
    all_count(PYTHON);
}

const TSCONFIG_AND_BASES: &[Case] = &[
    Case {
        name: "tsconfig beside a folder",
        config: IN_APP,
        files: &[
            ("app/tsconfig.json", r#"{"extends":"../conf/base"}"#),
            ("conf/base/a.txt", "1"),
        ],
        far: "conf/base.json",
    },
    Case {
        name: "tsconfig baseUrl",
        config: IN_APP,
        files: &[
            (
                "app/tsconfig.json",
                r#"{"compilerOptions":{"baseUrl":".."}}"#,
            ),
            ("app/a.ts", "import { x } from \"libs/shared/x\";\n"),
        ],
        far: "libs/shared/x.ts",
    },
    Case {
        name: "tsconfig baseUrl above",
        config: IN_APP,
        files: &[
            (
                "app/tsconfig.json",
                r#"{"extends":"../tsconfig.base.json"}"#,
            ),
            (
                "tsconfig.base.json",
                r#"{"compilerOptions":{"baseUrl":"."}}"#,
            ),
            ("app/a.ts", "import { x } from \"libs/shared/x\";\n"),
        ],
        far: "libs/shared/x.ts",
    },
];

#[test]
fn a_change_behind_a_base_or_beside_a_folder_of_a_tsconfig_runs_the_task_again() {
    all_count(TSCONFIG_AND_BASES);
}

const OTHER_FORMS: &[Case] = &[
    Case {
        name: "rust toolchain",
        config: IN_APP,
        files: &[("app/Cargo.toml", "[package]\nname = \"app\"\n")],
        far: "rust-toolchain.toml",
    },
    Case {
        name: "composer autoload",
        config: IN_APP,
        files: &[(
            "app/composer.json",
            r#"{"name":"a/a","autoload":{"psr-4":{"A\\":"../src/"}}}"#,
        )],
        far: "src/a.php",
    },
    Case {
        name: "make cd",
        config: IN_APP,
        files: &[("app/Makefile", "all:\n	cd ../lib && make\n")],
        far: "lib/a.c",
    },
    Case {
        name: "npm folder with a space",
        config: IN_APP,
        files: &[
            (
                "app/package.json",
                r#"{"dependencies":{"lib":"file:../my%20lib"}}"#,
            ),
            ("my lib/package.json", r#"{"name":"lib"}"#),
        ],
        far: "my lib/a.js",
    },
];

#[test]
fn a_change_behind_a_form_that_is_written_less_often_runs_the_task_again() {
    all_count(OTHER_FORMS);
}

const COPIES: &[Case] = &[
    Case {
        name: "copy in a built folder",
        config: IN_APP,
        files: &[
            ("package.json", r#"{"name":"shop"}"#),
            (
                "pnpm-workspace.yaml",
                "packages:\n  - app\n  - ../libs/**\n",
            ),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"workspace:*"}}"#,
            ),
            ("../libs/left/package.json", r#"{"name":"left"}"#),
            ("../libs/left/target/CACHEDIR.TAG", ""),
            (
                "../libs/left/target/left/package.json",
                r#"{"name":"left"}"#,
            ),
        ],
        far: "../libs/left/a.js",
    },
    Case {
        name: "copy in a hidden folder",
        config: IN_APP,
        files: &[
            ("package.json", r#"{"name":"shop"}"#),
            (
                "pnpm-workspace.yaml",
                "packages:\n  - app\n  - ../libs/**\n",
            ),
            (
                "app/package.json",
                r#"{"name":"app","dependencies":{"left":"workspace:*"}}"#,
            ),
            ("../libs/left/package.json", r#"{"name":"left"}"#),
            (
                "../libs/left/.cache/left/package.json",
                r#"{"name":"left"}"#,
            ),
        ],
        far: "../libs/left/a.js",
    },
];

#[test]
fn a_copy_of_a_package_in_a_built_or_hidden_folder_does_not_hide_the_package() {
    all_count(COPIES);
}

#[test]
fn a_folder_that_a_tool_only_writes_to_leaves_the_task_cached() {
    let dir = project(&[
        (
            "app/pyproject.toml",
            "[project]\nname = \"app\"\n[tool.ruff]\ncache-dir = \"../made\"\n[tool.coverage.html]\ndirectory = \"../made\"\n",
        ),
        ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "app/.cargo/config.toml",
            "[build]\ntarget-dir = \"../made\"\n",
        ),
        (
            "app/CMakeLists.txt",
            "project(app)\nset(CMAKE_RUNTIME_OUTPUT_DIRECTORY ${CMAKE_SOURCE_DIR}/../made)\n",
        ),
    ]);
    let root = dir.path().join("shop");
    write(&root, "rasp.toml", IN_APP);
    write(&root, "made/a.txt", "1\n");
    assert!(!is_cached(&root));
    write(&root, "made/a.txt", "2\n");
    assert!(is_cached(&root));
}

#[test]
fn a_gem_that_is_read_only_when_its_folder_is_there_leaves_the_task_cached_without_it() {
    for gems in [
        "gem \"left\", :path => \"../left\" if Dir.exist?(\"../left\")\n",
        "left = File.expand_path('../left', __dir__)\ngem 'left', path: left if Dir.exist? left\n",
    ] {
        let dir = project(&[("Gemfile", gems)]);
        let root = dir.path().join("shop");
        write(&root, "rasp.toml", AT_THE_TOP);
        assert!(!is_cached(&root), "{gems}");
        assert!(is_cached(&root), "{gems}");
        write(&root, "../left/left.gemspec", "1\n");
        assert!(!is_cached(&root), "{gems}");
        assert!(is_cached(&root), "{gems}");
        write(&root, "../left/a.rb", "1\n");
        assert!(!is_cached(&root), "{gems}");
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
