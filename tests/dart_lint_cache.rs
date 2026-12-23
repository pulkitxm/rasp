#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Project {
    dir: tempfile::TempDir,
}

const FILES: &[(&str, &str)] = &[
    ("app/pubspec.yaml", "name: app\n"),
    ("app/analysis_options.yaml", "include: base.yaml\n"),
    (
        "app/base.yaml",
        "include: [../shared.yaml, 'package:near/lints.yaml']\n",
    ),
    ("shared.yaml", "linter:\n"),
    ("near/lib/lints.yaml", "linter:\n"),
    ("app/lib/a.dart", "import '../bin/tool.dart';\n"),
    ("app/lib/b.dart", "import 'package:near/near.dart';\n"),
    ("app/bin/tool.dart", "void main() {}\n"),
    ("near/lib/near.dart", "int near = 1;\n"),
    ("hosted/pub.dev/far-1.0.0/lib/far.dart", "int far = 1;\n"),
    (
        "app/.dart_tool/package_config.json",
        r#"{"configVersion":2,"packages":[{"name":"near","rootUri":"../../near","packageUri":"lib/"},{"name":"far","rootUri":"../../hosted/pub.dev/far-1.0.0","packageUri":"lib/"},{"name":"app","rootUri":"../","packageUri":"lib/"}]}"#,
    ),
    ("sdk/version", "3.14.4\n"),
];

