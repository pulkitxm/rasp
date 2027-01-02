use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn run_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .envs(env.iter().copied());
    let out = command.output().unwrap();
    text(&out.stdout) + &text(&out.stderr)
}

fn run(dir: &Path, args: &[&str]) -> String {
    run_env(dir, args, &[])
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

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for (path, content) in files {
        write(dir.path(), path, content);
    }
    dir
}

const ROOT: (&str, &str) = (
    "package.json",
    r#"{"name": "shop", "private": true, "workspaces": ["packages/*", "apps/*"]}"#,
);
const UTILS: (&str, &str) = ("packages/utils/package.json", r#"{"name": "utils"}"#);
const UI: (&str, &str) = (
    "packages/ui/package.json",
    r#"{"name": "ui", "dependencies": {"utils": "*"}}"#,
);
const DOCS: (&str, &str) = ("packages/docs/package.json", r#"{"name": "docs"}"#);
const WEB: (&str, &str) = (
    "apps/web/package.json",
    r#"{"name": "web", "dependencies": {"ui": "*"}}"#,
);

const NONE: [&str; 0] = [];

fn shop(config: &str) -> tempfile::TempDir {
    project(&[ROOT, UTILS, UI, DOCS, WEB, ("rasp.toml", config)])
}

fn keys(dir: &Path, task: &str) -> BTreeMap<String, String> {
    let said = run(dir, &["plan", task, "--json"]);
    let plan: serde_json::Value =
        serde_json::from_str(&said).unwrap_or_else(|error| panic!("{error}: {said}"));
    let nodes = plan["nodes"].as_array().unwrap();
    nodes
        .iter()
        .map(|node| {
            let id = node["id"].as_str().unwrap();
            let key = node["key"].as_str().unwrap_or_else(|| panic!("{said}"));
            (id.rsplit('#').next().unwrap().to_owned(), key.to_owned())
        })
        .collect()
}

fn rerun_after(dir: &Path, task: &str, change: impl FnOnce()) -> Vec<String> {
    let before = keys(dir, task);
    change();
    let after = keys(dir, task);
    assert_eq!(before.len(), after.len(), "{before:?} {after:?}");
    let changed = after
        .into_iter()
        .filter(|(id, key)| before.get(id) != Some(key));
    changed.map(|(id, _)| id).collect()
}

fn affected(dir: &Path) -> Vec<String> {
    let said = run(dir, &["workspaces", "--affected", "--json"]);
    let found: serde_json::Value = serde_json::from_str(&said).unwrap();
    let packages = found["affected"]["packages"].as_array().unwrap();
    let mut names: Vec<String> = packages
        .iter()
        .map(|name| name.as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

fn is_cached(said: &str, id: &str) -> bool {
    let mut lines = said.lines();
    let line = lines.find(|line| line.split_whitespace().nth(1) == Some(id));
    line.unwrap_or_else(|| panic!("no line for {id} in:\n{said}"))
        .ends_with("cached")
}

#[test]
fn a_task_runs_again_when_a_package_it_depends_on_changes() {
    for (task, file) in [
        ("cache = true", "index.js"),
        ("inputs = [\"src/**\"]", "src/index.js"),
        ("inputs = [\"src/**\"]\ndeps = [\"^test\"]", "src/index.js"),
    ] {
        let dir = shop(&format!(
            "[tasks.test]\nrun = \"git --version\"\nworkspaces = true\n{task}\n"
        ));
        let root = dir.path();
        assert!(!is_cached(&run(root, &["run", "test"]), "test#web"));
        assert!(is_cached(&run(root, &["run", "test"]), "test#web"));
        for package in ["ui", "utils"] {
            write(root, &format!("packages/{package}/{file}"), "let a = 1;\n");
            let said = run(root, &["run", "test"]);
            assert!(!is_cached(&said, "test#web"), "{task} {package}: {said}");
            assert!(is_cached(&said, "test#docs"), "{task} {package}: {said}");
            assert!(is_cached(&run(root, &["run", "test"]), "test#web"));
        }
    }
}

#[test]
fn the_same_inputs_and_outputs_choose_the_files_of_every_package() {
    let dir = shop(
        "[tasks.test]\nrun = \"true\"\nworkspaces = true\ninputs = [\"src/**\", \"!src/*.md\", \"../../shared/**\"]\noutputs = [\"src/made/**\"]\n",
    );
    let root = dir.path();
    let after = |path: &str| rerun_after(root, "test", || write(root, path, "a\n"));
    assert_eq!(after("packages/utils/src/a.js"), ["ui", "utils", "web"]);
    assert_eq!(after("packages/ui/src/a.js"), ["ui", "web"]);
    for path in ["readme.txt", "src/a.md", "src/made/a.js"] {
        assert_eq!(after(&format!("packages/utils/{path}")), NONE);
    }
    assert_eq!(after("shared/a.js"), ["docs", "ui", "utils", "web"]);
}

#[test]
fn an_input_above_the_package_is_not_looked_for_above_the_others() {
    let config = "[tasks.test]\nrun = \"true\"\nworkspaces = [\"web\"]\ninputs = [\"src/**\", \"../../../notes/**\"]\n";
    let workspaces = r#"{"name": "shop", "private": true, "workspaces": ["lib", "apps/shop/web"]}"#;
    let web = r#"{"name": "web", "dependencies": {"lib": "*"}}"#;
    let dir = project(&[
        ("shop/package.json", workspaces),
        ("shop/lib/package.json", r#"{"name": "lib"}"#),
        ("shop/apps/shop/web/package.json", web),
        ("shop/rasp.toml", config),
    ]);
    let root = dir.path().join("shop");
    let after = |path: &str| rerun_after(&root, "test", || write(&root, path, "a\n"));
    assert_eq!(after("notes/a.md"), ["web"]);
    assert_eq!(after("lib/src/a.js"), ["web"]);
    assert_eq!(after("../../notes/a.md"), NONE);
}

type Kind = (&'static str, Vec<(String, String)>);

fn kinds_of_node() -> Vec<Kind> {
    let of_node = |root: &'static str, more: &[(&'static str, &'static str)]| {
        let mut files = vec![
            ("package.json".to_owned(), root.to_owned()),
            (
                "a/package.json".to_owned(),
                r#"{"name": "a", "devDependencies": {"b": "*"}}"#.to_owned(),
            ),
            (
                "b/package.json".to_owned(),
                r#"{"name": "b", "peerDependencies": {"c": "*"}}"#.to_owned(),
            ),
            ("c/package.json".to_owned(), r#"{"name": "c"}"#.to_owned()),
            ("d/package.json".to_owned(), r#"{"name": "d"}"#.to_owned()),
        ];
        let more = more.iter();
        files.extend(more.map(|(path, text)| ((*path).to_owned(), (*text).to_owned())));
        files
    };
    let listed = r#"{"name": "shop", "private": true, "workspaces": ["a", "b", "c", "d"]}"#;
    let pnpm = "packages:\n  - a\n  - b\n  - c\n  - d\n";
    vec![
        (
            "pnpm",
            of_node(r#"{"name": "shop"}"#, &[("pnpm-workspace.yaml", pnpm)]),
        ),
        ("npm", of_node(listed, &[("package-lock.json", "{}")])),
        ("yarn", of_node(listed, &[("yarn.lock", "")])),
        ("bun", of_node(listed, &[("bun.lock", "{}")])),
        (
            "turbo",
            of_node(listed, &[("turbo.json", "{}"), ("package-lock.json", "{}")]),
        ),
    ]
}

fn kinds_of_other_languages() -> Vec<Kind> {
    let cargo = |name: &str, needs: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\n{needs}")
    };
    let python = |name: &str, needs: &str| {
        format!("[project]\nname = \"{name}\"\nversion = \"1.0.0\"\ndependencies = [{needs}]\n")
    };
    vec![
        (
            "cargo",
            vec![
                (
                    "Cargo.toml".to_owned(),
                    "[workspace]\nmembers = [\"a\", \"b\", \"c\", \"d\"]\n".to_owned(),
                ),
                (
                    "a/Cargo.toml".to_owned(),
                    cargo("a", "[dev-dependencies]\nb = { path = \"../b\" }\n"),
                ),
                (
                    "b/Cargo.toml".to_owned(),
                    cargo("b", "[build-dependencies]\nc = { path = \"../c\" }\n"),
                ),
                ("c/Cargo.toml".to_owned(), cargo("c", "")),
                ("d/Cargo.toml".to_owned(), cargo("d", "")),
            ],
        ),
        (
            "go",
            vec![
                (
                    "go.work".to_owned(),
                    "go 1.22\n\nuse (\n\t./a\n\t./b\n\t./c\n\t./d\n)\n".to_owned(),
                ),
                (
                    "a/go.mod".to_owned(),
                    "module a\n\nrequire b v0.0.0\n".to_owned(),
                ),
                (
                    "b/go.mod".to_owned(),
                    "module b\n\nrequire c v0.0.0\n".to_owned(),
                ),
                ("c/go.mod".to_owned(), "module c\n".to_owned()),
                ("d/go.mod".to_owned(), "module d\n".to_owned()),
            ],
        ),
        (
            "uv",
            vec![
                (
                    "pyproject.toml".to_owned(),
                    "[tool.uv.workspace]\nmembers = [\"a\", \"b\", \"c\", \"d\"]\n".to_owned(),
                ),
                ("a/pyproject.toml".to_owned(), python("a", "\"b\"")),
                ("b/pyproject.toml".to_owned(), python("b", "\"c>=1\"")),
                ("c/pyproject.toml".to_owned(), python("c", "")),
                ("d/pyproject.toml".to_owned(), python("d", "")),
            ],
        ),
        (
            "nx",
            vec![
                ("nx.json".to_owned(), "{}".to_owned()),
                (
                    "a/project.json".to_owned(),
                    r#"{"name": "a", "implicitDependencies": ["b"]}"#.to_owned(),
                ),
                (
                    "b/project.json".to_owned(),
                    r#"{"name": "b", "implicitDependencies": ["c"]}"#.to_owned(),
                ),
                ("c/project.json".to_owned(), r#"{"name": "c"}"#.to_owned()),
                ("d/project.json".to_owned(), r#"{"name": "d"}"#.to_owned()),
            ],
        ),
    ]
}

#[test]
fn every_kind_of_workspace_follows_its_packages_and_agrees_with_affected() {
    for (kind, files) in kinds_of_node()
        .into_iter()
        .chain(kinds_of_other_languages())
    {
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        let dir = project(&files);
        let root = dir.path();
        write(
            root,
            "rasp.toml",
            "[tasks.test]\nrun = \"true\"\ncache = true\nworkspaces = true\n",
        );
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "start"]);
        for (package, expected) in [
            ("a", vec!["a"]),
            ("b", vec!["a", "b"]),
            ("c", vec!["a", "b", "c"]),
            ("d", vec!["d"]),
        ] {
            let again = rerun_after(root, "test", || {
                write(root, &format!("{package}/new.txt"), "new\n");
            });
            assert_eq!(again, expected, "{kind}: {package}");
            assert_eq!(affected(root), again, "{kind}: {package}");
            std::fs::remove_file(root.join(package).join("new.txt")).unwrap();
        }
    }
}

#[test]
fn a_package_that_holds_others_counts_without_them() {
    let config = "[tasks.test]\nrun = \"true\"\ncache = true\nworkspaces = [\"web\"]\n";
    let root_manifest = "[workspace]\nmembers = [\"web\", \"tool[s]\", \"base/inner\"]\n\n[package]\nname = \"base\"\nversion = \"1.0.0\"\n";
    let dir = project(&[
        ("Cargo.toml", root_manifest),
        ("rasp.toml", config),
        (
            "web/Cargo.toml",
            "[package]\nname = \"web\"\n\n[dependencies]\nbase = { path = \"..\" }\n",
        ),
        ("tool[s]/Cargo.toml", "[package]\nname = \"tools\"\n"),
        ("base/inner/Cargo.toml", "[package]\nname = \"inner\"\n"),
    ]);
    let root = dir.path();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "start"]);
    let after = |path: &str| rerun_after(root, "test", || write(root, path, "a\n"));
    assert_eq!(after("base/inner/a.rs"), NONE);
    assert_eq!(after("base/a.rs"), ["web"]);
    assert_eq!(after("src/lib.rs"), ["web"]);
}

#[test]
fn packages_that_depend_on_each_other_are_both_read() {
    let dir = project(&[
        ROOT,
        (
            "packages/a/package.json",
            r#"{"name": "a", "dependencies": {"b": "*"}}"#,
        ),
        (
            "packages/b/package.json",
            r#"{"name": "b", "devDependencies": {"a": "*"}}"#,
        ),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"true\"\ncache = true\nworkspaces = true\n",
        ),
    ]);
    let root = dir.path();
    for package in ["a", "b"] {
        let path = format!("packages/{package}/a.js");
        let again = rerun_after(root, "test", || write(root, &path, "a\n"));
        assert_eq!(again, ["a", "b"], "{package}");
    }
}

#[test]
fn a_variable_that_a_package_below_reads_counts() {
    let dir = shop("[tasks.test]\nrun = \"git --version\"\nworkspaces = [\"web\"]\ncache = true\n");
    let root = dir.path();
    write(
        root,
        "packages/utils/index.js",
        "export const url = process.env.TEA_URL;\n",
    );
    let with = |value: &str| run_env(root, &["run", "test"], &[("TEA_URL", value)]);
    assert!(!is_cached(&with("green"), "test#web"));
    assert!(is_cached(&with("green"), "test#web"));
    assert!(!is_cached(&with("black"), "test#web"));
}

#[test]
fn a_package_that_changes_during_the_run_leaves_nothing_in_the_cache() {
    let dir = shop(
        "[tasks.test]\nrun = \"git config --file ../../packages/utils/state tea.is green\"\nworkspaces = [\"web\"]\ncache = true\n",
    );
    let said = run(dir.path(), &["run", "test"]);
    assert!(
        said.contains("test#web is not cached: files it reads changed during the run"),
        "{said}"
    );
}

#[test]
fn an_output_that_a_later_task_changes_leaves_that_task_out_of_the_cache() {
    let dir = project(&[
        ("made/.keep", ""),
        (
            "rasp.toml",
            "[tasks.make]\nrun = \"git config --file made/state tea.is green\"\ninputs = [\"rasp.toml\"]\noutputs = [\"made/state\"]\ncache = true\n\n[tasks.use]\nrun = \"git config --file made/state tea.is black\"\ndeps = [\"make\"]\ninputs = [\"rasp.toml\"]\ncache = true\n\n[tasks.look]\nrun = \"git config --file made/state --list\"\ndeps = [\"make\"]\ninputs = [\"rasp.toml\"]\ncache = true\n",
        ),
    ]);
    let said = run(dir.path(), &["run", "use"]);
    assert!(
        said.contains("use is not cached: files it reads changed during the run"),
        "{said}"
    );
    let said = run(dir.path(), &["run", "look"]);
    assert!(!said.contains("is not cached"), "{said}");
}

const SEE: &str = "run = \"git hash-object --no-filters ../../packages/ui/state\"\nworkspaces = [\"web\"]\ncache = true";

fn state(dir: &Path) -> String {
    let out = Command::new("git")
        .args(["hash-object", "--no-filters", "packages/ui/state"])
        .current_dir(dir)
        .output()
        .unwrap();
    text(&out.stdout).trim().to_owned()
}

fn seen(said: &str, id: &str) -> String {
    let mut lines = said.lines();
    let _ = lines.find(|line| line.split_whitespace().nth(1) == Some(id));
    let line = lines.next();
    line.unwrap_or_else(|| panic!("nothing after {id} in:\n{said}"))
        .trim()
        .to_owned()
}

#[test]
fn files_that_come_back_from_the_cache_count_for_the_tasks_after_them() {
    let set = |color: &str| {
        format!(
            "run = \"git config --file packages/ui/state tea.is {color}\"\ncache = true\ninputs = [\"package.json\"]\noutputs = [\"packages/ui/state\"]"
        )
    };
    let dir = shop(&format!(
        "[tasks.green]\n{}\n[tasks.first]\n{SEE}\ndeps = [\"green\"]\n[tasks.black]\n{}\ndeps = [\"first\"]\n[tasks.second]\n{SEE}\ndeps = [\"black\"]\n",
        set("green"),
        set("black"),
    ));
    let root = dir.path();
    write(root, "packages/ui/state", "[tea]\n\tis = green\n");
    let green = state(root);
    write(root, "packages/ui/state", "[tea]\n\tis = black\n");
    let black = state(root);
    for round in 0..3 {
        let said = run(root, &["run", "second"]);
        assert_eq!(seen(&said, "first#web"), green, "{round}: {said}");
        assert_eq!(seen(&said, "second#web"), black, "{round}: {said}");
        assert_eq!(is_cached(&said, "second#web"), round > 0, "{said}");
    }
}

#[test]
fn a_package_that_another_task_writes_to_at_the_same_time_is_never_cached_wrongly() {
    for (package, file) in [("ui", "state"), ("docs", "../ui/state")] {
        let dir = shop(&format!(
            "[tasks.grow]\nrun = \"git config --file {file} --add tea.cups one\"\nworkspaces = [\"{package}\"]\n[tasks.see]\n{SEE}\n[tasks.see-again]\n{SEE}\n[pipelines.both]\ntasks = [\"see\", \"grow\", \"see-again\"]\n"
        ));
        let root = dir.path();
        write(root, "packages/ui/state", "[tea]\n");
        for round in 0..8 {
            let both = run(root, &["run", "both"]);
            let now = state(root);
            for task in ["see", "see-again"] {
                let id = format!("{task}#web");
                let first = run(root, &["run", task]);
                assert_eq!(seen(&first, &id), now, "{package} {round}: {both}{first}");
                let again = run(root, &["run", task]);
                assert!(is_cached(&again, &id), "{package} {round}: {again}");
                assert_eq!(seen(&again, &id), now, "{package} {round}: {again}");
            }
        }
    }
}

const PER_PACKAGE: &str = "[tasks.test]\nrun = \"true\"\ncache = true\nworkspaces = true\n";

fn named_by_path() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    vec![
        (
            "npm",
            vec![
                (
                    "package.json",
                    r#"{"name": "shop", "private": true, "workspaces": ["a", "d", "e"]}"#,
                ),
                (
                    "a/package.json",
                    r#"{"name": "a", "dependencies": {"b": "file:../vendor/b"}}"#,
                ),
                (
                    "vendor/b/package.json",
                    r#"{"name": "b", "dependencies": {"c": "link:../c", "e": "*"}}"#,
                ),
                ("vendor/c/package.json", r#"{"name": "c"}"#),
                ("d/package.json", r#"{"name": "d"}"#),
                ("e/package.json", r#"{"name": "e"}"#),
            ],
        ),
        (
            "cargo",
            vec![
                (
                    "Cargo.toml",
                    "[workspace]\nmembers = [\"a\", \"d\", \"e\"]\nexclude = [\"vendor\"]\n",
                ),
                (
                    "a/Cargo.toml",
                    "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"../vendor/b\" }\n",
                ),
                (
                    "vendor/b/Cargo.toml",
                    "[package]\nname = \"b\"\n[dependencies]\nc = { path = \"../c\" }\ne = { path = \"../../e\" }\n",
                ),
                ("vendor/c/Cargo.toml", "[package]\nname = \"c\"\n"),
                ("d/Cargo.toml", "[package]\nname = \"d\"\n"),
                ("e/Cargo.toml", "[package]\nname = \"e\"\n"),
            ],
        ),
        (
            "go",
            vec![
                (
                    "go.work",
                    "go 1.22\n\nuse (\n\t./a\n\t./d\n\t./e\n)\n\nreplace c => ./vendor/c\n",
                ),
                (
                    "a/go.mod",
                    "module a\n\nrequire b v0.0.0\n\nreplace (\n\tb v0.0.0 => ../vendor/b\n\tunused => ../d\n)\n",
                ),
                (
                    "vendor/b/go.mod",
                    "module b\n\nrequire (\n\tc v0.0.0\n\te v0.0.0\n)\n",
                ),
                ("vendor/c/go.mod", "module c\n"),
                ("d/go.mod", "module d\n"),
                ("e/go.mod", "module e\n"),
            ],
        ),
        (
            "uv",
            vec![
                (
                    "pyproject.toml",
                    "[tool.uv.workspace]\nmembers = [\"a\", \"d\", \"e\"]\n",
                ),
                (
                    "a/pyproject.toml",
                    "[project]\nname = \"a\"\ndependencies = [\"B_b\"]\n[tool.uv.sources]\nb-b = { path = \"../vendor/b\", editable = true }\n",
                ),
                (
                    "vendor/b/pyproject.toml",
                    "[project]\nname = \"b-b\"\ndependencies = [\"c\", \"e\"]\n[tool.uv.sources]\nc = [{ path = \"../c\" }]\n",
                ),
                ("vendor/c/pyproject.toml", "[project]\nname = \"c\"\n"),
                ("d/pyproject.toml", "[project]\nname = \"d\"\n"),
                ("e/pyproject.toml", "[project]\nname = \"e\"\n"),
            ],
        ),
    ]
}

#[test]
fn a_named_folder_counts_with_the_packages_inside_of_it() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "vendor/x"]}"#,
        ),
        (
            "a/package.json",
            r#"{"name": "a", "dependencies": {"b": "file:../vendor"}}"#,
        ),
        ("vendor/x/package.json", r#"{"name": "x"}"#),
        ("rasp.toml", PER_PACKAGE),
    ]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    let again = rerun_after(dir.path(), "test", || {
        write(dir.path(), "vendor/x/index.js", "1\n");
    });
    assert_eq!(again, ["a", "x"]);
    assert_eq!(affected(dir.path()), again);
}

#[test]
fn a_folder_that_a_package_names_by_path_counts_as_a_package_below_it() {
    for (kind, files) in named_by_path() {
        let dir = project(&files);
        let root = dir.path();
        write(root, "rasp.toml", PER_PACKAGE);
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "start"]);
        for (folder, expected) in [
            ("vendor/b", vec!["a"]),
            ("vendor/c", vec!["a"]),
            ("vendor/other", vec![]),
            ("e", vec!["a", "e"]),
            ("d", vec!["d"]),
        ] {
            let again = rerun_after(root, "test", || {
                write(root, &format!("{folder}/new.txt"), "new\n");
            });
            assert_eq!(again, expected, "{kind}: {folder}");
            assert_eq!(affected(root), again, "{kind}: {folder}");
            std::fs::remove_file(root.join(folder).join("new.txt")).unwrap();
        }
    }
}

