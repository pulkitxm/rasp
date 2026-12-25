use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const UGLY: &str = "x  =  1\nputs  x\n";
const NEAT: &str = "x = 1\nputs x\n";
const SHARED: &str = "AllCops:\n  Exclude:\n    - db/*schema.rb\n";

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_RUBOCOP") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_RUBOCOP must point at the official rubocop in CI"
    );
    None
}

fn knows(rubocop: &Path, options: &str) -> bool {
    let help = Command::new(rubocop).arg("--help").output().unwrap();
    let help = String::from_utf8_lossy(&help.stdout);
    let newer = ["--changed", "--diff"];
    let mut given = options.split_whitespace();
    !given.any(|option| newer.contains(&option) && !help.contains(option))
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        write(&root, rel, text);
    }
    (dir, root)
}

fn rasp(root: &Path, rubocop: &Path, args: &[&str], threads: &str) -> Output {
    rasp_command(root, rubocop, args, threads).output().unwrap()
}

fn rasp_command(root: &Path, rubocop: &Path, args: &[&str], threads: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("RASP_RUBOCOP", rubocop)
        .env("RAYON_NUM_THREADS", threads)
        .env("RASP_CACHE_DIR", root.parent().unwrap().join("cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RUBOCOP_CACHE_ROOT")
        .env_remove("RUBOCOP_OPTS");
    command
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel))
        .unwrap()
        .replace("\r\n", "\n")
}

fn official_layout(root: &Path, rubocop: &Path, rel: &str) -> String {
    let output = Command::new(rubocop)
        .args(["--fix-layout", "--force-exclusion", "--stderr"])
        .args(["--format=quiet", "--stdin", rel])
        .current_dir(root)
        .env_remove("RUBOCOP_OPTS")
        .stdin(Stdio::from(std::fs::File::open(root.join(rel)).unwrap()))
        .output()
        .unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn excludes_of_a_shared_config_hold_in_a_batch() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (".rubocop.yml", "inherit_from: config/shared.yml\n"),
        ("Gemfile", ""),
        ("config/shared.yml", SHARED),
        ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
        ("api/Gemfile", ""),
        ("api/config/shared.yml", SHARED),
    ]);
    let kept = [
        "db/schema.rb",
        "db/cache_schema.rb",
        "api/db/schema.rb",
        "api/db/cache_schema.rb",
    ];
    for rel in kept {
        write(&root, rel, UGLY);
    }
    let mut fixed = vec!["lib/db/schema.rb".to_owned()];
    for index in 0..12 {
        fixed.push(format!("db/migrate/m{index}.rb"));
        fixed.push(format!("api/lib/l {index}.rb"));
    }
    for rel in &fixed {
        write(&root, rel, UGLY);
    }
    let output = rasp(&root, &rubocop, &["fmt", "."], "2");
    let shown = String::from_utf8_lossy(&output.stderr);
    for rel in kept {
        assert_eq!(read(&root, rel), UGLY, "{rel}\n{shown}");
    }
    for rel in &fixed {
        assert_eq!(read(&root, rel), NEAT, "{rel}\n{shown}");
    }
}

