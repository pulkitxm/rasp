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
fn the_scripts_a_laravel_vite_config_names_are_used() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"devDependencies":{"laravel-vite-plugin":"^2.0.0","vite":"^7.0.0"}}"#,
        ),
        (
            "vite.config.js",
            "import laravel from 'laravel-vite-plugin';\nexport default {\n  plugins: [\n    laravel({\n      input: ['resources/css/app.css', './resources/js/app.js'],\n      ssr: 'resources/js/ssr.js',\n    }),\n  ],\n};\n",
        ),
        ("resources/css/app.css", "a {\n  color: red;\n}\n"),
        ("resources/js/app.js", "import './greet';\n"),
        ("resources/js/greet.js", "console.log('hello');\n"),
        ("resources/js/ssr.js", "console.log('server');\n"),
        ("resources/js/old.js", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["resources/js/old.js"]);
}

#[test]
fn the_scripts_laravel_mix_builds_are_used() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"devDependencies":{"laravel-mix":"^6.0.0"}}"#,
        ),
        (
            "webpack.mix.js",
            "const mix = require('laravel-mix');\nmix\n  .js('resources/js/app.js', 'public/js')\n  .sass('resources/sass/app.scss', 'public/css');\n",
        ),
        ("resources/js/app.js", "require('./bootstrap');\n"),
        ("resources/js/bootstrap.js", "console.log('start');\n"),
        ("resources/js/old.js", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["resources/js/old.js"]);
}

#[test]
fn the_pages_the_inertia_plugin_loads_are_used() {
    let unused = unused_files(&[
        (
            "package.json",
            r#"{"private":true,"devDependencies":{"@inertiajs/vite":"^3.0.0","laravel-vite-plugin":"^2.0.0","vite":"^7.0.0"}}"#,
        ),
        (
            "vite.config.ts",
            "import inertia from '@inertiajs/vite';\nimport laravel from 'laravel-vite-plugin';\nexport default { plugins: [laravel('resources/js/app.tsx'), inertia()] };\n",
        ),
        ("resources/js/app.tsx", "console.log('start');\n"),
        (
            "resources/js/pages/users/index.tsx",
            "import '../../button';\n",
        ),
        ("resources/js/button.tsx", "console.log('button');\n"),
        ("resources/js/old.tsx", "console.log('old');\n"),
    ]);
    assert_eq!(unused, ["resources/js/old.tsx"]);
}

#[test]
fn the_entry_files_of_wordpress_and_symfony_builds_are_used() {
    for (package, config) in [
        (
            r#"{"private":true,"devDependencies":{"@wordpress/scripts":"^30.0.0"}}"#,
            "module.exports = { entry: { admin: './assets/admin.js' } };\n",
        ),
        (
            r#"{"private":true,"devDependencies":{"@symfony/webpack-encore":"^5.0.0"}}"#,
            "const Encore = require('@symfony/webpack-encore');\nEncore.addEntry('admin', './assets/admin.js');\nmodule.exports = Encore.getWebpackConfig();\n",
        ),
        (
            r#"{"private":true,"devDependencies":{"10up-toolkit":"^6.0.0"},"10up-toolkit":{"entry":{"admin":"./assets/admin.js"}}}"#,
            "module.exports = {};\n",
        ),
        (
            r#"{"private":true,"scripts":{"build":"npx parcel build assets/admin.js --dist-dir out"}}"#,
            "module.exports = {};\n",
        ),
        (
            r#"{"private":true,"scripts":{"build":"wp-scripts build assets/admin.js"}}"#,
            "module.exports = {};\n",
        ),
    ] {
        let mut unused = unused_files(&[
            ("package.json", package),
            ("webpack.config.js", config),
            ("assets/admin.js", "import './part';\n"),
            ("assets/part.js", "console.log('part');\n"),
            ("assets/old.js", "console.log('old');\n"),
        ]);
        unused.retain(|file| file != "webpack.config.js");
        assert_eq!(unused, ["assets/old.js"], "{package}");
    }
}