#[test]
fn a_crate_of_another_workspace_and_a_patched_crate_count() {
    let dir = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"d\", \"e\"]\nexclude = [\"vendor\"]\n[patch.crates-io]\nserde = { path = \"vendor/serde\" }\n",
        ),
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"../vendor/own/b\" }\n",
        ),
        ("d/Cargo.toml", "[package]\nname = \"d\"\n"),
        (
            "e/Cargo.toml",
            "[package]\nname = \"e\"\n[dependencies]\nserde = \"1\"\n",
        ),
        (
            "vendor/own/Cargo.toml",
            "[workspace]\nmembers = [\"b\", \"c\"]\n[workspace.dependencies]\nc = { path = \"c\" }\n",
        ),
        (
            "vendor/own/b/Cargo.toml",
            "[package]\nname = \"b\"\n[dependencies]\nc.workspace = true\n",
        ),
        ("vendor/own/c/Cargo.toml", "[package]\nname = \"c\"\n"),
        ("vendor/serde/Cargo.toml", "[package]\nname = \"serde\"\n"),
        ("rasp.toml", PER_PACKAGE),
    ]);
    let after = |path: &str| rerun_after(dir.path(), "test", || write(dir.path(), path, "2\n"));
    assert_eq!(after("vendor/own/c/src/lib.rs"), ["a"]);
    assert_eq!(after("vendor/serde/src/lib.rs"), ["e"]);
}

