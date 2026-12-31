use std::path::Path;
use std::process::Command;

use regex::Regex;

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

#[derive(Clone, Copy)]
struct Step {
    command: &'static str,
    code: i32,
    says: &'static str,
}

const fn step(command: &'static str, code: i32, says: &'static str) -> Step {
    Step {
        command,
        code,
        says,
    }
}

fn skill(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("plugin/skills/{name}/SKILL.md"));
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn blocks(skill: &str, lang: &str) -> Vec<String> {
    let block = Regex::new(&format!(r"(?s)```{lang}\n(.*?)```")).unwrap();
    block
        .captures_iter(skill)
        .map(|found| found[1].to_owned())
        .collect()
}

fn words(command: &str) -> Vec<String> {
    let word = Regex::new(r#""([^"]*)"|[^ "]+"#).unwrap();
    word.captures_iter(command)
        .map(|found| found.get(1).unwrap_or_else(|| found.get(0).unwrap()))
        .map(|word| word.as_str().to_owned())
        .collect()
}

fn commands(skill: &str) -> Vec<String> {
    let inline = Regex::new("`(rasp [a-z-]+ [^`]+)`").unwrap();
    let mut commands: Vec<String> = blocks(skill, "sh")
        .iter()
        .flat_map(|block| block.lines())
        .map(str::to_owned)
        .chain(inline.captures_iter(skill).map(|found| found[1].to_owned()))
        .map(|command| command.split(" > ").next().unwrap().to_owned())
        .filter(|command| command.starts_with("rasp ") && !command.contains("{staged_files}"))
        .collect();
    commands.sort();
    commands.dedup();
    commands
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=dev", "-c", "user.email=dev@example.com"])
        .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for (file, text) in files {
        write(dir.path(), file, text);
    }
    git(dir.path(), &["add", "-A"]);
    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "start"],
    );
    git(
        dir.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    dir
}

fn run(root: &Path, steps: &[Step]) {
    for Step {
        command,
        code,
        says,
    } in steps
    {
        let output = Command::new(RASP)
            .args(words(command).iter().skip(1))
            .current_dir(root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("DATABASE_URL")
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(*code), "`{command}`: {said}");
        assert!(
            said.contains(says),
            "`{command}` did not say {says:?}: {said}"
        );
    }
}

fn assert_covered(name: &str, steps: &[Step]) {
    assert_covered_but(name, steps, &[]);
}

fn assert_covered_but(name: &str, steps: &[Step], need_the_network: &[&str]) {
    let commands = commands(&skill(name));
    for command in &commands {
        assert!(
            steps.iter().any(|step| step.command == command)
                || need_the_network.contains(&command.as_str()),
            "no test runs `{command}` from the {name} skill"
        );
    }
    for command in need_the_network {
        assert!(commands.iter().any(|known| known == command), "{command}");
    }
}

#[test]
fn every_skill_is_short_and_named_after_its_folder() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin/skills");
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert!(names.len() >= 15, "{names:?}");
    for name in names {
        let text = skill(&name);
        assert!(
            text.starts_with(&format!("---\nname: {name}\ndescription: ")),
            "{name} front matter"
        );
        assert!(text.split_whitespace().count() < 450, "{name} is too long");
    }
}

#[test]
fn commands_in_the_rasp_skill_find_and_fix_what_changed() {
    let steps = [
        step("rasp lint --fix --changed", 0, "oxlint/eslint/no-debugger"),
        step("rasp check --fix --changed", 0, "debug-leftovers"),
        step("rasp fmt --changed", 0, "formatted 2 files"),
        step("rasp spell --changed", 0, "no problems"),
        step("rasp fmt --check --changed", 0, "0 files need formatting"),
        step("rasp lint --changed", 0, "1 warning"),
        step("rasp check --changed", 0, "src/app.js"),
        step("rasp ci", 0, "pipeline ci: 3 passed"),
        step("rasp lint --explain F401", 0, "unused-import"),
        step(
            "rasp explain debug-leftovers",
            0,
            "Finds console.log, debugger",
        ),
    ];
    assert_covered("rasp", &steps);
    let project = project(&[]);
    write(
        project.path(),
        "src/app.js",
        "export const a = 'x'\ndebugger   \n",
    );
    write(project.path(), "src/app.py", "import os\nx = 'a'\n");
    run(project.path(), &steps);
    let python = std::fs::read_to_string(project.path().join("src/app.py")).unwrap();
    assert_eq!(python, "x = \"a\"\n", "the unused import is gone");
}

