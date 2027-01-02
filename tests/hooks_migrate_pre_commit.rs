use std::path::Path;
use std::process::{Command, Output};

fn migrated(config: &str) -> (Vec<toml::Table>, String) {
    let dir = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    std::fs::write(dir.path().join(".pre-commit-config.yaml"), config).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["hooks", "migrate", "--dry-run"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let table: toml::Table = text.parse().unwrap();
    let commands = table["hooks"]["pre-commit"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|command| command.as_table().unwrap().clone())
        .collect();
    (commands, text)
}

fn remote(hook: &str) -> String {
    format!(
        "repos:\n  - repo: https://example.com/hooks\n    rev: v1\n    hooks:\n      - {hook}\n"
    )
}

fn local(hook: &str) -> String {
    format!("repos:\n  - repo: local\n    hooks:\n      - {hook}\n")
}

fn globs(command: &toml::Table) -> Vec<&str> {
    words(command, "glob")
}

fn words<'a>(command: &'a toml::Table, key: &str) -> Vec<&'a str> {
    command.get(key).map_or_else(Vec::new, |words| {
        words
            .as_array()
            .unwrap()
            .iter()
            .map(|glob| glob.as_str().unwrap())
            .collect()
    })
}

#[test]
fn python_hooks_keep_to_python_files_and_scripts() {
    let python = ["*.py", "*.pyi", "*.pyw"];
    let notebooks = ["*.py", "*.pyi", "*.pyw", "*.ipynb"];
    for (hook, run, expected) in [
        ("black", "rasp fmt {files}", &python[..]),
        ("isort", "rasp lint --fix --select I {files}", &python),
        ("flake8", "rasp lint {files}", &python),
        ("ruff-check", "rasp lint {files}", &notebooks),
        ("ruff-format", "rasp fmt {files}", &notebooks),
    ] {
        let (commands, text) = migrated(&remote(&format!("id: {hook}")));
        assert_eq!(commands[0]["run"].as_str(), Some(run), "{text}");
        assert_eq!(globs(&commands[0]), expected, "{text}");
        assert_eq!(words(&commands[0], "shebang"), ["python"], "{text}");
        assert!(!commands[0].contains_key("regex"), "{text}");
    }
    let (commands, _) = migrated(&remote("{id: ruff-format, types_or: [python]}"));
    assert_eq!(globs(&commands[0]), python);
}

#[test]
fn a_files_pattern_or_always_run_does_not_lift_the_language_of_a_hook() {
    for hook in [
        "{id: black, files: ^src/}",
        "{id: black, files: ^src/, always_run: true}",
        "{id: black, files: ^src/, types: [file]}",
    ] {
        let (commands, text) = migrated(&remote(hook));
        assert_eq!(commands[0]["regex"].as_str(), Some("^src/"), "{text}");
        assert_eq!(globs(&commands[0]), ["*.py", "*.pyi", "*.pyw"], "{text}");
        assert_eq!(words(&commands[0], "shebang"), ["python"], "{text}");
    }
}

#[test]
fn the_other_hooks_keep_to_the_files_of_their_tool() {
    let (commands, text) = migrated(&remote("id: eslint"));
    assert_eq!(globs(&commands[0]), ["*.js", "*.mjs", "*.cjs"], "{text}");
    assert_eq!(words(&commands[0], "shebang"), ["node", "nodejs"], "{text}");
    for id in ["biome-check", "biome-ci", "biome-format", "biome-lint"] {
        let (commands, text) = migrated(&remote(&format!("id: {id}")));
        for glob in ["*.tsx", "*.md", "*.yml"] {
            assert!(globs(&commands[0]).contains(&glob), "{glob}: {text}");
        }
        assert!(!globs(&commands[0]).contains(&"*.html"), "{text}");
        assert!(words(&commands[0], "shebang").is_empty(), "{text}");
        let (commands, text) = migrated(&remote(&format!("{{id: {id}, files: html$}}")));
        assert!(globs(&commands[0]).contains(&"*.html"), "{text}");
    }
    let (commands, text) = migrated(&local(
        "{id: x, entry: check, language: system, types: [shell]}",
    ));
    assert!(words(&commands[0], "shebang").contains(&"bash"), "{text}");
}

