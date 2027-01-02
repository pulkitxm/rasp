use std::path::Path;

use super::super::around::Around;
use super::super::config::Step;
use super::{
    Read, is_a_function_of_the_shell, is_listed, is_the_same_program, loads_code, may_be_an_option,
};

fn steps(script: &str) -> Option<Vec<Step>> {
    Read::of(script).map(|read| read.steps)
}

#[test]
fn a_command_of_rasp_is_read_as_its_step() {
    for (script, step) in [
        ("rasp", Step::Check),
        ("rasp --deny-warnings", Step::Check),
        ("rasp check", Step::Check),
        ("  rasp\tcheck  \n", Step::Check),
        ("rasp check --rule trailing-whitespace src", Step::Check),
        ("rasp deadcode", Step::Deadcode),
        (
            "rasp deadcode --lang js,python --production",
            Step::Deadcode,
        ),
        ("rasp deadcode --reporter=json -W web", Step::Deadcode),
        ("rasp env check", Step::Env),
        ("rasp fmt", Step::Fmt),
        ("rasp fmt --check -- src 'a b.ts'", Step::Fmt),
        ("rasp \"lint\" ./src", Step::Lint),
        ("rasp lint --deny-warnings", Step::Lint),
        ("rasp loc", Step::Loc),
        ("rasp schema validate --offline", Step::Schema),
        ("rasp spell --format json", Step::Spell),
        ("set -e\n\nrasp spell;\n", Step::Spell),
        ("echo '== words $HOME' && rasp spell", Step::Spell),
    ] {
        assert_eq!(steps(script), Some(vec![step]), "{script}");
    }
    let all = "rasp check && rasp lint || rasp fmt --check; rasp spell\nrasp loc";
    let found = [Step::Check, Step::Lint, Step::Fmt, Step::Spell, Step::Loc];
    assert_eq!(steps(all), Some(found.to_vec()));
}

#[test]
fn the_names_that_git_lists_reach_rasp_through_xargs() {
    for script in [
        "git ls-files -z -- '*.ts' | xargs -0 rasp fmt --check",
        "git ls-files -z -- '*.ts' |\n  xargs -0 rasp fmt --check",
        "git ls-files --cached --others --exclude-standard -z | xargs --null -r -n 50 rasp fmt",
        "git ls-files \"*.ts\" | xargs -n50 -P4 rasp fmt --check --",
        "git ls-files -z -- '*.ts' ':!gen/**' ':(exclude)*.d.ts' | xargs -0 rasp fmt",
    ] {
        let read = Read::of(script).unwrap_or_default();
        assert_eq!(read.steps, [Step::Fmt], "{script}");
        assert_eq!(read.programs, ["git", "xargs"], "{script}");
        assert!(read.takes_names, "{script}");
    }
}

