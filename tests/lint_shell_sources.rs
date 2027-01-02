use std::path::Path;
use std::process::Command;

#[cfg(unix)]
#[path = "support/work.rs"]
mod work;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[cfg(unix)]
fn link(to: impl AsRef<Path>, at: impl AsRef<Path>) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

fn rasp(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json"])
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("SHELLCHECK_OPTS")
        .env_remove("XDG_CONFIG_HOME");
    if cfg!(unix) {
        _ = command.env("HOME", "/nonexistent");
    }
    command
}

fn report(command: &mut Command) -> serde_json::Value {
    read(&command.output().unwrap())
}

fn read(output: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stderr)))
}

fn rules(report: &serde_json::Value) -> Vec<(String, String)> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            let text = |key: &str| found[key].as_str().unwrap().replace('\\', "/");
            (text("path"), text("rule"))
        })
        .collect()
}

fn found(command: &mut Command) -> Vec<(String, String)> {
    let report = report(command);
    assert_eq!(report["summary"]["complete"], true, "{report}");
    rules(&report)
}

fn named(path: &str, rule: &str) -> (String, String) {
    (path.to_owned(), format!("shellcheck/{rule}"))
}

#[test]
fn a_sourced_script_is_followed_in_a_project_of_many_scripts() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    for at in 0..600 {
        let text = "#!/bin/sh\n. ./z/lib.sh\necho \"$from_lib\"\n";
        write(root, &format!("a/{at:03}.sh"), text);
    }
    write(root, "z/lib.sh", "#!/bin/sh\nfrom_lib=1\n");
    write(root, "z/last.sh", "#!/bin/sh\necho $1\n");
    assert_eq!(
        found(&mut rasp(root)),
        [named("z/last.sh", "SC2086"), named("z/lib.sh", "SC2034")]
    );
}

#[test]
fn a_sourced_script_is_followed_however_its_name_is_written() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, "my env.sh", "#!/bin/bash\nexport value=1\n");
    write(root, "z/lib.sh", "#!/bin/bash\nexport value=1\n");
    for (at, source) in [
        ". ./z/'lib'.sh; echo \"$value\"",
        ". \\\n  ./z/lib.sh; echo \"$value\"",
        "x=$(. \"./my env.sh\"; echo \"$value\"); echo \"$x\"",
        "echo \"foo\nbar\"; . './my env.sh'; echo \"$value\"",
        "# shellcheck source=z/lib.sh\n. \"$1\"; echo \"$value\"",
        "# shellcheck source=SCRIPTDIR/../z/lib.sh\n. \"$1/lib.sh\"; echo \"$value\"",
        ". $'z/l\\x69b.sh'; echo \"$value\"",
    ]
    .iter()
    .enumerate()
    {
        for (hidden, head) in ["", "# shellcheck disable=SC1091\n"].iter().enumerate() {
            let text = format!("#!/bin/bash\n{head}true\n{source}\n");
            write(root, &format!("a/{at}-{hidden}.sh"), &text);
        }
    }
    assert_eq!(found(&mut rasp(root)), []);
}

#[test]
fn a_followed_script_counts_though_the_rule_about_missing_ones_is_off() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(
        root,
        "my env.sh",
        "#!/bin/bash\nexport target=\"$HOME/a b\"\n",
    );
    let source = "# shellcheck disable=SC1091\n. './my env.sh'";
    let text = format!("#!/bin/bash\n{source}\necho \"$target\"\n");
    write(root, "a.sh", &text);
    let text = format!("#!/bin/bash\ntarget=1\n{source}\necho $target\n");
    write(root, "b.sh", &text);
    assert_eq!(found(&mut rasp(root)), [named("b.sh", "SC2086")]);
}

