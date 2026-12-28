#[cfg(unix)]
#[path = "support/running.rs"]
mod running;
#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

use std::path::Path;
use std::process::Command;

#[cfg(unix)]
#[path = "support/time_limit.rs"]
mod time_limit;
#[cfg(unix)]
#[path = "support/work.rs"]
mod work;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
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
        let tools = std::env::var_os("RASP_TOOLS_DIR").map_or_else(
            || {
                let cache = std::env::var_os("XDG_CACHE_HOME").map_or_else(
                    || std::env::home_dir().unwrap().join(".cache"),
                    std::path::PathBuf::from,
                );
                cache.join("rasp/tools")
            },
            std::path::PathBuf::from,
        );
        _ = command
            .env("RASP_TOOLS_DIR", tools)
            .env("HOME", "/nonexistent");
    }
    command
}

fn lint(root: &Path, shellcheck: Option<&Path>) -> serde_json::Value {
    let mut command = rasp(root);
    if let Some(shellcheck) = shellcheck {
        _ = command.env("RASP_SHELLCHECK", shellcheck);
    }
    report(&command.output().unwrap())
}

fn report(output: &std::process::Output) -> serde_json::Value {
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

#[test]
fn a_sourced_script_is_followed_in_a_project_of_many_scripts() {
    let project = tempfile::tempdir().unwrap();
    for at in 0..600 {
        write(
            project.path(),
            &format!("a/{at:03}.sh"),
            "#!/bin/sh\n. ./z/lib.sh\necho \"$from_lib\"\n",
        );
    }
    write(project.path(), "z/lib.sh", "#!/bin/sh\nfrom_lib=1\n");
    write(project.path(), "z/last.sh", "#!/bin/sh\necho $1\n");
    let report = lint(project.path(), None);
    assert_eq!(
        rules(&report),
        [
            ("z/last.sh".to_owned(), "shellcheck/SC2086".to_owned()),
            ("z/lib.sh".to_owned(), "shellcheck/SC2034".to_owned()),
        ],
        "{report}"
    );
    assert_eq!(report["summary"]["complete"], true, "{report}");
}

#[test]
fn a_sourced_script_is_followed_however_its_name_is_written() {
    let project = tempfile::tempdir().unwrap();
    for (at, source) in [". ./z/'li'b.sh", ". \\\n  ./z/lib.sh", ". './z/my lib.sh'"]
        .iter()
        .enumerate()
    {
        write(
            project.path(),
            &format!("a/{at}.sh"),
            &format!("#!/bin/sh\n{source}\necho \"$from_lib\"\n"),
        );
    }
    for at in 0..600 {
        write(project.path(), &format!("m/{at}.sh"), "#!/bin/sh\ntrue\n");
    }
    for lib in ["z/lib.sh", "z/my lib.sh"] {
        write(
            project.path(),
            lib,
            "#!/bin/sh\nfrom_lib=1\nexport from_lib\n",
        );
    }
    let report = lint(project.path(), None);
    assert_eq!(
        rules(&report),
        [("a/0.sh".to_owned(), "shellcheck/SC1011".to_owned())],
        "{report}"
    );
}

#[test]
fn a_source_is_followed_though_the_rule_that_would_tell_is_off() {
    let project = tempfile::tempdir().unwrap();
    for at in 0..600 {
        write(project.path(), &format!("m/{at}.sh"), "#!/bin/sh\ntrue\n");
    }
    write(
        project.path(),
        "z/my env.sh",
        "#!/bin/bash\nexport target=\"$HOME/a b\"\n",
    );
    let directive = "# shellcheck disable=SC1091\n. 'z/my env.sh'";
    write(
        project.path(),
        "a.sh",
        &format!("#!/bin/bash\n{directive}\necho \"$target\"\n"),
    );
    write(
        project.path(),
        "b.sh",
        &format!("#!/bin/bash\ntarget=1\n{directive}\necho $target\n"),
    );
    let report = lint(project.path(), None);
    assert_eq!(
        rules(&report),
        [("b.sh".to_owned(), "shellcheck/SC2086".to_owned())],
        "{report}"
    );
}

#[cfg(unix)]
fn fake_shellcheck(dir: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("shellcheck");
    let script = r#"#!/bin/sh
comments=
limited=
for arg; do
  case $arg in
    --extended-analysis=false) limited=1 ;;
    *heavy.sh) [ -n "$limited" ] || sleep 600 ;;
    *worst.sh) sleep 600 ;;
    *unreadable.sh) echo cannot read >&2; exit 2 ;;
  esac
  case $arg in
    *.sh) comments="$comments${comments:+,}{\"file\":\"$arg\",\"line\":1,\"endLine\":1,\"column\":1,\"endColumn\":1,\"level\":\"info\",\"code\":2000,\"message\":\"m\",\"fix\":null}" ;;
  esac
