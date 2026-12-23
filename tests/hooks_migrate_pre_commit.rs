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
fn python_hooks_keep_to_python_files_and_scripts() {
    let python = r"(\.(py|pyi)|(^|/)\.?[^./]+)$";
    let notebooks = r"(\.(py|pyi|ipynb)|(^|/)\.?[^./]+)$";
    for (hook, run, expected) in [
        ("black", "rasp fmt {files}", python),
        ("isort", "rasp lint --fix --select I {files}", python),
        ("flake8", "rasp lint {files}", python),
        ("ruff-check", "rasp lint {files}", notebooks),
        ("ruff-format", "rasp fmt {files}", notebooks),
    ] {
        let (commands, text) = migrated(&remote(&format!("id: {hook}")));
        assert_eq!(commands[0]["run"].as_str(), Some(run), "{text}");
        assert_eq!(commands[0]["regex"].as_str(), Some(expected), "{text}");
    }
    let (commands, _) = migrated(&remote("{id: ruff-format, types_or: [python]}"));
    assert_eq!(commands[0]["regex"].as_str(), Some(python));
    let (commands, text) = migrated(&remote("{id: black, files: ^src/}"));
    assert_eq!(commands[0]["regex"].as_str(), Some("^src/"), "{text}");
    assert!(globs(&commands[0]).is_empty(), "{text}");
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

fn run_of(config: &str, hook: &str) -> Vec<String> {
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
        .map(|command| command["run"].as_str().unwrap().to_owned())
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
fn a_known_commit_message_hook_without_stages_goes_to_commit_msg() {
    let config = remote("{ id: conventional-pre-commit, args: [feat, fix] }");
    assert_eq!(
        run_of(&config, "commit-msg"),
        [
            "pre-commit run conventional-pre-commit --hook-stage commit-msg --commit-msg-filename {1}"
        ]
    );
}

#[test]
fn a_hook_that_always_runs_is_not_skipped_for_lack_of_files() {
    let remote_hook = remote("{ id: no-commit-to-branch, always_run: true }");
    assert_eq!(
        run_of(&remote_hook, "pre-commit"),
        ["pre-commit run no-commit-to-branch --hook-stage pre-commit"]
    );
    let message = local(
        "{ id: x, language: system, entry: check-message, stages: [commit-msg], always_run: true }",
    );
    assert_eq!(run_of(&message, "commit-msg"), ["check-message {1}"]);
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

#[test]
fn a_script_with_no_extension_reaches_a_python_hook() {
    let (commands, text) = migrated(&remote("id: ruff"));
    let regex = regex::Regex::new(commands[0]["regex"].as_str().unwrap()).unwrap();
    for file in ["tool", "bin/tool", "src/app.py", "a b/note.ipynb"] {
        assert!(regex.is_match(file), "{file}: {text}");
    }
    for file in ["README.md", "src/app.js", "bin.d/a.toml"] {
        assert!(!regex.is_match(file), "{file}: {text}");
    }
    let dir = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    std::fs::write(
        dir.path().join(".pre-commit-config.yaml"),
        local("{id: check, entry: check, language: system, types: [python]}"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["hooks", "migrate", "--dry-run"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let notes = String::from_utf8_lossy(&output.stderr);
    assert!(
        notes.contains("a script with no extension is not passed"),
        "{notes}"
    );
}
