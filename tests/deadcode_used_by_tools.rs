#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn findings(files: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut out = Vec::new();
    for issue in report["js"]["issues"].as_array().unwrap() {
        for (kind, found) in issue.as_object().unwrap() {
            for one in found.as_array().into_iter().flatten() {
                let name = one["name"].as_str().or_else(|| one[0]["name"].as_str());
                out.push(format!("{kind} {}", name.unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_name_that_a_file_only_passes_on_is_reported() {
    let found = findings(&[
        ("package.json", r#"{"private":true,"main":"index.ts"}"#),
        (
            "index.ts",
            "import { used } from './all';\nconsole.log(used);\n",
        ),
        ("all.ts", "export { used, idle, Shape } from './lib';\n"),
        (
            "lib.ts",
            "export const used = 1;\nexport const idle = 2;\nexport interface Shape {}\n",
        ),
    ]);
    assert_eq!(
        found,
        ["exports idle", "exports idle", "types Shape", "types Shape"]
    );
}

#[test]
fn an_unused_enum_is_a_type() {
    let found = findings(&[
        ("package.json", r#"{"private":true,"main":"index.ts"}"#),
        (
            "index.ts",
            "import { used } from './lib';\nconsole.log(used);\n",
        ),
        (
            "lib.ts",
            "export const used = 1;\nexport enum Color { Red }\n",
        ),
    ]);
    assert_eq!(found, ["types Color"]);
}

#[test]
fn the_configurations_that_a_tsconfig_extends_name_packages_too() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.ts","devDependencies":{"tslib":"2","@types/google.maps":"3","idle":"1"}}"#,
        ),
        ("index.ts", "console.log(1);\n"),
        ("tsconfig.json", r#"{"extends":"./config/base.json"}"#),
        (
            "config/base.json",
            r#"{"compilerOptions":{"importHelpers":true}}"#,
        ),
        (
            "maps/tsconfig.json",
            r#"{"compilerOptions":{"types":["google.maps"]}}"#,
        ),
    ]);
    assert_eq!(found, ["devDependencies idle"]);
}

#[test]
fn the_projects_of_a_vitest_configuration_have_their_own_setup() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"test":"vitest"},"devDependencies":{"vitest":"4"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        (
            "vitest.config.js",
            "export default { test: { projects: ['parts/*'] } };\n",
        ),
        (
            "parts/one/vitest.config.js",
            "export default { test: { setupFiles: ['./begin.js'] } };\n",
        ),
        ("parts/one/begin.js", "console.log(2);\n"),
        ("parts/one/idle.js", "console.log(3);\n"),
    ]);
    assert_eq!(found, ["files parts/one/idle.js"]);
}

#[test]
fn a_shared_configuration_that_a_jest_configuration_spreads_counts() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"workspaces":["packages/*"]}"#,
        ),
        (
            "jest.shared.config.js",
            "module.exports = { testMatch: ['<rootDir>/specs/*.js'], testEnvironment: 'jsdom', setupFiles: ['<rootDir>/begin'] };\n",
        ),
        (
            "packages/a/package.json",
            r#"{"name":"a","main":"index.js","scripts":{"test":"jest"},"devDependencies":{"jest":"30","jest-environment-jsdom":"30"}}"#,
        ),
        (
            "packages/a/jest.config.js",
            "const shared = require('../../jest.shared.config');\nmodule.exports = { ...shared };\n",
        ),
        ("packages/a/index.js", "console.log(1);\n"),
        ("packages/a/begin.js", "console.log(2);\n"),
        ("packages/a/specs/first.js", "console.log(3);\n"),
        ("packages/a/idle.js", "console.log(4);\n"),
    ]);
    assert_eq!(found, ["files packages/a/idle.js"]);
}

#[test]
fn a_setup_file_without_an_extension_and_a_named_environment_count() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"test":"vitest"},"devDependencies":{"vitest":"4","happy-dom":"20"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        (
            "vitest.config.js",
            "export { default } from './shared.config.js';\n",
        ),
        (
            "shared.config.js",
            "export default { test: { setupFiles: ['src/begin', __dirname + '/src/late.js'] } };\n",
        ),
        ("src/begin.js", "console.log(2);\n"),
        ("src/late.js", "console.log(2);\n"),
        (
            "src/page.test.js",
            "// @vitest-environment happy-dom\nconsole.log(3);\n",
        ),
        ("src/idle.js", "console.log(4);\n"),
    ]);
    assert_eq!(found, ["files src/idle.js"]);
}

