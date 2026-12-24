use std::process::Command;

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
    command.get("glob").map_or_else(Vec::new, |globs| {
        globs
            .as_array()
            .unwrap()
            .iter()
            .map(|glob| glob.as_str().unwrap())
            .collect()
    })
}

#[test]
fn python_hooks_keep_to_python_files() {
    for (hook, run, expected) in [
        ("black", "rasp fmt {files}", vec!["*.py", "*.pyi"]),
        (
            "isort",
            "rasp lint --fix --select I {files}",
            vec!["*.py", "*.pyi"],
        ),
        ("flake8", "rasp lint {files}", vec!["*.py", "*.pyi"]),
        (
            "ruff-check",
            "rasp lint {files}",
            vec!["*.py", "*.pyi", "*.ipynb"],
        ),
        (
            "ruff-format",
            "rasp fmt {files}",
            vec!["*.py", "*.pyi", "*.ipynb"],
        ),
    ] {
        let (commands, text) = migrated(&remote(&format!("id: {hook}")));
        assert_eq!(commands[0]["run"].as_str(), Some(run), "{text}");
        assert_eq!(globs(&commands[0]), expected, "{text}");
    }
    let (commands, _) = migrated(&remote("{id: ruff-format, types_or: [python]}"));
    assert_eq!(globs(&commands[0]), ["*.py", "*.pyi"]);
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
        (
            "flake8",
            remote("{id: flake8, additional_dependencies: [flake8-bugbear]}"),
        ),
        ("black", remote("{id: black, entry: black --check}")),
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
fn a_hook_id_that_is_used_twice_runs_through_pre_commit_once() {
    let (commands, text) = migrated(
        "repos:\n  - repo: https://example.com/hooks\n    rev: v1\n    hooks:\n      - {id: ruff, args: [--config, a.toml]}\n      - {id: ruff, args: [--config, b.toml]}\n",
    );
    assert_eq!(commands.len(), 1, "{text}");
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
