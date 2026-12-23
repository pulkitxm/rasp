use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

const MARKED: &str = "x\n<<<<<<< HEAD\n";

fn tree(root: &Path, files: &[&str]) {
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
    for rel in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let manifest = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ["json", "toml", "xml", "kts", "mod"].contains(&ext));
        let text = if manifest { "" } else { MARKED };
        std::fs::write(path, text).unwrap();
    }
}

fn checked(dir: &Path, args: &[&str]) -> BTreeSet<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--format", "json"])
        .args(args)
        .current_dir(dir)
        .env("RASP_CACHE_DIR", dir.join(".git").join("rasp-cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "rasp printed no JSON: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|diagnostic| diagnostic["rule"] == "conflict-markers")
        .map(|diagnostic| diagnostic["path"].as_str().unwrap().replace('\\', "/"))
        .collect()
}

fn assert_only(root: &Path, args: &[&str], sources: &[&str]) {
    let want: BTreeSet<String> = sources.iter().map(|rel| (*rel).to_owned()).collect();
    assert_eq!(checked(root, args), want);
}

#[test]
fn gradle_output_is_skipped_and_build_packages_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let sources = [
        "app/src/main/java/org/demo/build/Task.java",
        "app/src/main/kotlin/org/demo/out/Writer.kt",
        "app/src/test/java/org/demo/build/TaskTest.java",
        "buildSrc/src/main/java/org/demo/build/Plugin.java",
    ];
    let output = [
        "build/classes/java/main/Generated.java",
        "app/build/generated/sources/Generated.java",
        "app/build/tmp/kotlin/Generated.kt",
        "buildSrc/build/generated/Generated.java",
        "app/out/production/Generated.java",
    ];
    let markers = ["settings.gradle.kts", "app/build.gradle.kts"];
    tree(dir.path(), &[&sources[..], &output, &markers].concat());
    assert_only(dir.path(), &[], &sources);
}

#[test]
fn maven_target_is_skipped_and_target_packages_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let sources = [
        "core/src/main/java/org/demo/aop/target/HotSwappable.java",
        "core/src/test/java/org/demo/dist/DistTest.java",
        "core/src/main/resources/org/demo/coverage/report.txt",
    ];
    let output = [
        "target/classes/Generated.java",
        "core/target/generated-sources/Generated.java",
        "core/target/site/coverage/report.txt",
    ];
    tree(
        dir.path(),
        &[&sources[..], &output, &["pom.xml", "core/pom.xml"]].concat(),
    );
    assert_only(dir.path(), &[], &sources);
}

#[test]
fn js_output_and_dependencies_are_skipped_and_src_build_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let sources = [
        "packages/next/src/build/index.ts",
        "packages/ui/src/out/render.ts",
        "packages/ui/src/dist/paths.ts",
        "src/coverage/merge.ts",
    ];
    let output = [
        "dist/index.js",
        "build/static/main.js",
        "out/index.js",
        "coverage/lcov-report/prettify.js",
        "packages/ui/dist/index.js",
        "packages/next/build/index.js",
        "packages/ui/coverage/report.js",
        "node_modules/pkg/src/build/index.js",
        "packages/ui/node_modules/pkg/src/dist/index.js",
        "src/vendor/jquery.js",
    ];
    let markers = [
        "package.json",
        "packages/next/package.json",
        "packages/ui/package.json",
    ];
    tree(dir.path(), &[&sources[..], &output, &markers].concat());
    assert_only(dir.path(), &[], &sources);
}

#[test]
fn rust_and_go_output_is_skipped_and_same_named_modules_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let sources = [
        "src/build/mod.rs",
        "crates/core/src/target/mod.rs",
        "cmd/tool/src/dist/main.go",
    ];
    let output = [
        "target/debug/build/demo/out/generated.rs",
        "crates/core/target/release/build/core/out/generated.rs",
        "vendor/github.com/pkg/errors/errors.go",
        "cmd/tool/vendor/golang.org/x/sys/unix.go",
    ];
    let markers = ["Cargo.toml", "crates/core/Cargo.toml", "go.mod"];
    tree(dir.path(), &[&sources[..], &output, &markers].concat());
    assert_only(dir.path(), &[], &sources);
}

