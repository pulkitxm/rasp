use std::path::{Path, PathBuf};
use std::process::Command;

struct Project {
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Project {
    fn rasp(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let said = format!("{}{}", text(&output.stdout), text(&output.stderr));
        (output.status.code(), said)
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn with(files: &[(&str, &str)]) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    for (name, text) in files {
        write(&root.join(name), text);
    }
    git(&root, &["init", "-q"]);
    Project { root, _dir: dir }
}

fn git(root: &Path, args: &[&str]) {
    let git = Command::new("git").args(args).current_dir(root).status();
    assert!(git.unwrap().success());
}

fn migrated(files: &[(&str, &str)], args: &[&str]) -> (Project, String) {
    let project = with(files);
    let all: Vec<&str> = ["hooks", "migrate"].iter().chain(args).copied().collect();
    let (code, said) = project.rasp(&all);
    assert_eq!(code, Some(0), "{said}");
    (project, said)
}

#[test]
fn hooks_migrate_keeps_what_the_hooks_call() {
    let project = with(&[
        (".husky/pre-commit", "sh .husky/check.sh\n"),
        (".husky/check.sh", ". \"$(dirname \"$0\")/lib/common.sh\"\n"),
        (".husky/lib/common.sh", "true\n"),
        (".husky/lib/uncommon.sh", "true\n"),
        (".husky/notes.md", "none\n"),
        (".husky/_/husky.sh", "true\n"),
    ]);
    let (code, said) = project.rasp(&["hooks", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(0), "{said}");
    for kept in ["check.sh", "lib/common.sh"] {
        assert!(project.root.join(".husky").join(kept).is_file(), "{said}");
        assert!(said.contains(kept), "{said}");
    }
    for gone in ["pre-commit", "lib/uncommon.sh", "notes.md", "_"] {
        assert!(!project.root.join(".husky").join(gone).exists(), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn hooks_migrate_keeps_every_helper_while_one_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = with(&[
        (".husky/pre-commit", "sh .husky/check.sh\n"),
        (".husky/check.sh", "sh .husky/more.sh\n"),
        (".husky/more.sh", "true\n"),
    ]);
    let script = project.root.join(".husky/check.sh");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o000)).unwrap();
    let (_, said) = project.rasp(&["hooks", "migrate", "--remove-sources"]);
    assert!(project.root.join(".husky/more.sh").is_file(), "{said}");
    assert!(script.is_file(), "{said}");
}

#[test]
fn migrated_hooks_keep_their_meaning_and_name_what_they_lose() {
    let project = with(&[
        (
            "lefthook.yml",
            "remotes: []\npre-commit:\n  exclude_tags: [a]\n  commands:\n    lint:\n      run: \
             npx eslint --max-warnings 0 src && npm test\n      only: main\n      env:\n        A: 1\n    \
             show:\n      run: prettier src\n    pipe:\n      run: eslint src | tee log\n    \
             many:\n      run: |\n        npx eslint {staged_files}\n        npx prettier --check {staged_files}\n  \
             scripts:\n    a.sh:\n      stage_fixed: true\n",
        ),
        (
            ".husky/pre-push",
            "npx eslint --ext .js lib\nbiome migrate\n",
        ),
        (
            "package.json",
            "{ \"name\": \"a\", \"lint-staged\": { \"*.js\": \"prettier --write --tab-width 4\" } }\n",
        ),
    ]);
    let (code, said) = project.rasp(&["hooks", "migrate", "--dry-run"]);
    assert_eq!(code, Some(0), "{said}");
    for expected in [
        "\"rasp lint src && npm test\"",
        "\"prettier src\"",
        "rasp lint {staged_files}\nrasp fmt --check {staged_files}",
        "`stage_fixed` of lefthook pre-commit `a.sh` was dropped",
        "\"eslint src | tee log\"",
        "\"rasp lint lib\"",
        "\"biome migrate\"",
        "A = \"1\"",
        "`--max-warnings 0` of eslint was dropped",
        "`--ext .js` of eslint was dropped",
        "`only` of lefthook pre-commit `lint` was dropped",
        "`exclude_tags` of lefthook pre-commit was dropped",
        "`remotes` of the lefthook config was dropped",
    ] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
    let project = with(&[("lefthook.toml", "[pre-commit]\n")]);
    let (_, said) = project.rasp(&["hooks", "migrate", "--dry-run"]);
    assert!(said.contains("lefthook.toml was not imported"), "{said}");
}

#[test]
fn hooks_that_rasp_cannot_express_stay_as_they_are() {
    let project = with(&[
        (".husky/pre-commit", "cd web && npm test\n"),
        (
            ".husky/pre-push",
            "[ -n \"$CI\" ] && exit 0\nexport NODE_ENV=test\nnpm test\n",
        ),
        ("package.json", "{ \"name\": \"a\" }\n"),
    ]);
    let (code, said) = project.rasp(&["hooks", "migrate", "--dry-run"]);
    assert_eq!(code, Some(0), "{said}");
    for expected in [
        "\"cd web && npm test\"",
        "set -e\n[ -n \"$CI\" ] && exit 0\nexport NODE_ENV=test\nnpm test",
    ] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
}

#[test]
fn common_hooks_keep_what_they_do() {
    let husky = ".husky/pre-commit";
    for (name, text, expected) in [
        (
            husky,
            "git diff --name-only | awk '{print $0}'\n".to_owned(),
            vec!["awk '{print $0}'"],
        ),
        (
            husky,
            "# don't accept\ngrep -qE '^[A-Z]+-[0-9]{4}' \"${0}\"\n".to_owned(),
            vec!["[0-9]{''4}", "\".husky/pre-commit\""],
        ),
        (
            husky,
            "npx lint-staged --config tools/a.json\n".to_owned(),
            vec!["run = \"npx lint-staged --config tools/a.json\""],
        ),
        (
            husky,
            "git diff --cached --name-only | grep -q x && echo ruff\necho tests\n".to_owned(),
            vec!["set -e\ngit diff --cached --name-only | grep -q x && echo ruff\necho tests"],
        ),
        (
            husky,
            "grep -q x a.txt || exit 0\nnpm test\n".to_owned(),
            vec!["set -e\ngrep -q x a.txt || exit 0\nnpm test"],
        ),
        (
            husky,
            ". \"${0%/*}/common.sh\"\n".to_owned(),
            vec!["uses `$0`"],
        ),
        (
            ".huskyrc.yaml",
            "hooks:\n  pre-push: npm test\n".to_owned(),
            vec!["[[hooks.pre-push.commands]]\nrun = \"npm test\""],
        ),
        (
            "package.json",
            "{ \"commitlint\": { \"rules\": {} }, \"husky\": { \"hooks\": { \"commit-msg\": \"commitlint -E X\" } } }\n"
                .to_owned(),
            vec!["the rules of the `commitlint` key in package.json were not imported"],
        ),
        (
            husky,
            "npx eslint \"src/**/*.{js,ts}\"\nprettier --check \"**/*.md\"\n".to_owned(),
            vec!["npx eslint \"src/**/*.{js,ts}\"", "prettier --check \"**/*.md\""],
        ),
        (
            husky,
            "npm run lint; npm test\n".to_owned(),
            vec!["set -e\nnpm run lint; npm test"],
        ),
        (
            husky,
            "node \"$(dirname \"$0\")/check.js\" \"$1\"\n".to_owned(),
            vec!["$(dirname \".husky/pre-commit\")/check.js"],
        ),
        (
            husky,
            "grep -qE \"^[A-Z]{3}-[0-9]{1,4}: \" \"$1\"\ngrep -E 'a{2}' x\n".to_owned(),
            vec!["[A-Z]{\"\"3}-[0-9]{1,4}: ", "'a{''2}'"],
        ),
        (husky, "npm run eslint\n".to_owned(), vec!["\"npm run eslint\""]),
        (
            ".husky/pre-push",
            "npx commitlint --from origin/main --to HEAD\n".to_owned(),
            vec!["\"npx commitlint --from origin/main --to HEAD\""],
        ),
        (
            "package.json",
            "{ \"husky\": { \"hooks\": { \"pre-push\": \"npm test\", \"commit-msg\": \"commitlint -E HUSKY_GIT_PARAMS\" } } }\n"
                .to_owned(),
            vec!["[[hooks.pre-push.commands]]\nrun = \"npm test\"", "[hooks.commit-msg]\nconventional = true"],
        ),
        (
            "package.json",
            "{ \"lint-staged\": { \"*.ts?(x)\": \"stylelint --fix\", \"*.@(a|b)\": \"x\" } }\n".to_owned(),
            vec!["\"*.tsx\"", "\"*.ts\"", "\"*.a\"", "\"*.b\""],
        ),
        (
            "lefthook.yml",
            "pre-commit:\n  commands:\n    10_c:\n      run: c\n    2_b:\n      run: b\n      exclude: \"*.snap\"\n      \
             fail_text: no\n  scripts:\n    a.py: {}\n"
                .to_owned(),
            vec![
                "stage_fixed = false",
                "exclude = [\"*.snap\"]",
                "run = \"./.lefthook/pre-commit/a.py {0}\"",
                "is not executable; run `chmod +x",
                "`fail_text` of lefthook",
            ],
        ),
    ] {
        let (_, said) = migrated(&[(name, &text)], &["--dry-run"]);
        for part in expected {
            let plain = said.replace("\\\"", "\"").replace("\\n", "\n");
            if cfg!(windows) && part.contains("chmod") {
                continue;
            }
            assert!(said.contains(part) || plain.contains(part), "{part}: {said}");
        }
    }
}

#[test]
fn a_config_that_was_not_imported_stays() {
    let (project, said) = migrated(
        &[
            (".husky/pre-commit", "npx lint-staged\n"),
            ("lint-staged.config.mjs", "export default {};\n"),
            (
                "package.json",
                "{ \"scripts\": { \"prepare\": \"husky install && npm run build\" } }\n",
            ),
        ],
        &["--remove-sources"],
    );
    let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
    assert!(
        config.contains("run = \"npx lint-staged\""),
        "{config}{said}"
    );
    assert!(!said.contains("no lint-staged config"), "{said}");
    assert!(
        project.root.join("lint-staged.config.mjs").is_file(),
        "{said}"
    );
    let package = std::fs::read_to_string(project.root.join("package.json")).unwrap();
    assert!(
        package.contains("\"prepare\": \"npm run build\""),
        "{package}"
    );
}

#[test]
fn hooks_of_an_old_husky_stay_retired() {
    let package = "{ \"scripts\": { \"prepare\": \"husky && npm run build || true\" }, \"husky\": { \"hooks\": { \"pre-push\": \"npm run old\" } } }\n";
    let (project, said) = migrated(
        &[
            (".husky/pre-commit", "npm test\n"),
            ("package.json", package),
        ],
        &["--remove-sources"],
    );
    let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
    assert!(!config.contains("npm run old"), "{config}{said}");
    assert!(
        said.contains("are from husky 4 and were not imported"),
        "{said}"
    );
    let package = std::fs::read_to_string(project.root.join("package.json")).unwrap();
    assert!(package.contains("\"npm run build || true\""), "{package}");
}

#[test]
fn lint_staged_stays_when_rasp_would_do_something_else() {
    for (name, text) in [
        (
            "a/package.json",
            "{ \"lint-staged\": { \"*.css\": \"x\" } }\n",
        ),
        ("a/.lintstagedrc.json", "{ \"*.css\": \"x\" }\n"),
        (
            "package.json",
            "{ \"lint-staged\": { \"src/*.js\": \"x\" } }\n",
        ),
        (
            "package.json",
            "{ \"lint-staged\": { \"!*.css\": \"x\" } }\n",
        ),
    ] {
        let root = "{ \"lint-staged\": { \"*.js\": \"y\", \"src/**/*.js\": \"z\" } }\n";
        let (_, said) = migrated(
            &[
                (".husky/pre-commit", "npx lint-staged\n"),
                ("package.json", root),
                (name, text),
            ],
            &["--dry-run"],
        );
        assert!(said.contains("run = \"npx lint-staged\""), "{text}: {said}");
        assert!(
            said.contains("so the hook still runs lint-staged"),
            "{text}: {said}"
        );
    }
}

#[test]
fn a_script_that_brings_husky_back_is_told() {
    for script in [
        "is-ci || husky install",
        "npx husky install",
        "cd .. && husky install web/.husky",
    ] {
        let package = format!("{{ \"scripts\": {{ \"prepare\": \"{script}\" }} }}\n");
        let (project, said) = migrated(
            &[
                (".husky/pre-commit", "npm test\n"),
                ("package.json", &package),
            ],
            &["--remove-sources"],
        );
        assert!(
            said.contains("the `prepare` script in package.json still runs husky"),
            "{script}: {said}"
        );
        let now = std::fs::read_to_string(project.root.join("package.json")).unwrap();
        assert!(now.contains(script), "{now}");
    }
}

#[cfg(unix)]
#[test]
fn a_config_behind_a_broken_link_is_named() {
    for name in ["lefthook.yml", ".lintstagedrc.json", ".husky/pre-commit"] {
        let project = with(&[(".husky/.gitignore", "_\n")]);
        std::os::unix::fs::symlink("nowhere", project.root.join(name)).unwrap();
        let (code, said) = project.rasp(&["hooks", "migrate", "--dry-run"]);
        assert_eq!(code, Some(2), "{said}");
        let named = format!("{name}: it is a broken link");
        assert!(said.contains(&named), "{said}");
    }
}

#[test]
fn a_script_that_brings_lefthook_back_is_told() {
    let package = "{ \"scripts\": { \"prepare\": \"lefthook install\" } }\n";
    let hooks = "pre-commit:\n  commands:\n    t:\n      run: npm test\n";
    let files = [("lefthook.yml", hooks), ("package.json", package)];
    let (_project, said) = migrated(&files, &["--remove-sources"]);
    let wanted = "the `prepare` script in package.json still runs lefthook";
    assert!(said.contains(wanted), "{said}");
}

#[test]
fn a_lefthook_config_with_only_comments_stops_no_other_import() {
    let files = [
        ("lefthook.yml", "# pre-commit:\n#   parallel: true\n"),
        (".husky/pre-commit", "npm test\n"),
    ];
    let (project, said) = migrated(&files, &[]);
    assert!(
        said.contains("lefthook.yml was not imported; it sets nothing"),
        "{said}"
    );
    let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
    assert!(config.contains("npm test"), "{config}");
}

#[test]
fn a_lefthook_script_that_goes_on_over_lines_stays_as_it_is() {
    for script in [
        "npx foo \\\n  eslint src\n",
        "echo \"one\n  eslint src\n  two\"\n",
        "node -e '\n  eslint src\n  '\n",
    ] {
        let body = script.replace('\n', "\n        ");
        let hooks = format!("pre-commit:\n  commands:\n    t:\n      run: |\n        {body}\n");
        let (project, said) = migrated(&[("lefthook.yml", &hooks)], &[]);
        let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
        assert!(config.contains("eslint src"), "{config}{said}");
        assert!(!config.contains("rasp lint"), "{config}{said}");
    }
    let hooks =
        "pre-commit:\n  commands:\n    t:\n      run: |\n        npx foo\n        eslint src\n";
    let (project, said) = migrated(&[("lefthook.yml", hooks)], &[]);
    let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
    assert!(config.contains("rasp lint src"), "{config}{said}");
}

#[test]
fn a_lefthook_config_with_a_part_that_was_not_imported_stays() {
    let job = "pre-commit:\n  jobs:\n    - run: npm test\n";
    for (more, count) in [
        (
            "    - group:\n        jobs:\n          - run: ./check-prices.sh\n",
            "1 setting",
        ),
        ("      tags: [slow]\n      only: merge\n", "2 settings"),
        ("      files: git ls-files\n", "1 setting"),
        ("      fail_text: Ask Mia\n", "1 setting"),
        ("      skip:\n        - ref: main\n", "1 setting"),
        ("extends: [shared.yml]\n", "1 setting"),
    ] {
        let hooks = format!("{job}{more}");
        let (project, said) = migrated(&[("lefthook.yml", &hooks)], &["--remove-sources"]);
        let kept = format!("kept lefthook.yml: {count} not imported");
        assert!(said.contains(&kept), "{more}: {said}");
        assert!(!said.contains("removed lefthook.yml"), "{more}: {said}");
        let now = std::fs::read_to_string(project.root.join("lefthook.yml"));
        assert_eq!(now.unwrap_or_default(), hooks, "{said}");
        let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
        assert!(config.contains("npm test"), "{config}");
    }
    let hooks = "commit-msg:\n  jobs:\n    - run: npx commitlint --edit {1}\n      skip: merge\n      env: { MODE: strict }\n";
    let (project, said) = migrated(&[("lefthook.yml", hooks)], &["--remove-sources"]);
    let kept = "kept lefthook.yml: 2 settings not imported";
    assert!(said.contains(kept), "{said}");
    assert!(project.root.join("lefthook.yml").exists(), "{said}");
    let env = format!("{job}      env:\n        SHOP: null\n");
    let (project, said) = migrated(&[("lefthook.yml", &env)], &["--remove-sources"]);
    assert!(said.contains("kept lefthook.yml: 1 setting not"), "{said}");
    assert!(project.root.join("lefthook.yml").exists(), "{said}");
    let (project, said) = migrated(&[("lefthook.yml", job)], &["--remove-sources"]);
    assert!(said.contains("removed lefthook.yml"), "{said}");
    assert!(!project.root.join("lefthook.yml").exists(), "{said}");
}

#[test]
fn a_pre_commit_config_with_a_hook_for_a_stage_that_was_not_imported_stays() {
    let repos = |stage: &str| {
        format!(
            "repos:\n  - repo: local\n    hooks:\n      - id: test\n        name: test\n        entry: npm test\n        language: system\n        pass_filenames: false\n      - id: prices\n        name: prices\n        entry: ./check-prices.sh\n        language: system\n        pass_filenames: false\n        stages: [{stage}]\n"
        )
    };
    let file = ".pre-commit-config.yaml";
    for (stage, is_kept) in [("manual", true), ("pre-push", false)] {
        let hooks = repos(stage);
        let (project, said) = migrated(&[(file, &hooks)], &["--remove-sources"]);
        let kept = said.contains("kept .pre-commit-config.yaml: 1 setting not imported");
        assert_eq!(kept, is_kept, "{stage}: {said}");
        assert_eq!(project.root.join(file).exists(), is_kept, "{stage}: {said}");
    }
}

#[test]
fn a_pre_commit_config_with_a_key_that_was_not_imported_stays() {
    for (key, is_kept) in [
        ("verbose: true", true),
        ("log_file: prices.log", true),
        ("verbose: false", false),
        ("require_serial: true", false),
    ] {
        let file = ".pre-commit-config.yaml";
        let config = format!(
            "repos:\n  - repo: local\n    hooks:\n      - id: prices\n        name: prices\n        entry: ./prices.sh\n        language: system\n        {key}\n"
        );
        let (project, said) = migrated(&[(file, &config)], &["--remove-sources"]);
        let kept = format!("kept {file}: 1 setting not imported");
        assert_eq!(said.contains(&kept), is_kept, "{key}: {said}");
        assert_eq!(project.root.join(file).exists(), is_kept, "{key}: {said}");
    }
}

#[test]
fn hooks_with_an_option_that_was_not_imported_stay() {
    for (file, name, text) in [
        (
            "lefthook.yml",
            "lefthook.yml",
            "pre-commit:\n  commands:\n    fmt:\n      run: black --line-length 100 {staged_files}\n",
        ),
        (".husky/pre-commit", ".husky", "black --line-length 100 .\n"),
        (
            ".simple-git-hooks.json",
            ".simple-git-hooks.json",
            "{\"pre-commit\": \"black --line-length 100 .\"}\n",
        ),
        (
            ".lintstagedrc.json",
            "the lint-staged tasks in .lintstagedrc.json",
            "{\"*.py\": \"black --line-length 100\"}\n",
        ),
        (
            "package.json",
            "`husky` in package.json",
            "{\"husky\": {\"hooks\": {\"pre-commit\": \"black --line-length 100 .\"}}}\n",
        ),
    ] {
        let (project, said) = migrated(&[(file, text)], &["--remove-sources"]);
        let kept = format!("kept {name}: 1 setting not imported");
        assert!(said.contains(&kept), "{file}: {said}");
        let now = std::fs::read_to_string(project.root.join(file));
        assert_eq!(now.unwrap_or_default(), text, "{file}: {said}");
        let less = text.replace(" --line-length 100", "");
        let (project, said) = migrated(&[(file, &less)], &["--remove-sources"]);
        assert!(!said.contains("kept "), "{file}: {said}");
        let now = std::fs::read_to_string(project.root.join(file));
        assert_ne!(now.unwrap_or_default(), less, "{file}: {said}");
    }
}

#[test]
fn a_pre_commit_hook_of_a_stage_without_a_hook_keeps_the_config() {
    let config = |stages: &str| {
        format!(
            "repos:\n  - repo: local\n    hooks:\n      - {{ id: shop, name: shop, entry: ./check.sh, language: system, pass_filenames: false, stages: [{stages}] }}\n"
        )
    };
    for (stages, is_kept, outcome) in [
        (
            "manual",
            true,
            "nothing to migrate: .pre-commit-config.yaml",
        ),
        (
            "pre-commit, manual",
            true,
            "kept .pre-commit-config.yaml: 1 setting not imported",
        ),
        ("pre-commit", false, "removed .pre-commit-config.yaml"),
    ] {
        let (project, said) = migrated(
            &[(".pre-commit-config.yaml", &config(stages))],
            &["--remove-sources"],
        );
        let is_there = project.root.join(".pre-commit-config.yaml").exists();
        assert_eq!(is_there, is_kept, "{stages}: {said}");
        assert!(said.contains(outcome), "{stages}: {said}");
    }
}

#[test]
fn hooks_with_an_entry_that_was_not_imported_stay() {
    for (file, text) in [
        (
            "package.json",
            "{\"simple-git-hooks\": {\"pre-commit\": \"npm test\", \"pre-comit\": \"npm run secrets\"}}\n",
        ),
        (
            ".simple-git-hooks.json",
            "{\"pre-commit\": \"npm test\", \"pre-push\": [\"npm run secrets\"]}\n",
        ),
        (
            "package.json",
            "{\"husky\": {\"hooks\": {\"pre-commit\": \"npm test\", \"pre-comit\": \"npm run secrets\"}}}\n",
        ),
        (
            "lefthook.yml",
            "pre-commit:\n  follow: true\n  commands:\n    test:\n      run: npm test\n",
        ),
    ] {
        let (project, said) = migrated(&[(file, text)], &["--remove-sources"]);
        assert!(said.contains(": 1 setting not imported"), "{text}: {said}");
        let now = std::fs::read_to_string(project.root.join(file));
        assert_eq!(now.unwrap_or_default(), text, "{said}");
    }
}

#[test]
fn a_setting_of_pre_commit_that_is_dropped_is_named() {
    let file = ".pre-commit-config.yaml";
    let hooks = |top: &str, own: &str| {
        format!(
            "{top}repos:\n  - repo: local\n    hooks:\n      - {{ id: shop, name: shop, entry: ./check.sh, language: system{own} }}\n"
        )
    };
    for (top, own, said_then, is_kept) in [
        ("", ", log_file: shop.log", "`log_file: shop.log`", true),
        ("ci: { autofix_prs: false }\n", "", "`ci`", true),
        ("colour: red\n", "", "`colour`", true),
        (
            "fail_fast: false\n",
            ", fail_fast: true",
            "`fail_fast`",
            true,
        ),
        (
            "default_language_version: { python: python3.12 }\n",
            "",
            "`default_language_version`",
            false,
        ),
        (
            "default_install_hook_types: [pre-commit]\n",
            "",
            "`default_install_hook_types`",
            false,
        ),
        ("fail_fast: true\n", "", "", false),
        ("", ", verbose: true", "`verbose`", true),
        ("", ", verbose: false, require_serial: true", "", false),
    ] {
        let text = hooks(top, own);
        let (project, said) = migrated(&[(file, &text)], &["--remove-sources"]);
        assert!(said.contains(said_then), "{text}{said}");
        assert!(said.matches(said_then).count() == 1 || said_then.is_empty());
        assert_eq!(
            said.contains("dropped"),
            !said_then.is_empty() && said_then != "`ci`"
        );
        let kept = said.contains("kept .pre-commit-config.yaml: 1 setting not imported");
        assert_eq!(kept, is_kept, "{text}{said}");
        assert_eq!(project.root.join(file).exists(), is_kept, "{text}{said}");
    }
}

#[test]
fn a_pre_commit_config_that_goes_on_after_a_failure_still_does() {
    let hooks = "fail_fast: false\nrepos:\n  - repo: local\n    hooks:\n      - { id: shop, name: shop, entry: ./check.sh, language: system }\n";
    let file = ".pre-commit-config.yaml";
    let (project, said) = migrated(&[(file, hooks)], &["--remove-sources"]);
    let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
    assert!(config.contains("fail_fast = false"), "{config}{said}");
    assert!(!project.root.join(file).exists(), "{said}");
    let (project, said) = migrated(
        &[(file, hooks), (".husky/pre-commit", "npm test\n")],
        &["--remove-sources"],
    );
    let dropped = "`fail_fast: false` of .pre-commit-config.yaml was dropped for pre-commit";
    assert!(said.contains(dropped), "{said}");
    assert!(project.root.join(file).exists(), "{said}");
}

#[test]
fn keys_that_are_merged_into_a_hook_of_pre_commit_or_lefthook_count() {
    let pre_commit = "x-common: &common\n  files: ^src/\n  exclude: ^src/gen/\nrepos:\n  - repo: local\n    hooks:\n      - id: one\n        name: one\n        entry: echo one\n        language: system\n        <<: *common\n";
    let lefthook = "pre-commit:\n  commands:\n    one: &one\n      glob: '*.js'\n      run: echo one\n    two:\n      <<: *one\n      run: echo two\n";
    for (file, text, filters) in [
        (
            ".pre-commit-config.yaml",
            pre_commit,
            ["regex = \"^src/\"", "exclude_regex = \"^src/gen/\""],
        ),
        (
            "lefthook.yml",
            lefthook,
            [
                "glob = [\"*.js\"]\n\n",
                "run = \"echo two\"\nglob = [\"*.js\"]",
            ],
        ),
    ] {
        let (project, said) = migrated(&[(file, text)], &["--remove-sources"]);
        let now = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
        for filter in filters {
            assert!(now.contains(filter), "{filter}: {now}\n{said}");
        }
        assert!(!project.root.join(file).exists(), "{said}");
    }
}