#[test]
fn a_folder_beside_the_workspace_counts_when_a_package_names_it() {
    let dir = project(&[
        (
            "shop/package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "d"]}"#,
        ),
        (
            "shop/a/package.json",
            r#"{"name": "a", "dependencies": {"b": "link:../../shared/b", "all": "link:../.."}}"#,
        ),
        ("shop/d/package.json", r#"{"name": "d"}"#),
        ("shop/rasp.toml", PER_PACKAGE),
        ("shared/b/index.js", "1\n"),
    ]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    let root = dir.path().join("shop");
    let shared = |name: &str| dir.path().join("shared").join(name);
    let again = rerun_after(&root, "test", || {
        std::fs::write(shared("b/index.js"), "2\n").unwrap();
    });
    assert_eq!(again, ["a"]);
    assert_eq!(affected(&root), ["a"]);
    std::fs::write(shared("b/index.js"), "1\n").unwrap();
    let again = rerun_after(&root, "test", || {
        std::fs::write(shared("c.js"), "1\n").unwrap();
    });
    assert_eq!(again, NONE);
    assert_eq!(affected(&root), NONE);
}

#[test]
fn a_folder_that_replaces_a_package_counts() {
    for field in [
        r#""overrides": {"left": "file:./vendor/left"}"#,
        r#""overrides": {"other": {"left": "file:./vendor/left"}}"#,
        r#""resolutions": {"left": "link:./vendor/left"}"#,
        r#""pnpm": {"overrides": {"left": "link:./vendor/left"}}"#,
    ] {
        let manifest =
            format!(r#"{{"name": "shop", "private": true, "workspaces": ["a", "d"], {field}}}"#);
        let dir = project(&[
            ("package.json", manifest.as_str()),
            (
                "a/package.json",
                r#"{"name": "a", "dependencies": {"left": "1"}}"#,
            ),
            ("d/package.json", r#"{"name": "d"}"#),
            ("vendor/left/index.js", "1\n"),
            ("rasp.toml", PER_PACKAGE),
        ]);
        let again = rerun_after(dir.path(), "test", || {
            write(dir.path(), "vendor/left/index.js", "2\n");
        });
        assert_eq!(again, ["a"], "{field}");
    }
}

#[test]
fn a_folder_inside_a_package_stands_for_that_package() {
    let dir = project(&[
        ROOT,
        UI,
        UTILS,
        (
            "apps/web/package.json",
            r#"{"name": "web", "dependencies": {"built": "link:../../packages/ui/lib"}}"#,
        ),
        ("packages/ui/lib/index.js", "1\n"),
        ("rasp.toml", PER_PACKAGE),
    ]);
    let after = |path: &str| rerun_after(dir.path(), "test", || write(dir.path(), path, "2\n"));
    assert_eq!(after("packages/ui/src/a.js"), ["ui", "web"]);
    assert_eq!(after("packages/ui/lib/index.js"), ["ui", "web"]);
}

#[test]
fn a_folder_that_a_dependency_names_counts_too() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "b"]}"#,
        ),
        (
            "a/package.json",
            r#"{"name": "a", "dependencies": {"b": "*"}}"#,
        ),
        (
            "b/package.json",
            r#"{"name": "b", "dependencies": {"c": "file:../vendor/c"}}"#,
        ),
        ("vendor/c/package.json", r#"{"name": "c"}"#),
        ("rasp.toml", PER_PACKAGE),
    ]);
    let again = rerun_after(dir.path(), "test", || {
        write(dir.path(), "vendor/c/index.js", "1\n");
    });
    assert_eq!(again, ["a", "b"]);
}

