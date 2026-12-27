use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official {name} binary in CI"
    );
    None
}

fn rasp(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env_remove("RASP_SHELLCHECK")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    dir
}

const SCRIPTS: &[(&str, &str)] = &[
    (
        "deploy.sh",
        "#!/bin/sh\nset -e\nif [ $1 = prod ];then\necho   deploying `date`\nfi\nfor f in *.txt ; do cat $f|wc -l; done\n",
    ),
    (
        "lib/util.bash",
        "#!/usr/bin/env bash\nfunction greet ( ) {\n  local name=$1\n    echo \"hi $name\"\n}\ncase \"$1\" in\nstart) greet world;;\n*) exit 1 ;;\nesac\narr=( a b   c )\necho ${arr[@]}\ncat <<EOF\n  keep   this\nEOF\n",
    ),
    (
        "scripts/check.ksh",
        "x=1\nwhile [[ $x -lt 3 ]]\ndo\nx=$((x+1))\ndone\nread line\necho $line >  out.txt 2>&1\n",
    ),
    (
        "test/run.bats",
        "#!/usr/bin/env bats\n@test \"adds\" {\n  result=\"$(echo 2+2 | bc)\"\n    [ \"$result\" -eq 4 ]\n}\n",
    ),
];

fn shfmt_output(shfmt: &Path, root: &Path, rel: &str, text: &str, flags: &[&str]) -> String {
    let mut child = Command::new(shfmt)
        .args(flags)
        .arg(format!("--filename={}", root.join(rel).display()))
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "shfmt failed on {rel}");
    String::from_utf8(output.stdout).unwrap()
}

fn check_fmt(config: &str, editorconfig: Option<&str>, flags: &[&str]) {
    let Some(shfmt) = official("RASP_PARITY_SHFMT", "shfmt") else {
        return;
    };
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("rasp.toml"), config).unwrap();
    if let Some(editorconfig) = editorconfig {
        std::fs::write(root.join(".editorconfig"), editorconfig).unwrap();
    }
    let mut expected = Vec::new();
    for (rel, text) in SCRIPTS {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        expected.push((rel, shfmt_output(&shfmt, &root, rel, text, flags)));
    }
    let output = rasp(&root, &["fmt", "--check", "."]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "unformatted scripts fail --check: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, want) in expected {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(got, want, "{rel} differs from shfmt");
    }
    let output = rasp(&root, &["fmt", "--check", "."]);
    assert!(
        output.status.success(),
        "formatted scripts pass --check: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn fmt_matches_shfmt_defaults() {
    check_fmt("", None, &[]);
}

#[test]
fn fmt_matches_shfmt_with_rasp_options() {
    check_fmt(
        "[fmt.shell]\nindent = 2\nswitch_case_indent = true\nspace_redirects = true\nbinary_next_line = true\n",
        None,
        &["-i=2", "-ci", "-sr", "-bn"],
    );
}

#[test]
fn fmt_matches_shfmt_with_editorconfig() {
    check_fmt(
        "",
        Some(
            "root = true\n[*]\nindent_style = space\nindent_size = 4\n[*.bash]\nswitch_case_indent = true\n",
        ),
        &[],
    );
}

#[test]
fn fmt_leaves_files_editorconfig_tells_shfmt_to_ignore() {
    let Some(shfmt) = official("RASP_PARITY_SHFMT", "shfmt") else {
        return;
    };
    let text = "if true; then\n      echo a\nfi\n";
    for (config, flags) in [("", &[][..]), ("[fmt.shell]\nindent = 4\n", &["-i=4"][..])] {
        let dir = project();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("rasp.toml"), config).unwrap();
        std::fs::write(
            root.join(".editorconfig"),
            "root = true\n[*.sh]\nindent_style = space\nindent_size = 2\n[generated/**]\nignore = true\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("generated")).unwrap();
        for rel in ["run.sh", "generated/run.sh"] {
            std::fs::write(root.join(rel), text).unwrap();
        }
        let listed = Command::new(&shfmt)
            .args(flags)
            .args(["-l", "."])
            .current_dir(&root)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&listed.stdout).trim(),
            "run.sh",
            "shfmt skips the ignored script"
        );
        for target in [".", "generated/run.sh"] {
            let output = rasp(&root, &["fmt", target]);
            assert!(
                output.status.success(),
                "rasp fmt failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                std::fs::read_to_string(root.join("generated/run.sh")).unwrap(),
                text,
                "the ignored script is left as it was"
            );
        }
        assert_eq!(
            std::fs::read_to_string(root.join("run.sh")).unwrap(),
            shfmt_output(&shfmt, &root, "run.sh", text, flags),
            "the other script is formatted"
        );
    }
}