#[test]
fn a_package_that_a_tool_knows_by_a_short_name_is_used() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js",
            "postcss":{"plugins":{"postcss-nesting":{}}},
            "devDependencies":{"eslint":"9","eslint-import-resolver-alias":"1","postcss":"8","postcss-nesting":"13","prisma":"6","@prisma/client":"6","size-limit":"11","@size-limit/file":"11","unplugin-icons":"22","@iconify-json/carbon":"1","idle":"1"},
            "scripts":{"a":"eslint .","b":"prisma generate","c":"size-limit"}}"#,
        ),
        (
            "index.js",
            "import postcss from 'postcss';\nimport icons from 'unplugin-icons';\nconsole.log(postcss, icons);\n",
        ),
        (
            "eslint.config.js",
            "export default [{ settings: { 'import/resolver': { alias: true } } }];\n",
        ),
    ]);
    assert_eq!(found, ["devDependencies idle"]);
}

#[test]
fn a_preset_of_babel_is_used_by_its_short_name() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"a":"babel ."},"devDependencies":{"@babel/cli":"7","@babel/preset-env":"7","@babel/preset-idle":"7"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        (
            "babel.config.js",
            "module.exports = { presets: [['@babel/env', {}]] };\n",
        ),
    ]);
    assert_eq!(found, ["devDependencies @babel/preset-idle"]);
}

#[test]
fn what_the_browser_or_a_type_argument_uses_is_not_reported() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.ts","dependencies":{"astro":"5"},"scripts":{"build":"astro build"}}"#,
        ),
        (
            "index.ts",
            "import './element';\nimport * as all from './shapes';\nconsole.log(load<typeof import('./part')>(), all.one);\nrequire.resolve('./worker');\n",
        ),
        (
            "element.ts",
            "export class First {}\ncustomElements.define('first-x', First);\n@customElement('second-x')\nexport class Second {}\nexport class Idle {}\n",
        ),
        ("part.ts", "export const part = 1;\n"),
        ("shapes.ts", "export const one = 1;\n"),
        ("worker.ts", "export const run = 1;\n"),
        (
            "src/pages/index.astro",
            "---\nexport const prerender = true;\n---\n<p>text</p>\n",
        ),
    ]);
    assert_eq!(found, ["exports Idle"]);
}

#[test]
fn a_command_in_a_shell_template_runs_its_program() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.ts","dependencies":{"zx":"8","typed":"1"},"devDependencies":{"rimraf":"6","idle":"1"}}"#,
        ),
        (
            "index.ts",
            "import { $ } from 'zx';\nawait $`rimraf dist`;\nawait $`node tools/build.js ${1}`;\ndeclare module 'typed' {\n  interface Extra {}\n}\n",
        ),
        ("tools/build.js", "console.log(1);\n"),
        ("tools/idle.js", "console.log(2);\n"),
    ]);
    assert_eq!(found, ["devDependencies idle", "files tools/idle.js"]);
}

#[test]
fn a_name_to_leave_out_can_be_a_regular_expression() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","devDependencies":{"@scope/one":"1","@scope/two":"1","other":"1"}}"#,
        ),
        ("knip.json", r#"{"ignoreDependencies":["@scope/.+"]}"#),
        ("index.js", "console.log(1);\n"),
    ]);
    assert_eq!(found, ["devDependencies other"]);
}

#[test]
fn an_optional_dependency_is_not_reported() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","optionalDependencies":{"fsevents":"2"},"dependencies":{"idle":"1"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
    ]);
    assert_eq!(found, ["dependencies idle"]);
}

#[test]
fn a_declaration_file_that_exports_nothing_declares_for_the_whole_project() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.ts","dependencies":{"vue":"3"}}"#,
        ),
        ("index.ts", "import 'vue';\nconsole.log(globalText);\n"),
        (
            "types/global.d.ts",
            "import { App } from 'vue';\ndeclare global {\n  const globalText: App;\n}\n",
        ),
        (
            "types/loader.d.ts",
            "import { Extra } from './extra';\ndeclare const load: Extra;\nexport = load;\n",
        ),
        ("types/extra.d.ts", "export interface Extra {}\n"),
        ("types/idle.d.ts", "export interface Idle {}\n"),
    ]);
    assert_eq!(found, ["files types/idle.d.ts"]);
}