#[test]
fn search_folders_are_tried_from_directives_settings_and_options() {
    let split = "# shellcheck disable=SC1091\n. ./env\n. \"$(\n  dirname \"$0\"\n)/z.sh\"";
    let twice = "# shellcheck source-path=no source-path=z disable=SC1091\n. ./y.sh";
    let handed_down = "# shellcheck source-path=z\n. ./use/x.sh";
    for (source, options, settings) in [
        (split, "", ""),
        (twice, "", ""),
        (handed_down, "", ""),
        (". ./y.sh", "-P z -e SC1091", ""),
        (". ./y.sh", "-eSC1091 --source-path=no:z", ""),
        (". ./y.sh", "", "disable=SC1091\nsource-path=SCRIPTDIR/z\n"),
    ] {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let values = "#!/bin/bash\nexport v=1\nexport w=2\n";
        write(root, ".shellcheckrc", settings);
        let user = format!("#!/bin/bash\n{source}\necho \"$v\" $w\n");
        write(root, "a.sh", &user);
        write(root, "env", "");
        write(root, "z.sh", values);
        write(root, "z/y.sh", values);
        let between = "#!/bin/bash\n# shellcheck disable=SC1091\n. y.sh\n";
        write(root, "use/x.sh", between);
        let found = found(rasp(root).env("SHELLCHECK_OPTS", options));
        assert_eq!(found, [], "{source} {options} {settings}");
    }
}

#[test]
fn a_file_that_is_not_checked_is_never_read() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let script = "#!/bin/sh\n. ./settings\necho \"$chosen\"\n";
    write(root, "run.sh", script);
    for text in ["chosen=1\n", "other=1\n"] {
        write(root, "hidden/settings", text);
        let found = found(
            rasp(root)
                .env("SHELLCHECK_OPTS", "-P hidden")
                .env("RASP_CACHE_DIR", root.join(".git/cache"))
                .env_remove("RASP_NO_CACHE"),
        );
        assert_eq!(
            found,
            [named("run.sh", "SC1091"), named("run.sh", "SC2154")]
        );
    }
}

#[test]
fn a_shared_script_finds_what_lies_beside_the_script_that_sources_it() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let settings = "source-path=SCRIPTDIR\nsource-path=SCRIPTDIR/lib\n";
    write(root, ".shellcheckrc", settings);
    write(root, "common/init.sh", "#!/bin/sh\n. ./env.sh\n");
    write(root, "common/env.sh", "#!/bin/sh\nexport other=1\n");
    let user = "#!/bin/sh\n. ../common/init.sh\necho \"$version\"\n";
    write(root, "p/build.sh", user);
    write(root, "p/env.sh", "#!/bin/sh\nexport version=1\n");
    write(root, "lib/one.sh", "#!/bin/sh\nexport one=1\n");
    write(root, "common/two.sh", "#!/bin/sh\n. one.sh\n");
    let first = "#!/bin/sh\n. common/two.sh\necho \"$one\"\n";
    write(root, "first.sh", first);
    assert_eq!(found(&mut rasp(root)), [named("common/two.sh", "SC1091")]);
}

#[test]
fn settings_in_an_editorconfig_hold_for_the_folders_below_it() {
    for (settings, wanted) in [
        ("[*]\nshellcheck.disable=SC2154", 4),
        ("[*]\nshellcheck.disable = SC2086", 3),
        ("[a.sh]\nshellcheck.enable=require-variable-braces", 7),
        ("[*]\nshellcheck.source-path = lib", 1),
        ("[*]\nshellcheck.external-sources=true", 5),
        ("[*]\nshellcheck.disable=not a rule", 6),
    ] {
        for place in ["", "project/"] {
            let above = tempfile::tempdir().unwrap();
            let root = &above.path().join("project");
            write(above.path(), &format!("{place}.editorconfig"), settings);
            write(root, "a.sh", "#!/bin/sh\n. ./two.sh\necho $two $NAME\n");
            write(root, "lib/two.sh", "#!/bin/sh\nexport two=1\nNAME=x\n");
            let found = found(&mut rasp(root));
            assert_eq!(found.len(), wanted, "{settings}: {found:?}");
        }
    }
}

#[test]
fn a_config_that_cannot_be_read_is_reported_once() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, "a.sh", "#!/bin/sh\n. ./b.sh\n");
    write(root, "b.sh", "#!/bin/sh\ntrue\n");
    for (settings, rule, times) in [
        ("garbage here\n", "SC1134", 1),
        ("foo=1 bar=2\n", "SC1107", 2),
    ] {
        write(root, ".shellcheckrc", settings);
        let expected = vec![named(".shellcheckrc", rule); times];
        assert_eq!(found(&mut rasp(root)), expected, "{settings}");
    }
}