#[test]
fn an_ignored_script_that_shfmt_cannot_parse_stays_as_it_is() {
    if official("RASP_PARITY_SHFMT", "shfmt").is_none() {
        return;
    }
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join(".editorconfig"),
        "root = true\n[generated/**]\nignore = true\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("generated")).unwrap();
    for rel in ["generated/half.sh", "half.sh"] {
        std::fs::write(root.join(rel), "if true; then\n").unwrap();
    }
    let ignored = rasp(&root, &["fmt", "generated"]);
    assert_eq!(
        ignored.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ignored.stdout)
    );
    let read = std::fs::read_to_string(root.join("generated/half.sh")).unwrap();
    assert_eq!(read, "if true; then\n");
    assert_eq!(rasp(&root, &["fmt", "half.sh"]).status.code(), Some(2));
}

type Key = (String, u64, u64, u64, u64, String);

fn shellcheck_findings(shellcheck: &Path, root: &Path) -> BTreeSet<Key> {
    let rels: Vec<&str> = SCRIPTS.iter().map(|(rel, _)| *rel).collect();
    shellcheck_findings_in(shellcheck, root, &rels)
}

fn shellcheck_findings_in(shellcheck: &Path, root: &Path, rels: &[&str]) -> BTreeSet<Key> {
    let output = Command::new(shellcheck)
        .arg("--format=json1")
        .args(rels)
        .current_dir(root)
        .output()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["comments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["file"].as_str().unwrap().to_owned(),
                c["line"].as_u64().unwrap(),
                c["column"].as_u64().unwrap(),
                c["endLine"].as_u64().unwrap(),
                c["endColumn"].as_u64().unwrap(),
                format!("shellcheck/SC{}", c["code"]),
            )
        })
        .collect()
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    let output = rasp(root, &["lint", "--output-format", "json", "."]);
    assert!(
        output.status.code().is_some_and(|code| code < 2),
        "rasp lint failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["end_line"].as_u64().unwrap(),
                d["end_column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_script_that_shellcheck_can_read_can_be_formatted() {
    let Some(shellcheck) = official("RASP_PARITY_SHELLCHECK", "shellcheck") else {
        return;
    };
    let names = ["a.sh", "a.bash", "a.ksh", "a.mksh", "a.bats"];
    let firsts = [
        "",
        "#!/bin/sh\n",
        "#!/bin/bash\n",
        "#!/bin/dash\n",
        "#!/bin/ksh\n",
        "#!/usr/bin/env ksh93\n",
        "#!/bin/busybox sh\n",
        "#!/bin/sh\n# shellcheck shell=ksh\n",
        "#!/bin/sh\n# shellcheck shell=bash\n",
    ];
    let bodies = [
        "a=(1   2)\necho \"${a[@]}\"\n",
        "echo   \"${ date; }\"\n",
        "f() { local   x; x=1; echo \"$x\"; }\nf\n",
    ];
    let dir = project();
    let root = dir.path();
    let mut read = 0;
    for (name, first) in names
        .iter()
        .flat_map(|name| firsts.iter().map(move |first| (name, first)))
    {
        for (at, body) in bodies.iter().enumerate() {
            std::fs::write(root.join(name), format!("{first}{body}")).unwrap();
            let findings = shellcheck_findings_in(&shellcheck, root, &[name]);
            if !findings.is_empty() {
                continue;
            }
            read += 1;
            let output = rasp(root, &["fmt", "--no-cache", name]);
            assert!(output.status.success(), "{name} {first} {at}: {output:?}");
        }
        std::fs::remove_file(root.join(name)).unwrap();
    }
    assert!(read > 60, "{read}");
}

fn lint_project() -> tempfile::TempDir {
    let dir = project();
    for (rel, text) in SCRIPTS {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    dir
}

#[test]
fn lint_matches_shellcheck() {
    let Some(shellcheck) = official("RASP_PARITY_SHELLCHECK", "shellcheck") else {
        return;
    };
    let dir = lint_project();
    let root = dir.path().canonicalize().unwrap();
    let want = shellcheck_findings(&shellcheck, &root);
    assert!(!want.is_empty(), "the corpus triggers shellcheck");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn scripts_that_source_each_other_are_linted_as_in_one_run() {
    let Some(shellcheck) = official("RASP_PARITY_SHELLCHECK", "shellcheck") else {
        return;
    };
    let dir = project();
    let mut scripts = vec![
        (
            "lib/common.sh".to_owned(),
            "#!/bin/bash\nshared=1\nunset_here() { echo $1; }\n. lib/Deep.bash\n".to_owned(),
        ),
        (
            "lib/Deep.bash".to_owned(),
            "deep=2\n. lib/common.sh\n".to_owned(),
        ),
        (
            "lib/with space.sh".to_owned(),
            "spaced=3\ncd /tmp\n".to_owned(),
        ),
    ];
    for n in 0..60 {
        let source = match n % 5 {
            0 => "source lib/common.sh",
            1 => ". ./lib/common.sh",
            2 => "# shellcheck source=lib/Deep.bash\n. \"$DIR/x\"",
            3 => "source 'lib/with space.sh'",
            _ => "source lib/missing.sh",
        };
        scripts.push((
            format!("run/{n}.sh"),
            format!(
                "#!/bin/bash\n{source}\necho $shared \"$deep\" \"$spaced\" \"$other\"\n{}",
                "echo $((n + 1))\n".repeat(n)
            ),
        ));
    }
    for (rel, text) in &scripts {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let root = dir.path().canonicalize().unwrap();
    let rels: Vec<&str> = scripts.iter().map(|(rel, _)| rel.as_str()).collect();
    let want = shellcheck_findings_in(&shellcheck, &root, &rels);
    let rules: BTreeSet<&str> = want.iter().map(|key| key.5.as_str()).collect();
    assert!(rules.contains("shellcheck/SC2154"), "{rules:?}");
    assert!(rules.contains("shellcheck/SC1091"), "{rules:?}");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn a_mistake_in_shellcheckrc_is_reported_once() {
    if official("RASP_PARITY_SHELLCHECK", "shellcheck").is_none() {
        return;
    }
    let dir = project();
    for name in ["a.sh", "b.sh"] {
        std::fs::write(dir.path().join(name), "#!/bin/bash\necho hi\n").unwrap();
    }
    std::fs::write(dir.path().join(".shellcheckrc"), "unknown-key=all\n").unwrap();
    let output = rasp(dir.path(), &["lint", "."]);
    let shown = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert_eq!(shown.matches("SC1107").count(), 1, "{shown}");
}

#[test]
fn lint_respects_shellcheckrc_and_rasp_rules() {
    let Some(shellcheck) = official("RASP_PARITY_SHELLCHECK", "shellcheck") else {
        return;
    };
    let dir = lint_project();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join(".shellcheckrc"), "disable=SC2086\n").unwrap();
    let want = shellcheck_findings(&shellcheck, &root);
    assert!(
        want.iter().all(|k| k.5 != "shellcheck/SC2086"),
        "rc applies"
    );
    assert_eq!(rasp_findings(&root), want);
    std::fs::write(
        root.join("rasp.toml"),
        "[rules]\n\"shellcheck/SC2006\" = \"off\"\n",
    )
    .unwrap();
    let filtered: BTreeSet<Key> = want
        .into_iter()
        .filter(|k| k.5 != "shellcheck/SC2006")
        .collect();
    assert_eq!(rasp_findings(&root), filtered);
}

fn lint_fix(script: &str) -> Option<String> {
    drop(official("RASP_PARITY_SHELLCHECK", "shellcheck")?);
    let dir = project();
    let path = dir.path().join("fixed.sh");
    std::fs::write(&path, script).unwrap();
    drop(rasp(dir.path(), &["lint", "--fix", "fixed.sh"]));
    Some(std::fs::read_to_string(path).unwrap())
}

#[test]
fn lint_fix_applies_shellcheck_fixes() {
    let Some(fixed) = lint_fix("#!/bin/sh\necho \"today: `date +%d`\"\n") else {
        return;
    };
    assert_eq!(fixed, "#!/bin/sh\necho \"today: $(date +%d)\"\n");
}

#[cfg(unix)]
#[test]
fn lint_fix_keeps_what_a_script_does() {
    let script = r#"#!/bin/sh
files="a b"
name="My File.xib"
printf '%s\n' $files
echo "`basename \"$name\" .xib`.nib"
echo `(echo one; echo two)`
echo `echo three # four
`
cd "$1"
echo five
"#;
    let Some(fixed) = lint_fix(script) else {
        return;
    };
    let run = |text: &str| {
        let output = Command::new("sh")
            .args(["-c", text, "sh", "/missing"])
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(run(script), "a\nb\nMy File.nib\none two\nthree\nfive\n");
    assert_eq!(run(&fixed), run(script), "{fixed}");
}

fn lint_fix_all(scripts: &[String]) -> Option<Vec<String>> {
    drop(official("RASP_PARITY_SHELLCHECK", "shellcheck")?);
    let dir = project();
    let path = |at: usize| dir.path().join(format!("a {at}.sh"));
    for (at, script) in scripts.iter().enumerate() {
        std::fs::write(path(at), script).unwrap();
    }
    drop(rasp(dir.path(), &["lint", "--fix", "."]));
    let read = |at| std::fs::read_to_string(path(at)).unwrap();
    Some((0..scripts.len()).map(read).collect())
}

#[test]
fn lint_fix_leaves_backquotes_that_another_place_reads_differently() {
    let scripts = [
        "#!/bin/bash\nf() {\n\tshopt -s extglob\n\techo \"`echo !(*.txt)`\"\n}\nf\n",
        "#!/bin/sh\nif [ -n \"$BASH\" ]; then\n\techo \"`function f { echo f; }; f`\"\nfi\n",
        "#!/bin/bash\nx=`coproc cat`\necho \"$x\"\n",
        "#!/bin/bash\nif [ -n \"$N\" ]; then\n\tx=`echo b; time`\n\techo \"$x\"\nfi\n",
        "#!/bin/sh\necho \"a$\\\n`echo b`\"\n",
        "#!/bin/sh\nmain() {\n\t. ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\nmain() {\n\ttrue;. ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\nmain() {\n\tX=1 . ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\nmain() {\n\teval '.' ./lib.sh\n\techo \"`hi`\"\n}\nmain\n",
        "#!/bin/sh\n.</dev/null ./rc; x=`foo`; echo \"$x\"\n",
        "#!/bin/bash\nBASH_ALIASES[a]=b; x=`a`\necho \"$x\"\n",
        "#!/bin/mksh\nf() { echo \"`hi`\"; }\nalias hi='echo hello'\nf\n",
        "#!/bin/sh\nif [ -n \"$N\" ]; then\n\tx=`[[ a =~ b ]] || echo n`\n\techo \"$x\"\nfi\n",
        "#!/bin/sh\nx=`echo }{`\necho \"$x\"\n",
        "#!/bin/ksh\nx=`echo }`\necho \"$x\"\n",
        "#!/bin/sh\nx=`echo a[b | cut -d\"[\" -f1`\necho \"$x\"\n",
        "#!/bin/sh\nx=`echo a | xargs -I { } echo c`\necho \"$x\"\n",
        "#!/bin/ksh\nx=`echo a | xargs -I {\t} echo c`\necho \"$x\"\n",
        "#!/bin/sh\nx=`echo a <2>&1`\necho \"$x\"\n",
    ]
    .map(str::to_owned);
    let Some(fixed) = lint_fix_all(&scripts) else {
        return;
    };
    assert_eq!(fixed, scripts);
}

#[test]
fn lint_fix_leaves_the_key_of_a_translation() {
    let scripts = [
        "prog=a\necho $\"Start `date` $prog: \"\n",
        "echo 5\\\" x$\"Hello `date`\"\n",
        "echo '\"\\\"'x$\"Hello `date`\"\n",
        "echo '\"'x$\"Hello `date`\"\n",
        "echo \"a\nb\"x$\"Hello `date`\"\n",
        "echo $\\\n\"Hello `date`\"\n",
        "echo \"$(echo $\"Hello `date`\")\"\n",
    ]
    .map(|script| format!("#!/bin/bash\n# shellcheck enable=require-variable-braces\n{script}"));
    let Some(fixed) = lint_fix_all(&scripts) else {
        return;
    };
    assert_eq!(fixed, scripts);
}

#[test]
fn lint_fix_leaves_a_script_that_reads_its_own_file() {
    let scripts = [
        "tail -n 2 \"$0\"\nexit 0",
        "exec cat<\"$0\"",
        "sed '1,2d' \"$0\"; exit 0",
        "main() {\n\ttail -n 2 \"$0\"\n\texit 0\n}\nmain \"$@\"",
        "main() {\n\texec tail -n 2 \"$0\"\n}\nmain; echo no",
        "{\n\ttail -n 2 \"$0\"\n\texit 0\n}",
        "true; exec tail -n 2 \"$0\"",
        "tail -n 2 \"$0\" && exit 0 || exit 1",
        "if [ \"$1\" ]; then\n\texec cat \"$0\"\nelse\n\texit 2\nfi",
        "case $1 in\na) exec cat \"$0\" ;;\n*) exit 1 ;;\nesac",
        "for f in \"$0\"; do\n\ttail -n 2 \"$f\"\n\texit\ndone",
        "set -e\ntail -n 3 <\"$0\"\nfalse",
        "me=$0\ntail -n 2 \"$me\" && exit",
        "text=\"$(sed 1,5d $0)\"\necho \"$text\"\nexit",
        "text=\"`sed 1,5d $0`\"\necho \"$text\"\nexit",
        "if true; then\n\tcommand sed 1,4d \"${BASH_SOURCE[0]}\"\n\texit\nfi",
        "cat <<END\ndon't\nEND\ntail -n 2 \"$0\"\nexit",
    ]
    .map(|script| format!("#!/bin/bash\n{script}\nuse `make install` to\ninstall\n"));
    let Some(fixed) = lint_fix_all(&scripts) else {
        return;
    };
    assert_eq!(fixed, scripts);
}

#[test]
fn lint_fix_goes_on_in_scripts_with_common_commands() {
    let scripts = [
        "exec > log 2>&1",
        "exit=1",
        "echo b \"a$\" b",
        "ps | grep `awk 'NR == 1 { print $1 }' f`",
        "echo `echo \"${HOME}\" | cut -d, -f1`",
        "[ \"$1\" ] || exit 1",
        "if [ \"$1\" ]; then\nexit 1\nfi",
        "usage() {\nexit 1\n}\n[ \"$1\" ] || usage",
        "case $1 in\na) exit 1 ;;\nesac",
        "(exit 1)",
        "grep 'a$' \"$1\" | grep \"b$\"",
        "awk '{ print $1 }' \"$1\"",
        "awk '{ print $0 }' \"$1\"",
        "awk '\n{ print $0 }\n' \"$1\"",
        "echo \"usage: $0\" \"$(basename \"$0\")\"",
        "echo \"usage: `basename $0` file\"",
        "me=\"${0##*/}\"",
        "cd \"$(dirname \"$0\")\" || exit",
        "[ \"$1\" ] || exec sh \"$0\" again",
        "[ \"$1\" ] || sudo \"$0\" again",
        "case $0 in */*) ;; esac",
        "# see . and source\nfind . -name x\ncd .",
        "x=`\ndate\n`",
        "x=`if true; then echo a; fi`",
    ]
    .map(|before| format!("#!/bin/sh\n{before}\nx=`date`\necho \"$x\"\n"));
    let Some(fixed) = lint_fix_all(&scripts) else {
        return;
    };
    for (fixed, script) in fixed.iter().zip(&scripts) {
        assert!(fixed.contains("x=$(date)"), "{script}");
        assert!(!fixed.contains('`'), "{fixed}");
    }
}

#[test]
fn lint_fix_in_bash_takes_no_account_of_aliases_from_other_files() {
    let script = "#!/bin/bash\n. ./lib.sh\nx=`date`\necho \"$x\"\n";
    let Some(fixed) = lint_fix(script) else {
        return;
    };
    assert_eq!(fixed, script.replace("`date`", "$(date)"));
}

#[test]
fn lint_fix_knows_the_shell_that_a_settings_file_names() {
    if official("RASP_PARITY_SHELLCHECK", "shellcheck").is_none() {
        return;
    }
    let script = "x=`date`\necho \"$x\"\n";
    let fixed = script.replace("`date`", "$(date)");
    for (settings, options, expected) in [
        ("shell=ksh\n", "", script),
        ("disable=SC1090\nshell=ksh\n", "", script),
        ("shell=bash\n", "-s ksh", script),
        ("shell=bash\n", "", &fixed),
    ] {
        let dir = project();
        let path = dir.path().join("in a/fixed.sh");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, script).unwrap();
        std::fs::write(dir.path().join(".shellcheckrc"), settings).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix", "."])
            .current_dir(dir.path())
            .env("SHELLCHECK_OPTS", options)
            .output()
            .unwrap();
        let after = std::fs::read_to_string(path).unwrap();
        assert_eq!(after, expected, "{settings} {options} {output:?}");
    }
}

#[test]
fn lint_fix_puts_braces_only_around_the_same_variable() {
    let head = "#!/bin/bash\n# shellcheck enable=require-variable-braces\nx=a\nn=a\n";
    let kept = [
        "echo $x{a,b} $x{1..3} {$x,$n}c $x\\\n{a,b}\n",
        "echo \"$\\\n$x\"\n",
        "echo \"${1:-$x\"_b\"}\"\n",
        "echo \"${1:-\"$n\\nBye\"}\"\n",
        "echo \"${1:-$n\"\"x}\"\n",
        "echo \"${1:-$n$'x'}\"\n",
        "echo \"${1:-$n\"\\b\"}\"\n",
        "echo \"$xé\"\n",
    ]
    .map(|line| format!("{head}{line}"));
    let changed = "echo \"$x,$n\" \"$x:b\" \"$x\\n\" \"$x\"\"b\" \"${1:-$x}\" {a,b}$x\n";
    let mut scripts = kept.to_vec();
    scripts.push(format!("{head}{changed}"));
    let Some(fixed) = lint_fix_all(&scripts) else {
        return;
    };
    assert_eq!(fixed[..kept.len()], kept);
    let braced = changed.replace("$x", "${x}").replace("$n", "${n}");
    assert_eq!(fixed[kept.len()], format!("{head}{braced}"));
}

#[test]
fn lint_fix_leaves_a_here_document_between_backticks() {
    for script in [
        "#!/bin/sh\nx=`cat <<EOF\nfoo\nEOF`\necho \"$x\"\n",
        "#!/bin/sh\nx=`cat <<-'EOF'\n\tisn't )\n\tEOF\n`\necho \"$x\"\n",
    ] {
        let Some(fixed) = lint_fix(script) else {
            return;
        };
        assert_eq!(fixed, script);
    }
    let fixed = lint_fix("#!/bin/bash\nx=`cat <<<\"$1\"`\necho \"$x\"\n");
    assert_eq!(
        fixed.as_deref(),
        Some("#!/bin/bash\nx=$(cat <<<\"$1\")\necho \"$x\"\n")
    );
}

#[test]
fn a_script_of_another_language_is_left_as_it_is() {
    let dir = project();
    let root = dir.path();
    let scripts = [
        ("one.sh", "#!/usr/bin/perl\nmy $x =   1;\nprint $x;\n"),
        ("two.sh", "#!/usr/bin/env -S node\nlet a  = `b`;\n"),
        ("three.bash", "#!/usr/bin/expect -f\nset timeout  5\n"),
    ];
    for (rel, text) in scripts {
        std::fs::write(root.join(rel), text).unwrap();
    }
    for args in [
        &["fmt", "one.sh", "two.sh", "three.bash"][..],
        &["fmt", "one.sh"],
    ] {
        let output = rasp(root, args);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let told = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            told.matches("its first line runs another program").count(),
            args.len() - 1,
            "{output:?}"
        );
    }
    drop(rasp(root, &["fmt", "."]));
    if official("RASP_PARITY_SHELLCHECK", "shellcheck").is_some() {
        drop(rasp(root, &["lint", "--fix", "."]));
    }
    for (rel, text) in scripts {
        assert_eq!(std::fs::read_to_string(root.join(rel)).unwrap(), text);
    }
}

#[test]
fn a_script_named_like_a_flag_is_linted_with_the_rest() {
    if official("RASP_PARITY_SHELLCHECK", "shellcheck").is_none() {
        return;
    }
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    for rel in ["-x.sh", "run.sh"] {
        std::fs::write(root.join(rel), "#!/bin/sh\necho $1\n").unwrap();
    }
    let paths: BTreeSet<String> = rasp_findings(&root).into_iter().map(|key| key.0).collect();
    assert_eq!(paths, ["-x.sh", "run.sh"].map(str::to_owned).into());
}

#[test]
fn a_script_without_a_first_line_for_a_shell_is_read_as_bash() {
    let Some(shfmt) = official("RASP_PARITY_SHFMT", "shfmt") else {
        return;
    };
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("with space")).unwrap();
    let body =
        "if [[ \"$MODE\" == \"on\" ]];then\nfiles=( a  b )\n  echo \"\u{e9} ${files[@]}\"\nfi";
    let scripts = [
        ("plain.sh", format!("{body}\n")),
        ("comment.sh", format!("# Upload.\n\n{body}\n")),
        ("with space/cut.sh", body.to_owned()),
        ("windows.sh", body.replace('\n', "\r\n") + "\r\n"),
        ("bash.sh", format!("#!/usr/bin/env bash\n{body}\n")),
    ];
    for (rel, text) in &scripts {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let expected: Vec<String> = scripts
        .iter()
        .map(|(rel, text)| shfmt_output(&shfmt, &root, rel, text, &[]))
        .collect();
    let output = rasp(&root, &["fmt", "."]);
    assert!(output.status.success(), "{output:?}");
    for ((rel, _), want) in scripts.iter().zip(expected) {
        assert_eq!(
            std::fs::read_to_string(root.join(rel)).unwrap(),
            want,
            "{rel}"
        );
    }
}

#[test]
fn a_bash_script_that_asks_for_sh_fails_and_says_what_to_change() {
    if official("RASP_PARITY_SHFMT", "shfmt").is_none() {
        return;
    }
    let dir = project();
    let root = dir.path();
    for (first, statement) in [
        ("#!/bin/sh", "[[ -s $HOME/env.sh ]] && . $HOME/env.sh"),
        ("#!/bin/sh -e", "here=\"${BASH_SOURCE[0]}\""),
        ("#! /usr/bin/env sh", "cat < <(date)"),
        ("#!/bin/sh\r", "files+=(a)\r"),
    ] {
        let text = format!("{first}\n\n{statement}\necho   done\n");
        std::fs::write(root.join("bundle.sh"), &text).unwrap();
        let output = rasp(root, &["fmt", "bundle.sh"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(
            shown.contains("start the script with #!/usr/bin/env bash if it needs bash"),
            "{shown}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("bundle.sh")).unwrap(),
            text
        );
    }
    std::fs::create_dir_all(root.join("my bash")).unwrap();
    for text in [
        "#!/bin/sh\nif true; then\n",
        "#!/bin/sh\necho ${%foo}\n",
        "#!/bin/mksh\ncat < <(date\n",
        "echo a |\n",
    ] {
        std::fs::write(root.join("my bash/bundle.sh"), text).unwrap();
        let output = rasp(root, &["fmt", "my bash/bundle.sh"]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(!shown.contains("start the script with"), "{shown}");
    }
}

#[test]
fn every_bash_script_that_asks_for_sh_in_one_run_says_what_to_change() {
    if official("RASP_PARITY_SHFMT", "shfmt").is_none() {
        return;
    }
    let dir = project();
    let root = dir.path();
    std::fs::create_dir_all(root.join("my scripts")).unwrap();
    let posix = "#!/bin/sh\n\n[[ -n $A ]] && echo   \u{e9}\n";
    let broken = "#!/bin/sh\nif true; then\n";
    for (rel, text) in [
        ("one.sh", posix),
        ("my scripts/two.sh", posix),
        ("broken.sh", broken),
        ("good.sh", "#!/bin/sh\necho   a\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let output = rasp(root, &["fmt", "."]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let shown = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        shown
            .matches("start the script with #!/usr/bin/env bash")
            .count(),
        2,
        "{shown}"
    );
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("one.sh"), posix);
    assert_eq!(read("my scripts/two.sh"), posix);
    assert_eq!(read("broken.sh"), broken);
    assert_eq!(read("good.sh"), "#!/bin/sh\necho a\n");
}
