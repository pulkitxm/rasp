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

fn report(root: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn listed(root: &Path) -> Vec<String> {
    let report: serde_json::Value = serde_json::from_str(&report(root)).unwrap();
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

const SOURCES: [(&str, &str); 3] = [
    ("src/index.js", "console.log('start');\n"),
    ("src/legacy.js", "console.log('legacy');\n"),
    ("src/old.js", "console.log('old');\n"),
];

fn unused_sources(files: &[(&str, &str)]) -> Vec<String> {
    let mut files = files.to_vec();
    files.extend(SOURCES);
    unused_files(&files)
}

#[test]
fn a_file_that_a_lint_config_ignores_stays_unused() {
    let package = r#"{"private":true,"main":"src/index.js","devDependencies":{"eslint":"^9.0.0"}}"#;
    let config = "module.exports = [{ ignores: ['src/legacy.js'] }];\n";
    assert_eq!(
        unused_sources(&[("package.json", package), ("eslint.config.js", config)]),
        ["src/legacy.js", "src/old.js"]
    );
}

#[test]
fn a_script_that_reads_all_sources_without_a_bundler_uses_none() {
    let package = r#"{"private":true,"main":"src/index.js","scripts":{"format":"node scripts/format.js"},"devDependencies":{"glob":"^11.0.0"}}"#;
    let script = "const { globSync } = require('glob');\nfor (const file of globSync('src/**/*.js')) console.log(file, 'src/legacy.js');\n";
    assert_eq!(
        unused_sources(&[("package.json", package), ("scripts/format.js", script)]),
        ["src/legacy.js", "src/old.js"]
    );
    let bundles = script.replace("require('glob');", "require('glob');\nrequire('esbuild');");
    let unused = unused_sources(&[("package.json", package), ("scripts/format.js", &bundles)]);
    assert_eq!(unused, Vec::<String>::new());
}

#[test]
fn files_that_a_build_leaves_out_stay_unused() {
    let package = r#"{"private":true,"devDependencies":{"vite":"^7.0.0","vitest":"^3.0.0"}}"#;
    let config = "export default { build: { rollupOptions: { input: 'src/index.js', external: ['src/old.js'] } }, test: { coverage: { exclude: ['src/legacy.js'] } } };\n";
    assert_eq!(
        unused_sources(&[("package.json", package), ("vite.config.js", config)]),
        ["src/legacy.js", "src/old.js"]
    );
    let package = r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#;
    let config = "require('gulp').src(['src/**/*.js', '!src/old.js', '!./src/leg*.js']);\n";
    assert_eq!(
        unused_sources(&[("package.json", package), ("gulpfile.js", config)]),
        ["src/legacy.js", "src/old.js"]
    );
}

#[test]
fn the_patterns_a_bundler_reads_name_files() {
    for (package, config, text) in [
        (
            r#"{"private":true,"devDependencies":{"tsup":"^8.0.0"}}"#,
            "tsup.config.js",
            "export default { entry: ['src/index.js', 'src/l*.js', '!src/old.js'] };\n",
        ),
        (
            r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#,
            "gulpfile.js",
            "require('gulp').src('src/{index,legacy}.js');\n",
        ),
    ] {
        let unused = unused_sources(&[("package.json", package), (config, text)]);
        assert_eq!(unused, ["src/old.js"], "{config}");
    }
}

#[test]
fn files_a_build_only_checks_watches_or_renames_stay_unused() {
    let gulp = r#"{"private":true,"devDependencies":{"gulp":"^5.0.0"}}"#;
    let grunt = r#"{"private":true,"devDependencies":{"grunt":"^1.6.0"}}"#;
    let vite = r#"{"private":true,"devDependencies":{"vite":"^7.0.0"}}"#;
    for (package, config, text) in [
        (
            gulp,
            "gulpfile.js",
            "const g = require('gulp');\ng.src('src/index.js').pipe(g.dest('out'));\ng.watch('src/**/*.js', g.series('build'));\n",
        ),
        (
            gulp,
            "gulpfile.js",
            "const g = require('gulp');\ng.src('src/index.js').pipe(g.dest('out'));\ng.src(['src/**/*.js', '!node_modules/**']).pipe(eslint()).pipe(eslint.format());\n",
        ),
        (
            gulp,
            "gulpfile.js",
            "const g = require('gulp'), e = require('gulp-eslint-new');\ng.src('src/index.js').pipe(g.dest('out'));\nexports.l = () => g.src('src/**/*.js').pipe(e());\n",
        ),
        (
            grunt,
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ uglify: { a: { src: 'src/index.js' } }, jshint: { all: ['src/**/*.js'] }, watch: { files: ['src/**/*.js'] } });\n",
        ),
        (
            vite,
            "vite.config.js",
            "export default { build: { rollupOptions: { input: 'src/index.js', external: ['src/legacy.js', 'src/old.js'] } } };\n",
        ),
        (
            grunt,
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ uglify: { a: { files: { 'src/old.js': ['src/index.js'] } }, b: { 'src/legacy.js': 'src/index.js' } } });\n",
        ),
    ] {
        let unused = unused_sources(&[("package.json", package), (config, text)]);
        assert_eq!(unused, ["src/legacy.js", "src/old.js"], "{text}");
    }
    let mended = "const g = require('gulp');\ng.src('src/*.js').pipe(eslint()).pipe(concat('a.js')).pipe(g.dest('out'));\n";
    let unused = unused_sources(&[("package.json", gulp), ("gulpfile.js", mended)]);
    assert!(unused.is_empty(), "{unused:?}");
}

