use std::path::Path;
use std::process::{Command, Output, Stdio};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn command(dir: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(arguments)
        .current_dir(dir)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_SHFMT")
        .env_remove("RASP_SHELLCHECK")
        .stdin(Stdio::null());
    command
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const FORMATTER: &str =
    "warning: RASP_SHFMT has no effect, because rasp formats and lints shell scripts itself";
const LINTER: &str =
    "warning: RASP_SHELLCHECK has no effect, because rasp formats and lints shell scripts itself";

#[test]
fn a_variable_for_a_tool_that_is_built_in_is_named_once() {
    let dir = project(&[
        ("a.sh", "#!/bin/sh\necho  a\n"),
        ("b.sh", "#!/bin/sh\necho  b\n"),
    ]);
    let run = |arguments: &[&str]| {
        let output = command(dir.path(), arguments)
            .env("RASP_SHFMT", "/missing/shfmt")
            .env("RASP_SHELLCHECK", "/missing/shellcheck")
            .output()
            .unwrap();
        errors(&output)
    };
    let formatted = run(&["fmt", "--check"]);
    assert_eq!(formatted.matches(FORMATTER).count(), 1, "{formatted}");
    assert!(!formatted.contains(LINTER), "{formatted}");
    let linted = run(&["lint"]);
    assert_eq!(linted.matches(LINTER).count(), 1, "{linted}");
    assert!(!linted.contains(FORMATTER), "{linted}");
}

#[test]
fn a_variable_for_a_tool_that_is_built_in_is_not_named_without_scripts() {
    let dir = project(&[("a.json", "{}\n")]);
    for arguments in [&["fmt", "--check"][..], &["lint"]] {
        let output = command(dir.path(), arguments)
            .env("RASP_SHFMT", "/missing/shfmt")
            .env("RASP_SHELLCHECK", "/missing/shellcheck")
            .output()
            .unwrap();
        assert!(!errors(&output).contains("has no effect"), "{output:?}");
    }
}

#[test]
fn the_variable_for_actionlint_does_not_change_other_commands() {
    let dir = project(&[("a.sh", "#!/bin/sh\necho a\n")]);
    let output = command(dir.path(), &["--version"])
        .env("RASP_AS_SHELLCHECK", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).starts_with("rasp "),
        "{output:?}"
    );
}