#[test]
fn a_walk_that_starts_inside_src_still_checks_build_packages() {
    let dir = tempfile::tempdir().unwrap();
    let sources = ["app/src/main/java/org/demo/build/Task.java"];
    tree(
        dir.path(),
        &[sources[0], "app/build/generated/Generated.java"],
    );
    assert_only(dir.path(), &["app/src/main/java"], &sources);
    assert_only(dir.path(), &["app/src/main/java/org/demo/build"], &sources);
}

#[test]
fn a_project_inside_a_folder_named_src_still_skips_its_output() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("src").join("demo");
    std::fs::create_dir_all(&project).unwrap();
    let sources = ["lib/Main.java", "src/main/java/org/demo/build/Task.java"];
    tree(
        &project,
        &[
            &sources[..],
            &["build/classes/Generated.java", "dist/index.js"],
        ]
        .concat(),
    );
    assert_only(&project, &[], &sources);
}

#[test]
fn out_and_target_folders_tracked_by_git_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sources = ["target/arm/cpu.c", "video/out/gpu.c", "video/out/wl.c"];
    let output = [
        "audio/out/generated.c",
        "docs/video/out/generated.c",
        "extension/out/main.js",
    ];
    tree(root, &[&sources[..], &output].concat());
    std::fs::write(
        root.join("extension/package.json"),
        "{ \"main\": \"./out/main.js\" }",
    )
    .unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        );
    };
    std::fs::write(root.join(".gitignore"), "*.log\n").unwrap();
    git(&["add", "target/arm/cpu.c", "video", "extension"]);
    assert_only(root, &[], &sources);
    git(&["rm", "-rq", "--cached", "target"]);
    assert_only(root, &[], &sources[1..]);
}

#[test]
fn build_and_coverage_folders_tracked_by_git_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sources = [
        "build/release.mjs",
        "build/lib/build/steps.ts",
        "packages/app/build/index.ts",
        "tools/coverage/merge.py",
    ];
    let output = [
        "dist/index.js",
        "packages/app/dist/index.js",
        "packages/ui/build/index.js",
        "packages/ui/coverage/index.js",
    ];
    tree(root, &[&sources[..], &output].concat());
    for (folder, manifest) in [
        ("", "{ \"main\": \"dist/index.js\" }"),
        ("packages/app", "{ \"files\": [\"dist\"] }"),
    ] {
        std::fs::write(root.join(folder).join("package.json"), manifest).unwrap();
    }
    assert!(
        Command::new("git")
            .arg("add")
            .args([&sources[..], &output[..2]].concat())
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
    assert_only(root, &[], &sources);
    assert_only(root, &["packages"], &["packages/app/build/index.ts"]);
}

#[test]
fn a_build_folder_is_checked_with_every_version_of_the_git_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sources = [
        "build/steps.mjs",
        "packages/app/build/index.ts",
        "packages/app/index.ts",
    ];
    tree(
        root,
        &[&sources[..], &["packages/ui/build/index.js"]].concat(),
    );
    let git = |args: &[&str]| {
        let status = Command::new("git").args(args).current_dir(root).status();
        assert!(status.unwrap().success(), "{args:?}");
    };
    git(&["add", "-N", "build", "packages/app"]);
    assert_only(root, &[], &sources);
    git(&["update-index", "--index-version", "4"]);
    assert_only(root, &[], &sources);
    git(&["add", "build", "packages/app"]);
    assert_only(root, &[], &sources);
    git(&["update-index", "--index-version", "2"]);
    assert_only(root, &[], &sources);
}

#[test]
fn a_tracked_build_folder_that_the_package_publishes_is_output() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tree(
        root,
        &["index.js", "build/bundle.js", "coverage/prettify.js"],
    );
    for (manifest, checked) in [
        ("{ \"main\": \"./build/bundle.js\" }", &["index.js"][..]),
        ("{ \"files\": [\"build\"] }", &["index.js"]),
        (
            "{ \"scripts\": { \"build\": \"node build/bundle.js\" } }",
            &["index.js", "build/bundle.js"],
        ),
    ] {
        std::fs::write(root.join("package.json"), manifest).unwrap();
        let status = Command::new("git")
            .args(["add", "."])
            .current_dir(root)
            .status();
        assert!(status.unwrap().success());
        assert_only(root, &[], checked);
    }
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn git_add(root: &Path, paths: &[&str]) {
    let status = Command::new("git")
        .args(["add", "-f"])
        .args(paths)
        .current_dir(root)
        .status();
    assert!(status.unwrap().success());
}