#[test]
fn files_that_a_bundler_may_bring_in_are_kept() {
    let tool = |name: &str| format!(r#"{{"private":true,"devDependencies":{{"{name}":"*"}}}}"#);
    let vite = r#"{"private":true,"devDependencies":{"vite":"*","vitest":"*"}}"#.to_owned();
    for (package, config, text) in [
        (
            vite.clone(),
            "vite.config.js",
            "export default { test: { include: ['src/{index,old}*.js'], setupFiles: ['./src/legacy.js'] } };\n",
        ),
        (
            vite.clone(),
            "vite.config.js",
            "export default { test: { include: ['src/i*.js', 'src/o*.js'], alias: { a: './src/legacy.js' } } };\n",
        ),
        (
            vite,
            "vite.config.js",
            "export default { resolve: { alias: { jquery: './src/old.js' } }, build: { rollupOptions: { input: 'src/index.js', output: { manualChunks: { v: ['src/legacy.js'] } } } } };\n",
        ),
        (
            tool("rollup"),
            "rollup.config.js",
            "export default { input: 'src/index.js', plugins: [alias({ entries: [{ find: 'env', replacement: './src/old.js' }] }), alias({ entries: { x: './src/legacy.js' } })] };\n",
        ),
        (
            tool("rollup"),
            "rollup.config.js",
            "const files = { 'src/index.js': 'd/a.js', 'src/old.js': 'd/b.js', 'src/legacy.js': 'd/c.js' };\nexport default Object.entries(files).map(([input, file]) => ({ input, output: { file } }));\n",
        ),
        (
            tool("rollup"),
            "rollup.config.js",
            "const bundles = [{ file: 'src/index.js' }, { file: 'src/old.js' }, { file: 'src/legacy.js' }];\nexport default bundles.map(({ file }) => ({ input: file, output: { dir: 'd' } }));\n",
        ),
        (
            tool("webpack"),
            "webpack.config.js",
            "const files = { './src/index.js': 'a', './src/old.js': 'b' };\nmodule.exports = Object.keys(files).map((f) => ({ entry: f, resolve: { alias: { jquery$: path.resolve(__dirname, 'src/legacy.js') } } }));\n",
        ),
        (
            tool("gulp"),
            "gulpfile.js",
            "const gulp = require('gulp');\nexports.js = () => gulp.src('src/index.js').pipe(webpack({ resolve: { alias: { jquery: path.resolve(__dirname, 'src/old.js') } }, module: { rules: [{ include: ['src/legacy.js'] }] } })).pipe(gulp.dest('d'));\n",
        ),
        (
            tool("gulp"),
            "gulpfile.js",
            "const gulp = require('gulp');\nconst bundles = [{ file: 'src/index.js' }, { file: 'src/old.js' }, { file: 'src/legacy.js' }];\nexports.js = () => bundles.map(({ file }) => gulp.src(file).pipe(gulp.dest('d')));\n",
        ),
        (
            tool("grunt"),
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ webpack: { a: { entry: './src/index.js', resolve: { alias: { jquery: './src/old.js' } } } }, replace: { b: { options: { file: 'src/legacy.js' } } } });\n",
        ),
        (
            tool("webpack"),
            "webpack.config.js",
            "module.exports = { entry: './src/index.js', externals: { config: './src/old.js' }, plugins: [new Html({ externals: [{ module: 'm', entry: './src/legacy.js' }] })] };\n",
        ),
        (
            tool("gulp"),
            "gulpfile.js",
            "const gulp = require('gulp');\nconst files = { 'src/index.js': 'a', 'src/old.js': 'b', 'src/legacy.js': 'c' };\nexports.js = () => Object.keys(files).map((f) => gulp.src(f).pipe(gulp.dest('d')));\n",
        ),
    ] {
        let unused = unused_sources(&[("package.json", &package), (config, text)]);
        assert!(unused.is_empty(), "{unused:?} {text}");
    }
}