done
[ -z "$LOG" ] || echo "$#" >> "$LOG"
echo "{\"comments\":[$comments]}"
"#;
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn a_script_past_the_limit_is_named_and_keeps_the_findings_of_all_others() {
    let run = |limit| {
        let project = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        let shellcheck = fake_shellcheck(tools.path());
        let limits = format!("[limits]\ntimeout = {limit}\n");
        write(project.path(), "rasp.toml", &limits);
        for name in ["a", "b", "heavy", "worst"] {
            write(project.path(), &format!("{name}.sh"), "#!/bin/sh\ntrue\n");
        }
        lint(project.path(), Some(&shellcheck))
    };
    let (limit, report) = time_limit::enough(6, run, |report, _| rules(report).len() < 3);
    let found: Vec<String> = rules(&report).into_iter().map(|(path, _)| path).collect();
    assert_eq!(found, ["a.sh", "b.sh", "heavy.sh"], "{report}");
    let mut failed: Vec<&str> = report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failed| failed["message"].as_str().unwrap())
        .collect();
    failed.sort_unstable();
    assert_eq!(
        failed,
        [
            format!(
                "shellcheck could not lint heavy.sh: shellcheck timed out after {limit}s while it followed the data flow, so only the rules that work without it ran; SC2071 between variables, SC2086, SC2218, SC2223, SC2248, SC2317 to SC2320, SC2324 and SC2329 were left out"
            ),
            format!("shellcheck could not lint worst.sh: shellcheck timed out after {limit}s"),
        ],
        "{report}"
    );
}

#[cfg(unix)]
#[test]
fn a_script_that_sources_a_library_past_the_limit_is_linted_with_it_but_without_data_flow() {
    let run = |limit| {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let tools = tempfile::tempdir().unwrap();
        let shellcheck = fake_shellcheck(tools.path());
        let limits = format!("[limits]\ntimeout = {limit}\n");
        write(root, "rasp.toml", &limits);
        write(root, "lib/heavy.sh", "#!/bin/sh\n. ./lib/other.sh\n");
        write(root, "lib/other.sh", "#!/bin/sh\n. ./lib/heavy.sh\n");
        for at in 0..100 {
            let name = format!("use/{at}.sh");
            write(root, &name, "#!/bin/sh\n. ./lib/heavy.sh\n");
        }
        lint(root, Some(&shellcheck))
    };
    let (_, report) = time_limit::enough(6, run, |report, _| rules(report).len() < 102);
    assert_eq!(rules(&report).len(), 102, "{report}");
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 102, "{report}");
    let because = "it sources lib/heavy.sh, and shellcheck timed out after";
    for message in failed.iter().map(|item| item["message"].as_str().unwrap()) {
        let own = message.contains("could not lint lib/");
        assert!(own || message.contains(because), "{message}");
    }
}

#[cfg(unix)]
#[test]
fn a_script_shellcheck_cannot_read_is_named_and_the_others_are_linted() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = fake_shellcheck(tools.path());
    for name in ["a", "b", "unreadable"] {
        write(project.path(), &format!("{name}.sh"), "#!/bin/sh\ntrue\n");
    }
    let report = lint(project.path(), Some(&shellcheck));
    assert_eq!(rules(&report).len(), 2, "{report}");
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    let message = failed[0]["message"].as_str().unwrap();
    assert!(
        message.contains("could not lint unreadable.sh"),
        "{message}"
    );
}

#[test]
fn a_source_found_in_no_simple_way_is_still_sent() {
    let split = "# shellcheck disable=SC1091\n. ./env\n. \"$(\n  dirname \"$0\"\n)/z.sh\"";
    let twice = "# shellcheck source-path=no source-path=z disable=SC1091\n. ./y.sh";
    let handed_down = "# shellcheck source-path=z\n. ./use/x.sh";
    for (source, options) in [
        (split, ""),
        (twice, ""),
        (handed_down, ""),
        (". ./y.sh", "-P z -e SC1091"),
    ] {
        let project = tempfile::tempdir().unwrap();
        let values = "#!/bin/bash\nexport v=1\nexport w=2\n";
        let user = format!("#!/bin/bash\n{source}\necho \"$v\" $w\n");
        write(project.path(), "a.sh", &user);
        write(project.path(), "env", "");
        for library in ["z.sh", "z/y.sh"] {
            write(project.path(), library, values);
        }
        write(
            project.path(),
            "use/x.sh",
            "#!/bin/bash\n# shellcheck disable=SC1091\n. y.sh\n",
        );
        for at in 0..600 {
            write(project.path(), &format!("m/{at}.sh"), "#!/bin/sh\ntrue\n");
        }
        let output = rasp(project.path())
            .env("SHELLCHECK_OPTS", options)
            .output()
            .unwrap();
        let report = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(rules(&report), [], "{source}: {report}");
    }
}

#[test]
fn a_file_that_no_run_lints_is_never_read() {
    let project = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let script = "#!/bin/sh\n. ./settings\necho \"$chosen\"\n";
    write(project.path(), "run.sh", script);
    for text in ["chosen=1\n", "other=1\n"] {
        write(project.path(), "hidden/settings", text);
        let output = rasp(project.path())
            .env("SHELLCHECK_OPTS", "-P hidden")
            .env("RASP_CACHE_DIR", cache.path())
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        let report = serde_json::from_slice(&output.stdout).unwrap();
        let expected = ["shellcheck/SC1091", "shellcheck/SC2154"];
        let found: Vec<String> = rules(&report).into_iter().map(|(_, rule)| rule).collect();
        assert_eq!(found, expected, "{report}");
    }
}

#[cfg(unix)]
#[test]
fn a_script_is_not_sent_with_every_namesake_of_what_it_sources() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = fake_shellcheck(tools.path());
    for at in 0..300 {
        write(
            project.path(),
            &format!("{at}/run.sh"),
            "#!/bin/sh\n. ./utils.sh\n",
        );
        write(
            project.path(),
            &format!("{at}/utils.sh"),
            "#!/bin/sh\ntrue\n",
        );
    }
    let log = tools.path().join("sent");
    let output = rasp(project.path())
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("LOG", &log)
        .output()
        .unwrap();
    let report = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(rules(&report).len(), 600, "{report}");
    let sent: usize = std::fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|line| line.parse::<usize>().unwrap())
        .sum();
    assert!(sent > 602 && sent < 900, "{sent}");
}

