use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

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
    text(&out.stdout) + &text(&out.stderr)
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.email=dev@example.com", "-c", "user.name=Dev"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
}

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for (path, content) in files {
        write(dir.path(), path, content);
    }
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "all"]);
    dir
}

fn graph(dir: &Path, args: &[&str]) -> Value {
    let args = [&["workspaces", "--json"], args].concat();
    serde_json::from_str(&run(dir, &args)).unwrap()
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap())
        .collect()
}

fn paths(graph: &Value) -> Vec<&str> {
    let packages = graph["packages"].as_array().unwrap();
    packages
        .iter()
        .map(|package| package["path"].as_str().unwrap())
        .collect()
}

fn dependencies<'a>(graph: &'a Value, path: &str) -> Vec<&'a str> {
    let packages = graph["packages"].as_array().unwrap();
    let package = packages.iter().find(|package| package["path"] == path);
    strings(&package.unwrap()["dependencies"])
}

fn crate_at(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n{rest}")
}

#[test]
fn a_crate_at_the_root_is_affected_like_any_other() {
    let dir = repo(&[
        (
            "Cargo.toml",
            &crate_at(
                "shop",
                "\n[workspace]\nmembers = [\"crates/*\"]\n\n[dependencies]\nbase = { path = \"crates/base\" }\n",
            ),
        ),
        ("src/lib.rs", ""),
        ("notes.py", "import os\n"),
        ("crates/base/Cargo.toml", &crate_at("base", "")),
        ("crates/base/src/lib.rs", ""),
        (
            "crates/tool/Cargo.toml",
            &crate_at("tool", "\n[dependencies]\nshop = { path = \"../..\" }\n"),
        ),
        ("crates/tool/src/lib.rs", ""),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"echo tested\"\nworkspaces = [\"*\"]\n",
        ),
    ]);
    let root = dir.path();
    write(root, "src/lib.rs", "pub fn new() {}\n");
    let found = graph(root, &["--affected"]);
    assert_eq!(strings(&found["affected"]["changed"]), ["shop"]);
    assert_eq!(strings(&found["affected"]["packages"]), ["shop", "tool"]);
    let tested = run(root, &["run", "test", "--affected"]);
    assert!(tested.contains("2 passed"), "{tested}");
    write(root, "src/lib.rs", "");
    write(root, "crates/base/src/lib.rs", "pub fn new() {}\n");
    let linted = run(root, &["lint", "--affected"]);
    assert!(linted.contains("notes.py"), "{linted}");
}