#[test]
fn the_source_of_a_package_wins_over_the_one_of_the_root() {
    let dir = project(&[
        (
            "pyproject.toml",
            "[tool.uv.workspace]\nmembers = [\"a\", \"d\"]\n[tool.uv.sources]\nb = { path = \"vendor/old\" }\n",
        ),
        (
            "a/pyproject.toml",
            "[project]\nname = \"a\"\ndependencies = [\"b\"]\n[tool.uv.sources]\nb = { path = \"../vendor/new\" }\n",
        ),
        ("d/pyproject.toml", "[project]\nname = \"d\"\n"),
        ("vendor/old/pyproject.toml", "[project]\nname = \"b\"\n"),
        ("vendor/new/pyproject.toml", "[project]\nname = \"b\"\n"),
        ("rasp.toml", PER_PACKAGE),
    ]);
    let after = |path: &str| rerun_after(dir.path(), "test", || write(dir.path(), path, "2\n"));
    assert_eq!(after("vendor/new/b.py"), ["a"]);
    assert_eq!(after("vendor/old/b.py"), NONE);
}

#[test]
fn a_replacement_in_the_pnpm_workspace_or_by_reference_counts() {
    let left = r#""left": "file:./vendor/left""#;
    for (more, pnpm) in [
        (
            format!(
                r#""workspaces": ["a", "d"], "overrides": {{"left": "$left"}}, "dependencies": {{{left}}}"#
            ),
            None,
        ),
        (
            r#""private": true"#.to_owned(),
            Some("packages: [a, d]\noverrides:\n  left: link:./vendor/left\n"),
        ),
        (
            r#""private": true"#.to_owned(),
            Some("packages: [a, d]\noverrides:\n  other>left: file:vendor/left\n"),
        ),
    ] {
        let manifest = format!(r#"{{"name": "shop", {more}}}"#);
        let dir = project(&[
            ("package.json", manifest.as_str()),
            (
                "a/package.json",
                r#"{"name": "a", "dependencies": {"left": "1"}}"#,
            ),
            ("d/package.json", r#"{"name": "d"}"#),
            ("vendor/left/index.js", "1\n"),
            ("rasp.toml", PER_PACKAGE),
        ]);
        if let Some(pnpm) = pnpm {
            write(dir.path(), "pnpm-workspace.yaml", pnpm);
        }
        let again = rerun_after(dir.path(), "test", || {
            write(dir.path(), "vendor/left/index.js", "2\n");
        });
        assert_eq!(again, ["a"], "{manifest} {pnpm:?}");
    }
}

#[test]
fn a_folder_that_only_the_root_names_counts_for_every_package_that_uses_it() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "d"], "dependencies": {"left": "file:./vendor/left"}}"#,
        ),
        (
            "a/package.json",
            r#"{"name": "a", "dependencies": {"left": "1"}}"#,
        ),
        (
            "d/package.json",
            r#"{"name": "d", "dependencies": {"right": "1"}}"#,
        ),
        ("vendor/left/index.js", "1\n"),
        ("rasp.toml", PER_PACKAGE),
    ]);
    let again = rerun_after(dir.path(), "test", || {
        write(dir.path(), "vendor/left/index.js", "2\n");
    });
    assert_eq!(again, ["a"]);
}