#[test]
fn lint_fix_leaves_what_could_change_a_script() {
    for script in [
        "#!/bin/bash\ncd ${DIR:-~/Library} || exit\n",
        "#!/bin/bash\necho ${OPT:-'a b'}\n",
        "#!/bin/bash\na='('\n[ x$a = xfoo -o y = y ]\n",
        "#!/bin/bash\n[ y ] | echo piped\n",
        "#!/bin/bash\r\ncd ${DIR:-~/Library} || exit\r\n",
        "#!/bin/bash\nf() {\n\tshopt -s extglob\n\techo \"`echo !(*.txt)`\"\n}\nf\n",
        "#!/bin/sh\nif [ -n \"$BASH\" ]; then\n\techo \"`function f { echo f; }; f`\"\nfi\n",
        "#!/bin/bash\nx=`coproc cat`\necho \"$x\"\n",
        "#!/bin/sh\necho \"a$\\\n`echo b`\"\n",
        "#!/bin/bash\n# shellcheck enable=require-variable-braces\necho \"$\\\n$x\" \"${1:-$x\"_b\"}\"\n",
        "#!/bin/ksh\n# shellcheck enable=require-variable-braces\necho $\\\nx\n",
        "#!/bin/bash\nif [ -n \"$N\" ]; then\n\tx=`echo b; time`\n\techo \"$x\"\nfi\n",
        "#!/bin/sh\nmain() {\n\t. ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\nmain() {\n\ttrue;. ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\nmain() {\n\tX=1 . ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\nmain() {\n\teval '.' ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\nif [ -n \"$N\" ]; then\n\tx=`[[ a =~ b ]] || echo n`\n\techo \"$x\"\nfi\n",
        "#!/bin/bash\nif [ -n \"$N\" ]; then\n\tx=`echo \"${N^^}\"`\n\techo \"$x\"\nfi\n",
        "#!/bin/bash\n# shellcheck enable=require-variable-braces\nprog=a\necho $\"Start `date` $prog: \"\n",
        "#!/bin/sh\ntail -n 2 \"$0\"\nexit 0\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nx=`echo }{`\necho \"$x\"\n",
        "#!/bin/bash\ny=`>o fi`\necho \"$y\"\n",
        "# shellcheck shell=sh enable=require-variable-braces\nx=a\necho \"$x[1]\" \"$x:h\"\n",
        "#!/bin/sh\n.</dev/null ./rc; x=`foo`; echo \"$x\"\n",
        "#!/bin/bash\nBASH_ALIASES[a]=b; x=`a`\necho \"$x\"\n",
        "#!/bin/sh\nx=`echo a[b | cut -d\"[\" -f1`\necho \"$x\"\n",
        "#!/bin/sh\nx=`echo a <2>&1`\necho \"$x\"\n",
        "#!/bin/bash\necho 5\\\" x$\"Hello `date`\"\n",
        "#!/bin/sh\nexec cat<\"$0\"\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nexec >log;exit\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nexit;: data\nuse `make install` to\ninstall\n",
        "#!/bin/bash\nx=`echo \"${N[${i}]^^}\"`\necho \"$x\"\n",
        "#!/bin/bash\necho '\"\\\"'x$\"Hello `date`\"\n",
        "#!/bin/sh\nx=`echo a | xargs -I { } echo c`\necho \"$x\"\n",
        "#!/bin/bash\nx=`\ndie\n`\necho \"$x\"\n",
        "#!/bin/ksh\nx=`echo }`\necho \"$x\"\n",
        "#!/bin/mksh\nf() { echo \"`hi`\"; }\nalias hi='echo hello'\nf\n",
        "#!/bin/bash\nx=`true\necho $LINENO`\necho \"$x\"\n",
        "#!/bin/bash\n# shellcheck enable=require-variable-braces\necho $x{a,b} $a{1..3} {$a,$b}c $x\\\n{a,b}\n",
        "#!/bin/sh\nsed '1,2d' \"$0\"; exit 0\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nmain() {\n\ttail -n 2 \"$0\"\n\texit 0\n}\nmain \"$@\"\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nmain() {\n\texec tail -n 2 \"$0\"\n}\nmain; echo no\nuse `make install` to\ninstall\n",
        "#!/bin/sh\n{\n\ttail -n 2 \"$0\"\n\texit 0\n}\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nexec >log&exit\nuse `make install` to\ninstall\n",
        "#!/bin/sh\ntrue; exec tail -n 2 \"$0\"\nuse `make install` to\ninstall\n",
        "#!/bin/sh\ntail -n 2 \"$0\" && exit 0 || exit 1\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nif [ \"$1\" ]; then\n\texec cat \"$0\"\nelse\n\texit 2\nfi\nuse `make install` to\ninstall\n",
        "#!/bin/sh\ncase $1 in\na) exec cat \"$0\" ;;\n*) exit 1 ;;\nesac\nuse `make install` to\ninstall\n",
        "#!/bin/bash\n# shellcheck extended-analysis=false\ntrue; exit\nuse `make install` to\ninstall\n",
        "#!/bin/ksh\nx=`echo a | xargs -I {\t} echo c`\necho \"$x\"\n",
        "#!/bin/bash\nx=`echo a | xargs -I {\t} echo c`\necho \"$x\"\n",
        "#!/bin/bash\nx=`echo \"it's\" | xargs -I { } echo c`\necho \"$x\"\n",
        "#!/bin/bash\necho '\"'x$\"Hello `date`\"\n",
        "#!/bin/bash\necho \"a\nb\"x$\"Hello `date`\"\n",
        "#!/bin/bash\necho $\\\n\"Hello `date`\"\n",
        "#!/bin/sh\ntail -n 2 \"$0\" || exit 1 && exit 0\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nsed 1,2d \"$0\" && exit\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nfor f in \"$0\"; do\n\ttail -n 2 \"$f\"\n\texit\ndone\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nset -e\ntail -n 3 <\"$0\"\nfalse\nuse `make install` to\ninstall\n",
        "#!/bin/sh\nme=$0\ntail -n 2 \"$me\" && exit\nuse `make install` to\ninstall\n",
        "#!/bin/bash\nif true; then\n\tcommand sed 1,4d \"${BASH_SOURCE[0]}\"\n\texit\nfi\nuse `make install` to\ninstall\n",
        "#!/bin/bash\n# shellcheck enable=require-variable-braces\nname=Bob\necho \"${1:-\"$name\\nBye\"}\"\n",
        "#!/bin/bash\n# shellcheck enable=require-variable-braces\nname=Bob\necho \"${1:-$name\"\"x}\"\n",
        "#!/bin/bash\n# shellcheck enable=require-variable-braces\nname=Bob\necho \"${1:-$name$'x'}\"\n",
        "#!/bin/bash\n# shellcheck enable=require-variable-braces\nname=Bob\necho \"${1:-$name\"\\b\"}\"\n",
    ] {
        let dir = project(&[("a b.sh", script)]);
        let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
        let after = std::fs::read_to_string(dir.path().join("a b.sh")).unwrap();
        assert_eq!(after, script, "{output:?}");
    }
}

