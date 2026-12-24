use std::process::Command;

fn unused_files(files: &[(&str, &str)]) -> Vec<String> {
    names_in(&report(files), "files")
}

fn report(files: &[(&str, &str)]) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

fn names_in(report: &serde_json::Value, kind: &str) -> Vec<String> {
    let mut names: Vec<String> = report["js"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|issue| issue[kind].as_array().unwrap())
        .map(|found| found["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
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
fn settings_that_only_leave_out_check_or_watch_files_use_no_file() {
    for (package, config, text) in [
        (
            r#"{"private":true,"main":"src/index.js","devDependencies":{"vite":"^7.0.0"}}"#,
            "vite.config.js",
            "export default { test: { coverage: { exclude: ['src/old.js'] }, exclude: ['src/old.js'] } };\n",
        ),
        (
            r#"{"private":true,"main":"src/index.js","devDependencies":{"gulp":"^5.0.0"}}"#,
            "gulpfile.js",
            "const { src, watch } = require('gulp');\nexports.dev = () => watch('src/**/*.js', exports.lint);\nexports.lint = () => src('**/*.js').pipe(filter('src/**/*.js'));\n",
        ),
        (
            r#"{"private":true,"main":"src/index.js","devDependencies":{"grunt":"^1.6.0"}}"#,
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ jshint: { src: ['src/**/*.js'], all: ['src/**/*.js'] }, watch: { src: 'src/**/*.js' } });\n",
        ),
        (
            r#"{"private":true,"main":"src/index.js","scripts":{"start":"node tools/server.js"}}"#,
            "tools/server.js",
            "require('node:fs').globSync('src/**/*.js');\nconsole.log(['../src/old.js']);\n",
        ),
        (
            r#"{"private":true,"main":"src/index.js","scripts":{"build":"node tools/build.js"},"devDependencies":{"esbuild":"^0.25.0"}}"#,
            "tools/build.js",
            "require('esbuild').build({ entryPoints: ['src/index.js'], external: ['../src/old.js'] });\nconsole.log('src/old.js');\n",
        ),
    ] {
        let mut unused = unused_files(&[
            ("package.json", package),
            (config, text),
            ("src/index.js", "console.log('start');\n"),
            ("src/old.js", "console.log('old');\n"),
        ]);
        unused.retain(|file| file != config);
        assert_eq!(unused, ["src/old.js"], "{config}: {text}");
    }
}

#[test]
fn what_a_bundler_writes_or_lints_uses_no_file() {
    for script in [
        "rollup src/index.js -o src/old.js",
        "rollup src/index.js -d src/old.js",
        "browserify src/index.js -u src/old.js",
        "browserify src/index.js --noparse src/old.js",
        "webpack src/index.js --output-filename src/old.js",
        "wp-scripts lint-js src/old.js",
    ] {
        let package =
            format!(r#"{{"private":true,"main":"src/index.js","scripts":{{"build":"{script}"}}}}"#);
        let unused = unused_files(&[
            ("package.json", &package),
            ("src/index.js", "console.log('start');\n"),
            ("src/old.js", "console.log('old');\n"),
        ]);
        assert_eq!(unused, ["src/old.js"], "{script}");
    }
}

#[test]
fn a_bundle_loads_only_what_it_does_not_hold() {
    for (names, expected) in [
        (
            r#"{"./internals/part":2,"_process":3,"left":"left"}"#,
            Vec::new(),
        ),
        (r#"{"./internals/part":"Xk3a","_process":3}"#, Vec::new()),
        (
            r#"{"_process":3,"left":undefined}"#,
            vec!["./internals/part"],
        ),
    ] {
        let bundle = format!(
            "(function(){{return function(m){{m[1][0](require);}};}})()({{1:[function(require,module,exports){{\nrequire('./internals/part');\nrequire('_process');\nrequire('left');\n}},{names}]}});\n"
        );
        let report = report(&[
            (
                "package.json",
                r#"{"private":true,"main":"dist/app.js","dependencies":{"left":"1.0.0"}}"#,
            ),
            ("dist/app.js", &bundle),
        ]);
        assert_eq!(names_in(&report, "unresolved"), expected, "{names}");
        for kind in ["unlisted", "dependencies"] {
            assert_eq!(names_in(&report, kind), Vec::<String>::new(), "{names}");
        }
    }
}

#[test]
fn the_files_a_task_writes_checks_or_deletes_are_not_used_by_it() {
    let gulp = r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#;
    let grunt = r#"{"private":true,"devDependencies":{"grunt":"^1.6.0"}}"#;
    let mix = r#"{"private":true,"devDependencies":{"laravel-mix":"^6.0.0"}}"#;
    for (package, config, text) in [
        (
            grunt,
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ concat: { js: { src: ['js/app.js'], dest: 'dist/app.js' } } });\n",
        ),
        (
            grunt,
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ browserify: { js: { files: { 'dist/app.js': ['js/app.js'] } } } });\n",
        ),
        (
            gulp,
            "gulpfile.js",
            "const { src, dest } = require('gulp');\nexports.js = () => src('js/*.js').pipe(concat('dist/app.js')).pipe(dest('.'));\n",
        ),
        (
            gulp,
            "Gulpfile.js",
            "const { src, dest } = require('gulp');\nexports.js = () => src('js/app.js').pipe(rename('dist/app.js')).pipe(dest('.'));\nexports.lint = () => src('dist/app.js').pipe(eslint());\n",
        ),
        (
            gulp,
            "gulpfile.js",
            "const { src, dest, watch } = require('gulp');\nexports.js = () => src('js/app.js').pipe(dest('out'));\nexports.dev = () => watch('dist/app.js', exports.js);\nexports.clean = () => del(['dist/app.js']);\n",
        ),
        (
            mix,
            "webpack.mix.js",
            "const mix = require('laravel-mix');\nmix.version().scripts('js/*.js', 'dist/app.js');\n",
        ),
    ] {
        let report = report(&[
            ("package.json", package),
            (config, text),
            ("js/app.js", "console.log('app');\n"),
            ("dist/app.js", "require('./part');\nrequire('left');\n"),
        ]);
        assert_eq!(names_in(&report, "files"), ["dist/app.js"], "{text}");
        for kind in ["unlisted", "unresolved"] {
            assert_eq!(names_in(&report, kind), Vec::<String>::new(), "{text}");
        }
    }
}

