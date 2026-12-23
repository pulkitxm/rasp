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
        ("app/analysis_options.yaml", "analyzer:\n  plugins: [x]\n"),
        ("app/.dart_tool/package_config.json", "broken"),
        ("shared.yaml", "analyzer:\n  plugins: [x]\n"),
        ("near/lib/lints.yaml", "analyzer:\n  plugins: [x]\n"),
        ("app/base.yaml", "include: file:///shared.yaml\n"),
        ("app/base.yaml", "include: a\ninclude: b\n"),
    ] {
        let project = Project::new();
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