#[test]
fn lint_fix_edits_the_right_place_behind_a_byte_order_mark() {
    for returns in ["\n", "\r\n"] {
        let script = "\u{feff}#!/bin/bash\necho \"é `date`\"\n".replace('\n', returns);
        let dir = project(&[("a.sh", &script)]);
        let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
        let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
        assert_eq!(after, script.replace("`date`", "$(date)"), "{output:?}");
    }
}

#[test]
fn a_long_line_with_many_findings_takes_linear_time() {
    let line = format!("a=({})\n", "$b ".repeat(20_000));
    let dir = project(&[(
        "a.sh",
        &format!("#!/bin/bash\nb=$1\n{line}echo \"${{a[@]}}\"\n"),
    )]);
    let started = std::time::Instant::now();
    let output = command(dir.path(), &["lint", "--format", "json"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.matches("shellcheck/SC2206").count() >= 20_000);
    assert!(text.len() < 20_000 * 1_000, "{}", text.len());
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}

#[test]
fn options_for_the_official_linter_are_named_and_not_used() {
    let dir = project(&[("a.sh", "#!/bin/sh\necho $1\n")]);
    let output = command(dir.path(), &["lint"])
        .env("SHELLCHECK_OPTS", "-e SC2086")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("SC2086"), "{shown}");
    assert_eq!(errors(&output).matches("SHELLCHECK_OPTS").count(), 1);
}

#[test]
fn a_very_large_script_is_skipped_with_a_warning() {
    let large = format!("#!/bin/sh\nexit 0\n{}\n", "A".repeat(11 << 20));
    let dir = project(&[("a.sh", "#!/bin/sh\necho $1\n"), ("b.sh", &large)]);
    let output = command(dir.path(), &["lint"]).output().unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("a.sh"));
    let warnings = errors(&output);
    assert!(
        warnings.contains("skipped") && warnings.contains("b.sh"),
        "{warnings}"
    );
}

#[test]
fn a_comment_about_a_definition_does_not_hide_a_script() {
    let script = "x=$1\necho $x\n#define the colours used below\n";
    let dir = project(&[("lib.sh", script)]);
    let output = command(dir.path(), &["lint"]).output().unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("SC2086"), "{shown}");
}

#[test]
fn deep_nesting_is_still_checked() {
    let script = format!(
        "#!/bin/bash\n{}echo $1{}\n",
        "(".repeat(900),
        ")".repeat(900)
    );
    let dir = project(&[("a.sh", &script.replace("((", "( ("))]);
    let output = command(dir.path(), &["lint"]).output().unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("SC2086"), "{shown} {}", errors(&output));
}