#[test]
fn a_task_that_a_watcher_starts_uses_its_files() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#,
        ),
        (
            "gulpfile.js",
            "const gulp = require('gulp');\nexports.dev = () => gulp.watch('js/old.js', () => gulp.src('js/app.js').pipe(gulp.dest('out')));\n",
        ),
        ("js/app.js", "console.log('app');\n"),
        ("js/old.js", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["js/old.js"]);
}

#[test]
fn names_in_a_subfolder_start_where_the_tool_runs() {
    for (package, config, text) in [
        (
            r#"{"private":true,"scripts":{"build":"node scripts/build.js"},"devDependencies":{"esbuild":"^0.25.0"}}"#,
            "scripts/build.js",
            "require('esbuild').build({ entryPoints: ['js/*.js'] });\n",
        ),
        (
            r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#,
            "gulpfile.js/index.js",
            "const { src, dest } = require('gulp');\nexports.js = () => src('js/*.js').pipe(dest('out'));\n",
        ),
    ] {
        let unused = unused_files(&[
            ("package.json", package),
            (config, text),
            ("js/app.js", "console.log('app');\n"),
            ("js/deep/old.js", "console.log('old');\n"),
        ]);
        assert_eq!(unused, ["js/deep/old.js"], "{config}");
    }
}