#[test]
fn the_options_file_of_a_project_applies_and_a_change_to_it_is_seen() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
        ("Gemfile", ""),
        ("config/tight.yml", "Layout/IndentationWidth:\n  Width: 6\n"),
        ("my conf/wide.yml", "Layout/IndentationWidth:\n  Width: 8\n"),
    ]);
    let source = "def  f\n   1\nend\n";
    let mut printed = Vec::new();
    for options in [
        "",
        "--except Layout/ExtraSpacing\n",
        "--parallel --format progress\n",
        "--config config/tight.yml\n",
        "-c \"my conf/wide.yml\"\n",
    ] {
        write(&root, ".rubocop", options);
        write(&root, "lib/a.rb", source);
        let expected = official_layout(&root, &rubocop, "lib/a.rb");
        let output = rasp(&root, &rubocop, &["fmt", "."], "1");
        let shown = String::from_utf8_lossy(&output.stderr);
        assert_eq!(read(&root, "lib/a.rb"), expected, "{options}\n{shown}");
        printed.push(expected);
    }
    assert_ne!(printed[0], printed[1]);
    assert_eq!(printed[0], printed[2]);
    assert_ne!(printed[3], printed[4]);
    let shared = root.display().to_string().replace('\\', "/");
    let relative = "inherit_from: config/{de,x}*.yml\n".to_owned();
    let absolute = format!("inherit_from: \"{shared}/con*/deep.yml\"\n");
    let loaded = "require: ./a\n".to_owned();
    let width_from_b =
        "RuboCop::ConfigLoader.default_configuration['Layout/IndentationWidth']['Width'] = WIDTH\n";
    write(
        &root,
        "a.rb",
        &format!("require_relative 'b'\n{width_from_b}"),
    );
    let own = "AllCops:\n  NewCops: disable\n".to_owned();
    for (config, options, changed, width) in [
        (&own, "-c \"my conf/wide.yml\"", "my conf/wide.yml", 6),
        (&own, "--config=\"my conf/wide.yml\"", "my conf/wide.yml", 3),
        (&relative, "", "config/deep.yml", 5),
        (&relative, "", "config/deep.yml", 7),
        (&absolute, "", "config/deep.yml", 5),
        (&absolute, "", "config/deep.yml", 9),
        (&loaded, "", "b.rb", 4),
        (&loaded, "", "b.rb", 7),
    ] {
        write(&root, ".rubocop.yml", config);
        write(&root, ".rubocop", options);
        let text = if changed == "b.rb" {
            format!("WIDTH = {width}\n")
        } else {
            format!("Layout/IndentationWidth:\n  Width: {width}\n")
        };
        write(&root, changed, &text);
        write(&root, "lib/a.rb", source);
        let expected = official_layout(&root, &rubocop, "lib/a.rb");
        drop(rasp(&root, &rubocop, &["fmt", "."], "1"));
        assert_eq!(read(&root, "lib/a.rb"), expected, "{width}");
        assert!(
            expected.contains(&format!("\n{:width$}1\n", "")),
            "{expected}"
        );
    }
}

#[test]
fn modes_in_the_options_file_change_nothing_a_command_may_not_change() {
    let Some(rubocop) = official() else {
        return;
    };
    let options = [
        "-a",
        "-A",
        "--autocorrect --disable-uncorrectable",
        "--diff",
        "--lint",
        "--only Style/StringLiterals",
        "--display-only-correctable",
        "--display-only-failed --format junit",
        "--fix-layout",
        "--auto-gen-config --exclude-limit 10",
        "--list-target-files",
        "--version",
    ];
    std::thread::scope(|scope| {
        for options in options.chunks(3) {
            let rubocop = &rubocop;
            drop(scope.spawn(move || {
                for options in options.iter().filter(|options| knows(rubocop, options)) {
                    assert_mode_changes_nothing(rubocop, options);
                }
            }));
        }
    });
}

fn assert_mode_changes_nothing(rubocop: &Path, options: &str) {
    let source = "x  =  1\nputs  \"a\"\ny = 2\n";
    let layout = "x = 1\nputs \"a\"\ny = 2\n";
    let (_dir, root) = project(&[
        (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
        ("Gemfile", ""),
        (".rubocop", options),
        ("lib/a.rb", source),
        ("lib/b.rb", source),
    ]);
    let linted = rasp(&root, rubocop, &["lint", "."], "1");
    assert_eq!(read(&root, "lib/a.rb"), source, "lint {options}");
    let text = String::from_utf8_lossy(&linted.stdout);
    let wanted = if options == "--lint" {
        "rubocop/Lint/"
    } else {
        "rubocop/Style/"
    };
    assert!(text.contains(wanted), "{options}\n{text}");
    let output = rasp(&root, rubocop, &["fmt", "--no-cache", "."], "1");
    let shown = String::from_utf8_lossy(&output.stderr);
    for rel in ["lib/a.rb", "lib/b.rb"] {
        assert_eq!(read(&root, rel), layout, "fmt {options} {rel}\n{shown}");
    }
    assert!(!root.join(".rubocop_todo.yml").exists(), "{options}");
}

#[test]
fn a_project_in_the_home_folder_keeps_its_settings() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (".rubocop.yml", "inherit_from: config/shared.yml\n"),
        ("Gemfile", ""),
        ("config/shared.yml", SHARED),
        ("db/schema.rb", UGLY),
        ("lib/a.rb", UGLY),
    ]);
    std::fs::remove_dir(root.join(".git")).unwrap();
    let output = rasp_command(&root, &rubocop, &["fmt", "."], "1")
        .env("HOME", &root)
        .env("USERPROFILE", &root)
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stderr);
    assert_eq!(read(&root, "db/schema.rb"), UGLY, "{shown}");
    assert_eq!(read(&root, "lib/a.rb"), NEAT, "{shown}");
}