#[cfg(unix)]
#[test]
fn a_config_shellcheck_complains_about_does_not_send_every_script_alone() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("log");
    let shellcheck = tools.path().join("shellcheck");
    let script = r#"#!/bin/sh
echo run >> "$LOG"
config=$PWD/.shellcheckrc
echo "{\"comments\":[{\"file\":\"$config\",\"line\":1,\"endLine\":1,\"column\":1,\"endColumn\":1,\"level\":\"error\",\"code\":1134,\"message\":\"Failed to process $config\",\"fix\":null}]}"
"#;
    std::fs::write(&shellcheck, script).unwrap();
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755)).unwrap();
    write(project.path(), ".shellcheckrc", "foo=bar\n");
    write(project.path(), "b.sh", "#!/bin/sh\ntrue\n");
    for at in 0..600 {
        write(
            project.path(),
            &format!("s{at}.sh"),
            "#!/bin/sh\n. ./b.sh\n",
        );
    }
    let output = rasp(project.path())
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("LOG", &log)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let config = std::fs::canonicalize(project.path())
        .unwrap()
        .join(".shellcheckrc");
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{report}");
    assert_eq!(found[0]["path"], config.to_str().unwrap(), "{report}");
    let message = format!("Failed to process {}", config.display());
    assert_eq!(found[0]["message"], message, "{report}");
    let runs = std::fs::read_to_string(&log).unwrap().lines().count();
    assert!(runs > 1 && runs <= 40, "{runs} runs");
}

#[cfg(target_os = "linux")]
#[test]
fn an_interrupted_lint_leaves_no_copy_of_the_scripts() {
    for signal in [
        nix::sys::signal::Signal::SIGTERM,
        nix::sys::signal::Signal::SIGQUIT,
    ] {
        interrupt_a_lint_with(signal);
    }
}

#[cfg(target_os = "linux")]
fn interrupt_a_lint_with(signal: nix::sys::signal::Signal) {
    use nix::sys::signal::kill;

    signals::are_heard();
    let project = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let text = format!("#!/bin/sh\n. ./s1.sh\n{}", "echo $x\n".repeat(200));
    for at in 0..400 {
        write(project.path(), &format!("s{at}.sh"), &text);
    }
    let mut child = rasp(project.path())
        .env("TMPDIR", scratch.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let left = || {
        ignore::WalkBuilder::new(scratch.path())
            .standard_filters(false)
            .build()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|name| name == "sh"))
            .count()
    };
    while left() == 0 {
        let ended = child.try_wait().unwrap();
        assert!(ended.is_none(), "the scripts were linted without a copy");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    for entry in std::fs::read_dir(scratch.path()).unwrap() {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = entry.unwrap().metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "others can read the copy");
    }
    kill(
        nix::unistd::Pid::from_raw(i32::try_from(child.id()).unwrap()),
        signal,
    )
    .unwrap();
    _ = child.wait().unwrap();
    assert_eq!(left(), 0);
}