#[test]
fn the_files_a_script_passes_to_a_bundler_are_used() {
    for script in [
        "browserify -e src/kept.js -o dist/app.js",
        "browserify -d src/kept.js",
        "watchify src/kept.js -o dist/app.js",
        "webpack --entry=./src/kept.js",
        "rolldown --input=src/kept.js",
        "rspack build --entry src/kept.js",
        "yarn rollup src/kept.js -o dist/app.js",
        "pnpm vite build --ssr src/kept.js",
        "npm exec -- rollup src/kept.js",
        "webpack ./src/kept.js ./src/old.js",
    ] {
        let package = format!(r#"{{"private":true,"scripts":{{"build":"{script}"}}}}"#);
        let unused = unused_files(&[
            ("package.json", &package),
            ("src/kept.js", "console.log('kept');\n"),
            ("src/old.js", "console.log('old');\n"),
        ]);
        assert_eq!(unused, ["src/old.js"], "{script}");
    }
}

#[test]
fn the_words_in_a_file_a_bundler_reads_use_nothing() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"scripts":{"build":"webpack src/app.js -o dist"}}"#,
        ),
        ("src/app.js", "console.log('src/old.js', './old.js');\n"),
        ("src/old.js", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["src/old.js"]);
}

#[test]
fn each_stream_leaves_out_only_its_own_files() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#,
        ),
        (
            "gulpfile.babel.js",
            "import gulp from 'gulp';\nexport const a = () => gulp.src(['js/*.js', '!js/admin.js']).pipe(gulp.dest('a'));\nexport const b = () => gulp.src('js/admin.js').pipe(gulp.dest('b'));\n",
        ),
        ("js/app.js", "console.log('app');\n"),
        ("js/admin.js", "console.log('admin');\n"),
        ("js/deep/old.js", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["js/deep/old.js"]);
}

#[test]
fn a_stream_that_is_only_linted_uses_no_file() {
    for (steps, expected) in [
        (".pipe(eslint()).pipe(eslint.format())", vec!["js/app.js"]),
        (
            ".pipe(jshint()).pipe(jshint.reporter('default'))",
            vec!["js/app.js"],
        ),
        (".pipe(eslint()).pipe(gulp.dest('build'))", vec![]),
        (".pipe(concat('app.js')).pipe(gulp.dest('build'))", vec![]),
    ] {
        let config = format!(
            "const gulp = require('gulp');\nexports.js = () => gulp.src('js/*.js'){steps};\n"
        );
        let unused = unused_files(&[
            (
                "package.json",
                r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#,
            ),
            ("gulpfile.js", &config),
            ("js/app.js", "console.log('app');\n"),
        ]);
        assert_eq!(unused, expected, "{steps}");
    }
}

#[test]
fn grunt_tasks_name_files_in_a_map_and_below_a_folder() {
    for task in [
        "concat: { dist: { files: { 'dist/a.js': ['js/*.js'] } } }",
        "uglify: { dist: { files: [{ expand: true, cwd: 'js', src: ['*.js'], dest: 'dist' }] } }",
        "uglify: { dist: { expand: true, cwd: 'js/', src: '*.js', dest: 'js/deep/other.js' } }",
        "uglify: { watch: { expand: true, cwd: './', src: 'js/*.js', dest: 'dist' } }",
    ] {
        let config = format!("module.exports = (grunt) => grunt.initConfig({{ {task} }});\n");
        let unused = unused_files(&[
            (
                "package.json",
                r#"{"private":true,"devDependencies":{"grunt":"^1.6.0"}}"#,
            ),
            ("Gruntfile.js", &config),
            ("js/app.js", "console.log('app');\n"),
            ("js/deep/other.js", "console.log('other');\n"),
        ]);
        assert_eq!(unused, ["js/deep/other.js"], "{task}");
    }
}

#[test]
fn a_module_wrapped_in_define_keeps_its_imports() {
    let unused = unused_files(&[
        ("package.json", r#"{"private":true,"main":"src/index.js"}"#),
        (
            "src/index.js",
            "define(function (require, module, exports) {\n  exports.part = require('./part');\n});\n",
        ),
        ("src/part.js", "module.exports = 1;\n"),
    ]);
    assert_eq!(unused, Vec::<String>::new());
}