#[test]
fn a_form_that_may_start_something_else_is_not_read() {
    for script in [
        "",
        "true",
        "echo rasp deadcode",
        "git ls-files",
        "bun run check:types",
        "rasp $COMMAND",
        "rasp ${COMMAND:-lint}",
        "rasp \"$COMMAND\"",
        "rasp lint $(git ls-files)",
        "rasp lint \"$(git ls-files)\"",
        "rasp lint `git ls-files`",
        "rasp lint \"`git ls-files`\"",
        "rasp lint <(git ls-files)",
        "rasp deadcode > report.txt",
        "rasp deadcode >> report.txt",
        "rasp deadcode 2>&1",
        "rasp check --files-from < names.txt",
        "rasp lint <<EOF\na\nEOF",
        "rasp deadcode | tee report.txt",
        "rasp deadcode | xargs rasp lint",
        "echo a.ts | xargs rasp lint",
        "rasp deadcode & rasp lint",
        "rasp deadcode &",
        "(rasp deadcode)",
        "{ rasp deadcode; }",
        "! rasp deadcode",
        "if rasp check; then rasp lint; fi",
        "for file in a b; do rasp lint; done",
        "rasp() { chrome; }; rasp lint",
        "alias rasp=chrome; rasp lint",
        "PATH=bin rasp lint",
        "env rasp lint",
        "exec rasp lint",
        "command rasp lint",
        "eval 'rasp lint'",
        "sh -c 'rasp lint'",
        "sh check.sh",
        "./check.sh",
        ". ./check.sh && rasp lint",
        "source check.sh\nrasp lint",
        "./rasp lint",
        "bin/rasp lint",
        "/usr/bin/rasp lint",
        ".\\rasp.exe lint",
        "C:\\tools\\rasp.exe lint",
        "cmd /c rasp lint",
        "powershell -Command rasp lint",
        "rasp.cmd lint",
        "rasp lint src\\a.ts",
        "rasp lint C:/other",
        "rasp lint %TARGET%\\a",
        "npx rasp lint",
        "bunx rasp lint",
        "cd web && rasp lint",
        "rasp lint && bun test",
        "bun test && rasp lint",
        "rasp lint; node a.js",
        "rasp run ci",
        "rasp ci",
        "rasp deploy",
        "rasp watch",
        "rasp doctor",
        "rasp audit web",
        "rasp files -x node",
        "rasp grep --pre node a",
        "rasp i18n translate",
        "rasp hooks run pre-commit",
        "rasp env",
        "rasp schema",
        "rasp unknown",
        "rasp lint --unknown",
        "rasp lint --fix",
        "rasp lint --online",
        "rasp lint --staged",
        "rasp lint --changed main",
        "rasp lint --config other.toml",
        "rasp check --config=other.toml",
        "rasp check --quiet=yes",
        "rasp check --rule",
        "rasp check --rule --strict",
        "rasp fmt --stdin-filepath a.ts",
        "rasp fmt -",
        "rasp schema validate --schema https://example.com/a.json",
        "rasp deadcode --config knip.ts",
        "rasp deadcode --fix",
        "rasp env check --process",
        "rasp lint ../other",
        "rasp lint /tmp/other",
        "rasp lint ''",
        "rasp lint *.ts",
        "rasp lint src/?.ts",
        "rasp lint [ab].ts",
        "rasp lint {a,b}.ts",
        "rasp lint ~/other",
        "rasp lint \\$a",
        "rasp lint # all",
        "rasp lint 'a",
        "rasp lint \"a",
        "rasp lint &&",
        "&& rasp lint",
        "| rasp lint",
        "; rasp lint",
        "rasp lint ;; rasp check",
        "rasp lint && && rasp check",
        "rasp lint | rasp check |",
        "rasp\u{a0}lint",
        "rasp lint\r\nchrome",
        "set -x; rasp lint",
        "set -- a; rasp lint",
        "set -e -- a; rasp lint",
        "git -c core.fsmonitor=node ls-files -z | xargs -0 rasp lint",
        "git ls-files --modified | xargs rasp lint",
        "git ls-files -z -- ../other | xargs -0 rasp lint",
        "git ls-files -z -- ':/' | xargs -0 rasp lint",
        "git ls-files -z -- ':(top)*.ts' | xargs -0 rasp lint",
        "git ls-files -z /other | xargs -0 rasp lint",
        "git diff --name-only | xargs rasp lint",
        "git log && rasp lint",
        "git ls-files | xargs",
        "git ls-files | xargs node",
        "git ls-files | xargs rasp",
        "git ls-files | xargs rasp --quiet",
        "git ls-files | xargs -I{} rasp lint {}",
        "git ls-files | xargs -a names rasp lint",
        "git ls-files | xargs -n rasp lint",
        "git ls-files | xargs rasp run",
        "git ls-files | xargs rasp check --rule",
        "git ls-files | sort | xargs rasp lint",
        "git ls-files && xargs rasp lint",
        "xargs rasp lint",
    ] {
        assert_eq!(Read::of(script), None, "{script}");
    }
}

#[test]
fn a_program_of_windows_is_known_with_its_ending_there_alone() {
    let found = steps("rasp.exe lint");
    assert_eq!(found, cfg!(windows).then(|| vec![Step::Lint]));
    let listed = Read::of("git.exe ls-files -z | xargs.exe -0 rasp.exe lint");
    assert_eq!(listed.is_some(), cfg!(windows));
}

