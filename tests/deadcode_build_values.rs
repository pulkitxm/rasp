use std::path::Path;
use std::process::{Command, Output};

const APP: &str = "src/js/app.js";
const OLD: &str = "src/js/old.js";

fn project(package: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let sources = [(APP, "1;\n"), (OLD, "2;\n"), ("package.json", package)];
    for (rel, text) in files.iter().chain(&sources) {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn deadcode(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("deadcode")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

fn unused(package: &str, files: &[(&str, &str)]) -> Vec<String> {
    let dir = project(package, files);
    let output = deadcode(dir.path(), &["--reporter", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut names: Vec<String> = report["js"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|issue| issue["files"].as_array().unwrap())
        .map(|file| file["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

fn package(tool: &str) -> String {
    format!(
        r#"{{"private":true,"scripts":{{"build":"node scripts/build.mjs"}},"devDependencies":{{"{tool}":"*"}}}}"#
    )
}

const GULP: &str = "const gulp = require('gulp'), jshint = require('gulp-jshint');\n";

#[test]
fn files_that_a_gulp_build_checks_and_then_writes_elsewhere_are_used() {
    for (step, expected) in [
        ("gulp.dest('dist/js')", vec![OLD]),
        ("gulp.dest(out)", vec![OLD]),
        ("gulp.dest('src/js')", vec![APP, OLD]),
        ("gulp.dest('.')", vec![OLD]),
        ("gulp.dest(() => 'dist')", vec![OLD]),
        ("gulp.dest('./src/js/')", vec![APP, OLD]),
        ("gulp.dest(file => file.base)", vec![APP, OLD]),
    ] {
        let text = format!(
            "{GULP}exports.js = () => gulp.src('src/js/app.js').pipe(jshint()).pipe({step});\n"
        );
        assert_eq!(
            unused(&package("gulp"), &[("gulpfile.js", &text)]),
            expected,
            "{step}"
        );
    }
    let text = format!(
        "{GULP}exports.js = () => gulp.src('src/js/app.js').pipe(jshint()).pipe(gulp.dest('dist'));\n"
    );
    let dir = project(&package("gulp"), &[("gulpfile.js", &text)]);
    let fixed = deadcode(dir.path(), &["--fix", "--allow-remove-files"]);
    assert!(dir.path().join(APP).is_file(), "{fixed:?}");
}

#[test]
fn a_constant_counts_wherever_it_is_declared_and_used() {
    for text in [
        "function js() { const files = [...base, 'x.js']; return gulp.src(files).pipe(gulp.dest('dist')); }\nconst base = ['src/js/app.js'];\nexports.js = js;\n",
        "function js() { const paths = { js: base }; return gulp.src(paths.js).pipe(gulp.dest('dist')); }\nconst base = ['src/js/app.js'];\nexports.js = js;\n",
        "const files = ['src/js/app.js'];\n",
        "let files;\nfiles = ['src/js/app.js'];\nexports.js = () => gulp.src(files).pipe(gulp.dest('dist'));\n",
        "const paths = { lint: 'src/js/old.js', js: 'src/js/app.js' };\nconst lintFiles = paths.lint;\nexports.lint = () => gulp.src(lintFiles).pipe(jshint());\nexports.js = () => gulp.src(paths.js).pipe(gulp.dest('dist'));\n",
    ] {
        let text = format!("{GULP}{text}");
        assert_eq!(
            unused(&package("gulp"), &[("gulpfile.js", &text)]),
            [OLD],
            "{text}"
        );
    }
    assert_eq!(
        unused(
            &package("gulp"),
            &[
                (
                    "gulpfile.mjs",
                    "import gulp from 'gulp';\nimport { paths } from './tasks/paths.mjs';\nexport const js = () => gulp.src(paths.js).pipe(gulp.dest('dist'));\n"
                ),
                (
                    "tasks/paths.mjs",
                    "const paths = { js: ['src/js/a*.js'] };\nexport { paths };\n"
                ),
            ]
        ),
        [OLD]
    );
}

#[test]
fn a_target_of_grunt_may_have_any_name() {
    for tasks in [
        "uglify: { footer: { files: { 'd/f.js': ['src/js/app.js'] } }, options: { banner: 'src/js/old.js' } }",
        "concat: { file: { src: 'src/js/app.js', dest: 'd' } }, jshint: { all: ['src/js/old.js'] }",
        "uglify: { a: { files: { 'dist/documentation/a.js': ['src/js/app.js'] } } }, clean: { src: ['src/js/old.js'] }",
    ] {
        let text = format!("module.exports = (grunt) => grunt.initConfig({{ {tasks} }});\n");
        assert_eq!(
            unused(&package("grunt"), &[("Gruntfile.js", &text)]),
            [OLD],
            "{tasks}"
        );
    }
}

#[test]
fn an_entry_that_another_file_or_a_function_gives_is_used() {
    for files in [
        vec![(
            "webpack.config.mjs",
            "const config = { entry: './src/js/app.js' };\nexport { config as default };\n",
        )],
        vec![
            (
                "webpack.config.js",
                "const paths = require('./config/paths');\nmodule.exports = { entry: paths.app };\n",
            ),
            (
                "config/paths.js",
                "const path = require('path');\nmodule.exports = { app: path.resolve(__dirname, '../src/js/app.js') };\n",
            ),
        ],
        vec![
            (
                "webpack.config.js",
                "module.exports = { entry: require('./entries') };\n",
            ),
            ("entries.js", "module.exports = { app: './src/js/app' };\n"),
        ],
        vec![(
            "webpack.config.js",
            "module.exports = { entry: () => ({ footer: './src/js/app.js' }) };\n",
        )],
        vec![(
            "webpack.config.js",
            "const c = module.exports = {};\nc.entry = {};\nc.entry.app = './src/js/app';\n",
        )],
    ] {
        assert_eq!(unused(&package("webpack"), &files), [OLD], "{files:?}");
    }
}

#[test]
fn a_build_script_that_works_in_a_folder_of_its_own_uses_its_entries() {
    let start = "import * as esbuild from 'esbuild';\nimport path from 'node:path';\nimport { fileURLToPath } from 'node:url';\n";
    for text in [
        "const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');\nawait esbuild.build({ absWorkingDir: root, entryPoints: ['src/js/app.js'] });\n",
        "const here = path.dirname(fileURLToPath(import.meta.url));\nconst js = path.join(here, '../src/js');\nawait esbuild.build({ entryPoints: [path.join(js, 'app.js')] });\n",
        "await esbuild.build({ entryPoints: [fileURLToPath(new URL('../src/js/app.js', import.meta.url))] });\n",
        "await esbuild.build({ absWorkingDir: process.env.ROOT, entryPoints: ['src/js/app.js'] });\n",
    ] {
        let text = format!("{start}{text}");
        assert_eq!(
            unused(&package("esbuild"), &[("scripts/build.mjs", &text)]),
            [OLD],
            "{text}"
        );
    }
    assert_eq!(
        unused(
            &package("esbuild"),
            &[
                (
                    "scripts/build.mjs",
                    "import * as esbuild from 'esbuild';\nimport { options } from './options.mjs';\nawait esbuild.build(options);\n"
                ),
                (
                    "scripts/options.mjs",
                    "export const options = { entryPoints: ['src/js/app.js'] };\n"
                ),
            ]
        ),
        [OLD]
    );
}

#[test]
fn a_config_with_many_values_is_read_in_time() {
    let blocks: Vec<String> = (0..3000)
        .map(|at| format!("{{const e=['q{at}.js'];gulp.src(e);}}\n"))
        .collect();
    let blocks = blocks.concat();
    let names: Vec<String> = (0..5000).map(|at| format!("'src/f{at}.js'")).collect();
    let text = format!(
        "{GULP}{blocks}gulp.src([{},'src/js/app.js']);\n",
        names.join(",")
    );
    let started = std::time::Instant::now();
    assert_eq!(unused(&package("gulp"), &[("gulpfile.js", &text)]), [OLD]);
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn a_bundle_finds_its_own_modules() {
    let bundle = "(function(){return r})()({1:[function(require,module,exports){\nvar a = require('./inside'), b = require('atoa'), c = require('outside');\n},{\"./inside\":2,\"atoa\":3}],2:[function(require,module,exports){},{}],3:[function(require,module,exports){},{}]},{},[1]);\n";
    let dir = project(
        r#"{"private":true,"main":"src/js/app.js","dependencies":{"outside":"*"}}"#,
        &[("src/js/app.js", bundle)],
    );
    std::fs::write(dir.path().join(APP), bundle).unwrap();
    let output = deadcode(dir.path(), &["--reporter", "json"]);
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(!shown.contains("./inside"), "{shown}");
    assert!(!shown.contains("atoa"), "{shown}");
    assert!(!shown.contains("outside"), "{shown}");
}

#[test]
fn a_template_of_grunt_stands_for_its_setting() {
    let named = r#"{"name":"app","private":true,"devDependencies":{"grunt":"*"}}"#;
    for tasks in [
        "pkg: grunt.file.readJSON('package.json'), uglify: { build: { files: { 'dist/<%= pkg.name %>.min.js': 'src/js/<%= pkg.name %>.js' } } }",
        "p: { src: 'src/js' }, uglify: { build: { src: '<%= p.src %>/app.js' } }",
        "p: { src: 'src/js' }, uglify: { build: { files: [{ expand: true, cwd: '<%= p.src %>', src: ['a*.js'], dest: 'd' }] } }",
        "jshint: { all: ['src/js/app.js'] }, concat: { build: { src: '<%= jshint.all %>', dest: 'd' } }",
        "concat: { options: { banner: grunt.file.read('src/js/app.js') } }",
        "karma: { unit: { configFile: 'src/js/app.js' } }",
        "uglify: { footer: ['src/js/app.js'] }",
        "jasmine: { unit: { src: 'src/js/old.js', options: { specs: 'src/js/a*.js' } } }",
        "copy: { all: { expand: true, cwd: 'src/js', src: ['**', '!old.js'], dest: 'd' } }",
        "copy: { all: { src: ['src/js/*.*', '!src/js/old.js'], dest: 'd' } }",
        "yeoman: { app: process.env.APP || 'src/js' }, copy: { all: { expand: true, cwd: '<%= yeoman.app %>', src: ['a*.js'], dest: 'd' } }",
        "dirs: grunt.file.readJSON('dirs.json'), copy: { a: { src: 'src/js/app.js', dest: 'd' }, b: { src: ['<%= dirs.src %>/**/*.js'], dest: 'd' } }",
    ] {
        for start in [
            format!("grunt.initConfig({{ {tasks} }});"),
            format!("const config = {{ {tasks} }};\n  grunt.initConfig(config);"),
        ] {
            let text = format!("module.exports = (grunt) => {{\n  {start}\n}};\n");
            assert_eq!(unused(named, &[("Gruntfile.js", &text)]), [OLD], "{text}");
        }
    }
}

#[test]
fn files_that_a_task_or_a_pattern_brings_in_are_used() {
    let gulp = "exports.js = () => gulp.src(files).pipe(gulp.dest('dist'));\n";
    for (tool, config, text) in [
        (
            "gulp",
            "gulpfile.js",
            "require('require-dir')('./src/js', { recurse: true });\n".to_owned(),
        ),
        (
            "gulp",
            "gulpfile.js",
            "const requireDir = require('require-dir');\nrequireDir('./src/js');\n".to_owned(),
        ),
        (
            "grunt",
            "Gruntfile.js",
            "module.exports = (grunt) => { grunt.loadTasks('src/js'); };\n".to_owned(),
        ),
    ] {
        assert_eq!(
            unused(&package(tool), &[(config, &text)]),
            Vec::<String>::new(),
            "{text}"
        );
    }
    for files in [
        "console.log('src/js/' + process.env.NAME);\nconst files = 'src/js/app.js';\nexports.b = () => gulp.src(files).pipe(rename(`src/js/${process.env.NAME}.js`)).pipe(gulp.dest('dist'));\n",
        "const file = `src/js/a${process.env.NAME}.js`;\nif (fs.existsSync(file)) build(file);\n",
        "const files = __dirname + '/src/js/a*.js';\n",
        "const files = `${process.cwd()}/src/js/a*.js`;\n",
        "// requireDir('./src/js');\nconst files = 'src/js/app.js';\n",
        "exports.c = () => gulp.src('src/js/**').pipe(clean());\nexports.d = () => gulp.src('src/js/*', { read: false }).pipe(rimraf());\nconst files = 'src/js/app.js';\n",
        "const files = `src/js/${process.env.NAME}pp.js`;\n",
        "const files = 'src/js/a' + process.env.NAME + '.js';\n",
        "const filter = require('gulp-filter'), del = require('del');\nfilter(['**/*.js']);\ndel('src/js/**');\nconst files = 'src/js/app.js';\n",
        "const files = {};\nfiles.js = ['src/js/app.js'];\nfiles.lint = ['src/**/*.js'];\nexports.lint = () => gulp.src(files.lint).pipe(jshint());\nexports.all = () => gulp.src(files.js).pipe(gulp.dest('dist'));\nconst unusedHere = 1;\n",
    ] {
        let used = if files.contains("files.js") {
            String::new()
        } else {
            gulp.to_owned()
        };
        let text = format!("{GULP}{files}{used}");
        assert_eq!(
            unused(&package("gulp"), &[("gulpfile.js", &text)]),
            [OLD],
            "{text}"
        );
    }
    for entry in [
        "globSync('src/**/*.js', { ignore: ['src/js/old.js'] })",
        "fg.sync('js/a*.js', { cwd: 'src' })",
        "[process.env.DEV ? './src/js/app' : './src/js/other']",
    ] {
        let text = format!(
            "const entry = {entry};\nexport default {{ input: entry, output: {{ file: 'dist/a.js' }} }};\n"
        );
        assert_eq!(
            unused(&package("rollup"), &[("rollup.config.mjs", &text)]),
            [OLD],
            "{text}"
        );
    }
    let script = r#"{"private":true,"scripts":{"build":"webpack src/js/app.js --output-filename src/js/old.js"},"devDependencies":{"webpack":"*"}}"#;
    assert_eq!(unused(script, &[]), [OLD]);
}

#[test]
fn settings_that_are_assigned_one_by_one_are_read_as_tasks() {
    let text = "module.exports = (grunt) => {\n  const app = { src: 'src/js' };\n  const config = { app };\n  config.where = app;\n  config.jasmine = { a: { src: 'src/js/x.js', options: { specs: '<%= where.src %>/a*.js' } } };\n  config.concat = { footer: { src: 'src/js/foot.js' } };\n  grunt.initConfig(config);\n};\n";
    let files = [("Gruntfile.js", text), ("src/js/foot.js", "a();\n")];
    assert_eq!(unused(&package("grunt"), &files), [OLD]);
}

#[test]
fn task_folders_are_read_as_deep_as_the_task_runner_reads_them() {
    let deep = "tasks/options/jshint.js";
    let check = "module.exports = { all: ['src/**/*.js'] };\n";
    let build = "module.exports = (grunt) => { grunt.registerTask('a', []); };\n";
    for (tool, config, text, extra) in [
        (
            "grunt",
            "Gruntfile.js",
            "module.exports = (grunt) => { grunt.loadTasks('tasks'); };\n",
            vec![deep],
        ),
        (
            "gulp",
            "gulpfile.js",
            "require('require-dir')('./tasks');\n",
            vec![deep],
        ),
        (
            "gulp",
            "gulpfile.js",
            "require('require-dir')('.');\n",
            vec![deep, "tasks/a.js"],
        ),
    ] {
        let found = unused(
            &package(tool),
            &[(config, text), (deep, check), ("tasks/a.js", build)],
        );
        let mut expected = vec![APP, OLD];
        expected.extend(extra);
        expected.sort_unstable();
        assert_eq!(found, expected, "{text}");
    }
}

#[test]
fn a_task_folder_that_loads_itself_is_used() {
    for call in ["requireDir('./')", "requireDir()", "requireDir(__dirname)"] {
        let index = format!("const requireDir = require('require-dir');\n{call};\n");
        let files = [
            ("gulpfile.js", "require('./gulp');\n"),
            ("gulp/index.js", index.as_str()),
            ("gulp/js.js", "require('gulp').src('src/js/app.js');\n"),
        ];
        assert_eq!(unused(&package("gulp"), &files), [OLD], "{call}");
    }
}

#[test]
fn a_template_outside_a_task_runner_is_plain_text() {
    let text = "require('esbuild').build({ entryPoints: ['src/js/app.js'], outdir: 'd' });\nconst t = 'src/js/<%= name %>.js';\nconsole.log(`src/js/${t}`);\n";
    let script =
        r#"{"private":true,"scripts":{"build":"node build.js"},"devDependencies":{"esbuild":"*"}}"#;
    assert_eq!(unused(script, &[("build.js", text)]), [OLD]);
}

#[test]
fn a_file_that_a_cdn_serves_is_published() {
    for key in ["jsdelivr", "unpkg", "cdn"] {
        let manifest = format!(r#"{{"name":"a","main":"src/js/app.js","{key}":"src/js/old.js"}}"#);
        assert_eq!(unused(&manifest, &[]), Vec::<String>::new());
    }
}

#[test]
fn a_large_bundle_that_a_script_works_on_is_not_a_build_script() {
    let filler = "x = { entry: ['a', 'b'] };\n".repeat(20_000);
    let bundle = format!("require('rollup');\nconst entry = 'src/js/old.js';\n{filler}");
    let script =
        r#"{"private":true,"main":"src/js/app.js","scripts":{"min":"node lib/bundle.js"}}"#;
    let started = std::time::Instant::now();
    assert_eq!(unused(script, &[("lib/bundle.js", &bundle)]), [OLD]);
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn a_task_reads_its_settings_from_a_folder_above() {
    let files = [
        (
            "gulpfile.js",
            "const requireDir = require('require-dir');\nrequireDir('./gulp/tasks');\n",
        ),
        (
            "gulp/tasks/scripts.js",
            "const gulp = require('gulp');\nconst CONFIG = require('../config.js');\ngulp.task('js', () => gulp.src(CONFIG.JS).pipe(gulp.dest('dist')));\n",
        ),
        (
            "gulp/config.js",
            "module.exports = { JS: ['src/js/app.js', 'src/js/o*.js'] };\n",
        ),
    ];
    assert_eq!(unused(&package("gulp"), &files), Vec::<String>::new());
}

#[test]
fn an_import_that_a_config_uses_only_as_text_names_no_entry() {
    let page = "{\"name\":\"s\",\"scripts\":{\"b\":\"vite build\"},\"devDependencies\":{\"vite\":\"6.0.0\"}}";
    for (settings, is_unused) in [
        ("{ define: values }", true),
        (
            "{ build: { rollupOptions: { external: values.list } } }",
            true,
        ),
        (
            "{ define: values, build: { rollupOptions: values } }",
            false,
        ),
        ("{ build: { rollupOptions: values } }", false),
        ("values", false),
    ] {
        let config =
            format!("import {{ values }} from './values.js';\nexport default {settings};\n");
        let files = [
            ("vite.config.js", config.as_str()),
            (
                "values.js",
                "export const values = { input: './page.js' };\n",
            ),
            ("page.js", "export {};\n"),
        ];
        let text = unused(page, &files).concat();
        assert_eq!(text.contains("page.js"), is_unused, "{settings}: {text}");
        assert!(!text.contains("values.js"), "{settings}: {text}");
    }
}

#[test]
fn a_module_used_only_as_text_still_names_the_files_it_works_on() {
    let page = "{\"name\":\"s\",\"scripts\":{\"b\":\"vite build\"},\"devDependencies\":{\"vite\":\"6.0.0\",\"esbuild\":\"*\"}}";
    for (settings, module) in [
        (
            "{ define: { v: values } }",
            "import { build } from 'esbuild';\nawait build({ entryPoints: ['page.js'] });\nexport const values = '1';\n",
        ),
        (
            "{ define: { v: values } }",
            "import { build } from 'esbuild';\nexport const values = './page.js';\nawait build({ entryPoints: [values] });\n",
        ),
        (
            "{ define: { v: values } }",
            "import { build } from 'esbuild';\nexport const values = { input: './page.js' };\nawait build({ entryPoints: [values.input] });\n",
        ),
        (
            "{ build: { rollupOptions: { output: { banner: readFileSync(values.licence, 'utf8') } } } }",
            "export const values = { licence: './page.js' };\n",
        ),
    ] {
        let config = format!(
            "import {{ readFileSync }} from 'node:fs';\nimport {{ values }} from './values.js';\nexport default {settings};\n"
        );
        let files = [
            ("vite.config.js", config.as_str()),
            ("values.js", module),
            ("page.js", "export {};\n"),
        ];
        let text = unused(page, &files).concat();
        assert!(!text.contains("page.js"), "{settings}: {text}");
        assert!(!text.contains("values.js"), "{settings}: {text}");
    }
}

#[test]
fn a_file_that_a_module_works_on_in_an_export_is_used() {
    let page = "{\"name\":\"s\",\"scripts\":{\"b\":\"vite build\"},\"devDependencies\":{\"vite\":\"6.0.0\",\"esbuild\":\"*\"}}";
    for module in [
        "import { buildSync } from 'esbuild';\nexport const values = buildSync({ entryPoints: ['page.js'], write: false }).outputFiles[0].text;\n",
        "import { readFileSync } from 'node:fs';\nexport const values = readFileSync('./page.js', 'utf8');\n",
        "import { build } from 'esbuild';\nexport const values = '1';\nexport async function run() { await build({ entryPoints: ['page.js'] }); }\nawait run();\n",
        "import { build } from 'esbuild';\nexport const values = './page.js';\nexport const run = () => build({ entryPoints: [values] });\nrun();\n",
    ] {
        let files = [
            (
                "vite.config.js",
                "import { values } from './values.js';\nexport default { define: { V: JSON.stringify(values) } };\n",
            ),
            ("values.js", module),
            ("page.js", "export {};\n"),
        ];
        let text = unused(page, &files).concat();
        assert!(!text.contains("page.js"), "{module}: {text}");
    }
}

#[test]
fn a_name_that_a_config_uses_for_a_file_is_not_only_text() {
    let page = "{\"name\":\"s\",\"scripts\":{\"b\":\"vite build\"},\"devDependencies\":{\"vite\":\"6.0.0\",\"esbuild\":\"*\"}}";
    let module = "export const values = { hero: './page.js' };\nexport const more = '1';\n";
    for config in [
        "import { values } from './values.js';\nexport default { build: { rollupOptions: { input: { banner: values.hero } } } };\n",
        "import { values } from './values.js';\nimport { buildSync } from 'esbuild';\nexport default { define: { V: buildSync({ entryPoints: [values.hero] }).outputFiles[0].text } };\n",
        "import { more } from './values.js';\nconst { values } = await import('./values.js');\nexport default { define: { more }, build: { rollupOptions: { input: values } } };\n",
        "import { more } from './values.js';\nexport { values } from './values.js';\nexport default { define: { more } };\n",
    ] {
        let files = [
            ("vite.config.js", config),
            ("values.js", module),
            ("page.js", "export {};\n"),
        ];
        let text = unused(page, &files).concat();
        assert!(!text.contains("page.js"), "{config}: {text}");
    }
}

#[test]
fn a_build_whose_values_grow_without_end_is_read_in_time() {
    use std::fmt::Write as _;
    let mut objects = "const a0 = { x: 'f0.js' };\n".to_owned();
    let mut lists = "const a0 = ['src/js/app.js'];\n".to_owned();
    for at in 1..1500 {
        let before = at - 1;
        writeln!(objects, "const a{at} = {{ p: a{before}, x: 'f{at}.js' }};").unwrap();
        writeln!(lists, "const a{at} = [...a{before}, 'f{at}.js'];").unwrap();
    }
    let sum = format!("const c = {}z();\n", "z() + ".repeat(6000));
    let template = format!("const c = {}1{};\n", "`${".repeat(3000), "}`".repeat(3000));
    let used = "gulp.src('src/js/app.js').pipe(gulp.dest('out'));\n";
    for text in [objects, lists, sum, template] {
        let build = format!("{GULP}{text}{used}");
        let started = std::time::Instant::now();
        let found = unused(&package("gulp"), &[("gulpfile.js", &build)]);
        assert_eq!(found, [OLD]);
        assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
    }
}