#[test]
fn a_vue_file_is_left_out_where_no_vue_compiler_is_installed() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","peerDependencies":{"vue":"3"}}"#,
        ),
        ("index.js", "import 'vue';\n"),
        ("samples/Page.vue", "<template><p /></template>\n"),
        ("samples/idle.js", "console.log(1);\n"),
    ]);
    assert_eq!(found, ["files samples/idle.js"]);
}

#[test]
fn the_commands_and_files_that_a_manifest_names_for_a_tool_count() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js",
            "scripts":{"check":"wireit","make":"tool --preset=@scope/preset"},
            "wireit":{"check":{"command":"node tools/check.js"}},
            "gitHooks":{"pre-commit":"node tools/hook.js"},
            "prisma":{"seed":"node tools/seed.js"},
            "preconstruct":{"entrypoints":["index.js","deep.js"]},
            "oclif":{"plugins":["@oclif/plugin-help"]},
            "pre-commit":["check"],
            "msw":{"workerDirectory":["public"]},
            "publishConfig":{"exports":{"production":"./dist/live.mjs"}},
            "build":{"afterSign":"tools/sign.js"},
            "dependencies":{"@oclif/plugin-help":"6"},
            "devDependencies":{"wireit":"1","pre-commit":"1","electron-builder":"26","@scope/preset":"1","idle":"1"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        ("src/deep.js", "console.log(1);\n"),
        ("src/live.js", "console.log(1);\n"),
        ("public/mockServiceWorker.js", "console.log(1);\n"),
        ("tools/check.js", "console.log(1);\n"),
        ("vercel.json", "{}"),
        ("api/hello.js", "console.log(1);\n"),
        ("tools/hook.js", "console.log(1);\n"),
        ("tools/seed.js", "console.log(1);\n"),
        ("tools/sign.js", "console.log(1);\n"),
        ("tools/idle.js", "console.log(1);\n"),
    ]);
    let found: Vec<String> = found
        .into_iter()
        .filter(|found| !found.starts_with("binaries") && !found.starts_with("unlisted"))
        .collect();
    assert_eq!(
        found,
        [
            "devDependencies electron-builder",
            "devDependencies idle",
            "files tools/idle.js"
        ]
    );
}

#[test]
fn a_command_for_another_folder_names_files_of_that_folder() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"build":"pnpm --dir app exec vite build --config ../tools/vite.config.js","old":"node node_modules/older/bin/run.js"},"devDependencies":{"vite":"7","older":"1"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        ("app/main.js", "console.log(1);\n"),
        ("tools/vite.config.js", "export default {};\n"),
    ]);
    assert_eq!(found, ["files app/main.js"]);
}

#[test]
fn a_composite_action_and_the_workflows_use_packages_of_every_workspace() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"workspaces":["packages/*"],"devDependencies":{"rimraf":"6"}}"#,
        ),
        (
            ".github/workflows/ci.yml",
            "jobs:\n  a:\n    steps:\n      - run: npx publint\n",
        ),
        (
            ".github/actions/clean/action.yml",
            "runs:\n  using: composite\n  steps:\n    - run: npx rimraf dist\n      shell: bash\n",
        ),
        (
            "packages/a/package.json",
            r#"{"name":"a","main":"index.js","devDependencies":{"publint":"0.3","idle":"1"}}"#,
        ),
        ("packages/a/index.js", "console.log(1);\n"),
    ]);
    assert_eq!(found, ["devDependencies idle"]);
}

#[test]
fn every_condition_of_an_import_of_the_package_is_used() {
    let found = findings(&[
        (
            "package.json",
            r##"{"private":true,"type":"module","main":"index.js","imports":{"#env":{"browser":"./env/browser.js","default":"./env/node.js"}}}"##,
        ),
        (
            "index.js",
            "import { env } from '#env';\nimport './both.js';\nconsole.log(env);\n",
        ),
        ("both.js", "console.log(1);\n"),
        ("both.ts", "console.log(1);\n"),
        ("env/browser.js", "export const env = 1;\n"),
        (
            "env/node.js",
            "export const env = 2;\nexport const idle = 3;\n",
        ),
    ]);
    assert_eq!(found, ["exports idle"]);
}