#[cfg(unix)]
fn runs_of(command: &mut Command) -> (serde_json::Value, usize) {
    let timings = tempfile::NamedTempFile::new().unwrap();
    let output = command
        .env("RASP_TIMINGS", timings.path())
        .output()
        .unwrap();
    let runs = std::fs::read_to_string(timings.path()).unwrap();
    let runs = runs
        .lines()
        .filter(|line| line.contains(r#""kind":"tool""#));
    (
        serde_json::from_slice(&output.stdout).unwrap(),
        runs.count(),
    )
}

#[cfg(target_os = "linux")]
#[test]
fn many_scripts_are_linted_in_several_confined_runs() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let padding = "# padding\n".repeat(200);
    let text = format!("#!/bin/sh\n. ./lib.sh\necho \"$from_lib\" $1\n{padding}");
    for at in 0..100 {
        write(root, &format!("a{at}.sh"), &text);
    }
    write(root, "lib.sh", "#!/bin/sh\nexport from_lib=1\n");
    write(
        root,
        "ci.sh",
        "#!/bin/sh\nshellcheck --external-sources ./*.sh\n",
    );
    let (report, runs) = runs_of(rasp(root).env("LC_ALL", "C"));
    assert_eq!(rules(&report).len(), 100, "{report}");
    assert!(runs > 3, "{runs}");
}

#[cfg(unix)]
fn assert_the_same_in_a_large_project(
    what: &str,
    root: &Path,
    is_copied: Option<bool>,
) -> serde_json::Value {
    write(root, "zz.sh", "#!/bin/sh\n");
    let small = lint(root, None);
    let padding = format!("#!/bin/sh\n{}", "# padding\n".repeat(7000));
    write(root, "zz.sh", &padding);
    let (large, runs) = runs_of(&mut rasp(root));
    if let Some(is_copied) = is_copied.filter(|_| cfg!(target_os = "linux")) {
        assert_eq!(runs > 2, is_copied, "{what}: {runs}");
    }
    assert_eq!(small["diagnostics"], large["diagnostics"], "{what}");
    assert_eq!(small["failed"], large["failed"], "{what}");
    assert_eq!(small["summary"], large["summary"], "{what}");
    small
}

#[cfg(unix)]
#[test]
fn settings_in_an_editorconfig_hold_in_a_large_project() {
    for (settings, wanted, is_copied) in [
        ("[*]\nshellcheck.disable=SC2154", 4, true),
        ("[*]\nshellcheck.disable = SC2086", 3, true),
        ("[a.sh]\nshellcheck.enable=require-variable-braces", 7, true),
        ("[*]\nshellcheck.source-path = lib", 1, true),
        ("[*]\nshellcheck.external-sources=true", 5, false),
        ("[*]\nshellcheck.disable=not a rule", 0, true),
    ] {
        for place in ["", "project/"] {
            let above = tempfile::tempdir().unwrap();
            let root = &above.path().join("project");
            write(above.path(), &format!("{place}.editorconfig"), settings);
            write(root, "a.sh", "#!/bin/sh\n. ./two.sh\necho $two $NAME\n");
            write(root, "lib/two.sh", "#!/bin/sh\nexport two=1\nNAME=x\n");
            let report = assert_the_same_in_a_large_project(settings, root, Some(is_copied));
            assert_eq!(rules(&report).len(), wanted, "{settings}: {report}");
        }
    }
}

#[cfg(unix)]
#[test]
fn configs_above_a_project_and_broken_ones_hold_in_a_large_project() {
    let above = tempfile::tempdir().unwrap();
    let root = &above.path().join("project");
    let config = above.path().join(".shellcheckrc");
    std::fs::create_dir_all(root.join("zed/x")).unwrap();
    std::fs::write(&config, "source-path=zed/../r\n").unwrap();
    write(root, "r/two.sh", "#!/bin/sh\nexport two=1\n");
    write(root, "q/a.sh", "#!/bin/sh\n. ./two.sh\necho \"$two\"\n");
    let report =
        assert_the_same_in_a_large_project("a folder only the config names", root, Some(true));
    assert_eq!(rules(&report), [], "{report}");
    std::fs::write(&config, "disable=SC2154\n").unwrap();
    write(root, "q/a.sh", "#!/bin/sh\necho $x\n");
    for target in [".shellcheckrc", "nowhere"] {
        std::os::unix::fs::symlink(target, root.join(".shellcheckrc")).unwrap();
        drop(assert_the_same_in_a_large_project(target, root, None));
        std::fs::remove_file(root.join(".shellcheckrc")).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_source_written_in_codes_is_followed_in_a_large_project() {
    for source in [&b". $'\\x7aed/../two.sh'"[..], b". z\xe9d/../two.sh"] {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        for folder in ["zed/x", "z\u{e9}d/x"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        write(root, "two.sh", "#!/bin/sh\nexport two=1\n");
        let text = [b"#!/bin/bash\n", source, b"\necho \"$two\"\n"].concat();
        std::fs::write(root.join("a.sh"), text).unwrap();
        let what = String::from_utf8_lossy(source);
        let report = assert_the_same_in_a_large_project(&what, root, Some(false));
        assert!(!report.to_string().contains("SC2154"), "{what}: {report}");
    }
}

#[cfg(unix)]
#[test]
fn a_changed_editorconfig_is_not_answered_from_the_cache() {
    let project = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(project.path(), "a.sh", "#!/bin/sh\necho $1\n");
    let found = |settings: &str| {
        write(project.path(), ".editorconfig", settings);
        let output = rasp(project.path())
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", cache.path())
            .output()
            .unwrap();
        rules(&serde_json::from_slice(&output.stdout).unwrap()).len()
    };
    assert_eq!(found("[*]\n"), 1);
    assert_eq!(found("[*]\nshellcheck.disable=SC2086\n"), 0);
}

#[cfg(unix)]
#[test]
fn a_library_that_shellcheck_opts_lets_in_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "app/a.sh",
        "#!/bin/sh\n. ../lib.sh\necho \"$value\"\n",
    );
    let run = || {
        let output = rasp(&dir.path().join("app"))
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", dir.path().join("cache"))
            .env("SHELLCHECK_OPTS", "-x")
            .output()
            .unwrap();
        rules(&serde_json::from_slice(&output.stdout).unwrap())
    };
    write(dir.path(), "lib.sh", "#!/bin/sh\nvalue=1\n");
    assert_eq!(run(), []);
    write(dir.path(), "lib.sh", "#!/bin/sh\nother=1\n");
    assert!(
        run()
            .iter()
            .any(|(path, rule)| path == "a.sh" && rule.contains("SC2154"))
    );
}

#[cfg(unix)]
#[test]
fn an_rcfile_that_shellcheck_opts_names_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "app/a.sh", "#!/bin/sh\nls $1\n");
    let rcfile = dir.path().join("rcfile");
    let run = || {
        let output = rasp(&dir.path().join("app"))
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", dir.path().join("cache"))
            .env("SHELLCHECK_OPTS", format!("--rcfile={}", rcfile.display()))
            .output()
            .unwrap();
        rules(&serde_json::from_slice(&output.stdout).unwrap()).len()
    };
    std::fs::write(&rcfile, "disable=SC2086\n").unwrap();
    assert_eq!(run(), 0);
    std::fs::write(&rcfile, "").unwrap();
    assert_eq!(run(), 1);
}