#[test]
fn hooks_that_rasp_would_run_in_another_way_stay_with_pre_commit() {
    for (id, config) in [
        ("black", remote("{id: black, args: [--line-length, '100']}")),
        ("ruff", remote("{id: ruff, args: [--fix, --select, I]}")),
        (
            "ruff-check",
            remote("{id: ruff-check, args: [--config, tools/ruff.toml]}"),
        ),
        ("flake8", remote("{id: flake8, args: ['--ignore=E501']}")),
        ("black", remote("{id: black, language: system}")),
        (
            "wide",
            local("{id: wide, name: x, entry: \"grep -LE 'x{2} y'\", language: system}"),
        ),
        (
            "named",
            local("{id: named, name: x, entry: tool, args: ['{files}'], language: system}"),
        ),
        (
            "tidy",
            local("{id: tidy, name: x, entry: echo a && rm b, language: system}"),
        ),
        (
            "home",
            local("{id: home, name: x, entry: 'echo \"$HOME\"', language: system}"),
        ),
        ("codespell", remote("{id: codespell, args: [-L, word]}")),
        (
            "mixed-line-ending",
            remote("{id: mixed-line-ending, args: ['--fix=crlf']}"),
        ),
        ("mixed-line-ending", remote("id: mixed-line-ending")),
        (
            "check-added-large-files",
            remote("{id: check-added-large-files, args: ['--maxkb=9000']}"),
        ),
        (
            "trailing-whitespace",
            remote("{id: trailing-whitespace, exclude_types: [diff]}"),
        ),
        (
            "trailing-whitespace",
            remote("{id: trailing-whitespace, types: [cython]}"),
        ),
        (
            "trailing-whitespace",
            remote("{id: trailing-whitespace, files: '^docs/(?!en/)'}"),
        ),
        ("black", remote("{id: black, files: {glob: 'src/**'}}")),
        (
            "no-print",
            local("{id: no-print, name: x, entry: 'print\\(', language: pygrep}"),
        ),
        (
            "old",
            local("{id: old, name: x, entry: Do not add files here, language: fail}"),
        ),
        (
            "types",
            local(
                "{id: types, name: x, entry: mypy, language: python, additional_dependencies: [mypy]}",
            ),
        ),
        (
            "cy",
            local("{id: cy, name: x, entry: lint-cython, language: system, types: [cython]}"),
        ),
        (
            "both",
            local(
                "{id: both, name: x, entry: lint, language: system, types: [python, executable]}",
            ),
        ),
    ] {
        let (commands, text) = migrated(&config);
        let run = format!("pre-commit run {id} --hook-stage pre-commit --files {{files}}");
        assert_eq!(commands[0]["run"].as_str(), Some(run.as_str()), "{text}");
    }
}

#[test]
fn harmless_arguments_do_not_keep_a_hook_with_pre_commit() {
    for (hook, run) in [
        (
            "{id: ruff, args: [--fix, --exit-non-zero-on-fix]}",
            "rasp lint --fix {files}",
        ),
        (
            "{id: isort, args: [--profile, black, --filter-files]}",
            "rasp lint --fix --select I {files}",
        ),
        (
            "{id: isort, args: ['--profile black']}",
            "rasp lint --fix --select I {files}",
        ),
        (
            "{id: mixed-line-ending, args: ['--fix=lf']}",
            "rasp check --fix --rule no-crlf {files}",
        ),
        (
            "{id: mixed-line-ending, args: [--fix, lf]}",
            "rasp check --fix --rule no-crlf {files}",
        ),
        (
            "{id: detect-aws-credentials, args: [--allow-missing-credentials]}",
            "rasp check --rule secrets {files}",
        ),
    ] {
        let (commands, text) = migrated(&remote(hook));
        assert_eq!(commands[0]["run"].as_str(), Some(run), "{text}");
    }
}