#[test]
fn a_folder_that_overrides_a_package_of_uv_counts() {
    let dir = project(&[
        (
            "pyproject.toml",
            "[tool.uv]\noverride-dependencies = [\"left\"]\n[tool.uv.workspace]\nmembers = [\"a\", \"d\"]\n[tool.uv.sources]\nleft = { path = \"vendor/left\" }\n",
        ),
        (
            "a/pyproject.toml",
            "[project]\nname = \"a\"\ndependencies = [\"big\"]\n",
        ),
        ("d/pyproject.toml", "[project]\nname = \"d\"\n"),
        ("vendor/left/pyproject.toml", "[project]\nname = \"left\"\n"),
        ("rasp.toml", PER_PACKAGE),
    ]);
    let again = rerun_after(dir.path(), "test", || {
        write(dir.path(), "vendor/left/left.py", "2\n");
    });
    assert_eq!(again, ["a"]);
}

#[test]
fn a_crate_follows_its_own_workspace_wherever_that_is() {
    let shared = |crates: &str| {
        format!(
            "[workspace]\nexclude = [\"app\"]\n[workspace.dependencies]\nc = {{ path = \"{crates}\" }}\n"
        )
    };
    for (manifest, text, more) in [
        ("Cargo.toml", shared("crates/c"), ""),
        (
            "other/Cargo.toml",
            shared("../crates/c"),
            "workspace = \"../../other\"\n",
        ),
    ] {
        let dir = project(&[
            (manifest, &text),
            ("app/Cargo.toml", "[workspace]\nmembers = [\"a\", \"d\"]\n"),
            (
                "app/a/Cargo.toml",
                "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"../../crates/b\" }\n",
            ),
            ("app/d/Cargo.toml", "[package]\nname = \"d\"\n"),
            (
                "crates/b/Cargo.toml",
                &format!("[package]\nname = \"b\"\n{more}[dependencies]\nc.workspace = true\n"),
            ),
            ("crates/c/Cargo.toml", "[package]\nname = \"c\"\n"),
            ("app/rasp.toml", PER_PACKAGE),
        ]);
        let again = rerun_after(&dir.path().join("app"), "test", || {
            write(dir.path(), "crates/c/src/lib.rs", "2\n");
        });
        assert_eq!(again, ["a"], "{manifest}");
    }
}