#[test]
fn a_script_that_cannot_be_replaced_does_not_stop_the_others() {
    let script = "#!/bin/sh\nx=`date`\necho \"$x\"\n";
    let dir = project(&[("a.sh", script), ("b.sh", script), ("c.sh", script)]);
    let locked = dir.path().join("b.sh");
    let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked, permissions).unwrap();
    if std::fs::OpenOptions::new()
        .write(true)
        .open(&locked)
        .is_ok()
    {
        return;
    }
    let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
    let after = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    let fixed = script.replace("`date`", "$(date)");
    assert_eq!(after("a.sh"), fixed);
    assert_eq!(after("b.sh"), script);
    assert_eq!(after("c.sh"), fixed);
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        errors(&output)
    );
    assert!(
        shown.contains("b.sh") && shown.contains("cannot write"),
        "{shown}"
    );
    assert!(shown.contains("SC2006"), "{shown}");
    let named = command(dir.path(), &["lint", "--fix", "b.sh"])
        .output()
        .unwrap();
    assert_eq!(named.status.code(), Some(2), "{named:?}");
}

#[test]
fn valid_scripts_that_shfmt_refuses_are_linted() {
    for line in [
        "z=`cat f; [[ -n $v ]]`",
        "cat <<\"$x\"\na\n$x",
        "cat <<`x`\na\n`x`",
        "z=`echo \\`[[ -n $v ]]\\``",
        "cat <<$(x)\na $v\n$(x)",
        "cat <<E$v\na\nE$v",
        "cat <<-${x}\n\t$v\n\t${x}",
    ] {
        let dir = project(&[("a.sh", &format!("#!/bin/bash\nv=2\n{line}\necho $1 $v\n"))]);
        let output = command(dir.path(), &["lint"]).output().unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(
            shown.contains("SC2086"),
            "{line}: {shown} {}",
            errors(&output)
        );
    }
}

#[test]
fn a_letter_after_a_variable_does_not_stop_the_other_fixes() {
    let script = "#!/bin/bash\n# shellcheck enable=require-variable-braces\nx=1\necho \"$x\u{e9}\" \"`date`\"\n";
    let dir = project(&[("a.sh", script)]);
    let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
    let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
    assert_eq!(after, script.replace("`date`", "$(date)"), "{output:?}");
}

#[test]
fn deep_nesting_of_any_kind_ends_without_a_crash() {
    let nested = |open: &str, middle: &str, close: &str, count: usize| {
        format!(
            "#!/bin/bash\n{}{middle}{}\n",
            open.repeat(count),
            close.repeat(count)
        )
    };
    for script in [
        format!(
            "#!/bin/bash\n[[ {}-n a{} ]]\n",
            "( ".repeat(60_000),
            " )".repeat(60_000)
        ),
        nested("coproc ", "a", "", 60_000),
        format!(
            "#!/bin/bash\necho {}b{}\n",
            "{a,".repeat(60_000),
            "}".repeat(60_000)
        ),
        format!(
            "#!/bin/bash\necho {}1{}\n",
            "${a[".repeat(40),
            "]}".repeat(40)
        ),
    ] {
        let dir = project(&[("a.sh", &script), ("b.sh", "#!/bin/sh\necho $1\n")]);
        let output = command(dir.path(), &["lint"]).output().unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(shown.contains("SC2086"), "{shown} {}", errors(&output));
    }
}

#[test]
fn a_delimiter_with_a_pattern_is_formatted() {
    let script = "#!/bin/bash\ncat <<@(a)\nfoo\n\necho   b\n";
    let dir = project(&[("a.sh", script)]);
    let output = command(dir.path(), &["fmt"]).output().unwrap();
    assert!(output.status.success(), "{}", errors(&output));
}

#[test]
fn a_script_that_names_its_folder_is_still_fixed() {
    let script = "#!/bin/sh\n# see . and source\nfind . -name x\ncd .\nx=`date`\necho \"$x\"\n";
    let dir = project(&[("a.sh", script)]);
    let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
    let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
    assert_eq!(after, script.replace("`date`", "$(date)"), "{output:?}");
}