#[test]
fn a_path_that_a_helper_of_the_build_gives_is_used() {
    let tool = |name: &str| format!(r#"{{"private":true,"devDependencies":{{"{name}":"*"}}}}"#);
    for helper in [
        "const src = (p) => path.join(__dirname, 'src', p);",
        "const src = (p) => { return path.resolve(__dirname, 'src', p); };",
        "const src = (p) => `src/${p}`;",
        "const src = (...p) => path.join('src', ...p);",
        "function src(p) { return 'src/' + p; }",
        "const src = function (p) { return path.join(__dirname, './src', p); };",
    ] {
        let gulp = format!(
            "const gulp = require('gulp');\n{helper}\nexports.js = () => gulp.src(src('index.js')).pipe(gulp.dest('d'));\n"
        );
        let rollup = format!("{helper}\nexport default {{ input: src('index.js') }};\n");
        let webpack =
            format!("{helper}\nmodule.exports = {{ entry: {{ a: src('index.js') }} }};\n");
        for (name, config, text) in [
            ("gulp", "gulpfile.js", gulp),
            ("rollup", "rollup.config.js", rollup),
            ("webpack", "webpack.config.js", webpack),
        ] {
            let unused = unused_sources(&[("package.json", &tool(name)), (config, &text)]);
            assert_eq!(unused, ["src/legacy.js", "src/old.js"], "{text}");
        }
    }
    let package = r#"{"private":true,"scripts":{"build":"webpack --config build/webpack.prod.js"},"devDependencies":{"webpack":"*"}}"#;
    let text = "function resolve(dir) { return path.join(__dirname, '..', dir); }\nmodule.exports = { entry: { a: resolve('src/index.js') } };\n";
    let unused = unused_sources(&[("package.json", package), ("build/webpack.prod.js", text)]);
    assert_eq!(unused, ["src/legacy.js", "src/old.js"]);
}

#[test]
fn settings_that_a_build_reads_from_json_name_files() {
    let package = r#"{"private":true,"devDependencies":{"gulp":"*"}}"#;
    let text = "const gulp = require('gulp');\nconst paths = require('./paths.json');\nexports.js = () => gulp.src(paths.js.main).pipe(gulp.dest('d'));\n";
    let unused = unused_sources(&[
        ("package.json", package),
        ("gulpfile.js", text),
        (
            "paths.json",
            r#"{"js":{"main":["src/*.js","!src/old.js"]}}"#,
        ),
    ]);
    assert_eq!(unused, ["src/old.js"]);
    for (text, name, settings, expected) in [
        (
            "const gulp = require('gulp');\nconst eslint = require('gulp-eslint');\nconst rules = require('./.eslintrc.json');\nexports.js = () => gulp.src('src/index.js').pipe(eslint(rules)).pipe(gulp.dest('d'));\n",
            ".eslintrc.json",
            r#"{"overrides":[{"files":["src/**/*.js"]}]}"#,
            vec!["src/legacy.js", "src/old.js"],
        ),
        (
            "const gulp = require('gulp');\nconst jsdoc = require('gulp-jsdoc3');\nconst config = require('./jsdoc.json');\nexports.doc = cb => gulp.src('src/index.js').pipe(jsdoc(config, cb));\n",
            "jsdoc.json",
            r#"{"source":{"include":["src/**/*.js"]}}"#,
            vec!["src/legacy.js", "src/old.js"],
        ),
        (
            "import gulp from 'gulp';\nimport paths from './paths.json' with { type: 'json' };\nexport const js = () => gulp.src(paths.js).pipe(gulp.dest('d'));\n",
            "paths.json",
            r#"{"js":["src/index.js","src/legacy.js"],"ignore":["src/old.js"]}"#,
            vec!["src/old.js"],
        ),
    ] {
        let unused = unused_sources(&[
            ("package.json", package),
            ("gulpfile.js", text),
            (name, settings),
        ]);
        assert_eq!(unused, expected, "{name}");
    }
}

#[test]
fn a_helper_that_is_defined_twice_does_not_replace_another_function() {
    let package = r#"{"private":true,"devDependencies":{"gulp":"*"}}"#;
    for (first, call, inner) in [
        (
            "const { resolve } = require('path');",
            "resolve('src', 'legacy.js')",
            "function resolve(id) { return '/virtual/' + id; }",
        ),
        (
            "const { join } = require('path');",
            "join('src', 'legacy.js')",
            "const join = id => '/virtual/' + id;",
        ),
        (
            "let join = id => '/virtual/' + id;\njoin = require('path').join;",
            "join('src', 'legacy.js')",
            "",
        ),
    ] {
        let text = format!(
            "const gulp = require('gulp');\n{first}\nexports.a = () => gulp.src(['src/index.js', {call}]).pipe(gulp.dest('d'));\nfunction plugin() {{\n  {inner}\n  return 1;\n}}\n"
        );
        let unused = unused_sources(&[("package.json", package), ("gulpfile.js", &text)]);
        assert_eq!(unused, ["src/old.js"], "{text}");
    }
}

#[test]
fn an_entry_put_together_from_parts_is_used() {
    let package = r#"{"private":true,"devDependencies":{"webpack":"^5.0.0"}}"#;
    for config in [
        "{ entry: path.join(__dirname, 'src', 'index.js') }",
        "{ entry: { app: [path.resolve(process.cwd(), './src/', 'index.js')] } }",
        "{ entry: __dirname + '/src/index.js' }",
        "{ entry: `${__dirname}/src/index.js` }",
        "{ context: path.resolve(__dirname, 'src'), entry: './index.js' }",
    ] {
        let text = format!("const path = require('path');\nmodule.exports = {config};\n");
        let unused = unused_sources(&[("package.json", package), ("webpack.config.js", &text)]);
        assert_eq!(unused, ["src/legacy.js", "src/old.js"], "{config}");
    }
}

#[test]
fn an_entry_of_a_bundler_command_names_no_other_file() {
    let package = r#"{"private":true,"scripts":{"build":"esbuild src/index.js --bundle --outfile=dist/old.js"},"devDependencies":{"esbuild":"^0.25.0"}}"#;
    assert_eq!(
        unused_files(&[
            ("package.json", package),
            ("src/index.js", "console.log('src/legacy.js');\n"),
            ("src/legacy.js", "console.log('legacy');\n"),
            ("src/old.js", "console.log('old');\n"),
        ]),
        ["src/legacy.js", "src/old.js"]
    );
}

const GULP: &str = r#"{"private":true,"main":"src/index.js","devDependencies":{"gulp":"^5.0.0"}}"#;
const GRUNT: &str =
    r#"{"private":true,"main":"src/index.js","devDependencies":{"grunt":"^1.6.0"}}"#;
const WEBPACK: &str = r#"{"private":true,"devDependencies":{"webpack":"^5.0.0"}}"#;

#[test]
fn a_list_of_files_counts_where_it_is_used() {
    for (package, config, text) in [
        (
            GULP,
            "gulpfile.js",
            "const files = ['src/**/*.js'];\nexports.l = () => g.src(files).pipe(eslint());\n",
        ),
        (
            GULP,
            "gulpfile.js",
            "const paths = { scripts: 'src/**/*.js' };\nexports.l = () => g.src(paths.scripts).pipe(eslint());\n",
        ),
        (
            GULP,
            "gulpfile.js",
            "exports.l = () => { const stream = g.src('src/**/*.js'); return stream.pipe(eslint()); };\n",
        ),
        (
            GULP,
            "gulpfile.js",
            "g.src(['src/**/*.js']).pipe(prettier()).pipe(g.dest((file) => file.base));\n",
        ),
        (
            GRUNT,
            "Gruntfile.js",
            "module.exports = (grunt) => grunt.initConfig({ standard: { app: { src: ['src/**/*.js'] } }, jsdoc: { dist: { src: ['src/**/*.js'] } } });\n",
        ),
    ] {
        let unused = unused_sources(&[("package.json", package), (config, text)]);
        assert_eq!(unused, ["src/legacy.js", "src/old.js"], "{text}");
    }
    for text in [
        "const files = ['src/l*.js'];\ng.src(files).pipe(eslint());\ng.src(files).pipe(g.dest('out'));\n",
        "const paths = { scripts: ['src/l*.js'], lint: 'src/**/*.js' };\ng.src(paths.scripts).pipe(g.dest('out'));\n",
        "const files = ['src/*.js'];\ng.src([...files, '!src/old.js']).pipe(g.dest('out'));\n",
        "const { scripts } = { scripts: 'src/l*.js' };\ng.src(scripts).pipe(g.dest('out'));\n",
        "const files = ['src/legacy.js'];\nfiles.forEach((file) => g.src(file).pipe(g.dest('out')));\n",
        "const dir = 'src';\ng.src(`${dir}/l*.js`).pipe(g.dest('out'));\n",
    ] {
        let unused = unused_sources(&[("package.json", GULP), ("gulpfile.js", text)]);
        assert_eq!(unused, ["src/old.js"], "{text}");
    }
}

#[test]
fn a_pattern_with_a_folder_of_its_own_counts_there_only() {
    let grunt = |rest: &str| {
        format!(
            "module.exports = (grunt) => grunt.initConfig({{ babel: {{ a: {{ files: [{{ expand: true, {rest}, dest: 'lib/' }}] }} }} }});\n"
        )
    };
    for (package, config, text) in [
        (GRUNT, "Gruntfile.js", grunt("cwd: 'src/', src: ['l*.js']")),
        (GRUNT, "Gruntfile.js", grunt("cwd: 'src', src: 'legacy.js'")),
        (
            GULP,
            "gulpfile.js",
            "g.src('**/l*.js', { cwd: 'src' }).pipe(g.dest('out'));\n".to_owned(),
        ),
    ] {
        let unused = unused_sources(&[
            ("package.json", package),
            (config, &text),
            ("tools/lost.js", "console.log('lost');\n"),
        ]);
        assert_eq!(unused, ["src/old.js", "tools/lost.js"], "{text}");
    }
    let unused = unused_sources(&[
        ("package.json", GRUNT),
        ("Gruntfile.js", &grunt("cwd: folder(), src: ['**/*.js']")),
    ]);
    assert_eq!(unused, ["src/legacy.js", "src/old.js"]);
}

#[test]
fn the_name_of_an_entry_never_hides_its_file() {
    let config = "const more = { banner: './src/legacy.js' };\nmodule.exports = { entry: { watch: './src/index.js', ...more, file: { import: './src/named.js', dependOn: 'old' } } };\n";
    let unused = unused_sources(&[
        ("package.json", WEBPACK),
        ("webpack.config.js", config),
        ("src/named.js", "console.log('named');\n"),
    ]);
    assert_eq!(unused, ["src/old.js"]);
}

#[test]
fn an_entry_without_an_ending_in_a_folder_or_another_config_is_used() {
    let encore = r#"{"private":true,"devDependencies":{"@symfony/webpack-encore":"^5.0.0","webpack":"^5.0.0"}}"#;
    let common = r#"{"private":true,"scripts":{"build":"webpack --config webpack.prod.js"},"devDependencies":{"webpack":"^5.0.0"}}"#;
    let shared = "module.exports = { entry: { a: './src/index.js', b: './src/admin' } };\n";
    for (package, files) in [
        (WEBPACK, vec![("webpack.config.js", shared)]),
        (
            WEBPACK,
            vec![(
                "webpack.config.js",
                "const SRC = path.join(__dirname, 'src');\nmodule.exports = { entry: [path.join(SRC, 'index'), path.join(SRC, 'admin/index.js')] };\n",
            )],
        ),
        (
            encore,
            vec![(
                "webpack.config.js",
                "Encore.addEntry('old', './src/index.js').addEntry('b', './src/admin');\n",
            )],
        ),
        (
            common,
            vec![
                ("webpack.common.js", shared),
                (
                    "webpack.prod.js",
                    "const common = require('./webpack.common.js');\nmodule.exports = { ...common, mode: 'production' };\n",
                ),
            ],
        ),
    ] {
        let mut all = vec![
            ("package.json", package),
            ("src/admin/index.js", "console.log('admin');\n"),
        ];
        all.extend(files.iter().copied());
        assert_eq!(
            unused_sources(&all),
            ["src/legacy.js", "src/old.js"],
            "{files:?}"
        );
    }
}

#[test]
fn a_pattern_with_several_endings_names_files() {
    let tsup = r#"{"private":true,"devDependencies":{"tsup":"^8.0.0"}}"#;
    for (package, config, text) in [
        (
            tsup,
            "tsup.config.js",
            "export default { entry: ['src/{index,legacy}.{js,tsx}'] };\n",
        ),
        (
            GULP,
            "gulpfile.js",
            "g.src('src/l*.{js,jsx}').pipe(g.dest('out'));\n",
        ),
        (
            GULP,
            "gulpfile.js",
            "g.src('src/l*.[jt]s').pipe(g.dest('out'));\n",
        ),
    ] {
        let unused = unused_sources(&[("package.json", package), (config, text)]);
        assert_eq!(unused, ["src/old.js"], "{text}");
    }
}

const ISTANBUL: &str = "export default { test: { coverage: { provider: 'istanbul' } } };\n";

#[test]
fn only_the_coverage_package_that_vitest_uses_is_used() {
    let both = |script: &str, config: &str, shared: &str| {
        let dir = tempfile::tempdir().unwrap();
        let package = serde_json::json!({
            "private": true,
            "scripts": { "test": script },
            "devDependencies": {
                "@vitest/coverage-istanbul": "^3.0.0",
                "@vitest/coverage-v8": "^3.0.0",
                "vitest": "^3.0.0"
            }
        });
        std::fs::write(dir.path().join("package.json"), package.to_string()).unwrap();
        std::fs::write(dir.path().join("vitest.config.js"), config).unwrap();
        std::fs::write(dir.path().join("vitest.unit.js"), ISTANBUL).unwrap();
        std::fs::write(dir.path().join("vitest.shared.js"), shared).unwrap();
        let text = report(dir.path());
        ["@vitest/coverage-istanbul", "@vitest/coverage-v8"].map(|name| text.contains(name))
    };
    let plain = "export default { test: {} };\n";
    let unused = |script: &str, config: &str| both(script, config, plain);
    assert_eq!(unused("vitest --coverage", plain), [true, false]);
    assert_eq!(
        unused("vitest --coverage.provider=istanbul", plain),
        [false, true]
    );
    for script in [
        "vitest --config vitest.unit.js --coverage",
        "CI=1 vitest run --coverage --config=vitest.unit.js",
    ] {
        assert_eq!(unused(script, plain), [false, true], "{script}");
    }
    assert_eq!(unused("vitest --coverage", ISTANBUL), [false, true]);
    let import = "import shared from './vitest.shared.js';\nexport default shared;\n";
    assert_eq!(both("vitest --coverage", import, ISTANBUL), [false, true]);
    assert_eq!(both("vitest --coverage", import, plain), [true, false]);
    let elsewhere = "import shared from '@acme/tests';\nexport default shared;\n";
    for (script, config) in [
        ("vitest --coverage", elsewhere),
        (
            "vitest --coverage",
            "import shared from '@repo/vitest-config';\nexport default shared;\n",
        ),
        (
            "vitest --coverage",
            "import shared from '#vitest';\nexport default shared;\n",
        ),
        (
            "vitest --coverage",
            "import coverage from './coverage.json';\nexport default { test: { coverage } };\n",
        ),
        ("cd web && vitest run --coverage", plain),
        ("vitest run --coverage --root web", plain),
        ("vitest run --coverage --dir=web", plain),
    ] {
        assert_eq!(unused(script, config), [false, false], "{script} {config}");
    }
    let open = "export default { test: { coverage: { provider: pick() } } };\n";
    assert_eq!(unused("vitest --coverage", open), [false, false]);
    assert_eq!(unused("vitest", ISTANBUL), [false, true]);
}

#[test]
fn a_helper_that_repeats_its_path_ends() {
    let package = r#"{"private":true,"devDependencies":{"webpack":"^5.0.0"}}"#;
    let calls = (0..26).fold("x".to_owned(), |inner, _| format!("f({inner})"));
    let text = format!(
        "const path = require('path');\nconst f = p => `${{p}}${{p}}${{p}}`;\nconst x = 'src';\nmodule.exports = {{ entry: {{ a: './src/index.js', b: path.join({calls}, 'main.js') }} }};\n"
    );
    let unused = unused_sources(&[("package.json", package), ("webpack.config.js", &text)]);
    assert_eq!(unused, ["src/legacy.js", "src/old.js"]);
}