#[test]
fn a_patch_in_the_cargo_config_and_one_behind_another_crate_count() {
    let workspace = "[workspace]\nmembers = [\"a\", \"d\", \"e\"]\nexclude = [\"vendor\"]\n";
    let patch = "[patch.crates-io]\nserde = { path = \"vendor/serde\" }\n";
    let replace = "[replace]\n\"serde:1.0.0\" = { path = \"vendor/serde\" }\n";
    for (manifest, config) in [
        (format!("{workspace}{patch}"), ""),
        (format!("{workspace}{replace}"), ""),
        (workspace.to_owned(), patch),
        (workspace.to_owned(), "paths = [\"vendor/serde\"]\n"),
    ] {
        let dir = project(&[
            ("Cargo.toml", &manifest),
            (".cargo/config.toml", config),
            (
                "a/Cargo.toml",
                "[package]\nname = \"a\"\n[dependencies]\nown = { path = \"../vendor/own\" }\n",
            ),
            ("d/Cargo.toml", "[package]\nname = \"d\"\n"),
            (
                "e/Cargo.toml",
                "[package]\nname = \"e\"\n[dependencies]\nserde = \"1\"\n",
            ),
            (
                "vendor/own/Cargo.toml",
                "[package]\nname = \"own\"\n[dependencies]\nserde = \"1\"\n",
            ),
            ("vendor/serde/Cargo.toml", "[package]\nname = \"serde\"\n"),
            ("rasp.toml", PER_PACKAGE),
        ]);
        let again = rerun_after(dir.path(), "test", || {
            write(dir.path(), "vendor/serde/src/lib.rs", "2\n");
        });
        assert_eq!(again, ["a", "e"], "{manifest}{config}");
    }
}

#[test]
fn what_a_folder_inside_a_package_names_counts_too() {
    let dir = project(&[
        ROOT,
        UI,
        UTILS,
        (
            "apps/web/package.json",
            r#"{"name": "web", "dependencies": {"own": "file:./own"}}"#,
        ),
        (
            "apps/web/own/package.json",
            r#"{"name": "own", "dependencies": {"left": "file:../../../vendor/left"}}"#,
        ),
        ("vendor/left/package.json", r#"{"name": "left"}"#),
        ("rasp.toml", PER_PACKAGE),
    ]);
    let again = rerun_after(dir.path(), "test", || {
        write(dir.path(), "vendor/left/index.js", "2\n");
    });
    assert_eq!(again, ["web"]);
}

#[cfg(unix)]
#[test]
fn a_folder_behind_a_link_is_affected_too() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "d"]}"#,
        ),
        (
            "a/package.json",
            r#"{"name": "a", "dependencies": {"left": "link:../left"}}"#,
        ),
        ("d/package.json", r#"{"name": "d"}"#),
        ("vendor/left/index.js", "1\n"),
        ("rasp.toml", PER_PACKAGE),
    ]);
    std::os::unix::fs::symlink("vendor/left", dir.path().join("left")).unwrap();
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    let again = rerun_after(dir.path(), "test", || {
        write(dir.path(), "vendor/left/index.js", "2\n");
    });
    assert_eq!(again, ["a"]);
    assert_eq!(affected(dir.path()), again);
}

fn taken_away(dir: &Path, path: &str) -> Vec<String> {
    let (from, to) = (dir.join(path), dir.join(".git/away"));
    std::fs::rename(&from, &to).unwrap();
    let found = affected(dir);
    std::fs::rename(to, from).unwrap();
    assert_eq!(affected(dir), NONE, "{path} is back");
    found
}