#[test]
fn a_key_with_brackets_is_linted() {
    for line in [
        "m[\"]]\"]=1",
        "m[']]']+=1",
        "m=([\"]]\"]=1)",
        "m[\"a]]b\"]=1",
    ] {
        let dir = project(&[(
            "a.sh",
            &format!("#!/bin/bash\ndeclare -A m\n{line}\necho $1 \"${{m[*]}}\"\n"),
        )]);
        let output = command(dir.path(), &["lint"]).output().unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(
            shown.contains("SC2086"),
            "{line}: {shown} {}",
            errors(&output)
        );
    }
}

#[test]
fn common_commands_do_not_stop_the_fixes() {
    for line in [
        "exec 2>&1",
        "exec > log 2>&1",
        "exit=1",
        "echo b \"a$\" b",
        "echo `echo \"${y}\" | cut -d, -f1`",
        "ps | grep `awk 'NR == 1 { print $1 }' f`",
    ] {
        let script = format!("#!/bin/sh\ny=a\n{line}\nx=`date`\necho \"$x\"\n");
        let dir = project(&[("a.sh", &script)]);
        let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
        let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
        assert!(after.contains("x=$(date)"), "{after} {output:?}");
        assert_eq!(after.matches('`').count(), 0, "{after}");
    }
}