#[test]
fn changed_settings_and_sources_are_not_answered_from_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("app");
    write(root, "a.sh", "#!/bin/sh\n. ../lib.sh\necho \"$value\" $1\n");
    let rcfile = dir.path().join("rcfile");
    let run = || {
        let options = format!(
            "-x --rcfile={}",
            rcfile.display().to_string().replace('\\', "/")
        );
        let mut command = rasp(root);
        _ = command
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", dir.path().join("cache"))
            .env("SHELLCHECK_OPTS", options);
        found(&mut command)
    };
    write(dir.path(), "rcfile", "");
    write(dir.path(), "lib.sh", "#!/bin/sh\nvalue=1\n");
    assert_eq!(run(), [named("a.sh", "SC2086")]);
    write(dir.path(), "rcfile", "disable=SC2086\n");
    assert_eq!(run(), []);
    write(dir.path(), "lib.sh", "#!/bin/sh\nother=1\n");
    assert_eq!(run(), [named("a.sh", "SC2154")]);
    write(root, ".editorconfig", "[*]\nshellcheck.disable=SC2154\n");
    assert_eq!(run(), []);
}

#[test]
fn a_script_that_a_workflow_step_sources_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".github/workflows/a.yml",
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          value=1\n          . ./lib.sh\n",
    );
    write(dir.path(), ".git/HEAD", "ref: refs/heads/main\n");
    let run = || {
        let mut command = rasp(dir.path());
        _ = command
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", dir.path().join("cache"));
        let found = found(&mut command).into_iter();
        found.filter(|(path, _)| path.contains("a.yml")).count()
    };
    write(dir.path(), "lib.sh", "#!/bin/sh\necho \"$value\"\n");
    let before = run();
    write(dir.path(), "lib.sh", "#!/bin/sh\necho hi\n");
    let after = run();
    assert!(after > before, "{before} {after}");
}

#[cfg(unix)]
#[test]
fn a_config_in_the_home_folder_counts() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write(project.path(), "a.sh", "#!/bin/sh\necho $1\n");
    for (name, settings, wanted) in [
        (".config/editorconfig.ini", "[*]\nindent_size = 2\n", 1),
        (".config/shellcheckrc", "disable=SC2086\n", 0),
        (".shellcheckrc", "disable=SC2034\n", 1),
    ] {
        write(home.path(), name, settings);
        let found = found(rasp(project.path()).env("HOME", home.path()));
        assert_eq!(found.len(), wanted, "{name}: {found:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_no_config_does_not_hide_the_one_above_and_a_loop_is_told() {
    let above = tempfile::tempdir().unwrap();
    let root = &above.path().join("project");
    write(above.path(), ".shellcheckrc", "disable=SC2154\n");
    write(root, "q/a.sh", "#!/bin/sh\necho $x\n");
    link("nowhere", root.join(".shellcheckrc"));
    assert_eq!(found(&mut rasp(root)), [named("q/a.sh", "SC2086")]);
    std::fs::remove_file(root.join(".shellcheckrc")).unwrap();
    link(".shellcheckrc", root.join(".shellcheckrc"));
    let report = report(&mut rasp(root));
    assert_eq!(report["summary"]["complete"], false, "{report}");
    let told = report["failed"][0]["message"].as_str().unwrap();
    assert!(told.starts_with("cannot read .shellcheckrc: "), "{report}");
}

#[cfg(unix)]
#[test]
fn a_source_that_leaves_the_project_and_returns_through_a_link_is_followed() {
    let outside = tempfile::tempdir().unwrap();
    let root = &outside.path().join("project");
    write(root, "lib.sh", "#!/bin/sh\nexport from_lib=1\n");
    std::fs::create_dir_all(outside.path().join("other")).unwrap();
    link(root, outside.path().join("alias"));
    link(root, outside.path().join("other/back"));
    link(root.join("lib.sh"), outside.path().join("only.sh"));
    link("..", root.join("up"));
    link(outside.path().join("other"), root.join("ext"));
    let here = outside.path().display();
    for source in [
        ". ./up/project/lib.sh".to_owned(),
        ". ./ext/back/lib.sh".to_owned(),
        ". ./ext/../project/lib.sh".to_owned(),
        ". ../alias/lib.sh".to_owned(),
        ". ../only.sh".to_owned(),
        format!(". {here}/alias/lib.sh"),
        format!(". \"{here}\"/only.sh"),
        format!("# shellcheck source-path={here}/alias\n. lib.sh"),
        "# shellcheck disable=SC1091\n. \"$(\n  dirname \"$0\"\n)/../alias/lib.sh\"".to_owned(),
        "# shellcheck source-path=.. disable=SC1091\n. ./alias/lib.sh".to_owned(),
    ] {
        let text = format!("#!/bin/sh\n{source}\necho \"$from_lib\"\n");
        write(root, "a.sh", &text);
        assert_eq!(found(&mut rasp(root)), [], "{source}");
    }
}

#[cfg(unix)]
#[test]
fn a_source_that_is_no_script_of_the_project_is_named() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, "one.sh", "#!/bin/sh\nexport one=1\n");
    write(root, "bin/tool", "no script\n");
    link("/etc", root.join("etc"));
    for (source, rule) in [
        (". /etc/passwd", Some("SC1091")),
        (". ./etc/passwd", Some("SC1091")),
        (". ./bin/tool", Some("SC1091")),
        (". ./absent.sh", Some("SC1091")),
        (". ./bin", Some("SC1091")),
        (". \"$1\"", Some("SC1090")),
        (". /dev/null", None),
        (". ./bin/../one.sh", None),
    ] {
        write(root, "a.sh", &format!("#!/bin/sh\n{source}\n"));
        let expected: Vec<_> = rule.iter().map(|rule| named("a.sh", rule)).collect();
        assert_eq!(found(&mut rasp(root)), expected, "{source}");
    }
}