#[test]
fn files_without_a_project_belong_to_the_folder_rasp_runs_in() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[("tmp/z.rb", UGLY), ("lib/a.rb", UGLY)]);
    std::fs::remove_dir(root.join(".git")).unwrap();
    let expected = official_layout(&root, &rubocop, "tmp/z.rb");
    drop(rasp(&root, &rubocop, &["fmt", "."], "1"));
    assert_eq!(expected, UGLY);
    assert_eq!(read(&root, "tmp/z.rb"), UGLY);
    assert_eq!(read(&root, "lib/a.rb"), NEAT);
}

#[test]
fn a_config_named_in_the_options_file_replaces_the_config_of_the_folder() {
    let Some(rubocop) = official() else {
        return;
    };
    let include = "AllCops:\n  NewCops: disable\n  Include:\n    - lib/**/*.rb\n";
    let (_dir, root) = project(&[
        (".rubocop", "--config config/r.yml\n"),
        (".rubocop.yml", "require: no_such_gem_at_all\n"),
        ("Gemfile", ""),
        ("config/r.yml", include),
        ("db/schema.rb", UGLY),
        ("lib/a.rb", UGLY),
    ]);
    let output = rasp(&root, &rubocop, &["fmt", "."], "1");
    let shown = String::from_utf8_lossy(&output.stderr);
    assert_eq!(read(&root, "db/schema.rb"), UGLY, "{shown}");
    assert_eq!(read(&root, "lib/a.rb"), NEAT, "{shown}");
    assert!(output.status.success(), "{shown}");
}

#[test]
fn lint_keeps_the_cache_folder_of_the_project() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  CacheRootDirectory: tmp/rc\n",
        ),
        ("Gemfile", ""),
        ("lib/a.rb", UGLY),
    ]);
    drop(rasp(&root, &rubocop, &["lint", "."], "1"));
    assert!(root.join("tmp/rc/rubocop_cache").is_dir());
}

#[cfg(unix)]
#[test]
fn a_running_rubocop_server_is_left_alone() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
        ("Gemfile", ""),
        ("lib/a.rb", UGLY),
    ]);
    let server = |args: &[&str]| {
        let output = Command::new(&rubocop)
            .args(args)
            .current_dir(&root)
            .env("RUBOCOP_CACHE_ROOT", root.join("tmp"))
            .env_remove("RUBOCOP_OPTS")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let rasp = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&root)
            .env("RASP_RUBOCOP", &rubocop)
            .env("RASP_NO_CACHE", "1")
            .env("RUBOCOP_CACHE_ROOT", root.join("tmp"))
            .env_remove("RUBOCOP_OPTS")
            .output()
            .unwrap()
    };
    let started = server(&["--start-server"]);
    drop(rasp(&["lint", "lib"]));
    drop(rasp(&["fmt", "lib"]));
    let formatted = read(&root, "lib/a.rb");
    write(&root, "lib/a.rb", "puts  \"a\"\n");
    drop(server(&["-a", "lib"]));
    let corrected = read(&root, "lib/a.rb");
    drop(server(&["--stop-server"]));
    write(&root, ".rubocop", "--server\n");
    write(&root, "lib/a.rb", UGLY);
    drop(rasp(&["fmt", "lib"]));
    let asked = read(&root, "lib/a.rb");
    let status = server(&["--server-status"]);
    assert!(started.contains("server starting"), "{started}");
    assert_eq!(formatted, NEAT);
    assert_eq!(corrected, "puts 'a'\n");
    assert_eq!(asked, NEAT);
    assert!(status.contains("not running"), "{status}");
}