fn completeness(dir: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--format", "json"])
        .args(args)
        .current_dir(dir)
        .env("RASP_CACHE_DIR", dir.join(".git").join("rasp-cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    (
        report["summary"]["complete"].as_bool().unwrap(),
        String::from_utf8_lossy(&output.stderr).replace('\\', "/"),
    )
}

#[test]
fn tracked_folders_named_like_output_are_source_in_every_layout() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sources = [
        "build/ci.go",
        "internal/build/env.go",
        "internal/dist/dist.go",
        "internal/out/out.go",
        "internal/target/target.go",
        "internal/coverage/coverage.go",
        "packages/build/src.js",
        "packages/dist/index.js",
        "python/build/namespace.py",
    ];
    tree(root, &sources);
    write(root, "go.mod", "module demo\n");
    write(root, "package.json", "{ \"workspaces\": [\"packages/*\"] }");
    write(
        root,
        "packages/dist/package.json",
        "{ \"main\": \"index.js\" }",
    );
    git_add(root, &sources);
    assert_only(root, &[], &sources);
    let (complete, stderr) = completeness(root, &[]);
    assert!(complete, "{stderr}");
    assert!(!stderr.contains("skipped"), "{stderr}");
}

#[test]
fn a_tracked_folder_that_a_project_file_calls_output_is_skipped_and_named() {
    for (manifest, text, folder) in [
        (
            "package.json",
            "{ \"exports\": { \".\": \"./dist/i.js\" } }",
            "dist",
        ),
        (
            "package.json",
            "{ \"scripts\": { \"b\": \"vite build\" } }",
            "dist",
        ),
        (
            "package.json",
            "{ \"scripts\": { \"b\": \"tsc --outDir out\" } }",
            "out",
        ),
        (
            "tsconfig.build.json",
            "// c\n{ \"compilerOptions\": { \"outDir\": \"./dist/\", }, }",
            "dist",
        ),
        (
            "action.yml",
            "runs:\n  using: node24\n  main: dist/index.js\n",
            "dist",
        ),
        ("Cargo.toml", "[package]\nname = \"demo\"\n", "target"),
        ("pom.xml", "<project/>\n", "target"),
        ("build.gradle", "", "build"),
        (
            ".cargo/config.toml",
            "[build]\ntarget-dir = \"out\"\n",
            "out",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let file = format!("{folder}/index.js");
        tree(root, &["index.js", &file]);
        write(root, manifest, text);
        git_add(root, &["index.js", &file]);
        assert_only(root, &[], &["index.js"]);
        let (complete, stderr) = completeness(root, &[]);
        assert!(!complete, "{manifest}");
        let said = format!("warning: skipped {folder}: git tracks files in it, but ");
        assert!(stderr.contains(&said), "{manifest}: {stderr}");
        write(
            root,
            "rasp.toml",
            &format!("[files]\nexclude = [\"{folder}/**\"]\n"),
        );
        let (complete, stderr) = completeness(root, &[]);
        assert!(complete, "{manifest}: {stderr}");
        assert!(!stderr.contains("skipped"), "{manifest}: {stderr}");
    }
}

#[test]
fn a_report_in_a_tracked_folder_is_output() {
    for (marker, folder) in [
        ("coverage/lcov.info", "coverage"),
        ("coverage/lcov-report/prettify.js", "coverage"),
        ("build/CMakeCache.txt", "build"),
        ("dist/CACHEDIR.TAG", "dist"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let file = format!("{folder}/report.js");
        tree(root, &["index.js", &file]);
        write(root, marker, "x\n");
        git_add(root, &["."]);
        assert_only(root, &[], &["index.js"]);
        assert!(!completeness(root, &[]).0, "{marker}");
    }
}

#[test]
fn untracked_output_is_skipped_quietly() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let output = [
        "dist/foo-1.0/src/lib.js",
        "dist/index.js",
        "build/lib/demo/__init__.py",
    ];
    tree(root, &[&["index.js"][..], &output].concat());
    write(
        root,
        "dist/foo-1.0/Cargo.toml",
        "[package]\nname = \"foo\"\n",
    );
    git_add(root, &["index.js"]);
    assert_only(root, &[], &["index.js"]);
    let (complete, stderr) = completeness(root, &[]);
    assert!(complete, "{stderr}");
    assert!(!stderr.contains("skipped"), "{stderr}");
}

#[test]
fn new_crates_and_swift_targets_are_source_before_git_knows_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sources = [
        "Sources/build/main.swift",
        "Sources/Tool/out/write.swift",
        "Tests/dist/test.swift",
        "build/xtask/src/main.rs",
    ];
    tree(root, &sources);
    write(root, "Package.swift", "// swift-tools-version:5.9\n");
    write(root, "Cargo.toml", "[workspace]\nmembers = [\"build/*\"]\n");
    write(
        root,
        "build/xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\n",
    );
    assert_only(root, &[], &sources);
}