#[test]
fn a_folder_or_a_config_that_is_gone_affects_the_package_that_names_it() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "b", "d"]}"#,
        ),
        (
            "a/package.json",
            r#"{"name": "a", "dependencies": {"left": "link:../vendor/left"}}"#,
        ),
        ("b/package.json", r#"{"name": "b"}"#),
        ("b/tsconfig.json", r#"{"extends": "../conf/base"}"#),
        ("d/package.json", r#"{"name": "d"}"#),
        ("conf/base.json", "{}"),
        ("vendor/left/package.json", r#"{"name": "left"}"#),
        ("vendor/left/index.js", "1\n"),
        ("notes/a.md", "1\n"),
    ]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    assert_eq!(taken_away(dir.path(), "vendor/left"), ["a"]);
    assert_eq!(taken_away(dir.path(), "vendor"), ["a"]);
    assert_eq!(taken_away(dir.path(), "conf/base.json"), ["b"]);
    assert_eq!(taken_away(dir.path(), "conf"), ["b"]);
    assert_eq!(taken_away(dir.path(), "notes"), NONE);
}

#[test]
fn a_folder_behind_a_star_inside_of_a_path_affects_the_package_that_imports_it() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "b", "c", "d"]}"#,
        ),
        ("a/package.json", r#"{"name": "a"}"#),
        ("b/package.json", r#"{"name": "b"}"#),
        ("c/package.json", r#"{"name": "c"}"#),
        ("d/package.json", r#"{"name": "d"}"#),
        (
            "base.json",
            r#"{"compilerOptions": {"paths": {"@l/*": ["libs/*/src"], "@x/*/x": ["libs/*/src"]}}}"#,
        ),
        ("a/tsconfig.json", r#"{"extends": "../base.json"}"#),
        ("b/tsconfig.json", r#"{"extends": "../base.json"}"#),
        ("c/tsconfig.json", r#"{"extends": "../base.json"}"#),
        ("d/tsconfig.json", r#"{"extends": "../base.json"}"#),
        ("a/a.ts", "import { one } from \"@l/one\";\n"),
        ("b/b.ts", "import { two } from \"@x/two/x\";\n"),
        ("c/c.ts", "export const c = (n) => import(`@l/${n}`);\n"),
        ("d/d.ts", "export const d = 1;\n"),
        ("libs/one/src/index.ts", "1\n"),
        ("libs/two/src/index.ts", "1\n"),
    ]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    for (file, expected) in [
        ("libs/one/src/index.ts", ["a", "c"]),
        ("libs/two/src/index.ts", ["b", "c"]),
    ] {
        write(dir.path(), file, "2\n");
        assert_eq!(affected(dir.path()), expected, "{file}");
        write(dir.path(), file, "1\n");
    }
    for (folder, expected) in [("libs/one", ["a", "c"]), ("libs/two", ["b", "c"])] {
        assert_eq!(taken_away(dir.path(), folder), expected, "{folder} is gone");
    }
}

#[test]
fn an_import_of_any_package_beside_it_affects_the_package() {
    let package = |name: &str| {
        (
            format!("packages/{name}/package.json"),
            format!(r#"{{"name": "{name}"}}"#),
        )
    };
    let mut files: Vec<(String, String)> = ["any", "some", "plain", "ui-one", "two"]
        .map(package)
        .into();
    let alias = r#"{"compilerOptions": {"paths": {"@l/*": ["../../packages/*/src"]}}}"#;
    for (name, text) in [
        ("any", "export const load = (n) => import(`@l/${n}`);\n"),
        ("some", "export const load = (n) => import(`@l/ui-${n}`);\n"),
        ("plain", "import react from \"@l/react\";\n"),
    ] {
        files.push((format!("packages/{name}/tsconfig.json"), alias.to_owned()));
        files.push((format!("packages/{name}/a.ts"), text.to_owned()));
    }
    for name in ["ui-one", "two"] {
        files.push((format!("packages/{name}/src/index.ts"), "1\n".to_owned()));
    }
    files.push((
        "package.json".to_owned(),
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"]}"#.to_owned(),
    ));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let dir = project(&files);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    let changed = |name: &str| {
        let file = format!("packages/{name}/src/index.ts");
        write(dir.path(), &file, "2\n");
        let found = affected(dir.path());
        write(dir.path(), &file, "1\n");
        found
    };
    assert_eq!(changed("ui-one"), ["any", "some", "ui-one"]);
    assert_eq!(changed("two"), ["any", "two"]);
}

#[cfg(unix)]
#[test]
fn what_lies_behind_a_link_in_a_package_affects_the_package() {
    use std::os::unix::fs::symlink;
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["a", "b", "c", "d"]}"#,
        ),
        ("a/package.json", r#"{"name": "a"}"#),
        ("b/package.json", r#"{"name": "b"}"#),
        (
            "c/package.json",
            r#"{"name": "c", "dependencies": {"left": "link:../left"}}"#,
        ),
        ("d/package.json", r#"{"name": "d"}"#),
        ("shared/one.js", "1\n"),
        ("single/two.js", "1\n"),
        ("vendor/left/index.js", "1\n"),
        ("vendor/right/index.js", "1\n"),
        ("deep/three.js", "1\n"),
    ]);
    let root = dir.path();
    symlink("../shared", root.join("a/src")).unwrap();
    symlink("../single/two.js", root.join("b/two.js")).unwrap();
    symlink("vendor/left", root.join("left")).unwrap();
    symlink("../../deep", root.join("vendor/left/deep")).unwrap();
    symlink("..", root.join("d/up")).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "start"]);
    for (path, expected) in [
        ("shared/one.js", "a"),
        ("single/two.js", "b"),
        ("vendor/left/index.js", "c"),
        ("deep/three.js", "c"),
    ] {
        write(root, path, "2\n");
        assert_eq!(affected(root), [expected], "{path}");
        write(root, path, "1\n");
        assert_eq!(taken_away(root, path), [expected], "{path} is gone");
    }
    write(root, "vendor/right/index.js", "2\n");
    assert_eq!(affected(root), NONE);
    write(root, "vendor/right/index.js", "1\n");
    std::fs::remove_file(root.join("left")).unwrap();
    symlink("vendor/right", root.join("left")).unwrap();
    assert_eq!(affected(root), ["c"], "the link leads elsewhere");
}

#[test]
fn a_package_that_is_gone_affects_the_packages_that_need_it() {
    let dir = shop("");
    let docs = r#"{"name": "docs", "keywords": ["ui", "utils"]}"#;
    write(dir.path(), "packages/docs/package.json", docs);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    assert_eq!(taken_away(dir.path(), "packages/ui"), ["web"]);
    assert_eq!(taken_away(dir.path(), "packages/utils"), ["ui", "web"]);
    assert_eq!(taken_away(dir.path(), "packages/docs"), NONE);
    std::fs::rename(dir.path().join("packages/ui"), dir.path().join("apps/ui")).unwrap();
    assert_eq!(affected(dir.path()), ["ui", "web"], "the package moved");
    let crates = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"lib\", \"d\"]\n[workspace.dependencies]\nmy_lib = { path = \"lib\" }\n",
        ),
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nmy_lib.workspace = true\n",
        ),
        (
            "d/Cargo.toml",
            "[package]\nname = \"d\"\ndescription = \"my_library\"\n",
        ),
        ("lib/Cargo.toml", "[package]\nname = \"my_lib\"\n"),
    ]);
    git(crates.path(), &["add", "-A"]);
    git(crates.path(), &["commit", "-qm", "start"]);
    assert_eq!(taken_away(crates.path(), "lib"), ["a"]);
}

#[test]
fn a_package_with_a_new_name_affects_the_packages_that_need_the_old_one() {
    let dir = shop("");
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    let (path, old) = UI;
    write(dir.path(), path, &old.replace("\"ui\"", "\"kit\""));
    assert_eq!(affected(dir.path()), ["kit", "web"]);
    write(dir.path(), path, old);
    assert_eq!(affected(dir.path()), NONE);
    let (path, old) = DOCS;
    write(dir.path(), path, &old.replace("docs", "pages"));
    assert_eq!(affected(dir.path()), ["pages"]);
}

#[test]
fn a_package_that_is_gone_is_not_mistaken_for_one_of_another_language() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["packages/*"]}"#,
        ),
        ("packages/shared/package.json", r#"{"name": "shared"}"#),
        (
            "pyproject.toml",
            "[tool.uv.workspace]\nmembers = [\"services/*\"]\n",
        ),
        (
            "services/api/pyproject.toml",
            "[project]\nname = \"api\"\ndependencies = [\"shared\"]\n\n[tool.uv.sources]\nshared = { workspace = true }\n",
        ),
        (
            "services/shared/pyproject.toml",
            "[project]\nname = \"shared\"\n",
        ),
    ]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    assert_eq!(taken_away(dir.path(), "services/shared"), ["api"]);
}