impl Project {
    fn new() -> Self {
        let project = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        for (rel, text) in FILES {
            project.write(rel, text);
        }
        project.dart("");
        project
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.path(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn dart(&self, meanwhile: &str) {
        let script = format!(
            "#!/bin/sh\necho run >> '{0}'\n{meanwhile}\necho \"INFO|LINT|SOME_RULE|{1}|1|1|1|found\"\nexit 1\n",
            self.path("runs").display(),
            self.path("app/lib/a.dart").display()
        );
        self.write("sdk/bin/dart", &script);
        std::fs::set_permissions(
            self.path("sdk/bin/dart"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }

    fn lint(&self) -> bool {
        self.lint_from(&self.path("app"))
    }

    fn lint_from(&self, root: &Path) -> bool {
        let runs = || std::fs::read_to_string(self.path("runs")).map_or(0, |text| text.len());
        let before = runs();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .current_dir(root)
            .env("RASP_DART", self.path("sdk/bin/dart"))
            .env("RASP_CACHE_DIR", self.path("cache"))
            .env("PUB_CACHE", self.path(""))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(shown.contains("dart/some_rule"), "{output:?}");
        runs() > before
    }
}

#[test]
fn dart_analyze_runs_again_only_when_something_it_reads_changed() {
    let project = Project::new();
    assert!(project.lint());
    assert!(!project.lint());
    for (rel, text) in [
        ("app/lib/a.dart", "import '../bin/tool.dart';\n\n"),
        ("app/lib/new.dart", ""),
        ("app/lib/deep/data.g.dart", "int a = 1;\n"),
        ("app/.dart_tool/build/generated/app/lib/x.dart", ""),
        ("shared.yaml", "linter:\n  rules:\n"),
        ("near/lib/lints.yaml", "linter:\n  rules:\n"),
        ("app/base.yaml", "linter:\n  rules:\n"),
        ("app/analysis_options.yaml", "include: base.yaml\n\n"),
        ("app/pubspec.yaml", "name: app\nversion: 1.0.0\n"),
        ("analysis_options.yaml", ""),
        ("app/assets/a.txt", ""),
        ("near/lib/near.dart", "int near = 2;\n"),
        ("near/lib/src/new.dart", ""),
        (
            "hosted/pub.dev/far-1.0.0/lib/far.dart",
            "int farther = 1;\n",
        ),
        ("sdk/version", "3.14.5\n"),
        (
            "app/.dart_tool/package_config.json",
            r#"{"configVersion":2,"packages":[{"name":"app","rootUri":"../","packageUri":"lib/"}]}"#,
        ),
    ] {
        project.write(rel, text);
        assert_eq!(project.lint(), !rel.ends_with("a.txt"), "{rel} was changed");
        assert!(!project.lint(), "{rel} is known");
    }
    std::fs::remove_file(project.path("app/lib/new.dart")).unwrap();
    assert!(project.lint(), "a file is gone");
}

#[test]
fn dart_analyze_is_not_cached_when_it_may_read_more_than_rasp_knows() {
    for (rel, text) in [
        ("app/lib/a.dart", "import '../../elsewhere/x.dart';\n"),
        ("app/lib/a.dart", "import 'file:///x.dart';\n"),
        ("near/lib/near.dart", "import '../../elsewhere/x.dart';\n"),
        ("app/lib/a.dart", "part 'a.inc';\n"),
        (
            "app/lib/a.dart",
            "@A<int>()\nimport '../../elsewhere/x.dart';\n",
        ),
        ("app/pubspec.yaml", "name: a\nname: b\n"),
        ("app/analysis_options.yaml", "analyzer:\n  plugins: [x]\n"),
        ("app/.dart_tool/package_config.json", "broken"),
        ("shared.yaml", "analyzer:\n  plugins: [x]\n"),
        ("near/lib/lints.yaml", "analyzer:\n  plugins: [x]\n"),
        ("app/analysis_options.yaml", "\"plug\\x69ns\": {x: any}\n"),
        ("app/base.yaml", "include: file:///shared.yaml\n"),
        ("app/base.yaml", "include: a\ninclude: b\n"),
    ] {
        let project = Project::new();
        assert!(project.lint());
        assert!(!project.lint());
        project.write(rel, text);
        assert!(project.lint());
        assert!(project.lint(), "{rel}: {text}");
    }
    let project = Project::new();
    project.write("elsewhere/x.dart", "");
    std::os::unix::fs::symlink(project.path("elsewhere"), project.path("app/lib/link")).unwrap();
    assert!(project.lint());
    assert!(project.lint(), "a linked folder");
}

#[test]
fn a_change_while_dart_analyze_runs_is_not_taken_for_checked() {
    let project = Project::new();
    project.dart(&format!(
        "echo 'int b = 1;' > '{}'",
        project.path("app/lib/b.dart").display()
    ));
    assert!(project.lint());
    assert!(project.lint());
    assert!(!project.lint());
}

#[test]
fn the_results_of_a_package_serve_every_part_of_it() {
    let project = Project::new();
    let options = project.path("app/analysis_options.yaml");
    let shared = format!(
        "echo 'WARNING|STATIC_WARNING|OLD_RULE|{}|1|1|1|old'",
        options.display()
    );
    project.dart(&shared);
    let root = project.path("app");
    let shown = |path: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", path])
            .current_dir(&root)
            .env("RASP_DART", project.path("sdk/bin/dart"))
            .env("RASP_CACHE_DIR", project.path("cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let count = |rule: &str| text.matches(rule).count();
        (count("dart/some_rule"), count("dart/old_rule"))
    };
    let runs = || std::fs::read_to_string(project.path("runs")).unwrap();
    assert_eq!(shown("."), (1, 1));
    let before = runs();
    for (path, expected) in [
        (".", (1, 1)),
        ("lib", (1, 1)),
        ("lib/a.dart", (1, 1)),
        ("lib/b.dart", (0, 1)),
        ("bin/tool.dart", (0, 1)),
    ] {
        assert_eq!(shown(path), expected, "{path}");
    }
    assert_eq!(runs(), before, "dart analyze ran again");
}

#[test]
fn a_dart_analyze_that_fails_without_a_finding_is_no_clean_check() {
    let project = Project::new();
    project.dart("exit 3");
    let shown = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "lib/a.dart"])
            .current_dir(project.path("app"))
            .env("RASP_DART", project.path("sdk/bin/dart"))
            .env("RASP_CACHE_DIR", project.path("cache"))
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).contains("dart analyze failed"),
        )
    };
    assert_eq!(shown(), (Some(2), true));
    assert_eq!(shown(), (Some(2), true));
}