#[test]
fn an_import_of_built_output_uses_the_source() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"serve":"node ./demo/server.js"}}"#,
        ),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"rootDir":"./src","outDir":"."}}"#,
        ),
        (".gitignore", "/lib/\n/demo/\n"),
        (
            "index.js",
            "import { used } from './lib/part.js';\nconsole.log(used);\n",
        ),
        (
            "lib/part.js",
            "export const used = 1;\nexport const idle = 2;\n",
        ),
        (
            "src/lib/part.ts",
            "export const used = 1;\nexport const idle = 2;\n",
        ),
        ("src/demo/server.ts", "console.log(1);\n"),
        ("src/old.ts", "console.log(1);\n"),
    ]);
    assert_eq!(found, ["exports idle", "files src/old.ts"]);
}

#[test]
fn a_path_into_a_workspace_that_its_exports_do_not_name_uses_the_source() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"workspaces":["packages/*"]}"#,
        ),
        (
            "packages/a/package.json",
            r#"{"name":"a","main":"index.js","dependencies":{"b":"*"}}"#,
        ),
        (
            "packages/a/index.js",
            "import { deep } from 'b/deep';\nconsole.log(deep);\n",
        ),
        (
            "packages/b/package.json",
            r#"{"name":"b","main":"dist/index.js"}"#,
        ),
        ("packages/b/src/index.ts", "export const b = 1;\n"),
        ("packages/b/src/deep.ts", "export const deep = 1;\n"),
        ("packages/b/tools/old.ts", "console.log(1);\n"),
    ]);
    assert_eq!(found, ["files packages/b/tools/old.ts"]);
}

#[test]
fn a_workspace_that_git_ignores_still_uses_its_packages() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"workspaces":["packages/a","made/*"],"devDependencies":{"rimraf":"6","idle":"1"}}"#,
        ),
        (".git/HEAD", "ref: refs/heads/main\n"),
        (".gitignore", "made\n"),
        (
            "packages/a/package.json",
            r#"{"name":"a","main":"index.js"}"#,
        ),
        ("packages/a/index.js", "console.log(1);\n"),
        (
            "made/b/package.json",
            r#"{"name":"b","main":"index.js","scripts":{"build":"rimraf dist"}}"#,
        ),
        ("made/b/index.js", "console.log(1);\n"),
    ]);
    assert_eq!(found, ["devDependencies idle"]);
}

#[test]
fn a_separate_project_and_a_linked_folder_use_what_they_import() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","devDependencies":{"rules":"link:./tools/rules.js"}}"#,
        ),
        (
            "index.js",
            "import { a } from './lib/a.js';\nconsole.log(a);\nimport 'rules';\n",
        ),
        (
            "lib/a.js",
            "export const a = 1;\nexport const b = 2;\nexport const c = 3;\n",
        ),
        ("lib/shown.js", "export const shown = 1;\n"),
        ("tools/rules.js", "console.log(1);\n"),
        (
            "examples/one/package.json",
            r#"{"private":true,"scripts":{"start":"vite"},"dependencies":{"vite":"7"}}"#,
        ),
        (
            "examples/one/main.js",
            "import { b } from '../../lib/a.js';\nimport { shown } from '../../lib/shown.js';\nconsole.log(b, shown);\n",
        ),
    ]);
    assert_eq!(found, ["exports c"]);
}

#[test]
fn a_folder_of_pages_or_components_that_a_plugin_reads_is_used() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"build":"vite build"},"devDependencies":{"vite":"7","vue":"3","vite-plugin-pages":"0.33","unplugin-vue-components":"29"}}"#,
        ),
        (
            "vite.config.js",
            "import Pages from 'vite-plugin-pages';\nimport Components from 'unplugin-vue-components/vite';\nexport default { plugins: [Pages({ dirs: 'client/pages' }), Components({ dirs: ['client/parts'] })] };\n",
        ),
        ("index.js", "import 'vue';\n"),
        ("client/pages/start.vue", "<template><Box /></template>\n"),
        ("client/parts/Box.vue", "<template><p /></template>\n"),
        ("client/Idle.vue", "<template><p /></template>\n"),
    ]);
    assert_eq!(found, ["files client/Idle.vue"]);
}