#[test]
fn a_staged_file_in_a_skipped_tracked_folder_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tree(root, &["dist/index.js"]);
    write(root, "package.json", "{ \"main\": \"dist/index.js\" }");
    git_add(root, &["dist/index.js"]);
    let (complete, stderr) = completeness(root, &["--staged"]);
    assert!(!complete, "{stderr}");
    assert!(stderr.contains("skipped dist: "), "{stderr}");
}

#[test]
fn a_manifest_above_or_beside_a_folder_can_call_it_output() {
    for (manifest, text, output) in [
        (
            "setup/action.yml",
            "runs:\n  using: node24\n  main: '../dist/setup/main.js'\n",
            "dist/setup/main.js",
        ),
        (
            "package.json",
            "{\"files\": [\"js/{src,dist}/**/*.js\"]}",
            "js/dist/alert.js",
        ),
        (
            "package.json",
            "{\"main\": \"js/dist/index.js\"}",
            "js/dist/index.js",
        ),
        (
            "package.json",
            "{\"scripts\": {\"compile\": \"webpack --mode production\"}}",
            "dist/main.js",
        ),
        (
            "Makefile",
            "install:\n\tkustomize build config > dist/install.yaml\n",
            "dist/install.yaml",
        ),
        (
            "tools/package.json",
            "{\"scripts\": {\"compile\": \"esbuild a.ts --outfile=../dist/a.js\"}}",
            "dist/a.js",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        tree(root, &["index.js", output]);
        write(root, manifest, text);
        git_add(root, &["."]);
        assert_only(root, &[], &["index.js"]);
        let (complete, stderr) = completeness(root, &[]);
        assert!(!complete, "{text}");
        assert!(stderr.contains("says it is build output"), "{stderr}");
    }
}

#[test]
fn compiled_files_make_a_tracked_folder_output() {
    for (files, text) in [
        (&["dist/a.js", "dist/a.js.map"][..], "a();\n"),
        (
            &["dist/deep/er/a.js"][..],
            "a();\n//# sourceMappingURL=a.js.map\n",
        ),
        (
            &["build/a.js"][..],
            "\"use strict\";\nObject.defineProperty(exports, \"__esModule\", { value: true });\n",
        ),
        (
            &["dist/a.js"][..],
            "(() => {\n/******/ \tvar m = {};\n})();\n",
        ),
        (&["dist/a.js"][..], "a();\n//# sourceMappingURL=a.js.map\n"),
        (
            &["dist/a.js"][..],
            "\"use strict\";\nvar __defProp = Object.defineProperty;\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        tree(root, &["index.js"]);
        for file in files {
            write(root, file, text);
        }
        git_add(root, &["."]);
        let (complete, stderr) = completeness(root, &[]);
        assert!(!complete, "{files:?}");
        assert!(stderr.contains("compiled output"), "{stderr}");
    }
}

#[test]
fn hand_written_build_folders_stay_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sources = [
        "build/css-minify.js",
        "build/fixtures/bundle.js",
        "build/vendor.min.js",
        "pkgs/build/src/index.js",
        "pkgs/build/dist.js",
    ];
    tree(root, &sources);
    write(
        root,
        "build/css-minify.js",
        &format!("write(`/*# sourceMappingURL=${{map}} */`);\n{MARKED}"),
    );
    write(
        root,
        "build/fixtures/bundle.js",
        &format!("{MARKED}//# sourceMappingURL=a.map\n"),
    );
    write(root, "pkgs/build/package.json", "{}");
    write(
        root,
        "package.json",
        "{\"exports\": {\"./build\": \"./pkgs/build/dist.js\"}}",
    );
    git_add(root, &["."]);
    assert_only(
        root,
        &[],
        &[
            "build/css-minify.js",
            "build/fixtures/bundle.js",
            "pkgs/build/src/index.js",
            "pkgs/build/dist.js",
        ],
    );
    let (complete, stderr) = completeness(root, &[]);
    assert!(complete, "{stderr}");
}

#[test]
fn a_crate_that_a_manifest_points_at_is_source_before_git_knows_it() {
    for manifest in [
        "[package]\nname = \"a\"\n[dependencies]\nh = { path = \"build/helper\" }\n",
        "[package]\nname = \"a\"\nbuild = \"build/helper/main.rs\"\n",
        "[workspace]\n[workspace.dependencies]\nh = { path = \"./build/helper\" }\n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        tree(root, &["build/helper/main.rs"]);
        write(root, "Cargo.toml", manifest);
        write(root, "build/helper/Cargo.toml", "[package]\nname = \"h\"\n");
        git_add(root, &["Cargo.toml"]);
        assert_only(root, &[], &["build/helper/main.rs"]);
    }
}

#[test]
fn a_submodule_named_like_output_is_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tree(root, &["index.js", "build/tool.js"]);
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
    for args in [
        &["init", "-q"][..],
        &["add", "."][..],
        &["commit", "-qm", "x"][..],
    ] {
        let status = Command::new("git")
            .args(identity)
            .args(args)
            .current_dir(root.join("build"))
            .status();
        assert!(status.unwrap().success());
    }
    git_add(root, &["index.js", "build"]);
    assert_only(root, &[], &["index.js", "build/tool.js"]);
}