#[test]
fn the_exclude_of_the_file_and_of_the_hook_both_count() {
    let config = format!(
        "exclude: ^vendor/\n{}",
        remote("{id: ruff-format, exclude: '(?x)^docs/ # built'}")
    );
    let (commands, text) = migrated(&config);
    let exclude = regex::Regex::new(commands[0]["exclude_regex"].as_str().unwrap()).unwrap();
    for (path, excluded) in [
        ("vendor/a.py", true),
        ("docs/a.py", true),
        ("src/a.py", false),
    ] {
        assert_eq!(exclude.is_match(path), excluded, "{path}: {text}");
    }
    let (commands, text) = migrated(&format!(
        "files: ^src/\n{}",
        remote("{id: ruff-format, files: 'gen'}")
    ));
    let run = commands[0]["run"].as_str().unwrap();
    assert!(run.starts_with("pre-commit run ruff-format"), "{text}");
}

#[test]
fn a_file_that_a_verbose_exclude_names_is_not_formatted() {
    for shared in [
        "(?x: ^vendor/ )",
        "(?x)^vendor/ # built",
        "((?x) ^vendor/ )",
    ] {
        let config = format!(
            "exclude: '{shared}'\n{}",
            remote("{id: ruff-format, exclude: ^docs/}")
        );
        let ugly = "x  = 1\n";
        let names = ["vendor/a.py", "docs/a.py", "b.py"];
        let dir = staged(&config, &names.map(|name| (name, ugly)));
        let (passed, text) = run_hook(dir.path());
        assert!(passed, "{shared}: {text}");
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read("vendor/a.py"), ugly, "{shared}: {text}");
        assert_eq!(read("docs/a.py"), ugly, "{shared}: {text}");
        assert_eq!(read("b.py"), "x = 1\n", "{shared}: {text}");
    }
}

#[test]
fn a_pyw_file_is_still_checked_by_a_python_hook() {
    let dir = staged(&remote("id: flake8"), &[("a.pyw", "import os\n")]);
    let (passed, text) = run_hook(dir.path());
    assert!(!passed && text.contains("F401"), "{text}");
}

#[test]
fn a_prettier_hook_formats_the_less_common_files_of_prettier() {
    let json = "{\"a\":1,   \"b\":2}\n";
    let css = "a  { b : c }\n";
    let files = [
        (".babelrc", json),
        (".prettierrc", json),
        ("web/a.webmanifest", json),
        ("a.importmap", json),
        ("a.code-snippets", json),
        ("a.pcss", css),
        ("a.postcss", css),
        ("a.es6", "let  a=1\n"),
        ("a.graphqls", "type   A { a : Int }\n"),
    ];
    let dir = staged(&remote("id: prettier"), &files);
    let (passed, text) = run_hook(dir.path());
    assert!(passed, "{text}");
    for (name, before) in files {
        let after = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_ne!(after, before, "{name}: {text}");
    }
}

#[test]
fn a_biome_ci_hook_reports_and_does_not_write() {
    let ugly = "export const  a = 1\n";
    let dir = staged(&remote("id: biome-ci"), &[("a.js", ugly)]);
    let (passed, text) = run_hook(dir.path());
    assert!(!passed, "{text}");
    let after = std::fs::read_to_string(dir.path().join("a.js")).unwrap();
    assert_eq!(after, ugly, "{text}");
}

#[test]
fn a_hook_id_that_is_used_twice_runs_through_pre_commit_once() {
    let (commands, text) = migrated(
        "repos:\n  - repo: https://example.com/hooks\n    rev: v1\n    hooks:\n      - {id: ruff, args: [--config, a.toml]}\n      - {id: ruff, args: [--config, b.toml]}\n",
    );
    assert_eq!(commands.len(), 1, "{text}");
}

fn run_of(config: &str, hook: &str) -> Vec<String> {
    commands_of(config, hook)
        .iter()
        .map(|command| command["run"].as_str().unwrap().to_owned())
        .collect()
}