#[test]
fn configurations_that_extend_each_other_end() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            (
                "package.json",
                r#"{"private":true,"main":"index.ts","devDependencies":{"tslib":"2","idle":"1"}}"#,
            ),
            ("index.ts", "console.log(1);\n"),
            (
                "tsconfig.json",
                r#"{"extends":["./a/../tsconfig.json","./b/../tsconfig.json","./a/tsconfig.json"]}"#,
            ),
            (
                "a/tsconfig.json",
                r#"{"extends":"../tsconfig.json","compilerOptions":{"importHelpers":true}}"#,
            ),
            ("b/idle.txt", ""),
        ],
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(dir.path())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed().as_secs() > 60 {
            child.kill().unwrap();
            drop(child.wait());
            panic!("the configurations are read again and again");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("\"idle\""), "{text}");
    assert!(!text.contains("\"tslib\""), "{text}");
}

#[test]
fn a_manifest_names_no_file_outside_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            (
                "part/package.json",
                r#"{"private":true,"main":"index.js",
                "publishConfig":{"exports":"../out/one.js"},
                "preconstruct":{"entrypoints":["../../out/two.js"]},
                "msw":{"workerDirectory":["../out"]},
                "build":{"afterSign":"../out/three.js"},
                "devDependencies":{"electron-builder":"26"},
                "scripts":{"dist":"electron-builder"}}"#,
            ),
            ("part/index.js", "console.log(1);\n"),
            ("out/one.js", "not a script (\n"),
            ("out/two.js", "not a script (\n"),
            ("out/three.js", "not a script (\n"),
            ("out/mockServiceWorker.js", "not a script (\n"),
        ],
    );
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(dir.path().join("part"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("out"),
        "{output:?}"
    );
}

#[test]
fn a_runner_that_a_coverage_tool_starts_is_used() {
    for script in [
        "nyc tape 'test/**/*.js'",
        "c8 --reporter lcov tap",
        "c8 --100 tap",
    ] {
        let runner = if script.contains("tape") {
            "tape"
        } else {
            "tap"
        };
        let manifest = format!(
            r#"{{"private":true,"main":"index.js","scripts":{{"test":"{script}"}},"devDependencies":{{"{runner}":"1.0.0","nyc":"1.0.0","c8":"1.0.0"}}}}"#
        );
        let found = findings(&[
            ("package.json", &manifest),
            ("index.js", "console.log(1);\n"),
        ]);
        let other = if script.contains("nyc") { "c8" } else { "nyc" };
        assert_eq!(found, [format!("devDependencies {other}")], "{script}");
    }
}

#[test]
fn the_tests_that_a_script_hands_to_a_runner_are_used() {
    for script in [
        "tape 'test/**/*.js'",
        "nyc tape 'test/**/*.js'",
        "playwright-test ./test/* --runner tape --browser=chromium",
    ] {
        let manifest =
            format!(r#"{{"private":true,"main":"index.js","scripts":{{"test":"{script}"}}}}"#);
        let found = findings(&[
            ("package.json", &manifest),
            ("index.js", "console.log(1);\n"),
            ("test/a.js", "require('node:assert');\n"),
        ]);
        assert!(
            !found.iter().any(|one| one.starts_with("files")),
            "{script}: {found:?}"
        );
    }
}

#[test]
fn a_package_that_sets_up_its_own_hook_is_used() {
    for hook in ["pre-commit", "@fastify/pre-commit"] {
        let manifest = format!(
            r#"{{"private":true,"main":"index.js","devDependencies":{{"{hook}":"1.0.0"}}}}"#
        );
        let files = [
            ("package.json", manifest.as_str()),
            ("index.js", "console.log(1);\n"),
        ];
        assert_eq!(findings(&files), <[String; 0]>::default(), "{hook}");
    }
}

#[test]
fn a_missing_package_or_module_is_named_once_for_a_file() {
    let found = findings(&[
        ("package.json", r#"{"private":true,"main":"index.js"}"#),
        (
            "index.js",
            "require('foo');\nrequire('foo');\nrequire('foo/x');\nrequire('./b');\nrequire('./c');\nrequire('./c');\n",
        ),
        ("b.js", "require('foo');\n"),
    ]);
    assert_eq!(found, ["unlisted foo", "unlisted foo", "unresolved ./c"]);
}

#[test]
fn a_member_of_an_enum_that_is_the_type_of_a_value_is_not_judged() {
    let members = |index: &str| {
        findings(&[
            ("package.json", r#"{"private":true,"main":"index.ts"}"#),
            ("code.ts", "export enum Code { A = \"a\", B = \"b\" }\n"),
            ("index.ts", index),
        ])
        .iter()
        .filter(|one| one.starts_with("enumMembers"))
        .count()
    };
    assert_eq!(
        members("import { Code } from \"./code\";\nconsole.log(Code.A);\n"),
        1
    );
    assert_eq!(
        members(
            "import { Code } from \"./code\";\nconst code: Code = JSON.parse(\"1\");\nconsole.log(code === Code.A);\n"
        ),
        0
    );
}

#[test]
fn a_command_in_a_script_of_lint_staged_is_used() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"prepare":"lint-staged"},"devDependencies":{"lint-staged":"1","xo":"1"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        (
            ".lintstagedrc.js",
            "module.exports = { '*.js': 'xo --fix' };\n",
        ),
    ]);
    assert!(!found.iter().any(|one| one.contains("xo")), "{found:?}");
}