#[test]
fn hand_written_source_beside_compiled_files_keeps_the_folder_source() {
    for (compiled, text) in [
        (
            &["build/assets/lib.js", "build/assets/lib.js.map"][..],
            "a();\n",
        ),
        (&["build/jq.js", "build/jq.min.js"][..], "a();\n"),
        (&["build/a.js"][..], "a();\n//# sourceMappingURL=a.js.map\n"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        tree(root, &["build/ci.go", "build/gen.py"]);
        for file in compiled {
            write(root, file, text);
        }
        git_add(root, &["."]);
        assert_only(root, &[], &["build/ci.go", "build/gen.py"]);
        let (complete, stderr) = completeness(root, &[]);
        assert!(complete, "{stderr}");
    }
}

#[test]
fn a_short_flag_of_an_unrelated_command_declares_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tree(root, &["build/ci.go"]);
    write(
        root,
        "package.json",
        "{\"scripts\": {\"up\": \"docker compose up -d build\"}}",
    );
    git_add(root, &["."]);
    assert_only(root, &[], &["build/ci.go"]);
}

#[test]
fn a_package_with_its_own_sources_is_output_only_when_a_manifest_names_it_whole() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tree(root, &["index.js", "dist/src/a.py", "dist/package.json"]);
    write(
        root,
        "tsconfig.json",
        "{\"compilerOptions\": {\"outDir\": \"dist\"}}",
    );
    git_add(root, &["."]);
    assert_only(root, &[], &["index.js"]);
    assert!(!completeness(root, &[]).0);
}

#[test]
fn a_skip_outside_the_project_is_named_too() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    tree(&a, &["index.js"]);
    tree(&b, &["index.js", "dist/main.js"]);
    write(&b, "package.json", "{\"main\": \"dist/main.js\"}");
    git_add(&b, &["."]);
    let (complete, stderr) = completeness(&a, &[".", "../b"]);
    assert!(!complete, "{stderr}");
    assert!(stderr.contains("dist: git tracks files in it"), "{stderr}");
}