#[test]
fn a_file_the_pubspec_names_is_part_of_what_dart_analyze_reads() {
    let project = Project::new();
    for (entry, file) in [
        ("[assets/logo.png]", "app/assets/2.0x/logo.png"),
        ("[my dir/a.png]", "app/my dir/a.png"),
        ("[\"assets/my file.png\"] # note", "app/assets/my file.png"),
        ("[{path: \"logo\\u00e9.png\"}]", "app/logo\u{e9}.png"),
    ] {
        project.write(
            "app/pubspec.yaml",
            &format!("name: app\nflutter:\n  assets: {entry}\n"),
        );
        project.write(file, "");
        assert!(project.lint(), "{entry}");
        assert!(!project.lint(), "{entry} is known");
        std::fs::remove_file(project.path(file)).unwrap();
        assert!(project.lint(), "{file} is gone");
    }
}

#[test]
fn a_finding_above_the_linted_folder_is_shown_every_time() {
    let project = Project::new();
    project.dart(&format!(
        "echo 'WARNING|STATIC_WARNING|OLD_RULE|{}|1|1|1|old'",
        project.path("app/pubspec.yaml").display()
    ));
    for _ in 0..2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .current_dir(project.path("app/lib"))
            .env("RASP_DART", project.path("sdk/bin/dart"))
            .env("RASP_CACHE_DIR", project.path("cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        assert_eq!(shown.matches("dart/old_rule").count(), 1, "{output:?}");
    }
}

#[test]
fn a_dependency_outside_the_pub_cache_counts_by_its_content() {
    let project = Project::new();
    let config = r#"{"configVersion":2,"packages":[{"name":"far","rootUri":"../../x/hosted/far","packageUri":"lib/"}]}"#;
    project.write("app/.dart_tool/package_config.json", config);
    let source = project.path("x/hosted/far/lib/far.dart");
    project.write("x/hosted/far/lib/far.dart", "int far = 1;\n");
    let time = std::fs::metadata(&source).unwrap().modified().unwrap();
    assert!(project.lint());
    assert!(!project.lint());
    std::fs::write(&source, "int far = 2;\n").unwrap();
    let file = std::fs::File::options().write(true).open(&source).unwrap();
    file.set_modified(time).unwrap();
    assert!(project.lint());
}

#[test]
fn the_links_flutter_makes_for_its_plugins_do_not_stop_the_cache() {
    let project = Project::new();
    std::fs::create_dir_all(project.path("app/.fvm")).unwrap();
    std::os::unix::fs::symlink(project.path("near"), project.path("app/.fvm/sdk")).unwrap();
    let links = project.path("app/linux/flutter/ephemeral/.plugin_symlinks");
    std::fs::create_dir_all(&links).unwrap();
    std::os::unix::fs::symlink(project.path("near"), links.join("near")).unwrap();
    assert!(project.lint());
    assert!(!project.lint());
    project.write(
        "app/lib/a.dart",
        "import '../linux/flutter/ephemeral/.plugin_symlinks/near/lib/near.dart';\n",
    );
    assert!(project.lint());
    assert!(project.lint());
}

#[test]
fn options_that_include_themselves_in_many_spellings_are_read_once() {
    let project = Project::new();
    let include = "include: [x/../analysis_options.yaml, y/../analysis_options.yaml, z/../analysis_options.yaml]\n";
    project.write("app/analysis_options.yaml", include);
    for dir in ["x", "y", "z"] {
        std::fs::create_dir_all(project.path("app").join(dir)).unwrap();
    }
    assert!(project.lint());
    assert!(!project.lint());
}

#[test]
fn only_the_library_of_a_dependency_counts() {
    let project = Project::new();
    project.write(
        "near/test/a_test.dart",
        "import '../../elsewhere/x.dart';\n",
    );
    assert!(project.lint());
    assert!(!project.lint());
    project.write("near/test/a_test.dart", "int changed = 1;\n");
    assert!(!project.lint());
    std::fs::remove_dir_all(project.path("near/lib")).unwrap();
    assert!(project.lint());
    assert!(!project.lint());
}

#[test]
fn generated_files_beside_the_package_config_count() {
    let project = Project::new();
    let generated = "app/.dart_tool/build/generated/m/lib/a.g.dart";
    project.write("app/lib/a.dart", "");
    project.write("app/pkgs/m/pubspec.yaml", "name: m\n");
    project.write("app/pkgs/m/lib/a.dart", "part 'a.g.dart';\n");
    project.write(generated, "part of 'a.dart';\n");
    project.dart(&format!(
        "echo 'INFO|LINT|SOME_RULE|{}|1|1|1|found'",
        project.path("app/pkgs/m/lib/a.dart").display()
    ));
    let member = project.path("app/pkgs/m");
    assert!(project.lint_from(&member));
    assert!(!project.lint_from(&member));
    project.write(generated, "part of 'a.dart';\nint a = 1;\n");
    assert!(project.lint_from(&member));
    assert!(!project.lint_from(&member));
    std::fs::remove_file(project.path(generated)).unwrap();
    assert!(project.lint_from(&member));
    project.write(generated, "import '../../x.dart';\n");
    assert!(project.lint_from(&member));
    assert!(project.lint_from(&member));
}

#[test]
fn text_that_looks_like_a_directive_does_not_stop_the_cache() {
    let project = Project::new();
    let mut text = "var a = [\n".to_owned();
    for _ in 0..20_000 {
        text.push_str("  {'type': 'part', 'text': \"import '../../../x.txt'\"},\n");
    }
    text.push_str("];\n");
    project.write("near/lib/near.dart", &text);
    project.write(
        "app/notes.yaml",
        &"a: Don't \"import\" 'x'\n".repeat(20_000),
    );
    let started = std::time::Instant::now();
    assert!(project.lint());
    assert!(!project.lint());
    assert!(started.elapsed().as_secs() < 20);
}

#[test]
fn a_dependency_behind_a_link_in_a_hidden_folder_counts() {
    let project = Project::new();
    std::fs::create_dir_all(project.path("app/.deps")).unwrap();
    std::os::unix::fs::symlink(project.path("near"), project.path("app/.deps/near")).unwrap();
    let config = r#"{"configVersion":2,"packages":[{"name":"near","rootUri":"../.deps/near","packageUri":"lib/"}]}"#;
    project.write("app/.dart_tool/package_config.json", config);
    assert!(project.lint());
    assert!(!project.lint());
    project.write("near/lib/near.dart", "String near = '';\n");
    assert!(project.lint());
    assert!(!project.lint());
}

#[test]
fn the_folder_a_workspace_pattern_starts_from_counts() {
    let project = Project::new();
    project.write(
        "app/pubspec.yaml",
        "name: app\nworkspace: ['pkgs/*/member']\n",
    );
    std::fs::create_dir_all(project.path("app/pkgs")).unwrap();
    assert!(project.lint());
    assert!(!project.lint());
    std::fs::remove_dir(project.path("app/pkgs")).unwrap();
    assert!(project.lint());
}

#[test]
fn the_options_flutter_writes_do_not_stop_the_cache() {
    let project = Project::new();
    project.write(
        "app/analysis_options.yaml",
        "# A set of recommended lints for Flutter apps, packages, and plugins.\ninclude: package:flutter_lints/flutter.yaml\nlinter:\n  rules:\n    # avoid_print: false\n",
    );
    assert!(project.lint());
    assert!(!project.lint());
}