#[cfg(unix)]
#[test]
fn a_long_line_full_of_paths_takes_no_time() {
    let project = tempfile::tempdir().unwrap();
    let paths = "\"/api/v0/item\":{\"source\":\"/etc/a b/0\"},/etc /usr ".repeat(4000);
    let text = format!("#!/bin/sh\ndata='{paths}'\necho \"$data\"\n");
    write(project.path(), "a.sh", &text);
    let report = report(&work::output(20, &mut rasp(project.path())));
    assert_eq!(report["summary"]["complete"], true, "{report}");
}

#[cfg(unix)]
#[test]
fn a_script_that_steers_shellcheck_itself_is_linted_as_in_a_small_project() {
    let first = "#!/bin/sh\n# shellcheck external-sources=false\n. ./b.sh\n";
    for source in [
        first,
        "#!/bin/sh\n. /dev/stdout\n",
        "#!/bin/sh\n. /dev/fd/2\n",
    ] {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        write(root, "a.sh", &format!("{source}echo \"$x\"\n"));
        write(root, "b.sh", "#!/bin/sh\n. ./z.sh\n");
        write(root, "z.sh", "#!/bin/sh\nexport x=1\n");
        drop(assert_the_same_in_a_large_project(
            source,
            root,
            Some(false),
        ));
    }
}

#[cfg(unix)]
#[test]
fn two_errors_on_one_line_of_a_config_are_both_reported() {
    let project = tempfile::tempdir().unwrap();
    write(project.path(), ".shellcheckrc", "foo=1 bar=2\n");
    write(project.path(), "a.sh", "#!/bin/sh\n");
    let report = assert_the_same_in_a_large_project("config", project.path(), Some(true));
    assert_eq!(rules(&report).len(), 2, "{report}");
}

#[cfg(unix)]
#[test]
fn scripts_of_one_name_are_not_all_sent_with_each_other() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    for at in 0..600 {
        let text = "#!/bin/sh\necho \"usage: ./build.sh\" $1\n";
        write(root, &format!("p{at}/build.sh"), text);
    }
    write(
        root,
        ".shellcheckrc",
        "external-sources=true\nsource-path=SCRIPTDIR\n",
    );
    write(root, "lib/two.sh", "#!/bin/sh\nexport two=1\n");
    write(root, "lib/a.sh", "#!/bin/sh\n. ./two.sh\necho \"$two\"\n");
    let (report, runs) = runs_of(&mut rasp(root));
    assert_eq!(rules(&report).len(), 600, "{report}");
    assert!(runs > 3, "{runs}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_config_in_the_home_folder_counts_only_when_it_is_about_shellcheck() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let text = format!("#!/bin/sh\necho $1\n{}", "# padding\n".repeat(4000));
    for name in ["a.sh", "b.sh", "c.sh"] {
        write(project.path(), name, &text);
    }
    for (settings, wanted, is_copied) in [
        ("indent_size = 2", 3, true),
        ("shellcheck.disable = SC2086", 0, false),
    ] {
        let settings = format!("[*]\n{settings}\n");
        write(home.path(), ".editorconfig", &settings);
        write(home.path(), ".config/editorconfig.ini", &settings);
        let (report, runs) = runs_of(rasp(project.path()).env("HOME", home.path()));
        assert_eq!(rules(&report).len(), wanted, "{settings}: {report}");
        assert_eq!(runs > 2, is_copied, "{settings}: {runs}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_locale_without_letters_beyond_ascii_loses_no_finding() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, "a.sh", "#!/bin/sh\n. ./\u{e9}.sh\necho $1\n");
    let (small, _) = runs_of(rasp(root).env("LC_ALL", "C"));
    let padding = format!("#!/bin/sh\n{}", "# padding\n".repeat(7000));
    write(root, "zz.sh", &padding);
    let (large, _) = runs_of(rasp(root).env("LC_ALL", "C"));
    assert_eq!(small["diagnostics"], large["diagnostics"]);
    assert_eq!(rules(&large).len(), 2, "{large}");
    assert_eq!(large["summary"]["complete"], true, "{large}");
}

#[cfg(unix)]
#[test]
fn a_source_that_leaves_the_project_and_returns_through_a_link_is_followed() {
    let outside = tempfile::tempdir().unwrap();
    let root = &outside.path().join("project");
    std::fs::create_dir_all(root).unwrap();
    let link = |to: &Path, name: std::path::PathBuf| std::os::unix::fs::symlink(to, name).unwrap();
    std::fs::create_dir_all(outside.path().join("other")).unwrap();
    link(root, outside.path().join("alias"));
    link(root, outside.path().join("other/back"));
    link(&root.join("lib.sh"), outside.path().join("only.sh"));
    link(Path::new(".."), root.join("up"));
    link(&outside.path().join("other"), root.join("ext"));
    write(root, "lib.sh", "#!/bin/sh\nexport from_lib=1\n");
    let here = outside.path().display();
    let padding = "# padding\n".repeat(7000);
    for source in [
        ". ./up/project/lib.sh".to_owned(),
        ". ./ext/back/lib.sh".to_owned(),
        ". ./ext/../project/lib.sh".to_owned(),
        ". ../alias/lib.sh".to_owned(),
        ". ../only.sh".to_owned(),
        format!(". {here}/alias/lib.sh"),
        format!(". \"{here}\"/only.sh"),
        "# shellcheck disable=SC1091\n. \"$(\n  dirname \"$0\"\n)/../alias/lib.sh\"".to_owned(),
        "# shellcheck source-path=.. disable=SC1091\n. ./alias/lib.sh".to_owned(),
    ] {
        let text = format!("#!/bin/sh\n{source}\necho \"$from_lib\"\n{padding}");
        write(root, "a.sh", &text);
        let report = lint(root, None);
        assert_eq!(rules(&report), [], "{source}: {report}");
    }
}

#[cfg(unix)]
#[test]
fn a_script_that_breaks_shellcheck_itself_is_named_and_the_others_are_linted() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let fake = root.join("fake");
    let finding = r#"{"comments":[{"file":"good.sh","line":1,"endLine":1,"column":1,"endColumn":1,"level":"info","code":2086,"message":"quote","fix":null}]}"#;
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *bad.sh*) echo 'internal failure' >&2; exit 1;; esac\necho '{finding}'\nexit 1\n"
    );
    std::fs::write(&fake, text).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    write(root, "bad.sh", "#!/bin/sh\n");
    write(root, "good.sh", "#!/bin/sh\n");
    let report = lint(root, Some(&fake));
    assert_eq!(rules(&report).len(), 1, "{report}");
    let failed = report["failed"].to_string();
    assert!(failed.contains("bad.sh: internal failure"), "{failed}");
    assert!(!failed.contains("good.sh"), "{failed}");
}