#[test]
fn a_config_at_the_root_affects_every_package() {
    let dir = repo(&[
        ("package.json", r#"{"workspaces": ["packages/*"]}"#),
        ("packages/ui/package.json", r#"{"name": "ui"}"#),
        ("packages/ui/a.py", "import os\n"),
        ("ruff.toml", "[lint]\nselect = []\n"),
    ]);
    let root = dir.path();
    write(root, "ruff.toml", "[lint]\nselect = [\"F401\"]\n");
    let linted = run(root, &["lint", "--affected"]);
    assert!(linted.contains("ruff/F401"), "{linted}");
    git(root, &["checkout", "-q", "ruff.toml"]);
    for config in [
        ".prettierrc.json",
        "eslint.config.js",
        "rust-toolchain.toml",
    ] {
        write(root, config, "");
        let found = graph(root, &["--affected"]);
        assert_eq!(found["affected"]["all"], true, "{config}: {found}");
        std::fs::remove_file(root.join(config)).unwrap();
    }
}

#[test]
fn a_pattern_finds_what_the_package_managers_find() {
    let dir = repo(&[
        (
            "pnpm-workspace.yaml",
            "packages:\n  - 'play/**'\n  - '.github/actions/*'\n  - 'tools/*'\n  - 'samples/.*/*'\n  - '!play/old/**'\n",
        ),
        ("package.json", r#"{"name": "root"}"#),
        ("play/package.json", r#"{"name": "play"}"#),
        ("play/a/b/package.json", r#"{"name": "b"}"#),
        ("play/.cache/package.json", r#"{"name": "hidden"}"#),
        ("play/old/package.json", r#"{"name": "old"}"#),
        ("play/old/c/package.json", r#"{"name": "c"}"#),
        (".github/actions/look/package.json", r#"{"name": "look"}"#),
        ("tools/target/package.json", r#"{"name": "target"}"#),
        ("samples/.test/one/package.json", r#"{"name": "one"}"#),
        ("samples/two/three/package.json", r#"{"name": "three"}"#),
    ]);
    let found = graph(dir.path(), &[]);
    assert_eq!(
        paths(&found),
        [
            ".github/actions/look",
            "play",
            "play/a/b",
            "samples/.test/one",
            "tools/target"
        ]
    );
}

#[test]
fn a_yarn_workspace_may_have_workspaces_of_its_own() {
    let dir = repo(&[
        (".yarnrc.yml", "nodeLinker: node-modules\n"),
        ("yarn.lock", ""),
        ("package.json", r#"{"workspaces": ["packages/*"]}"#),
        (
            "packages/tests/package.json",
            r#"{"name": "tests", "workspaces": ["core", "specs/*"]}"#,
        ),
        ("packages/tests/core/package.json", r#"{"name": "core"}"#),
        (
            "packages/tests/specs/a/package.json",
            r#"{"name": "a", "dependencies": {"core": "workspace:^"}}"#,
        ),
    ]);
    let found = graph(dir.path(), &[]);
    assert_eq!(
        paths(&found),
        [
            "packages/tests",
            "packages/tests/core",
            "packages/tests/specs/a"
        ]
    );
    assert_eq!(dependencies(&found, "packages/tests/specs/a"), ["core"]);
}

#[test]
fn a_crate_that_a_member_depends_on_by_its_path_is_a_member() {
    let dir = repo(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"extra/*\"]\nexclude = [\"extra/old\", \"far\"]\n\n[workspace.dependencies]\nshared = { path = \"libs/shared\" }\n",
        ),
        (
            "app/Cargo.toml",
            &crate_at(
                "app",
                "\n[dependencies]\nshared = { workspace = true }\nfar = { path = \"../far\" }\n\n[target.'cfg(unix)'.dev-dependencies]\nhelp = { path = \"../libs/help\", package = \"helpers\" }\n",
            ),
        ),
        (
            "libs/shared/Cargo.toml",
            &crate_at(
                "shared",
                "\n[dependencies]\nmacros = { path = \"./macros\" }\n",
            ),
        ),
        ("libs/shared/macros/Cargo.toml", &crate_at("macros", "")),
        ("libs/help/Cargo.toml", &crate_at("helpers", "")),
        ("libs/unused/Cargo.toml", &crate_at("unused", "")),
        ("extra/new/Cargo.toml", &crate_at("new", "")),
        ("extra/old/Cargo.toml", &crate_at("old", "")),
        ("far/Cargo.toml", &crate_at("far", "")),
    ]);
    let found = graph(dir.path(), &[]);
    assert_eq!(
        paths(&found),
        [
            "app",
            "extra/new",
            "libs/help",
            "libs/shared",
            "libs/shared/macros"
        ]
    );
    assert_eq!(dependencies(&found, "app"), ["helpers", "shared"]);
    assert_eq!(dependencies(&found, "libs/shared"), ["macros"]);
}

#[test]
fn a_dependency_on_a_folder_leads_to_that_folder() {
    let nested = r#"{"name": "nested"}"#;
    let user = |name: &str, wanted: &str| {
        format!(r#"{{"name": "{name}", "dependencies": {{"nested": "{wanted}"}}}}"#)
    };
    let dir = repo(&[
        ("package.json", r#"{"workspaces": ["play/**"]}"#),
        ("play/a/package.json", &user("a", "file:./nested")),
        ("play/a/nested/package.json", nested),
        ("play/b/package.json", &user("b", "file:./nested")),
        ("play/b/nested/package.json", nested),
        ("play/c/package.json", &user("c", "./nested")),
        ("play/c/nested/package.json", nested),
    ]);
    let root = dir.path();
    write(root, "play/b/nested/new.js", "");
    let found = graph(root, &["--affected"]);
    let affected = strings(&found["affected"]["packages"]);
    assert!(affected.contains(&"b"), "{found}");
    assert!(!affected.contains(&"a"), "{found}");
    assert!(!affected.contains(&"c"), "{found}");
    write(root, "play/c/nested/new.js", "");
    let found = graph(root, &["--affected"]);
    assert!(
        strings(&found["affected"]["packages"]).contains(&"c"),
        "{found}"
    );
}

#[test]
fn a_module_outside_the_root_that_is_named_is_affected_by_its_files() {
    let dir = repo(&[
        ("main/go.work", "go 1.22\nuse (\n\t./app\n\t../lib\n)\n"),
        ("main/app/go.mod", "module x/app\nrequire x/lib v0.0.0\n"),
        ("lib/go.mod", "module x/lib\n"),
        ("lib/lib.go", "package lib\n"),
        ("other/readme", ""),
    ]);
    let root = dir.path().join("main");
    write(dir.path(), "other/readme", "new");
    let found = graph(&root, &["--affected"]);
    assert!(
        strings(&found["affected"]["packages"]).is_empty(),
        "{found}"
    );
    write(dir.path(), "lib/lib.go", "package lib\n\nvar A = 1\n");
    let found = graph(&root, &["--affected"]);
    assert_eq!(strings(&found["affected"]["changed"]), ["x/lib"]);
    let mut affected = strings(&found["affected"]["packages"]);
    affected.sort_unstable();
    assert_eq!(affected, ["x/app", "x/lib"]);
}

#[test]
fn a_package_at_the_root_counts_for_the_packages_that_need_it() {
    let listed = r#"{"name": "lib", "workspaces": ["play", "docs"]}"#;
    let pnpm = "packages: [play, docs]\n";
    for (root, more, wanted) in [
        (
            r#"{"name": "lib"}"#,
            ("pnpm-workspace.yaml", pnpm),
            "workspace:*",
        ),
        (listed, ("yarn.lock", ""), "workspace:^"),
        (listed, ("package-lock.json", "{}"), "file:.."),
        (listed, ("package-lock.json", "{}"), "*"),
    ] {
        let play = format!(r#"{{"name": "play", "dependencies": {{"lib": "{wanted}"}}}}"#);
        let dir = repo(&[
            ("package.json", root),
            more,
            ("play/package.json", &play),
            ("docs/package.json", r#"{"name": "docs"}"#),
            ("src/index.js", "1\n"),
            (
                "rasp.toml",
                "[tasks.test]\nrun = \"git --version\"\ncache = true\nworkspaces = true\n",
            ),
        ]);
        let found = graph(dir.path(), &[]);
        assert_eq!(dependencies(&found, "play"), ["lib"], "{wanted}");
        let first = run(dir.path(), &["run", "test"]);
        assert!(first.contains("2 passed"), "{wanted}: {first}");
        let again = run(dir.path(), &["run", "test"]);
        assert!(again.contains("2 cached"), "{wanted}: {again}");
        write(dir.path(), "src/index.js", "2\n");
        let found = graph(dir.path(), &["--affected"]);
        let mut affected = strings(&found["affected"]["packages"]);
        affected.sort_unstable();
        assert_eq!(affected, ["lib", "play"], "{wanted}");
        let again = run(dir.path(), &["run", "test"]);
        let line = again.lines().find(|line| line.contains("test#play"));
        assert!(!line.unwrap().ends_with("cached"), "{wanted}: {again}");
    }
}

#[test]
fn a_root_that_packages_need_runs_no_task_that_it_did_not_ask_for() {
    let task = |workspaces: &str| {
        format!("[tasks.test]\nrun = \"git --version\"\nworkspaces = {workspaces}\n")
    };
    let dir = repo(&[
        (
            "package.json",
            r#"{"name": "lib", "workspaces": ["play", "docs"]}"#,
        ),
        (
            "play/package.json",
            r#"{"name": "play", "dependencies": {"lib": "*"}}"#,
        ),
        ("docs/package.json", r#"{"name": "docs"}"#),
        ("rasp.toml", &task("true")),
    ]);
    assert_eq!(paths(&graph(dir.path(), &[])), [".", "docs", "play"]);
    for (workspaces, wanted) in [
        ("true", 2),
        (r#"["*"]"#, 2),
        (r#"["**"]"#, 2),
        (r#"["lib"]"#, 1),
        (r#"["."]"#, 1),
        (r#"["lib", "*"]"#, 3),
    ] {
        write(dir.path(), "rasp.toml", &task(workspaces));
        let out = run(dir.path(), &["run", "test"]);
        assert!(
            out.contains(&format!("{wanted} passed")),
            "{workspaces}: {out}"
        );
    }
}

#[test]
fn a_root_that_needs_the_packages_that_need_it_makes_no_circle() {
    let dir = repo(&[
        (
            "package.json",
            r#"{"name": "lib", "workspaces": ["play", "docs", "config"], "devDependencies": {"play": "*", "docs": "*", "config": "*"}}"#,
        ),
        (
            "play/package.json",
            r#"{"name": "play", "dependencies": {"lib": "*"}}"#,
        ),
        (
            "docs/package.json",
            r#"{"name": "docs", "dependencies": {"lib": "*"}}"#,
        ),
        ("config/package.json", r#"{"name": "config"}"#),
        (
            "rasp.toml",
            "[tasks.build]\nrun = \"git --version\"\ndeps = [\"^build\"]\nworkspaces = true\n",
        ),
    ]);
    let found = graph(dir.path(), &[]);
    assert_eq!(dependencies(&found, "."), ["config"]);
    assert_eq!(dependencies(&found, "play"), ["lib"]);
    let out = run(dir.path(), &["run", "build"]);
    assert!(out.contains("3 passed"), "{out}");
    write(dir.path(), "play/a.js", "1\n");
    let found = graph(dir.path(), &["--affected"]);
    assert_eq!(strings(&found["affected"]["packages"]), ["play"]);
    write(dir.path(), "config/a.js", "1\n");
    let found = graph(dir.path(), &["--affected"]);
    let mut affected = strings(&found["affected"]["packages"]);
    affected.sort_unstable();
    assert_eq!(affected, ["config", "docs", "lib", "play"]);
}

#[test]
fn a_root_that_no_package_needs_is_not_a_package() {
    let dir = repo(&[
        ("pnpm-workspace.yaml", "packages: [play]\n"),
        (
            "package.json",
            r#"{"name": "lib", "devDependencies": {"play": "workspace:*"}}"#,
        ),
        ("play/package.json", r#"{"name": "play"}"#),
    ]);
    assert_eq!(paths(&graph(dir.path(), &[])), ["play"]);
}

#[test]
fn what_an_nx_project_names_without_importing_it_is_a_dependency() {
    let dir = repo(&[
        ("nx.json", "{}"),
        ("package.json", r#"{"workspaces": ["libs/*", "apps/*"]}"#),
        ("libs/ui/package.json", r#"{"name": "@shop/ui"}"#),
        ("libs/core/package.json", r#"{"name": "@shop/core"}"#),
        (
            "apps/web/package.json",
            r#"{"name": "web", "nx": {"implicitDependencies": ["@shop/ui"]}}"#,
        ),
        (
            "apps/e2e/project.json",
            r#"{"name": "e2e", "implicitDependencies": ["*", "!web"]}"#,
        ),
        (
            "apps/docs/project.json",
            r#"{"name": "docs", "implicitDependencies": ["libs/*", "!@shop/core"]}"#,
        ),
        ("libs/core/project.json", r#"{"name": "core"}"#),
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        ("crates/engine/Cargo.toml", &crate_at("engine", "")),
        (
            "apps/shop/project.json",
            r#"{"name": "shop", "implicitDependencies": ["libs/*", "!core", "engine"]}"#,
        ),
    ]);
    let found = graph(dir.path(), &[]);
    assert_eq!(dependencies(&found, "apps/web"), ["@shop/ui"]);
    assert_eq!(dependencies(&found, "apps/docs"), ["@shop/ui"]);
    assert_eq!(
        dependencies(&found, "apps/e2e"),
        ["@shop/core", "@shop/ui", "docs", "shop"]
    );
    assert_eq!(dependencies(&found, "apps/shop"), ["@shop/ui", "engine"]);
}

#[test]
fn a_project_is_named_in_every_way_that_nx_knows() {
    let needs = |wanted: &str| format!(r#"{{"implicitDependencies": [{wanted}]}}"#);
    let by_part = needs(r#""ui""#);
    let by_folder = needs(r#""libs/ui""#);
    let by_list = needs(r#""{web,data}", "!web""#);
    let by_tag = needs(r#""tag:scope:x""#);
    let by_kind = needs(r#""name:data", "directory:libs/u*""#);
    let two = r#"{"name": "two", "implicitDependencies": ["libs/*", "core", "!data"]}"#;
    let rest = needs(r#""apps/t*", "!two""#);
    let dir = repo(&[
        ("nx.json", "{}"),
        ("package.json", r#"{"workspaces": ["libs/*", "apps/*"]}"#),
        ("libs/ui/package.json", r#"{"name": "@shop/ui"}"#),
        ("libs/ui-kit/package.json", r#"{"name": "@shop/ui-kit"}"#),
        (
            "libs/data/package.json",
            r#"{"name": "data", "nx": {"tags": ["scope:x"]}}"#,
        ),
        ("apps/web/project.json", r#"{"name": "web", "tags": ["y"]}"#),
        ("apps/part/project.json", &by_part),
        ("apps/folder/project.json", &by_folder),
        ("apps/list/project.json", &by_list),
        ("apps/tag/project.json", &by_tag),
        ("apps/kind/project.json", &by_kind),
        ("apps/two/package.json", r#"{"name": "@shop/two"}"#),
        ("apps/two/project.json", two),
        ("apps/rest/project.json", &rest),
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        ("crates/core/Cargo.toml", &crate_at("core", "")),
        ("crates/core/src/lib.rs", ""),
    ]);
    let found = graph(dir.path(), &[]);
    for (path, wanted) in [
        ("apps/part", &["@shop/ui"][..]),
        ("apps/folder", &["@shop/ui"]),
        ("apps/list", &["data"]),
        ("apps/tag", &["data"]),
        ("apps/kind", &["@shop/ui", "@shop/ui-kit", "data"]),
        ("apps/two", &["@shop/ui", "@shop/ui-kit", "core"]),
        ("apps/rest", &["tag"]),
    ] {
        assert_eq!(dependencies(&found, path), wanted, "{path}");
    }
}