#[test]
fn packages_that_replace_crates_of_others_do_not_wait_for_each_other() {
    let dir = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\"]\n[patch.crates-io]\nfork-a = { path = \"a\" }\nfork-b = { path = \"b\" }\n",
        ),
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nserde = \"1\"\n",
        ),
        (
            "b/Cargo.toml",
            "[package]\nname = \"b\"\n[dependencies]\nlog = \"1\"\n",
        ),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"true\"\ncache = true\nworkspaces = true\ndeps = [\"^test\"]\n",
        ),
    ]);
    let after = |path: &str| rerun_after(dir.path(), "test", || write(dir.path(), path, "2\n"));
    assert_eq!(after("a/src/lib.rs"), ["a", "b"]);
    assert_eq!(after("b/src/lib.rs"), ["a", "b"]);
}

#[test]
fn a_package_behind_a_folder_is_a_dependency_in_the_list_of_packages() {
    for (kind, files) in named_by_path() {
        let dir = project(&files);
        let said = run(dir.path(), &["workspaces", "--json"]);
        let found: serde_json::Value = serde_json::from_str(&said).unwrap();
        let packages = found["packages"].as_array().unwrap();
        let a = packages.iter().find(|one| one["name"] == "a").unwrap();
        assert_eq!(a["dependencies"], serde_json::json!(["e"]), "{kind}");
    }
}

#[test]
fn a_package_that_only_a_tsconfig_names_is_affected_with_it() {
    let dir = project(&[
        ROOT,
        UI,
        UTILS,
        DOCS,
        ("packages/ui/tsconfig.json", "{}"),
        ("apps/web/package.json", r#"{"name": "web"}"#),
        (
            "apps/web/tsconfig.json",
            r#"{"references": [{"path": "../../packages/ui"}]}"#,
        ),
        ("rasp.toml", PER_PACKAGE),
    ]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "start"]);
    for (folder, expected) in [("ui", vec!["ui", "web"]), ("docs", vec!["docs"])] {
        let path = format!("packages/{folder}/src/a.ts");
        let again = rerun_after(dir.path(), "test", || write(dir.path(), &path, "2\n"));
        assert_eq!(again, expected, "{folder}");
        assert_eq!(affected(dir.path()), again, "{folder}");
        std::fs::remove_file(dir.path().join(path)).unwrap();
    }
}

#[test]
fn a_deleted_package_runs_the_tasks_of_the_packages_that_need_it() {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "shop", "private": true, "workspaces": ["packages/*"]}"#,
        ),
        (
            "packages/app/package.json",
            r#"{"name": "app", "dependencies": {"lib": "workspace:*", "far": "link:../../ext/lib"}}"#,
        ),
        ("packages/lib/package.json", r#"{"name": "lib"}"#),
        ("packages/other/package.json", r#"{"name": "other"}"#),
        ("ext/lib/index.js", "1\n"),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"true\"\nworkspaces = true\n",
        ),
    ]);
    let root = dir.path();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "start"]);
    git(root, &["checkout", "-qb", "change"]);
    for gone in ["packages/lib", "ext/lib"] {
        std::fs::remove_dir_all(root.join(gone)).unwrap();
        for (how, base) in [
            ("not committed", "--affected"),
            ("committed", "--affected=main"),
        ] {
            if how == "committed" {
                git(root, &["commit", "-qam", "gone"]);
            }
            let said = run(root, &["run", "test", base]);
            assert!(said.contains("✓ test#app "), "{gone} {how}:\n{said}");
            assert!(!said.contains("test#other"), "{gone} {how}:\n{said}");
        }
        git(root, &["reset", "-q", "--hard", "main"]);
    }
}

#[test]
fn a_step_that_makes_what_a_dependency_reads_is_seen_by_the_steps_after_it() {
    const STEPS: &str = r#"[tasks.one]
run = "true 1"
cache = true
workspaces = ["app"]

[tasks.two]
run = "true 2"
cache = true
workspaces = ["app"]

[tasks.three]
run = "true 3"
cache = true
workspaces = ["app"]

[tasks.last]
run = "true 4"
cache = true
workspaces = ["app"]

[tasks.rest]
run = "sleep 0.05"

[tasks.rests]
run = "sleep 0.06"

[tasks.make]
run = "sh make.sh"

[pipelines.ci]
tasks = ["one", "rest", "two", "rests", "three", "make", "last"]
parallel = 1
"#;
    let root = r#"{"name": "shop", "private": true, "workspaces": ["app", "lib"]}"#;
    let app = r#"{"name": "app", "dependencies": {"lib": "*"}}"#;
    for (name, files, make, made) in [
        (
            "a folder",
            vec![(
                "lib/package.json",
                r#"{"name": "lib", "dependencies": {"far": "link:../far"}}"#,
            )],
            "mkdir -p far\ncp version far/a\n",
            "far",
        ),
        (
            "a config",
            vec![
                ("lib/package.json", r#"{"name": "lib"}"#),
                ("lib/tsconfig.json", r#"{"extends": "../conf/base.json"}"#),
            ],
            "mkdir -p conf\ncp version conf/base.json\n",
            "conf",
        ),
        (
            "a folder behind a star inside of a path",
            vec![
                ("lib/package.json", r#"{"name": "lib"}"#),
                (
                    "lib/tsconfig.json",
                    r#"{"compilerOptions": {"paths": {"@gen/*": ["../gen/*/src"]}}}"#,
                ),
                ("lib/a.ts", "import { a } from \"@gen/a\";\n"),
                ("gen/keep", ""),
            ],
            "mkdir -p gen/a/src\ncp version gen/a/src/index.ts\n",
            "gen/a",
        ),
        (
            "a manifest above",
            vec![
                ("lib/package.json", r#"{"name": "lib"}"#),
                ("lib/go.mod", "module a/lib\nrequire a/far v1.0.0\n"),
                ("more/far/go.mod", "module a/far\n"),
            ],
            "cp work go.work\ncp version more/far/a.go\n",
            "go.work",
        ),
    ] {
        let dir = project(&[
            ("package.json", root),
            ("app/package.json", app),
            ("rasp.toml", STEPS),
            ("make.sh", make),
            ("work", "go 1.21\nuse ./lib\nuse ./more/far\n"),
        ]);
        for (path, text) in files {
            write(dir.path(), path, text);
        }
        for version in ["1", "2"] {
            write(dir.path(), "version", version);
            let said = run(dir.path(), &["run"]);
            assert!(!is_cached(&said, "last#app"), "{name} {version}:\n{said}");
            let path = dir.path().join(made);
            if path.is_dir() {
                std::fs::remove_dir_all(path).unwrap();
            } else {
                std::fs::remove_file(path).unwrap();
            }
        }
    }
}