#[test]
fn many_quoted_patterns_on_one_line_take_linear_time() {
    let script = format!("#!/bin/sh\necho {}\n", "\"^a$\" ".repeat(100_000));
    let dir = project(&[("a.sh", &script)]);
    let started = std::time::Instant::now();
    let output = command(dir.path(), &["lint"]).output().unwrap();
    assert!(output.status.code().is_some(), "{output:?}");
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn a_shell_from_the_settings_file_counts_for_the_fixes() {
    let script = "x=`date`\necho \"$x\"\n";
    let dir = project(&[("a.sh", script), (".shellcheckrc", "shell=ksh\n")]);
    drop(command(dir.path(), &["lint", "--fix"]).output().unwrap());
    let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
    assert_eq!(after, script);
}

#[test]
fn editorconfig_can_leave_scripts_alone() {
    let text = "if true; then\n      echo a\nfi\n";
    let spaced = "if true; then\n  echo a\nfi\n";
    let rules = "root = true\n[*]\nindent_style = space\nindent_size = 2\n";
    for settings in ["", "[fmt.shell]\nindent = 2\n"] {
        let dir = project(&[
            ("rasp.toml", settings),
            (".editorconfig", rules),
            ("made here/a.sh", text),
            ("made here/broken.sh", "if true; then\n"),
            ("made here/kept.sh", text),
            ("language.bash", text),
            ("upper.sh", text),
        ]);
        let fmt = |target: &str| {
            let output = command(dir.path(), &["fmt", target])
                .env_remove("RASP_NO_CACHE")
                .env("RASP_CACHE_DIR", dir.path().join(".cache"))
                .output()
                .unwrap();
            (output.status.code(), errors(&output))
        };
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(fmt("made here/broken.sh").0, Some(2));
        assert_eq!(fmt("made here/a.sh").0, Some(0));
        assert_eq!(read("made here/a.sh"), spaced);
        std::fs::write(dir.path().join("made here/a.sh"), text).unwrap();
        std::fs::write(
            dir.path().join(".editorconfig"),
            format!(
                "{rules}[made here/**]\nignore = true\n[kept.sh]\nignore = false\n[[bash]]\nignore = true\n[upper.sh]\nignore = TRUE\n"
            ),
        )
        .unwrap();
        for _ in 0..2 {
            assert_eq!(fmt("."), (Some(0), String::new()), "{settings}");
            assert_eq!(read("made here/a.sh"), text, "{settings}");
            assert_eq!(read("made here/broken.sh"), "if true; then\n");
            for name in ["made here/kept.sh", "language.bash", "upper.sh"] {
                assert_eq!(read(name), spaced, "{name} {settings}");
            }
        }
    }
}

#[test]
fn a_script_that_may_go_on_is_still_fixed() {
    for before in [
        "[ \"$1\" ] || exit 1",
        "if [ \"$1\" ]; then\nexit 1\nfi",
        "usage() {\nexit 1\n}\n[ \"$1\" ] || usage",
        "check() {\n\t[ \"$1\" ] && return\n\texit 1\n}\ncheck \"$1\"",
        "case $1 in\na) exit 1 ;;\nesac",
        "exec >log 2>&1",
        "(exit 1)",
        "exit 1 &",
        "grep 'a$' \"$1\" | grep \"b$\"",
        "awk '{ print $1 }' \"$1\"",
        "echo \"usage: $0\" \"$(basename \"$0\")\"",
        "[ \"$1\" ] || exec sh \"$0\" again",
        "case $0 in */*) ;; esac",
        "usage() {\n\techo usage\n\texit 1\n}\ncase $1 in\n-x)\n\tusage\n\texit 1\n\t;;\nesac",
        "die() { exit 1; }\nf() {\n\tdie\n\treturn 1\n}\n[ \"$1\" ] || f",
        "f() {\n\treturn 0\n\techo old\n}\nf",
        "(\n\texit 1\n\techo no\n)",
        "true | exit",
        "die() { exit 1; }\ndie() { echo no; }\ndie",
    ] {
        let script = format!("#!/bin/sh\n{before}\nx=`date`\necho \"$x\"\n");
        let dir = project(&[("a.sh", &script)]);
        let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
        let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
        assert_eq!(after, script.replace("`date`", "$(date)"), "{output:?}");
    }
}

#[test]
fn a_section_for_all_shells_can_leave_scripts_alone() {
    let text = "if true; then\n      echo a\nfi\n";
    let dir = project(&[
        (".editorconfig", "root = true\n[[shell]]\nignore = true\n"),
        ("a.sh", text),
        ("b.bash", text),
    ]);
    let output = command(dir.path(), &["fmt", "--check"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[test]
fn settings_that_cannot_be_read_stop_the_check_of_their_scripts() {
    let script = "#!/bin/sh\nx=`date`\necho \"$x\"\n";
    let dir = project(&[
        ("a/x.sh", script),
        ("b/x.sh", script),
        ("a/.shellcheckrc", "disable=SC2006\n"),
    ]);
    let settings = dir.path().join("a/.shellcheckrc");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    if std::fs::read(&settings).is_ok() {
        return;
    }
    let output = command(dir.path(), &["lint", "--fix", "a/x.sh", "b/x.sh"])
        .output()
        .unwrap();
    let after = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(after("a/x.sh"), script);
    assert_eq!(after("b/x.sh"), script.replace("`date`", "$(date)"));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let shown = [
        errors(&output),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ]
    .concat();
    assert!(shown.contains(".shellcheckrc"), "{shown}");
}

#[test]
fn a_folder_named_like_the_settings_file_is_passed_over() {
    let dir = project(&[("a.sh", "echo   a\n")]);
    std::fs::create_dir_all(dir.path().join(".editorconfig")).unwrap();
    let output = command(dir.path(), &["fmt"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
    assert_eq!(after, "echo a\n");
}

#[test]
fn a_shebang_that_moves_to_the_first_line_still_settles_in_one_run() {
    let settings = "[[bash]]\nindent_style = space\nindent_size = 4\n\n[[zsh]]\nindent_style = space\nindent_size = 2\n";
    let dir = project(&[
        (".editorconfig", settings),
        ("a.sh", "\n#!/bin/zsh\nif a; then\nb\nfi\n"),
    ]);
    let run = |arguments: &[&str]| command(dir.path(), arguments).output().unwrap();
    let formatted = run(&["fmt"]);
    assert_eq!(formatted.status.code(), Some(0), "{}", errors(&formatted));
    let text = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
    assert_eq!(text, "#!/bin/zsh\nif a; then\n  b\nfi\n");
    let again = run(&["fmt", "--check"]);
    assert_eq!(again.status.code(), Some(0), "{}", errors(&again));
}