fn commands_of(config: &str, hook: &str) -> Vec<toml::Table> {
    let dir = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    std::fs::write(dir.path().join(".pre-commit-config.yaml"), config).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["hooks", "migrate", "--dry-run"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let table: toml::Table = text.parse().unwrap();
    table["hooks"][hook]["commands"]
        .as_array()
        .unwrap_or_else(|| panic!("{text}"))
        .iter()
        .map(|command| command.as_table().unwrap().clone())
        .collect()
}

#[test]
fn a_hook_of_a_stage_without_files_is_given_what_pre_commit_needs_there() {
    for (stage, run) in [
        (
            "commit-msg",
            "pre-commit run x --hook-stage commit-msg --commit-msg-filename {1}",
        ),
        (
            "prepare-commit-msg",
            "pre-commit run x --hook-stage prepare-commit-msg --commit-msg-filename {1} --prepare-commit-message-source={2} --commit-object-name={3}",
        ),
        (
            "post-checkout",
            "pre-commit run x --hook-stage post-checkout --from-ref {1} --to-ref {2} --checkout-type {3}",
        ),
        (
            "post-merge",
            "pre-commit run x --hook-stage post-merge --is-squash-merge {1}",
        ),
        ("post-commit", "pre-commit run x --hook-stage post-commit"),
        (
            "push",
            "pre-commit run x --hook-stage pre-push --files {files}",
        ),
    ] {
        let config = remote(&format!("{{ id: x, stages: [{stage}] }}"));
        let hook = if stage == "push" { "pre-push" } else { stage };
        assert_eq!(run_of(&config, hook), [run], "{stage}");
    }
}

#[test]
fn a_local_commit_msg_hook_is_given_the_message_file() {
    let config = local("{ id: x, language: system, entry: check-message, stages: [commit-msg] }");
    assert_eq!(run_of(&config, "commit-msg"), ["check-message {1}"]);
}

#[test]
fn an_entry_or_a_plugin_of_a_known_hook_keeps_it_with_pre_commit() {
    for hook in [
        "{ id: black, entry: black --line-length 100 }",
        "{ id: flake8, additional_dependencies: [flake8-bugbear] }",
        "{ id: prettier, additional_dependencies: ['prettier@3.1.0', '@prettier/plugin-xml'] }",
    ] {
        let run = run_of(&remote(hook), "pre-commit");
        assert!(run[0].starts_with("pre-commit run "), "{hook}: {run:?}");
    }
    let own = remote("{ id: prettier, additional_dependencies: ['prettier@3.1.0'] }");
    assert_eq!(run_of(&own, "pre-commit"), ["rasp fmt {files}"]);
}

#[test]
fn a_commit_message_hook_with_a_script_of_its_own_still_runs_it() {
    let own = "{ id: commitlint, entry: ./my-lint.sh, language: script }";
    let run = run_of(&remote(own), "commit-msg");
    assert_eq!(
        run,
        ["pre-commit run commitlint --hook-stage commit-msg --commit-msg-filename {1}"]
    );
    let known = "{ id: commitlint, additional_dependencies: ['@commitlint/config-conventional'] }";
    let dir = staged(&remote(known), &[]);
    let config = std::fs::read_to_string(dir.path().join("rasp.toml")).unwrap();
    assert!(config.contains("conventional = true"), "{config}");
}

#[test]
fn a_known_commit_message_hook_without_stages_goes_to_commit_msg() {
    let config = remote("{ id: conventional-pre-commit, args: [feat, fix] }");
    assert_eq!(
        run_of(&config, "commit-msg"),
        [
            "pre-commit run conventional-pre-commit --hook-stage commit-msg --commit-msg-filename {1}"
        ]
    );
}

fn always_runs(command: &toml::Table) -> Option<bool> {
    command.get("always_run").and_then(toml::Value::as_bool)
}

#[test]
fn a_hook_that_always_runs_is_not_skipped_for_lack_of_files() {
    let in_commit = "pre-commit run x --hook-stage pre-commit";
    let in_push = "pre-commit run x --hook-stage pre-push";
    let push = "stages: [pre-push]";
    let entry = "language: system, entry: check, types: [python]";
    let with_names = format!("{in_push} --files {{files}}");
    for (config, hook, run, always) in [
        (
            remote("{ id: x, always_run: true }"),
            "pre-commit",
            in_commit,
            None,
        ),
        (
            local(&format!("{{ id: x, {entry}, always_run: true }}")),
            "pre-commit",
            in_commit,
            None,
        ),
        (
            remote(&format!("{{ id: x, always_run: true, {push} }}")),
            "pre-push",
            &with_names,
            Some(true),
        ),
        (
            local(&format!("{{ id: x, {entry}, always_run: true, {push} }}")),
            "pre-push",
            &with_names,
            Some(true),
        ),
        (
            remote(&format!(
                "{{ id: x, always_run: true, pass_filenames: false, {push} }}"
            )),
            "pre-push",
            in_push,
            None,
        ),
        (
            local(&format!(
                "{{ id: x, {entry}, always_run: true, pass_filenames: false, {push} }}"
            )),
            "pre-push",
            "check",
            None,
        ),
        (
            local(
                "{ id: x, language: system, entry: check, stages: [commit-msg], always_run: true }",
            ),
            "commit-msg",
            "check {1}",
            None,
        ),
    ] {
        let commands = commands_of(&config, hook);
        assert_eq!(commands.len(), 1, "{config}");
        assert_eq!(commands[0]["run"].as_str(), Some(run), "{config}");
        assert_eq!(always_runs(&commands[0]), always, "{config}");
        assert!(globs(&commands[0]).is_empty(), "{config}");
    }
}

#[test]
fn a_hook_listed_twice_always_runs_when_one_of_the_two_does() {
    let config = remote(
        "{ id: gen, files: ^a/, stages: [pre-push] }\n      - { id: gen, always_run: true, stages: [pre-push] }",
    );
    let commands = commands_of(&config, "pre-push");
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert_eq!(always_runs(&commands[0]), Some(true), "{commands:?}");
}

#[test]
fn an_id_that_pre_commit_runs_is_not_run_a_second_time_by_hand() {
    let config = local(
        "{ id: lint, name: a, language: system, entry: first }\n      - { id: lint, name: b, language: fail, entry: nope }",
    );
    assert_eq!(
        run_of(&config, "pre-commit"),
        ["pre-commit run lint --hook-stage pre-commit --files {files}"]
    );
}

#[test]
fn a_hook_id_with_a_space_stays_one_word() {
    let config = local("{ id: check version, language: python, entry: x }");
    assert_eq!(
        run_of(&config, "pre-commit"),
        ["pre-commit run 'check version' --hook-stage pre-commit --files {files}"]
    );
}

#[test]
fn a_lefthook_command_with_the_name_of_a_delegated_hook_stays() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .unwrap();
    assert!(git.success());
    std::fs::write(
        root.join("lefthook.yml"),
        "pre-commit:\n  commands:\n    mypy:\n      run: mypy --strict src\n",
    )
    .unwrap();
    std::fs::write(root.join(".pre-commit-config.yaml"), remote("id: mypy")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["hooks", "migrate", "--dry-run"])
        .current_dir(root)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("run = \"mypy --strict src\""), "{text}");
    assert!(text.contains("pre-commit run mypy "), "{text}");
}