#[cfg(unix)]
#[test]
fn the_findings_of_a_script_do_not_depend_on_the_size_of_its_project() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let uses = "echo \"$one\" \"$two\" \"$NAME\" $plain\n";
    let split = "$(\n  cd \"$(dirname \"$0\")\" || exit\n  pwd\n)";
    write(root, "one.sh", "#!/bin/sh\none=1\n. /etc/passwd\n");
    write(root, "deep/two.sh", "#!/bin/sh\ntwo=1\n");
    write(root, "bin/tool", "no script\n");
    std::os::unix::fs::symlink("deep", root.join("k")).unwrap();
    std::os::unix::fs::symlink("/etc", root.join("etc")).unwrap();
    for (at, source) in [
        ". /etc/passwd",
        ". /etc/passwd/",
        "function f { . /etc/passwd; }",
        "x=ls . /etc/passwd",
        ">/dev/null 2>&1 . /etc/passwd",
        "trap '. /etc/passwd' EXIT",
        "source /dev/stdin <<<\"$x\"",
        ". -",
        ". ./etc/passwd",
        ". ../../../../../../../../../../../etc/passwd",
        ". ./one.sh",
        ". ./one.sh/",
        ". ./bin/../deep/two.sh",
        ". ./k/two.sh",
        ". ./k/../one.sh",
        ". ./absent/../one.sh",
        "# shellcheck source-path=bin/../deep\n. two.sh",
        "# shellcheck source=SCRIPTDIR/two.sh\n. \"$D/two.sh\"",
        &format!(". \"{split}/one.sh\""),
        &format!(". \"{split}/deep/two.sh\""),
    ]
    .iter()
    .enumerate()
    {
        for (kind, head) in [("seen", ""), ("hidden", "# shellcheck disable=SC1091\n")] {
            let text = format!("#!/bin/bash\n{head}{source}\n{uses}");
            write(root, &format!("{kind}{at}.sh"), &text);
        }
    }
    let small = lint(root, None);
    let padding = format!("#!/bin/sh\n{}", "# padding\n".repeat(7000));
    write(root, "zz.sh", &padding);
    let large = lint(root, None);
    assert_eq!(small["diagnostics"], large["diagnostics"]);
    assert!(rules(&small).len() > 100, "{small}");
    assert_eq!(large["summary"]["complete"], true, "{large}");
}

#[cfg(unix)]
#[test]
fn a_source_reached_in_a_way_the_copy_does_not_have_is_still_followed() {
    let uses = "echo \"$from_lib\"\n";
    let hidden = "# shellcheck disable=SC1090-SC1099\n";
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, "bin/tool", "no script\n");
    write(root, "lib/c.sh", "#!/bin/sh\nexport from_lib=1\n");
    write(
        root,
        "turns.sh",
        &format!("#!/bin/sh\n{hidden}. ./bin/../lib/c.sh\n{uses}"),
    );
    std::os::unix::fs::symlink("lib", root.join("k")).unwrap();
    write(root, "a0.sh", &format!("#!/bin/sh\n. ./z.sh\n{uses}"));
    write(
        root,
        "z.sh",
        "#!/bin/sh\n. \"$(\n  dirname \"$0\"\n)/k/c.sh\"\n",
    );
    for at in 0..40 {
        write(root, &format!("m/{at}.sh"), "#!/bin/sh\n. ./lib/c.sh\n");
    }
    let report = assert_the_same_in_a_large_project("links", root, Some(true));
    assert_eq!(rules(&report), [], "{report}");
    let (report, runs) = runs_of(rasp(root).env("SHELLCHECK_OPTS", "-S style"));
    assert_eq!(rules(&report), [], "{report}");
    assert_eq!(runs, 1, "{report}");
}