#[test]
fn paths_in_the_options_file_never_join_the_files_asked_for() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[(".rubocop.yml", "AllCops:\n  NewCops: disable\n")]);
    for options in [
        "lib\n",
        "--parallel lib/b.rb\n",
        "# the options of this project\n--parallel\n",
        "--changed lib\n",
        "nope.rb\n",
    ]
    .into_iter()
    .filter(|options| knows(&rubocop, options))
    {
        write(&root, ".rubocop", options);
        write(&root, "lib/a.rb", UGLY);
        write(&root, "lib/b.rb", UGLY);
        let output = rasp(&root, &rubocop, &["fmt", "lib/a.rb"], "1");
        assert_eq!(read(&root, "lib/a.rb"), NEAT, "{options}\n{output:?}");
        assert_eq!(read(&root, "lib/b.rb"), UGLY, "{options}\n{output:?}");
        write(&root, "lib/a.rb", UGLY);
        let lint = ["lint", "--output-format", "json", "lib/a.rb"];
        let output = rasp(&root, &rubocop, &lint, "1");
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(
            shown.contains("rubocop/Layout/ExtraSpacing"),
            "{options}\n{output:?}"
        );
        assert!(!shown.contains("lib/b.rb"), "{options}\n{shown}");
        let output = rasp(&root, &rubocop, &["lint", "--fix", "lib/a.rb"], "1");
        assert_ne!(read(&root, "lib/a.rb"), UGLY, "{options}\n{output:?}");
        assert_eq!(read(&root, "lib/b.rb"), UGLY, "{options}\n{output:?}");
    }
}

#[test]
fn a_name_that_begins_with_a_dash_is_a_file() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[(".rubocop.yml", "AllCops:\n  NewCops: disable\n")]);
    let files = ["a.rb", "foo.rb", "-ofoo.rb", "-a.rb"];
    for rel in files {
        write(&root, rel, UGLY);
    }
    let lint = rasp(
        &root,
        &rubocop,
        &["lint", "--output-format", "json", "."],
        "1",
    );
    let shown = String::from_utf8_lossy(&lint.stdout);
    for rel in files {
        assert!(shown.contains(&format!("\"{rel}\"")), "{rel}\n{shown}");
    }
    let output = rasp(&root, &rubocop, &["lint", "--fix", "."], "1");
    for rel in files {
        assert_eq!(read(&root, rel), NEAT, "{rel}\n{output:?}");
    }
}

#[test]
fn a_run_that_an_option_stops_early_is_a_failure_and_keeps_the_file() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
        (".rubocop", "--help\n"),
        ("lib/a.rb", UGLY),
    ]);
    for args in [
        ["fmt", "."].as_slice(),
        &["lint", "."],
        &["lint", "--fix", "."],
    ] {
        let output = rasp(&root, &rubocop, args, "1");
        assert_eq!(read(&root, "lib/a.rb"), UGLY, "{args:?}\n{output:?}");
        let shown = [output.stdout.as_slice(), &output.stderr].concat();
        let shown = String::from_utf8_lossy(&shown);
        assert!(
            shown.contains("stops RuboCop before it reads"),
            "{args:?}\n{shown}"
        );
        assert!(!shown.contains("no problems"), "{args:?}\n{shown}");
    }
}

#[test]
fn files_outside_the_folder_of_the_run_are_checked() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[("here/a.rb", UGLY), ("there/b.rb", UGLY)]);
    std::fs::remove_dir_all(root.join(".git")).unwrap();
    let there = root.join("there/b.rb").to_string_lossy().into_owned();
    for file in ["../there/b.rb", &there] {
        let lint = rasp(&root.join("here"), &rubocop, &["lint", file], "1");
        let shown = String::from_utf8_lossy(&lint.stdout);
        assert!(shown.contains("Layout/"), "{file}\n{lint:?}");
        let fixed = rasp(&root.join("here"), &rubocop, &["lint", "--fix", file], "1");
        assert_eq!(read(&root, "there/b.rb"), NEAT, "{file}\n{fixed:?}");
        write(&root, "there/b.rb", UGLY);
    }
}