#[test]
fn a_program_is_the_same_when_its_contents_are() {
    let dir = tempfile::tempdir().unwrap();
    let around = Around::new(dir.path());
    let at = |name: &str| dir.path().join(name);
    for (name, text) in [
        ("one", "rasp 1"),
        ("copy", "rasp 1"),
        ("other", "rasp 2"),
        ("long", "rasp 11"),
    ] {
        std::fs::write(at(name), text).unwrap();
    }
    let is_one = |name: &str| is_the_same_program(&around, &at("one"), &at(name));
    assert!(is_one("one") && is_one("copy"));
    assert!(!is_one("other") && !is_one("long") && !is_one("missing"));
    assert!(!is_the_same_program(
        &around,
        &at("missing"),
        &at("missing")
    ));
}

#[test]
fn a_path_counts_when_the_files_of_the_task_hold_it() {
    let files = ["src/a.ts".to_owned(), "b.ts".to_owned()];
    for path in [".", "./", "src", "src/", "./src", "src/a.ts", "./b.ts"] {
        assert!(is_listed(path, &files), "{path}");
    }
    for path in ["dist", "sr", "src/a", "src/a.ts/b", "b"] {
        assert!(!is_listed(path, &files), "{path}");
    }
}

#[test]
fn a_file_name_that_xargs_may_give_as_an_option_is_seen() {
    for name in [
        "--config=a.toml",
        "a --fix",
        "a\n-b",
        "a\"-b",
        "a'-b",
        "a\\-b",
    ] {
        assert!(may_be_an_option(name), "{name}");
    }
    for name in ["a-b.ts", "src/-b.ts", "a b.ts"] {
        assert!(!may_be_an_option(name), "{name}");
    }
}

#[test]
fn a_function_that_bash_gets_from_outside_is_seen() {
    for name in ["BASH_FUNC_rasp%%", "BASH_FUNC_git()", "BASH_FUNC_xargs%%"] {
        assert!(is_a_function_of_the_shell(name), "{name}");
    }
    for name in ["BASH_FUNC_module%%", "rasp", "BASH_FUNC_raspberry%%"] {
        assert!(!is_a_function_of_the_shell(name), "{name}");
    }
}

#[test]
fn settings_that_load_code_are_seen() {
    let dir = tempfile::tempdir().unwrap();
    let holds = |step: Step, name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        loads_code(step, Path::new(&path))
    };
    for (name, text) in [
        ("oxlint.config.ts", "export default {};\n"),
        (".oxlintrc.json", "{ \"jsPlugins\": [\"./a.js\"] }"),
        (".oxlintrc.json", "{ \"js\\u0050lugins\": [\"./a.js\"] }"),
        (".oxlintrc.jsonc", "{ \"extends\": [\"./other.json\"] }"),
        (
            "rasp.toml",
            "[lint.javascript]\njs_plugins = [\"./a.js\"]\n",
        ),
    ] {
        assert!(holds(Step::Lint, name, text), "{name}: {text}");
        assert!(!holds(Step::Deadcode, name, text), "{name}: {text}");
    }
    for (name, text) in [
        (".oxlintrc.json", "{ \"rules\": {} }"),
        ("rasp.toml", "[lint]\nstrict = true\n"),
        ("prettier.config.js", "export default make();\n"),
    ] {
        assert!(!holds(Step::Lint, name, text), "{name}: {text}");
    }
    for (name, text) in [
        (
            "prettier.config.js",
            "module.exports = require(\"node:os\").cpus();\n",
        ),
        (".prettierrc.mjs", "export default await make();\n"),
        (".prettierrc", "\"@tea/prettier\"\n"),
        (".prettierrc.yaml", "'@tea/prettier'\n"),
        ("package.json", "{ \"prettier\": \"@tea/prettier\" }"),
    ] {
        assert!(holds(Step::Fmt, name, text), "{name}: {text}");
    }
    for (name, text) in [
        (".prettierrc", "semi: false\n"),
        (".prettierrc.json", "{ \"semi\": false }"),
        (
            "package.json",
            "{ \"devDependencies\": { \"prettier\": \"3.0.0\" } }",
        ),
        ("package.json", "{ \"prettier\": { \"semi\": false } }"),
        ("vite.config.ts", "export default make();\n"),
    ] {
        assert!(!holds(Step::Fmt, name, text), "{name}: {text}");
    }
    #[cfg(feature = "js")]
    assert!(!holds(
        Step::Fmt,
        "prettier.config.js",
        "export default { semi: false };\n"
    ));
}