#[test]
fn exceptions_in_the_rasp_skill_silence_one_line() {
    let text = skill("rasp");
    let ignore = "rasp-ignore debug-leftovers";
    let noqa = "# noqa: F401";
    let disable = "// oxlint-disable-next-line no-debugger";
    for comment in [ignore, noqa, disable] {
        assert!(text.contains(&format!("`{comment}`")), "{comment}");
    }
    let project = project(&[
        (
            "app.js",
            &format!("{disable}\ndebugger; // {ignore}\ndebugger;\n"),
        ),
        (
            "app.py",
            &format!("import os  {noqa}\nimport sys\n\nx = 1\n"),
        ),
    ]);
    run(
        project.path(),
        &[
            step("rasp lint app.js", 0, "3:1"),
            step("rasp lint app.js", 0, "0 errors and 1 warning"),
            step("rasp lint app.py", 1, "2:8"),
            step("rasp lint app.py", 1, "1 error and 0 warnings"),
            step("rasp check app.js", 0, "3:1"),
            step("rasp check app.js", 0, "0 errors and 1 warning"),
        ],
    );
}

#[test]
fn commands_and_keys_in_the_config_skill_work() {
    let steps = [
        step("rasp rules", 0, "max-lines"),
        step("rasp explain max-lines", 0, "line budget"),
        step("rasp schema validate rasp.toml", 0, "no problems"),
        step("rasp schema validate", 0, "no problems"),
        step("rasp check", 1, "no-legacy-fetch"),
    ];
    assert_covered("rasp-config", &steps);
    let project = project(&[
        ("generated/api.js", "debugger;\n"),
        ("scripts/build.js", "debugger;\n"),
        ("src/api.ts", "legacyFetch('/');\n"),
    ]);
    let [config] = blocks(&skill("rasp-config"), "toml").try_into().unwrap();
    write(project.path(), "rasp.toml", &config);
    run(project.path(), &steps);
    run(
        project.path(),
        &[step("rasp check", 1, "1 error and 0 warnings")],
    );
}

#[test]
fn commands_in_the_migrate_skill_move_a_project_to_rasp() {
    let steps = [
        step("rasp config migrate --dry-run", 0, "+++ b/.oxlintrc.json"),
        step("rasp config migrate", 0, "imported rules eqeqeq"),
        step("rasp fmt --check", 0, "0 files need formatting"),
        step("rasp lint", 1, "oxlint/eslint/eqeqeq"),
        step(
            "rasp hooks migrate --dry-run",
            0,
            "run = \"rasp lint {staged_files}\"",
        ),
        step(
            "rasp hooks migrate --remove-sources",
            0,
            "imported lefthook.yml",
        ),
        step("rasp hooks install", 0, "installed pre-commit"),
        step("rasp hooks list", 0, "pre-commit (installed"),
        step("rasp run ci", 1, "lint failed"),
        step("rasp init --ci github", 0, ".github/workflows/rasp.yml"),
        step("rasp config migrate --remove-sources", 0, ".eslintrc.json"),
        step("rasp config migrate", 0, "Found no"),
    ];
    let forced = [
        step("rasp hooks install", 1, "kept existing hooks"),
        step("rasp hooks install --force", 0, "installed pre-commit"),
        step("rasp hooks list", 0, "pre-commit (installed"),
    ];
    assert_covered("rasp-migrate", &[&steps[..], &forced].concat());
    let project = project(&[
        (".prettierrc", "{ \"semi\": false }\n"),
        (
            ".eslintrc.json",
            "{ \"rules\": { \"eqeqeq\": \"error\" } }\n",
        ),
        (
            "lefthook.yml",
            "pre-commit:\n  commands:\n    lint:\n      glob: \"*.js\"\n      run: npx eslint {staged_files}\n",
        ),
        ("src/app.js", "export const same = (a, b) => a == b\n"),
    ]);
    run(project.path(), &steps);
    for gone in [".eslintrc.json", "lefthook.yml"] {
        assert!(!project.path().join(gone).exists(), "{gone} is removed");
    }
    assert!(
        project.path().join(".prettierrc").is_file(),
        "the config rasp reads stays"
    );
    let config = std::fs::read_to_string(project.path().join("rasp.toml")).unwrap();
    assert_eq!(
        config.matches("rasp lint {staged_files}").count(),
        1,
        "hooks are imported once: {config}"
    );
    let old = "#!/bin/sh\necho old\n";
    write(project.path(), ".git/hooks/pre-commit", old);
    run(project.path(), &forced);
    let kept = std::fs::read_to_string(project.path().join(".git/hooks/pre-commit.pre-rasp"));
    assert_eq!(kept.unwrap(), old, "the old script is kept");
    assert!(skill("rasp-migrate").contains("`.pre-rasp`"));
}