fn in_repo(dir: &Path, program: &str, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("RASP_SKIP_HOOKS")
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap()
}

fn staged(config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for args in [&["init", "-q"][..], &["config", "core.autocrlf", "false"]] {
        assert!(in_repo(root, "git", args).status.success());
    }
    std::fs::write(root.join(".pre-commit-config.yaml"), config).unwrap();
    let rasp = env!("CARGO_BIN_EXE_rasp");
    let migrated = in_repo(root, rasp, &["hooks", "migrate"]);
    assert!(migrated.status.success(), "{migrated:?}");
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = if name.starts_with("plain") {
                0o644
            } else {
                0o755
            };
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        assert!(in_repo(root, "git", &["add", name]).status.success());
    }
    dir
}

fn run_hook(root: &Path) -> (bool, String) {
    let out = in_repo(
        root,
        env!("CARGO_BIN_EXE_rasp"),
        &["hooks", "run", "pre-commit"],
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

const DOCKERFILE: &str = "from   debian\nRUN cd /tmp\n";
const MAKEFILE: &str = "all :\n\techo   hi\n";
const SHELL: &str = "#!/bin/sh\nif [ $1 = a ]; then\n      echo   $1\nfi\n";
const OTHERS: [(&str, &str); 4] = [
    ("Dockerfile", DOCKERFILE),
    ("Makefile", MAKEFILE),
    ("deploy", SHELL),
    ("bin/run me", SHELL),
];

#[test]
fn a_python_formatter_hook_formats_python_scripts_and_no_other_file_without_an_extension() {
    let script = "#!/usr/bin/env python3\nx = {  'a':1 }\n";
    let done = "#!/usr/bin/env python3\nx = {\"a\": 1}\n";
    for id in ["black", "ruff-format"] {
        let mut files = OTHERS.to_vec();
        files.extend([("tool", script), ("bin/my tool", script)]);
        let dir = staged(&remote(&format!("id: {id}")), &files);
        let (passed, text) = run_hook(dir.path());
        assert!(passed, "{id}: {text}");
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        for (name, before) in OTHERS {
            assert_eq!(read(name), before, "{id}: {name}: {text}");
        }
        for name in ["tool", "bin/my tool"] {
            assert_eq!(read(name), done, "{id}: {name}: {text}");
        }
    }
}

#[test]
fn a_python_lint_hook_fails_on_python_scripts_and_on_no_other_file_without_an_extension() {
    for id in ["flake8", "ruff"] {
        let config = remote(&format!("id: {id}"));
        let dir = staged(&config, &OTHERS);
        let (passed, text) = run_hook(dir.path());
        assert!(passed, "{id}: {text}");
        assert!(text.contains("no matching files"), "{id}: {text}");

        let mut files = OTHERS.to_vec();
        files.push(("tool", "#!/usr/bin/python3.12\nimport os\n"));
        let dir = staged(&config, &files);
        let (passed, text) = run_hook(dir.path());
        assert!(!passed, "{id}: {text}");
        assert!(text.contains("F401"), "{id}: {text}");
        for name in ["Dockerfile", "Makefile", "deploy", "run me"] {
            assert!(!text.contains(name), "{id}: {name}: {text}");
        }
    }
}

#[test]
fn a_hook_is_given_the_scripts_that_its_type_names() {
    let files = [
        ("Dockerfile", DOCKERFILE),
        ("Makefile", MAKEFILE),
        ("app.py", "x = 1\n"),
        ("empty", ""),
        ("env-s", "#!/usr/bin/env -S python3 -u\n"),
        ("env3", "#!/usr/bin/env python3\n"),
        ("crlf", "#!/usr/bin/env python\r\nx = 1\r\n"),
        ("no-newline", "#! /opt/bin/python3.12"),
        ("threads", "#!/usr/bin/env python3.13t\n"),
        ("node", "#!/usr/bin/env node\n"),
        ("sh", SHELL),
        ("bash", "#!/bin/bash\n"),
        ("late", "\n#!/usr/bin/python3\n"),
        ("pythonic", "#!/usr/bin/pythonic\n"),
        ("tool.txt", "#!/usr/bin/python3\n"),
    ];
    for (kind, expected) in [
        ("python", "app.py crlf env-s env3 no-newline threads"),
        ("javascript", "node"),
        ("shell", "bash sh"),
        ("bash", "bash"),
    ] {
        let config = local(&format!(
            "{{id: x, entry: echo given, language: system, types: [{kind}]}}"
        ));
        let dir = staged(&config, &files);
        let (passed, text) = run_hook(dir.path());
        assert!(passed, "{kind}: {text}");
        assert!(
            text.lines().any(|line| line == format!("given {expected}")),
            "{kind}: {text}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_script_that_is_not_executable_or_is_a_link_is_not_passed() {
    let config = local("{id: x, entry: echo given, language: system, types: [python]}");
    let script = "#!/usr/bin/env python3\n";
    let dir = staged(&config, &[("plain", script), ("tool", script)]);
    std::os::unix::fs::symlink("tool", dir.path().join("link")).unwrap();
    assert!(
        in_repo(dir.path(), "git", &["add", "link"])
            .status
            .success()
    );
    let (passed, text) = run_hook(dir.path());
    assert!(passed, "{text}");
    assert!(text.lines().any(|line| line == "given tool"), "{text}");
}

#[test]
fn a_biome_hook_formats_what_biome_handles_and_nothing_else() {
    let mut files = OTHERS.to_vec();
    files.extend([
        ("a.ts", "let  a = 1\n"),
        ("a.yml", "a:   1\n"),
        ("a.py", "a  = 1\n"),
    ]);
    let dir = staged(&remote("id: biome-format"), &files);
    let (passed, text) = run_hook(dir.path());
    assert!(passed, "{text}");
    for (name, before) in files {
        let after = std::fs::read_to_string(dir.path().join(name)).unwrap();
        let handled = matches!(name, "a.ts" | "a.yml");
        assert_eq!(after != before, handled, "{name}: {text}");
    }
}

#[test]
fn a_staged_script_is_judged_by_what_is_staged() {
    let config = remote("id: flake8");
    let python = "#!/usr/bin/env python3\nimport os\n";
    for edit in ["deleted", "without its first line", "not executable"] {
        let dir = staged(&config, &[("bin/my tool", python)]);
        let path = dir.path().join("bin/my tool");
        match edit {
            "deleted" => std::fs::remove_file(path).unwrap(),
            "without its first line" => std::fs::write(path, "import os\n").unwrap(),
            _ => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    let plain = std::fs::Permissions::from_mode(0o644);
                    std::fs::set_permissions(path, plain).unwrap();
                }
            }
        }
        let (passed, text) = run_hook(dir.path());
        assert!(!passed && text.contains("F401"), "{edit}: {text}");
    }
    let dir = staged(&config, &[("deploy", SHELL)]);
    std::fs::write(dir.path().join("deploy"), python).unwrap();
    let (passed, text) = run_hook(dir.path());
    assert!(passed && text.contains("no matching files"), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("deploy")).unwrap(),
        python
    );
}

#[test]
fn the_shebang_key_takes_one_name_and_is_listed() {
    let dir = staged("repos: []\n", &[("tool", "#!/usr/bin/env python3\n")]);
    std::fs::write(
        dir.path().join("rasp.toml"),
        "[[hooks.pre-commit.commands]]\nrun = \"echo given {files}\"\nshebang = \"python\"\n",
    )
    .unwrap();
    let (passed, text) = run_hook(dir.path());
    assert!(passed, "{text}");
    assert!(text.lines().any(|line| line == "given tool"), "{text}");
    let rasp = env!("CARGO_BIN_EXE_rasp");
    let list = in_repo(dir.path(), rasp, &["hooks", "list"]);
    let list = String::from_utf8_lossy(&list.stdout);
    assert!(list.contains("[shebang python]"), "{list}");
    let json = in_repo(dir.path(), rasp, &["hooks", "list", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(json["hooks"][0]["commands"][0]["shebang"][0], "python");
}

#[test]
fn an_entry_that_a_shell_reads_the_same_way_is_migrated() {
    for (entry, run) in [
        ("cargo test --all", "cargo test --all {files}"),
        (
            "bash -c 'a && b \"$@\"' --",
            "bash -c 'a && b \"$@\"' -- {files}",
        ),
        ("tool --name \"a b\"", "tool --name \"a b\" {files}"),
    ] {
        let hook = format!(
            "id: t\n        name: t\n        language: system\n        entry: {}",
            serde_json::to_string(entry).unwrap()
        );
        let (commands, text) = migrated(&local(&hook));
        assert_eq!(commands[0]["run"].as_str(), Some(run), "{text}");
    }
}

#[test]
fn a_script_is_run_from_the_root_of_the_repository() {
    for (language, entry, run) in [
        ("script", "run.sh --a", "./run.sh --a {files}"),
        ("script", "tools/run.sh", "tools/run.sh {files}"),
        ("system", "run --a", "run --a {files}"),
    ] {
        let hook =
            format!("id: t\n        name: t\n        language: {language}\n        entry: {entry}");
        let (commands, text) = migrated(&local(&hook));
        assert_eq!(commands[0]["run"].as_str(), Some(run), "{text}");
    }
}

#[test]
fn prettier_with_a_plugin_stays_with_pre_commit() {
    for (dependencies, stays) in [
        ("[prettier@3]", false),
        ("[prettier@3, prettier-plugin-svelte]", true),
        ("['@prettier/plugin-xml@3']", true),
    ] {
        let hook = format!("id: prettier\n        additional_dependencies: {dependencies}");
        let (commands, text) = migrated(&remote(&hook));
        let run = commands[0]["run"].as_str().unwrap();
        assert_eq!(run.starts_with("pre-commit run"), stays, "{text}");
    }
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

fn in_a_repository() -> (tempfile::TempDir, impl Fn(&[&str]) -> Output) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let git = move |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {}", said(&output));
        output
    };
    drop(git(&["init", "-q"]));
    (dir, git)
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", dir.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

const LARGE: usize = 3 << 20;

#[test]
fn the_check_for_large_files_stops_images_and_archives_after_the_move_too() {
    let (commands, text) = migrated(&remote("id: check-added-large-files"));
    let run = "rasp check --deny-warnings --rule max-file-size {files}";
    assert_eq!(commands[0]["run"].as_str(), Some(run), "{text}");
    for (name, byte) in [
        ("a.png", 0),
        ("a.zip", 0),
        ("a.min.js", b' '),
        ("package-lock.json", b' '),
        ("a.scene", 0),
        ("a.txt", b' '),
    ] {
        let (dir, git) = in_a_repository();
        let config = remote("id: check-added-large-files");
        std::fs::write(dir.path().join(".pre-commit-config.yaml"), config).unwrap();
        let moved = rasp(dir.path(), &["hooks", "migrate"]);
        assert!(moved.status.success(), "{}", said(&moved));
        std::fs::write(dir.path().join(name), vec![byte; LARGE]).unwrap();
        drop(git(&["add", "."]));
        let output = rasp(dir.path(), &["hooks", "run", "pre-commit"]);
        let told = said(&output);
        assert_eq!(output.status.code(), Some(1), "{name}: {told}");
        assert!(told.contains(name), "{name}: {told}");
        assert!(told.contains("3145728 bytes, budget is 1048576"), "{told}");
        std::fs::write(dir.path().join(name), vec![byte; 9]).unwrap();
        drop(git(&["add", "."]));
        let output = rasp(dir.path(), &["hooks", "run", "pre-commit"]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", said(&output));
    }
}

#[test]
fn a_large_file_of_git_lfs_passes_the_check_for_large_files() {
    let (dir, _) = in_a_repository();
    let root = dir.path();
    std::fs::write(
        root.join(".gitattributes"),
        "*.png filter=lfs -text\nb.txt filter=lfs\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    for name in ["sub/a.png", "b.txt", "c.zip"] {
        std::fs::write(root.join(name), vec![0; LARGE]).unwrap();
    }
    let args = ["check", "--deny-warnings", "--rule", "max-file-size"];
    let output = rasp(root, &[&args[..], &["sub/a.png", "b.txt"]].concat());
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let output = rasp(root, &args);
    let told = said(&output);
    assert_eq!(output.status.code(), Some(1), "{told}");
    assert!(told.contains("c.zip") && !told.contains("a.png"), "{told}");
}

#[test]
fn only_a_check_that_names_the_rule_measures_binary_files() {
    let (dir, _) = in_a_repository();
    std::fs::write(dir.path().join("a.png"), vec![0; LARGE]).unwrap();
    let output = rasp(dir.path(), &["check", "--deny-warnings"]);
    let told = said(&output);
    assert_eq!(output.status.code(), Some(0), "{told}");
    assert!(told.contains("Skipped 1 file: 1 binary"), "{told}");
    let both = ["check", "--rule", "secrets", "--rule", "max-file-size"];
    let told = said(&rasp(dir.path(), &both));
    assert!(
        told.contains("max-file-size") && told.contains("a.png"),
        "{told}"
    );
    std::fs::write(dir.path().join("a.png"), [0; 9]).unwrap();
    let told = said(&rasp(dir.path(), &both));
    assert!(told.contains("Skipped 1 file: 1 binary"), "{told}");
}

#[test]
fn the_move_names_the_other_limit_for_large_files() {
    let (dir, _) = in_a_repository();
    let config = remote("id: check-added-large-files");
    std::fs::write(dir.path().join(".pre-commit-config.yaml"), config).unwrap();
    let args = ["hooks", "migrate", "--dry-run"];
    let told = said(&rasp(dir.path(), &args));
    assert!(
        told.contains("set `max-file-size = { max_bytes = 512000 }` under [rules]"),
        "{told}"
    );
    let own = "[rules]\nmax-file-size = { max_bytes = 512000 }\n";
    std::fs::write(dir.path().join("rasp.toml"), own).unwrap();
    let told = said(&rasp(dir.path(), &args));
    assert!(!told.contains("512000 }` under"), "{told}");
}