#[test]
fn the_folder_above_and_a_command_that_does_nothing_are_not_missing() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"lib/index.js","scripts":{"test":"node test/a.js ||:"}}"#,
        ),
        (
            "test/a.js",
            "console.log(require('..'), require('./'), require('./gone'));\n",
        ),
    ]);
    assert_eq!(found, ["unresolved ./gone"]);
}

#[test]
fn a_name_that_a_list_gives_a_second_time_is_no_duplicate() {
    let duplicates = |lib: &str| {
        findings(&[
            ("package.json", r#"{"private":true,"main":"index.ts"}"#),
            (
                "index.ts",
                "import * as lib from './lib';\nconsole.log(lib);\n",
            ),
            ("lib.ts", lib),
        ])
        .iter()
        .filter(|one| one.starts_with("duplicates"))
        .count()
    };
    assert_eq!(duplicates("export class A {}\nexport { A as Old };\n"), 0);
    assert_eq!(duplicates("export class A {}\nexport default A;\n"), 1);
}

#[test]
fn packages_that_a_config_names_in_its_own_way_are_used() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","scripts":{"test":"karma start && eslint . && semantic-release"},
            "release":{"plugins":[["@semantic-release/commit-analyzer",{"preset":"conventionalcommits"}]]},
            "devDependencies":{"karma":"1","karma-mocha":"1","karma-chrome-launcher":"1","mocha":"1","eslint":"1","eslint-config-prettier":"1","shared":"1","semantic-release":"1","conventional-changelog-conventionalcommits":"1"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        (
            "karma.conf.js",
            "module.exports = (config) => config.set({ frameworks: ['mocha'], browsers: ['ChromeHeadless'] });\n",
        ),
        (
            ".eslintrc.js",
            "module.exports = { overrides: [require('shared/config/.eslintrc')] };\n",
        ),
        (
            "node_modules/shared/package.json",
            r#"{"name":"shared","version":"1.0.0"}"#,
        ),
        (
            "node_modules/shared/config/.eslintrc.js",
            "module.exports = { extends: ['prettier'] };\n",
        ),
    ]);
    let unused = found
        .iter()
        .filter(|one| one.starts_with("devDependencies"));
    assert_eq!(unused.count(), 0, "{found:?}");
}

#[test]
fn a_package_that_only_exists_as_a_mock_is_not_missing() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.js","devDependencies":{"jest":"1"},"scripts":{"test":"jest"}}"#,
        ),
        ("index.js", "console.log(1);\n"),
        (
            "index.test.js",
            "console.log(require('only-mocked'), require('gone'));\n",
        ),
        ("__mocks__/only-mocked.js", "module.exports = 1;\n"),
    ]);
    let missing = found.iter().filter(|one| one.starts_with("unlisted"));
    assert_eq!(missing.collect::<Vec<_>>(), ["unlisted gone"]);
}

#[test]
fn files_that_git_ignores_have_no_findings_of_their_own() {
    let manifest = r#"{"private":true,"main":"index.js"}"#;
    let built = "export const used = 1;\nexport const spare = 2;\n";
    let index = "import { used } from './dist/tea.js';\nconsole.log(used);\n";
    let files = [
        ("package.json", manifest),
        ("index.js", index),
        ("dist/tea.js", built),
    ];
    assert_eq!(findings(&files), ["exports spare"]);
    let ignored = [&files[..], &[(".gitignore", "dist/\n")]].concat();
    assert_eq!(findings(&ignored), Vec::<String>::new());
}