#[cfg(unix)]
#[test]
fn a_long_line_full_of_paths_takes_no_time() {
    let project = tempfile::tempdir().unwrap();
    let paths = "\"/api/v0/item\":{\"source\":\"/etc/a b/0\"},/etc /usr ".repeat(4000);
    let text = format!("#!/bin/sh\ndata='{paths}'\necho \"$data\"\n");
    write(project.path(), "a.sh", &text);
    let report = read(&work::output(20, &mut rasp(project.path())));
    assert_eq!(report["summary"]["complete"], true, "{report}");
}

#[cfg(debug_assertions)]
#[test]
fn a_script_with_too_many_paths_is_named_and_keeps_its_other_findings() {
    use std::fmt::Write as _;

    let project = tempfile::tempdir().unwrap();
    let mut heavy = "#!/bin/bash\nunused=1\n".to_owned();
    for at in 0..24 {
        writeln!(
            heavy,
            "f{at}() {{ x{at}=$1; if a; then f{0} b; else unset x{at}; f{0} c; fi; y=$x{at}; f{0}; }}",
            at + 1
        )
        .unwrap();
    }
    heavy.push_str("f24() { x=2; }\nf0\necho \"$x\"\n");
    write(project.path(), "heavy.sh", &heavy);
    write(project.path(), "light.sh", "#!/bin/sh\necho $1\n");
    let all = report(&mut rasp(project.path()));
    assert_eq!(all["summary"]["complete"], true, "{all}");
    let report = report(rasp(project.path()).env("RASP_MOST_SHELL_STEPS", "500"));
    let found = rules(&report);
    assert!(found.contains(&named("heavy.sh", "SC2034")), "{report}");
    assert!(found.contains(&named("light.sh", "SC2086")), "{report}");
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    assert_eq!(
        failed[0]["message"],
        "shellcheck could not lint heavy.sh: it has more paths than rasp follows, so the rules that follow values were left out"
    );
}

#[test]
fn a_setting_for_a_code_without_a_rule_is_named() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, "a.sh", "#!/bin/sh\nrm $1\n");
    write(
        root,
        "rasp.toml",
        "[rules]\n\"shellcheck/SC2114\" = \"error\"\n\"shellcheck/SC2086\" = \"error\"\n\"shellcheck/SC2067\" = \"off\"\n\"hadolint/DL3006\" = \"warn\"\n\n[[overrides]]\nfiles = [\"*.sh\"]\nrules = { \"hadolint/SC2289\" = \"warn\" }\n",
    );
    let output = rasp(root).output().unwrap();
    let told = String::from_utf8_lossy(&output.stderr);
    for name in ["shellcheck/SC2114", "hadolint/SC2289"] {
        assert_eq!(told.matches(&format!("`{name}` in ")).count(), 1, "{told}");
    }
    assert_eq!(told.matches("rasp has no rule for it").count(), 2, "{told}");
    assert_eq!(rules(&read(&output)), [named("a.sh", "SC2086")]);
}