#[cfg(unix)]
#[test]
fn a_source_path_among_personal_settings_is_searched() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = project.path();
    for at in 0..600 {
        let text = "#!/bin/sh\necho \"usage: ./build.sh\"\n";
        write(root, &format!("p{at}/build.sh"), text);
    }
    write(
        root,
        "lib/two.sh",
        "#!/bin/sh\nexport target=\"$HOME/a b\"\n",
    );
    let user = "#!/bin/sh\ntarget=1\n. two.sh\nrm $target\n";
    write(root, "x/b.sh", user);
    let settings = "disable=SC1091\nsource-path=SCRIPTDIR/../lib\n";
    write(home.path(), ".shellcheckrc", settings);
    let expected = [("x/b.sh".to_owned(), "shellcheck/SC2086".to_owned())];
    let (report, _) = runs_of(rasp(root).env("HOME", home.path()));
    assert_eq!(rules(&report), expected, "{report}");
    for options in [
        "-e SC1091 -P SCRIPTDIR/../lib",
        "-eSC1091 --source-path=no:lib",
    ] {
        let (report, runs) = runs_of(rasp(root).env("SHELLCHECK_OPTS", options));
        assert_eq!(rules(&report), expected, "{options}: {report}");
        assert!(runs > 1, "{options}: {runs}");
    }
}

#[cfg(unix)]
#[test]
fn a_shared_script_finds_what_lies_beside_the_script_that_sources_it() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let settings = "source-path=SCRIPTDIR\nsource-path=SCRIPTDIR/lib\n";
    write(root, ".shellcheckrc", settings);
    write(root, "common/init.sh", "#!/bin/sh\n. ./env.sh\n");
    write(root, "common/env.sh", "#!/bin/sh\nexport other=1\n");
    for at in 0..300 {
        let user = "#!/bin/sh\n. ../common/init.sh\necho \"$version\"\n";
        write(root, &format!("p{at}/build.sh"), user);
        let version = "#!/bin/sh\nexport version=1\n";
        write(root, &format!("p{at}/env.sh"), version);
    }
    write(root, "lib/one.sh", "#!/bin/sh\nexport one=1\n");
    write(root, "common/two.sh", "#!/bin/sh\n. one.sh\n");
    let first = "#!/bin/sh\n. common/two.sh\necho \"$one\"\n";
    write(root, "first.sh", first);
    let report = assert_the_same_in_a_large_project("shared", root, Some(true));
    let alone = [("common/two.sh".to_owned(), "shellcheck/SC1091".to_owned())];
    assert_eq!(rules(&report), alone, "{report}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_list_of_all_scripts_does_not_send_each_of_them_alone() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, ".shellcheckrc", "disable=SC1091\n");
    let mut all = vec!["#!/bin/sh".to_owned()];
    for at in 0..600 {
        let text = format!(
            "#!/bin/sh\necho \"usage: ./all.sh\"\n{}",
            "# pad\n".repeat(50)
        );
        write(root, &format!("s{at}.sh"), &text);
        all.push(format!("./s{at}.sh"));
    }
    write(root, "all.sh", &all.join("\n"));
    let (report, runs) = runs_of(&mut rasp(root));
    assert_eq!(rules(&report), [], "{report}");
    assert!((3..40).contains(&runs), "{runs}");
}

#[test]
fn a_config_that_shellcheck_cannot_read_is_reported() {
    let project = tempfile::tempdir().unwrap();
    write(project.path(), ".shellcheckrc", "garbage here\n");
    write(project.path(), "a.sh", "#!/bin/sh\n. ./b.sh\n");
    write(project.path(), "b.sh", "#!/bin/sh\ntrue\n");
    let report = lint(project.path(), None);
    let found = rules(&report);
    let config = found.iter().filter(|(_, rule)| rule == "shellcheck/SC1134");
    assert_eq!(config.count(), 1, "{report}");
}

#[cfg(unix)]
#[test]
fn an_interrupted_lint_leaves_no_shellcheck_running() {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    use std::os::unix::fs::PermissionsExt as _;

    signals::are_heard();
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let started = tools.path().join("started");
    let shellcheck = tools.path().join("shellcheck");
    std::fs::write(
        &shellcheck,
        "#!/bin/sh\necho $$ >> \"$STARTED\"\nexec sleep 100\n",
    )
    .unwrap();
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755)).unwrap();
    for at in 0..600 {
        let next = if at % 2 == 0 { at } else { at + 1 };
        let text = format!("#!/bin/sh\n. ./s{next}.sh\n");
        write(project.path(), &format!("s{at}.sh"), &text);
    }
    let pids = || -> Vec<String> {
        let text = std::fs::read_to_string(&started).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    };
    let within = |seconds: u64, done: &dyn Fn() -> bool| {
        let started = std::time::Instant::now();
        while !done() && started.elapsed().as_secs() < seconds {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        done()
    };
    let mut child = rasp(project.path())
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("STARTED", &started)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(
        within(30, &|| !pids().is_empty()),
        "shellcheck never started"
    );
    kill(
        Pid::from_raw(i32::try_from(child.id()).unwrap()),
        Signal::SIGTERM,
    )
    .unwrap();
    _ = child.wait().unwrap();
    let ours = [shellcheck.to_str().unwrap(), "sleep 100"];
    let running = || -> Vec<String> {
        let alive = |pid: &String| running::runs(pid, &ours);
        pids().into_iter().filter(alive).collect()
    };
    let ended = within(20, &|| running().is_empty());
    let left = running();
    for pid in &left {
        _ = kill(Pid::from_raw(pid.parse().unwrap()), Signal::SIGKILL);
    }
    assert!(ended, "{left:?}");
}

