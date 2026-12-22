use std::path::Path;
use std::process::Command;

fn unused_files(files: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    listed(dir.path())
}

fn listed(root: &Path) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut files: Vec<String> = report["js"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|issue| issue["files"].as_array().unwrap())
        .map(|file| file["name"].as_str().unwrap().to_owned())
        .collect();
    files.sort();
    files
}

#[test]
fn the_files_a_build_script_names_are_used() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"scripts":{"build":"node dev/build/esbuild.mjs production"},"devDependencies":{"esbuild":"^0.25.0"}}"#,
        ),
        (
            "dev/build/esbuild.mjs",
            "import * as esbuild from 'esbuild';\nimport path from 'node:path';\nesbuild.build({ entryPoints: { app: path.join(__dirname, '../../resources/js/app.ts'), code: 'resources/js/code.ts' } });\n",
        ),
        ("resources/js/app.ts", "import './part';\n"),
        ("resources/js/part.ts", "console.log('part');\n"),
        ("resources/js/code.ts", "console.log('code');\n"),
        ("resources/js/old.ts", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["resources/js/old.ts"]);
}

#[test]
fn the_files_gulp_and_grunt_read_are_used() {
    for (package, config, text) in [
        (
            r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#,
            "gulpfile.js",
            "const gulp = require('gulp');\nexports.js = () => gulp.src(['./js/app.ts', './js/modules/*.ts', '!./js/old/*.ts']).pipe(gulp.dest('build'));\n",
        ),
        (
            r#"{"private":true,"devDependencies":{"grunt":"^1.6.0"}}"#,
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ concat: { src: ['js/app.ts', 'js/modules/*.ts'], dest: 'build/app.js' } });\n",
        ),
    ] {
        let unused = unused_files(&[
            ("package.json", package),
            (config, text),
            ("js/app.ts", "console.log('app');\n"),
            ("js/modules/menu.ts", "console.log('menu');\n"),
            ("js/old/menu.ts", "console.log('old');\n"),
        ]);
        assert_eq!(unused, ["js/old/menu.ts"], "{config}");
    }
}

#[test]
fn a_pattern_in_a_lint_config_uses_no_file() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"main":"src/index.js","devDependencies":{"eslint":"^9.0.0"}}"#,
        ),
        (
            "eslint.config.js",
            "module.exports = [{ files: ['**/*.js'] }];\n",
        ),
        ("src/index.js", "console.log('start');\n"),
        ("src/old.js", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["src/old.js"]);
}

#[test]
fn a_second_vite_config_in_a_script_is_used() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"scripts":{"build":"vite build && vite build --config vite.config.worker.js"},"devDependencies":{"vite":"^7.0.0"}}"#,
        ),
        (
            "vite.config.js",
            "export default { build: { rollupOptions: { input: 'src/app.js' } } };\n",
        ),
        (
            "vite.config.worker.js",
            "export default { build: { rollupOptions: { input: 'src/worker.js' } } };\n",
        ),
        ("src/app.js", "console.log('app');\n"),
        ("src/worker.js", "console.log('worker');\n"),
        ("src/old.js", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["src/old.js"]);
}