#[test]
fn the_mcp_check_tool_lists_the_folders_it_left_out() {
    use std::io::{BufRead as _, BufReader, Write as _};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tree(root, &["index.js", "dist/main.js"]);
    write(root, "package.json", "{\"main\": \"dist/main.js\"}");
    git_add(root, &["."]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".git").join("rasp-cache"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"check","arguments":{}}});
    writeln!(stdin, "{request}").unwrap();
    let mut line = String::new();
    let read = BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(read > 0);
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        reply["result"]["structuredContent"]["skipped"],
        serde_json::json!(["dist"]),
        "{reply}"
    );
}

#[cfg(unix)]
#[test]
fn a_named_pipe_in_a_tracked_folder_does_not_hang() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tree(root, &["build/ci.go"]);
    git_add(root, &["."]);
    let status = Command::new("mkfifo").arg(root.join("build/x.js")).status();
    assert!(status.unwrap().success());
    assert_only(root, &[], &["build/ci.go"]);
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    tree(dir.path(), &[]);
    for (rel, text) in files {
        write(dir.path(), rel, text);
    }
    git_add(dir.path(), &["."]);
    dir
}

fn said(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_CACHE_DIR", dir.join(".git").join("rasp-cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_path_declared_inside_a_folder_leaves_hand_written_code_checked() {
    for (manifest, text, declared) in [
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"outDir":"build/types"}}"#,
            "build/types/a.d.ts",
        ),
        (
            "Makefile",
            "v:\n\tgit describe > build/VERSION\n",
            "build/VERSION",
        ),
        (
            "package.json",
            r#"{"files":["build/icon.png"]}"#,
            "build/icon.png",
        ),
    ] {
        let dir = project(&[
            (manifest, text),
            (declared, "x\n"),
            ("build/notarize.js", MARKED),
        ]);
        let checked = checked(dir.path(), &[]);
        assert!(
            checked.contains("build/notarize.js"),
            "{manifest}: {checked:?}"
        );
    }
}

#[test]
fn one_hand_written_file_keeps_a_folder_of_compiled_ones() {
    let compiled = "a();\n//# sourceMappingURL=a.js.map\n";
    for (name, text) in [
        ("build/helpers.js", "go();\n"),
        ("build/installer.ps1", "Get-Item .\n"),
        ("build/api.proto", "syntax = \"proto3\";\n"),
        ("build/run.pl", "print 1;\n"),
        ("build/index.html", "<p></p>\n"),
    ] {
        let dir = project(&[
            ("build/a.js", compiled),
            ("build/helpers.min.js", "go()\n"),
            (name, text),
        ]);
        let shown = said(dir.path(), &["check"]);
        assert!(!shown.contains("skipped build"), "{name}: {shown}");
    }
    let mut files: Vec<(String, &str)> = (0..220)
        .map(|n| (format!("build/a{n:03}.js"), compiled))
        .collect();
    files.push(("build/zz/hand.sh".to_owned(), MARKED));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    assert_only(project(&files).path(), &[], &["build/zz/hand.sh"]);
}

#[test]
fn an_output_folder_named_with_config_dir_is_skipped() {
    let dir = project(&[
        (
            "tsconfig.base.json",
            r#"{"compilerOptions":{"outDir":"${configDir}/dist"}}"#,
        ),
        ("a/tsconfig.json", r#"{"extends":"../tsconfig.base.json"}"#),
        ("a/dist/index.js", MARKED),
        ("index.js", MARKED),
    ]);
    assert_only(dir.path(), &[], &["index.js"]);
}

#[test]
fn a_folder_named_on_the_command_line_is_not_called_skipped() {
    let dir = project(&[
        ("package.json", r#"{"files":["build"]}"#),
        ("build/a.sh", "echo   1\n"),
    ]);
    let shown = said(dir.path(), &["fmt", "--check", "build"]);
    assert!(
        shown.contains("build/a.sh") && !shown.contains("skipped build"),
        "{shown}"
    );
}

#[test]
fn manifests_above_a_project_without_git_are_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[package]\nname = \"a\"\n[[bin]]\nname = \"x\"\npath = \"project/dist/x.rs\"\n",
    );
    write(root, "project/dist/x.rs", MARKED);
    write(root, "project/dist/y.js", MARKED);
    write(root, "project/a.js", MARKED);
    assert_only(&root.join("project"), &[], &["a.js"]);
}