const WORKFLOW: &str = "name: test\non: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: echo tested\n";

fn add_the_checks(root: &Path) {
    let path = root.join("rasp.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let more = config.replace("tasks = [\"test\"]", "tasks = [\"check\", \"test\"]");
    assert_ne!(more, config, "the pipeline has only the imported task");
    std::fs::write(path, more).unwrap();
}

#[test]
fn commands_in_the_setup_skill_add_rasp_to_a_project() {
    let look = [
        step("rasp --version", 0, "rasp "),
        step("rasp check", 0, "no problems"),
        step("rasp lint", 0, "no problems"),
        step("rasp fmt --check", 1, "1 file needs formatting"),
        step("rasp fmt", 0, "formatted src/app.js"),
        step("rasp lint --fix", 0, "no problems"),
        step("rasp check --fix", 0, "no problems"),
        step("rasp init --local-ci", 0, "pre-push runs: rasp ci --push"),
    ];
    let keep = [
        step("rasp init --agents", 0, ".claude/skills/rasp/SKILL.md"),
        step("rasp init --ci github", 0, ".github/workflows/rasp.yml"),
        step("rasp ci", 0, "pipeline ci: 2 passed"),
        step("rasp fmt --check", 0, "0 files need formatting"),
        step("rasp spell", 0, "no problems"),
    ];
    assert_covered("rasp-setup", &[&look[..], &keep].concat());
    let project = project(&[
        ("src/app.js", "export const  a = 1;\n"),
        (".github/workflows/test.yml", WORKFLOW),
    ]);
    run(project.path(), &look);
    add_the_checks(project.path());
    run(project.path(), &keep);
    let ignored = std::fs::read_to_string(project.path().join(".gitignore")).unwrap();
    assert!(ignored.contains(".rasp/cache/"), "{ignored}");
}

#[test]
fn commands_in_the_ci_skill_import_and_run_the_ci() {
    let import = [
        step("rasp ci import --dry-run", 0, "nothing was written"),
        step("rasp ci import", 0, "imported 1 task"),
    ];
    let steps = [
        step("rasp ci import", 0, "nothing changed"),
        step("rasp ci", 0, "pipeline ci: 2 passed"),
        step("rasp ci --job test", 0, "task test: 1 passed"),
        step("rasp ci --force", 0, "2 passed (0 cached)"),
        step("rasp ci --job missing", 2, "missing"),
        step("rasp hooks install --local-ci", 0, "installed pre-push"),
        step("rasp init --ci github", 0, ".github/workflows/rasp.yml"),
    ];
    assert_covered("rasp-ci", &[&import[..], &steps].concat());
    let project = project(&[(".github/workflows/test.yml", WORKFLOW)]);
    run(project.path(), &import);
    add_the_checks(project.path());
    run(project.path(), &steps);
    let config = std::fs::read_to_string(project.path().join("rasp.toml")).unwrap();
    assert!(
        config.contains("tasks = [\"check\", \"test\"]"),
        "the next import keeps them: {config}"
    );
}

#[test]
fn commands_in_the_deadcode_skill_find_and_remove_unused_code() {
    let steps = [
        step("rasp deadcode", 1, "parsePrice"),
        step("rasp grep -n -F parsePrice", 0, "parsePrice = 2"),
        step("rasp deadcode --max-issues 40", 0, "parsePrice"),
        step(
            "rasp deadcode --lang python --min-confidence 80",
            1,
            "unused import 'os'",
        ),
        step("rasp deadcode --fix", 0, "removed 1 exports"),
        step("rasp deadcode", 0, ""),
    ];
    assert_covered("rasp-deadcode", &steps);
    let project = project(&[
        (
            "package.json",
            "{ \"name\": \"app\", \"main\": \"src/index.js\" }\n",
        ),
        (
            "src/index.js",
            "import { a } from \"./a.js\";\nconsole.info(a);\n",
        ),
        (
            "src/a.js",
            "export const a = 1;\nexport const parsePrice = 2;\n",
        ),
        ("tool.py", "import os\n"),
    ]);
    run(project.path(), &steps);
    write(project.path(), "src/a.js", "export const a = ;\n");
    run(project.path(), &[step("rasp deadcode", 2, "src/a.js")]);
}

#[test]
fn commands_in_the_doctor_skill_measure_and_raise_the_score() {
    let steps = [
        step("rasp doctor", 0, "/100"),
        step("rasp doctor --verbose", 0, "ruff/F401"),
        step("rasp doctor --base origin/main", 0, "no new findings"),
        step("rasp lint --fix", 0, "fixed 1 problem"),
        step("rasp check --fix", 0, "no problems"),
        step("rasp doctor", 0, "100/100"),
    ];
    assert_covered_but("rasp-doctor", &steps, &["rasp doctor update"]);
    let project = project(&[("tool.py", "import os\n")]);
    run(project.path(), &steps);
    let [config] = blocks(&skill("rasp-doctor"), "toml").try_into().unwrap();
    write(project.path(), "rasp.toml", &config);
    write(project.path(), "tool.py", "import os\n");
    run(project.path(), &[step("rasp doctor", 1, "ruff/F401")]);
    run(
        project.path(),
        &[step("rasp doctor --locked", 2, "rasp doctor update")],
    );
}

#[test]
fn commands_and_keys_in_the_env_skill_find_wrong_values() {
    let wrong = [
        step("rasp env check", 1, "PORT must be at most 65535"),
        step("rasp env check --process", 1, "DATABASE_URL is required"),
        step("rasp schema validate", 1, "deploy/app.yaml"),
    ];
    assert_covered("rasp-env", &wrong);
    let [vars, mappings, pipeline] = blocks(&skill("rasp-env"), "toml").try_into().unwrap();
    let schema = "{ \"properties\": { \"replicas\": { \"type\": \"integer\" } } }\n";
    let project = project(&[
        ("rasp.toml", &[vars, mappings, pipeline].join("\n")),
        ("schemas/service.json", schema),
        ("deploy/app.yaml", "replicas: many\n"),
        (".env", "DATABASE_URL=postgres://localhost/db\nPORT=80000\n"),
    ]);
    run(project.path(), &wrong);
    write(project.path(), "deploy/app.yaml", "replicas: 2\n");
    write(
        project.path(),
        ".env",
        "DATABASE_URL=postgres://localhost/db\nPORT=80\n",
    );
    run(
        project.path(),
        &[
            step("rasp env check", 0, "no problems"),
            step("rasp schema validate", 0, "no problems"),
            step("rasp schema validate missing.json", 2, "missing.json"),
            step("rasp run ci", 0, "pipeline ci: 5 passed"),
        ],
    );
    write(
        project.path(),
        "deploy/app.json",
        "{ \"$schema\": \"./missing.json\" }\n",
    );
    run(
        project.path(),
        &[step("rasp schema validate", 1, "schema-load")],
    );
}

#[test]
fn commands_and_keys_in_the_hooks_skill_guard_a_commit() {
    let steps = [
        step("rasp hooks install", 1, "kept existing hooks"),
        step("rasp hooks install --force", 0, "installed pre-commit"),
        step("rasp hooks list", 0, "ci: rasp ci --push"),
        step("rasp hooks run pre-commit", 0, "restaged 1 fixed file"),
        step("rasp hooks uninstall", 0, "restored"),
    ];
    assert_covered("rasp-hooks", &steps);
    let [config] = blocks(&skill("rasp-hooks"), "toml").try_into().unwrap();
    let project = project(&[("rasp.toml", &config)]);
    write(project.path(), ".git/hooks/pre-commit", "#!/bin/sh\n");
    write(project.path(), "src/app.js", "export const  a = 1;\n");
    git(project.path(), &["add", "src/app.js"]);
    run(project.path(), &steps);
    write(project.path(), "src/app.js", "debugger;\n");
    git(project.path(), &["add", "src/app.js"]);
    run(
        project.path(),
        &[step("rasp hooks run pre-commit", 0, "debug-leftovers")],
    );
    let strict = config.replace(
        "\"rasp check {staged_files}\"",
        "\"rasp check --deny-warnings {staged_files}\"",
    );
    assert_ne!(strict, config);
    write(project.path(), "rasp.toml", &strict);
    run(
        project.path(),
        &[step("rasp hooks run pre-commit", 1, "debug-leftovers")],
    );
}

#[test]
fn commands_in_the_i18n_skill_complete_a_language() {
    let steps = [
        step("rasp i18n check", 1, "missing-key"),
        step("rasp i18n translate --print-prompt", 0, "\"bye\""),
        step(
            "rasp i18n translate --apply reply.json --dry-run",
            0,
            "validated 1 translation",
        ),
        step("rasp i18n check", 1, "missing-key"),
        step(
            "rasp i18n translate --apply reply.json",
            0,
            "wrote 1 translation",
        ),
        step("rasp i18n check", 0, "100.0%"),
        step("rasp i18n extract src", 0, "About our company"),
        step(
            "rasp i18n extract src/pages/About.tsx --write",
            0,
            "added 1 key",
        ),
    ];
    let next = [
        step(
            "rasp i18n migrate",
            0,
            "+import { useTranslations } from \"#i18n\";",
        ),
        step("rasp i18n migrate --write", 0, "wrote the typed texts"),
        step("rasp i18n generate", 0, "2 texts in 2 languages"),
        step("rasp i18n generate --check", 0, "is up to date"),
    ];
    assert_covered("rasp-i18n", &steps);
    let shop = project(&[
        (
            "package.json",
            "{ \"dependencies\": { \"next\": \"16.5.3\", \"next-intl\": \"4.17.5\" } }\n",
        ),
        (
            "messages/en.json",
            "{ \"Home\": { \"title\": \"Fresh bread\", \"open\": \"Until 6 pm\" } }\n",
        ),
        (
            "messages/de.json",
            "{ \"Home\": { \"title\": \"Frisches Brot\", \"open\": \"Bis 18 Uhr\" } }\n",
        ),
        (
            "app/page.tsx",
            "import { useTranslations } from \"next-intl\";\n\nexport default function Home() {\n  const t = useTranslations(\"Home\");\n  return <h1>{t(\"title\")}</h1>;\n}\n",
        ),
    ]);
    run(shop.path(), &next);
    let project = project(&[
        (
            "package.json",
            "{ \"dependencies\": { \"next-intl\": \"4.0.0\" } }\n",
        ),
        (
            "messages/en.json",
            "{ \"greet\": \"Hi {name}\", \"bye\": \"Bye\" }\n",
        ),
        ("messages/de.json", "{ \"greet\": \"Hallo {name}\" }\n"),
        (
            "src/pages/About.tsx",
            "export default function About() {\n  return <p>About our company</p>;\n}\n",
        ),
    ]);
    write(
        project.path(),
        "reply.json",
        "{ \"de\": { \"bye\": \"Bis bald\" } }\n",
    );
    run(project.path(), &steps);
    write(
        project.path(),
        "messages/de.json",
        "{ \"bye\": \"Bis bald\" }\n",
    );
    write(
        project.path(),
        "reply.json",
        "{ \"de\": { \"greet\": \"Hallo\" } }\n",
    );
    run(
        project.path(),
        &[step("rasp i18n translate --apply reply.json", 1, "greet")],
    );
}

#[test]
fn commands_in_the_monorepo_skill_follow_a_change() {
    let steps = [
        step("rasp workspaces", 0, "-> ui"),
        step(
            "rasp workspaces --affected=origin/main",
            0,
            "2 packages affected",
        ),
        step("rasp fmt --check --affected=origin/main", 0, "0 files need"),
        step("rasp lint --affected=origin/main", 0, "no problems"),
        step("rasp check --affected=origin/main", 0, "Checked"),
        step(
            "rasp run ci --affected=origin/main",
            0,
            "pipeline ci: 3 passed",
        ),
        step("rasp plan build", 0, "<- build#ui"),
        step("rasp run build#web", 0, "2 passed"),
        step("rasp run ci", 0, "pipeline ci: 3 passed"),
        step("rasp new package icons", 0, "packages/icons"),
        step("rasp workspaces", 0, "icons"),
        step("rasp workspaces --affected=nothing", 2, "nothing"),
    ];
    assert_covered("rasp-monorepo", &steps);
    let project = project(&[
        (
            "package.json",
            "{\n  \"private\": true,\n  \"workspaces\": [\n    \"packages/*\"\n  ]\n}\n",
        ),
        (
            "packages/ui/package.json",
            "{\n  \"name\": \"ui\",\n  \"version\": \"1.0.0\"\n}\n",
        ),
        (
            "packages/web/package.json",
            "{\n  \"name\": \"web\",\n  \"version\": \"1.0.0\",\n  \"dependencies\": {\n    \"ui\": \"1.0.0\"\n  }\n}\n",
        ),
        (
            "rasp.toml",
            "[tasks.build]\nrun = \"git --version\"\ndeps = [\"^build\"]\nworkspaces = true\n",
        ),
    ]);
    write(project.path(), "packages/ui/a.js", "export const a = 1;\n");
    run(project.path(), &steps);
}

#[test]
fn commands_in_the_search_skill_find_what_they_say() {
    let steps = [
        step("rasp grep -n \"TODO\"", 0, "1:// TODO"),
        step("rasp grep -n -F \"price(\" src", 0, "retry = price(2)"),
        step("rasp grep -l -t py \"import requests\"", 0, "client.py"),
        step(
            "rasp grep -n -C 2 -g \"!tests/**\" \"retry\"",
            0,
            "1-// TODO",
        ),
        step("rasp grep nowhere", 1, ""),
        step("rasp grep [", 2, ""),
        step("rasp files config", 0, "config.ts"),
        step("rasp files -g \"*.test.ts\"", 0, "price.test.ts"),
        step("rasp files -e md . docs", 0, "guide.md"),
        step("rasp files -t d", 0, "docs"),
        step("rasp files nowhere", 0, ""),
        step("rasp files -q nowhere", 1, ""),
        step("rasp loc", 0, "TypeScript"),
        step("rasp loc src --files", 0, "client.py"),
        step("rasp loc --output json", 0, "\"TypeScript\""),
    ];
    assert_covered("rasp-search", &steps);
    let project = project(&[
        (
            "src/config.ts",
            "// TODO: move this\nexport const retry = price(2);\n",
        ),
        ("src/client.py", "import requests\n"),
        ("tests/price.test.ts", "const again = 1;\n"),
        ("docs/guide.md", "# Guide\n"),
    ]);
    run(project.path(), &steps);
}

#[test]
fn commands_and_keys_in_the_tasks_skill_build_a_pipeline() {
    let steps = [
        step("rasp tasks", 0, "check, fmt, lint, test"),
        step("rasp plan", 0, "<- build"),
        step("rasp run test", 0, "0 cached"),
        step("rasp run test", 0, "2 cached"),
        step("rasp run ci", 0, "pipeline ci: 5 passed"),
        step("rasp run ci --force", 0, "0 cached"),
        step("rasp run nothing", 2, "nothing"),
    ];
    assert_covered("rasp-tasks", &steps);
    let [config] = blocks(&skill("rasp-tasks"), "toml").try_into().unwrap();
    let config = config
        .replace("npm run build", "git --version")
        .replace("npm test", "git --version");
    let project = project(&[
        ("rasp.toml", &config),
        ("src/app.js", "export const a = 1;\n"),
    ]);
    run(project.path(), &steps);
    write(project.path(), "src/app.js", "export const a = 2;\n");
    run(project.path(), &[step("rasp run test", 0, "0 cached")]);
}

#[test]
fn commands_in_the_audit_skill_find_what_a_page_lacks() {
    let steps = [step(
        "rasp audit web dist --static-only",
        1,
        "error image-alt",
    )];
    assert_covered_but(
        "rasp-audit",
        &steps,
        &[
            "rasp audit web dist",
            "rasp audit web dist --fix --build \"npm run build\"",
            "rasp audit web dist --fix --dry-run",
            "rasp audit web dist --runs 1 --report-dir audit",
        ],
    );
    let page = "<!doctype html>\n<html lang=\"en\">\n<head><title>Home</title><meta name=\"viewport\" content=\"width=device-width\"></head>\n<body><main><img src=\"a.png\"></main></body>\n</html>\n";
    let project = project(&[("dist/index.html", page)]);
    run(project.path(), &steps);
    write(
        project.path(),
        "dist/index.html",
        &page.replace(
            "<img ",
            "<img alt=\"A red house\" width=\"4\" height=\"3\" ",
        ),
    );
    run(
        project.path(),
        &[step(
            "rasp audit web dist --static-only",
            0,
            "0 static error",
        )],
    );
}

#[test]
fn commands_in_the_deploy_skill_put_a_commit_out_and_back() {
    let folder = tempfile::tempdir().unwrap();
    let help = Command::new(RASP)
        .args(["deploy", "--help"])
        .current_dir(folder.path())
        .output()
        .unwrap();
    if !String::from_utf8_lossy(&help.stdout).contains("Usage: rasp deploy") {
        return;
    }
    let look = [
        step("rasp deploy --list", 0, "site"),
        step("rasp deploy --status", 0, "site"),
        step("rasp deploy --dry-run", 0, "DEPLOY_TOKEN"),
        step("rasp deploy site --dry-run", 0, "way back"),
        step("rasp deploy", 0, "site is out at"),
        step("rasp deploy --status", 0, "is out since"),
    ];
    let back = [
        step("rasp deploy", 0, "second"),
        step("rasp deploy --rollback", 0, "start"),
    ];
    assert_covered("rasp-deploy", &[&look[..], &back].concat());
    let project = project(&[
        (
            "rasp.toml",
            "[deploy.site]\nrun = \"git --version\"\nneeds_env = [\"DEPLOY_TOKEN\"]\nenv_file = \".env.deploy\"\nagents = true\n",
        ),
        (".gitignore", ".env.deploy\n"),
    ]);
    run(
        project.path(),
        &[
            step("rasp deploy", 2, "DEPLOY_TOKEN"),
            step("rasp deploy --dry-run", 1, "it would not start"),
        ],
    );
    write(
        project.path(),
        ".env.deploy",
        "DEPLOY_TOKEN=a-secret-value\n",
    );
    run(project.path(), &look);
    write(project.path(), "new.txt", "new\n");
    run(project.path(), &[step("rasp deploy", 2, "new.txt")]);
    git(project.path(), &["add", "-A"]);
    git(project.path(), &["commit", "-q", "-m", "second"]);
    run(project.path(), &back);
}