#[cfg(unix)]
#[test]
fn a_source_behind_a_link_or_an_absolute_search_folder_is_still_sent() {
    let above = tempfile::tempdir().unwrap();
    let project = dunce::canonicalize(above.path()).unwrap().join("project");
    for at in 0..600 {
        write(&project, &format!("m/{at}.sh"), "#!/bin/sh\ntrue\n");
    }
    write(&project, "zlib/real.sh", "#!/bin/sh\nexport v=1\n");
    write(&project, "links/README", "");
    write(&project, "../out/README", "");
    for (target, link) in [
        ("../zlib/real.sh", "links/x.sh"),
        ("../zlib", "links/current"),
        ("../project/zlib/real.sh", "../out/y.sh"),
    ] {
        std::os::unix::fs::symlink(target, project.join(link)).unwrap();
    }
    let folder = project.join("zlib");
    let sources = [
        ". links/x.sh".to_owned(),
        ". links/current/real.sh".to_owned(),
        ". ../out/y.sh".to_owned(),
        format!("# shellcheck source-path={}\n. real.sh", folder.display()),
    ];
    for (at, source) in sources.iter().enumerate() {
        let text = format!("#!/bin/sh\ntrue\n{source}\necho \"$v\" $1\n");
        write(&project, &format!("app/{at}.sh"), &text);
    }
    let options = rasp(&project)
        .env("SHELLCHECK_OPTS", "-S style")
        .output()
        .unwrap();
    let with_options: serde_json::Value = serde_json::from_slice(&options.stdout).unwrap();
    for report in [with_options, lint(&project, None)] {
        let expected: Vec<(String, String)> = (0..sources.len())
            .map(|at| (format!("app/{at}.sh"), "shellcheck/SC2086".to_owned()))
            .collect();
        assert_eq!(rules(&report), expected, "{report}");
    }
}

#[cfg(unix)]
#[test]
fn one_script_that_breaks_a_large_run_does_not_send_all_others_alone() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    for at in 0..250 {
        write(project.path(), &format!("m/{at}.sh"), "#!/bin/sh\ntrue\n");
    }
    write(project.path(), "z/unreadable.sh", "#!/bin/sh\ntrue\n");
    let log = tools.path().join("log");
    let report = rasp(project.path())
        .env("RASP_SHELLCHECK", fake_shellcheck(tools.path()))
        .env("LOG", &log)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(report["failed"].as_array().unwrap().len(), 1, "{report}");
    let message = report["failed"][0]["message"].as_str().unwrap();
    assert!(message.contains("z/unreadable.sh"), "{message}");
    let runs = std::fs::read_to_string(log).unwrap().lines().count();
    assert!(runs <= 50, "{runs}");
}

#[cfg(unix)]
#[test]
fn a_source_counts_however_it_is_written_when_one_run_names_all_scripts() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    for at in 0..300 {
        write(root, &format!("m/{at}.sh"), "#!/bin/sh\ntrue\n");
    }
    write(root, "my env.sh", "#!/bin/bash\nexport one=1\n");
    write(root, "z/my env.sh", "#!/bin/bash\nexport two=2\n");
    write(root, "z/a\\b.sh", "#!/bin/bash\nexport two=2\n");
    write(root, "z/lib.sh", "#!/bin/bash\nexport two=2\n");
    let sources = [
        "x=$(. \"./my env.sh\"; echo \"$one\"); echo \"$x\"",
        "x=$(. \"z/my env.sh\"; echo \"$two\"); echo \"$x\"",
        "echo \"foo\nbar\"; . \"z/my env.sh\"; echo \"$two\"",
        "# shellcheck source=z/a\\b.sh\n. \"$1\"; echo \"$two\"",
        ". $'z/l\\x69b.sh'; echo \"$two\"",
    ];
    for (at, source) in sources.iter().enumerate() {
        let directive = ["", "# shellcheck disable=SC1091\n"];
        for (hidden, directive) in directive.iter().enumerate() {
            let text = format!("#!/bin/bash\n{directive}true\n{source}\n");
            write(root, &format!("a/{at}-{hidden}.sh"), &text);
        }
    }
    let (report, runs) = runs_of(rasp(root).env("SHELLCHECK_OPTS", "-S warning"));
    assert_eq!(rules(&report), [], "{report}");
    assert_eq!(runs, 1);
}

#[cfg(unix)]
#[test]
fn a_script_that_mentions_more_scripts_than_fit_one_command_is_still_linted() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let mut list = "#!/bin/sh\n# shellcheck disable=SC1091\n".to_owned();
    for at in 0..2600 {
        let rel = format!("{0}/{0}/{at}.sh", "n".repeat(100));
        write(project.path(), &rel, "#!/bin/sh\ntrue\n");
        list.extend(["echo ./", &rel, "\n"]);
    }
    write(project.path(), "all.sh", &list);
    let text = "#!/bin/sh\n# shellcheck disable=SC1091\n# run after ./all.sh\ntrue\n";
    write(project.path(), "ci.sh", text);
    let output = rasp(project.path())
        .env("RASP_SHELLCHECK", fake_shellcheck(tools.path()))
        .env("SHELLCHECK_OPTS", "-S style")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["failed"], serde_json::json!([]), "{report}");
    assert_eq!(rules(&report).len(), 2602, "{report}");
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
        let output = rasp(dir.path())
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", dir.path().join("cache"))
            .output()
            .unwrap();
        let report = serde_json::from_slice(&output.stdout).unwrap();
        rules(&report)
            .into_iter()
            .filter(|(path, _)| path.contains("a.yml"))
            .count()
    };
    write(dir.path(), "lib.sh", "#!/bin/sh\necho \"$value\"\n");
    let before = run();
    write(dir.path(), "lib.sh", "#!/bin/sh\necho hi\n");
    let after = run();
    assert!(after > before, "{before} {after}");
}