#[test]
fn a_lint_after_a_fix_reads_the_files_again() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
        ("lib/a.rb", UGLY),
        ("lib/u.rb", "puts 1\n"),
    ]);
    let lint = || {
        let output = rasp(
            &root,
            &rubocop,
            &["lint", "--output-format", "json", "lib"],
            "1",
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let findings = |shown: &str| -> serde_json::Value {
        let mut shown: serde_json::Value = serde_json::from_str(shown).unwrap();
        shown["diagnostics"].take()
    };
    drop(rasp(&root, &rubocop, &["lint", "--fix", "lib"], "1"));
    write(&root, "lib/a.rb", UGLY);
    let after = lint();
    assert!(!after.contains("Comment: Missing"), "{after}");
    let (_other, fresh) = project(&[
        (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
        ("lib/a.rb", UGLY),
        ("lib/u.rb", "puts 1\n"),
    ]);
    let alone = rasp(
        &fresh,
        &rubocop,
        &["lint", "--output-format", "json", "lib"],
        "1",
    );
    let alone = String::from_utf8_lossy(&alone.stdout);
    assert_eq!(findings(&after), findings(&alone));
}

#[test]
fn a_project_that_rubocop_cannot_read_hides_no_other_one() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        ("good/.rubocop.yml", "AllCops:\n  NewCops: disable\n"),
        ("good/Gemfile", "\n"),
        ("good/a.rb", UGLY),
        ("bad/.rubocop.yml", "Layout: [\n"),
        ("bad/Gemfile", "\n"),
        ("bad/b.rb", UGLY),
        ("bad/c.rb", UGLY),
    ]);
    let lint = |args: &[&str]| {
        let args = [&["lint"], args].concat();
        let output = rasp(&root, &rubocop, &args, "2");
        let error = String::from_utf8_lossy(&output.stderr).into_owned();
        (
            String::from_utf8_lossy(&output.stdout).into_owned(),
            error.matches("rubocop could not lint bad").count(),
        )
    };
    for _ in 0..2 {
        let (shown, failures) = lint(&["."]);
        assert!(shown.contains("good/a.rb"), "{shown}");
        assert_eq!(failures, 1, "{shown}");
    }
    write(&root, "bad/.rubocop.yml", "AllCops:\n  NewCops: disable\n");
    let (shown, failures) = lint(&["."]);
    assert!(
        shown.contains("bad/b.rb") && shown.contains("bad/c.rb"),
        "{shown}"
    );
    assert_eq!(failures, 0);
}

#[test]
fn a_config_that_rubocop_cannot_read_hides_only_the_files_below_it() {
    let Some(rubocop) = official() else {
        return;
    };
    let good = "AllCops:\n  NewCops: disable\n";
    let (_dir, root) = project(&[
        ("Gemfile", "\n"),
        (".rubocop.yml", good),
        ("a.rb", UGLY),
        ("sub/.rubocop.yml", "Layout: [\n"),
        ("sub/b.rb", UGLY),
    ]);
    let output = rasp(&root, &rubocop, &["lint", "."], "2");
    let shown = String::from_utf8_lossy(&output.stdout);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains("a.rb"), "{shown}{error}");
    assert!(error.contains("rubocop could not lint sub:"), "{error}");
}

#[test]
fn every_project_that_rubocop_cannot_read_is_named() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        ("one/Gemfile", "\n"),
        ("one/.rubocop.yml", "Layout: [\n"),
        ("one/a.rb", UGLY),
        ("two/Gemfile", "\n"),
        ("two/.rubocop.yml", "require: not_there_at_all\n"),
        ("two/b.rb", UGLY),
    ]);
    let output = rasp(&root, &rubocop, &["lint", "."], "2");
    let error = String::from_utf8_lossy(&output.stderr);
    for name in ["one", "two"] {
        let line = format!("rubocop could not lint {name}:");
        assert!(error.contains(&line), "{error}");
    }
}
