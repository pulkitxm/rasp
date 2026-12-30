#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const APP: &str = "{\"name\":\"app\",\"type\":\"module\",\"main\":\"index.ts\"}";

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn fix(files: &[(&str, &str)]) -> tempfile::TempDir {
    fix_with(&[], files)
}

fn fix_with(args: &[&str], files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("package.json", APP)]);
    write(dir.path(), files);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--lang", "js", "--fix"])
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    dir
}

fn read(dir: &tempfile::TempDir, name: &str) -> String {
    std::fs::read_to_string(dir.path().join(name)).unwrap()
}

fn fixed(index: &str, lib: &str) -> String {
    read(&fix(&[("index.ts", index), ("lib.ts", lib)]), "lib.ts")
}

#[test]
fn a_statement_with_a_used_name_stays_exported() {
    let index = "import { a, c } from './lib';\nconsole.log(a, c);\n";
    let lib = "export const a = 1, b = 2;\nexport const { c, d } = { c: 1, d: 2 };\n";
    assert_eq!(fixed(index, lib), lib);
}

#[test]
fn every_declaration_of_a_name_loses_its_export() {
    let index = "import { used } from './lib';\nconsole.log(used);\n";
    let lib = "export const used = 1;\nexport function over(x: string): void;\nexport function over(x: number): void;\nexport function over(x: unknown) { console.log(x); }\nexport interface Two { a: 1 }\nexport interface Two { b: 1 }\nexport const Pair = 1;\nexport type Pair = 1;\n";
    let kept = lib.replacen("export", "keep", 1).replace("export ", "");
    assert_eq!(fixed(index, lib), kept.replacen("keep", "export", 1));
}

#[test]
fn a_decorator_and_a_comment_stay() {
    let index = "import { dec } from './lib';\nconsole.log(dec);\n";
    let lib = "export const dec = (x: any, _: any) => x;\n@dec\nexport class A {}\nexport @dec class B {}\nexport /* why */ const c = 1;\n";
    let kept = "export const dec = (x: any, _: any) => x;\n@dec\nclass A {}\n@dec class B {}\n/* why */ const c = 1;\n";
    assert_eq!(fixed(index, lib), kept);
}

#[test]
fn a_list_of_names_still_parses() {
    let index = "import { z } from './lib';\nconsole.log(z);\n";
    let names = "const exportA = 1, z = 2, y = 3;\n";
    for (list, kept) in [
        ("export { exportA, z, y };\n", "export { z };\n"),
        (
            "export {\n  exportA\n, z\n, y\n};\n",
            "export {\n  \n z\n\n};\n",
        ),
        (
            "export { exportA // one\n, z };\n",
            "export {  // one\n z };\n",
        ),
        ("export { z, y /* two */ };\n", "export { z, /* two */ };\n"),
        ("export { z };\nexport { exportA, y };\n", "export { z };\n"),
    ] {
        let after = fixed(index, &format!("{names}{list}"));
        assert_eq!(after, format!("{names}{kept}"), "{list}");
    }
}

#[test]
fn an_empty_export_of_the_project_stays() {
    let index = "import { text } from './lib';\nconsole.log(text);\n";
    let lib = "export {};\nexport const text = `\nexport { }\nexport { x, }\n`;\nexport const idle = 1;\n";
    assert_eq!(
        fixed(index, lib),
        lib.replace("export const idle", "const idle")
    );
}

#[test]
fn a_module_without_exports_stays_a_module() {
    let dir = fix(&[
        ("index.ts", "import { x } from './all';\nconsole.log(x);\n"),
        (
            "all.ts",
            "export * from './idle';\nexport * from './list';\nexport const x = 1;\n",
        ),
        ("idle.ts", "export type A = 1;\nexport const b = 1;\n"),
        ("list.ts", "const c = 1;\nexport { c };\n"),
    ]);
    let idle = "type A = 1;\nconst b = 1;\n\nexport {};\n";
    assert_eq!(read(&dir, "idle.ts"), idle);
    assert_eq!(read(&dir, "list.ts"), "const c = 1;\n\nexport {};\n");
}

#[test]
fn the_added_export_has_the_line_ends_of_the_file() {
    let dir = fix(&[
        ("index.ts", "import { x } from './all';\nconsole.log(x);\n"),
        ("all.ts", "export * from './idle';\nexport const x = 1;\n"),
        ("idle.ts", "export type A = 1;\r\nexport const b = 1;\r\n"),
    ]);
    let idle = "type A = 1;\r\nconst b = 1;\r\n\r\nexport {};\r\n";
    assert_eq!(read(&dir, "idle.ts"), idle);
}

#[test]
fn a_fix_of_one_workspace_leaves_hidden_findings_and_the_others_alone() {
    let lib = "export const used = 1;\nexport const idle = 2;\nexport const spare = 3;\n";
    let index = "import { used } from './lib';\nconsole.log(used);\n";
    let dir = fix_with(
        &["-W", "one"],
        &[
            (
                "package.json",
                r#"{"name":"app","private":true,"workspaces":["one","two"]}"#,
            ),
            (
                "knip.json",
                r#"{"ignoreIssues":{"one/other.ts":["exports"]}}"#,
            ),
            ("one/package.json", r#"{"name":"one","main":"index.ts"}"#),
            (
                "one/index.ts",
                "import { used } from './lib';\nimport { used as other } from './other';\nconsole.log(used, other);\n",
            ),
            ("one/lib.ts", lib),
            ("one/other.ts", lib),
            ("two/package.json", r#"{"name":"two","main":"index.ts"}"#),
            ("two/index.ts", index),
            ("two/lib.ts", lib),
        ],
    );
    assert_eq!(
        read(&dir, "one/lib.ts"),
        "export const used = 1;\nconst idle = 2;\nconst spare = 3;\n"
    );
    assert_eq!(read(&dir, "one/other.ts"), lib);
    assert_eq!(read(&dir, "two/lib.ts"), lib);
}

#[test]
fn a_finding_that_the_configuration_hides_is_not_fixed() {
    let lib = "export const used = 1;\nexport const idle = 2;\n";
    let dir = fix(&[
        ("knip.json", r#"{"ignoreIssues":{"hidden.ts":["exports"]}}"#),
        (
            "index.ts",
            "import { used } from './hidden';\nimport { used as shown } from './shown';\nconsole.log(used, shown);\n",
        ),
        ("hidden.ts", lib),
        ("shown.ts", lib),
    ]);
    assert_eq!(read(&dir, "hidden.ts"), lib);
    assert_eq!(
        read(&dir, "shown.ts"),
        lib.replace("export const idle", "const idle")
    );
}

#[test]
fn an_export_that_another_file_still_names_stays() {
    let lib = "export const used = 1;\nexport const passed = 2;\nexport const old = 3;\nexport const idle = 4;\n";
    let dir = fix(&[
        (
            "index.ts",
            "import { used } from './lib';\nimport './all';\nconsole.log(used);\n",
        ),
        ("all.ts", "export { used, passed as other } from './lib';\n"),
        ("lib.ts", lib),
        (
            "unused.ts",
            "import { old } from './lib';\nconsole.log(old);\n",
        ),
    ]);
    assert_eq!(
        read(&dir, "lib.ts"),
        lib.replace("export const idle", "const idle")
    );
}

#[test]
fn a_list_that_ends_the_statement_above_it_leaves_a_semicolon() {
    let index = "import { u } from './lib';\nconsole.log(u);\n";
    for next in [
        "(() => u)()",
        "[u].map(String)",
        "`t`.trim()",
        "/t/.test('t')",
    ] {
        for list in ["export { a }", "export { a };"] {
            for between in ["\n", "\n// why (\n", " /* why */\n"] {
                let lib = format!("export const u = 1\nconst a = u\n{list}{between}{next}\n");
                let kept = lib.replace(list, ";");
                assert_eq!(fixed(index, &lib), kept, "{lib}");
            }
        }
    }
    let lib = "export const u = 1\nconst a = u;\nexport { a }\n[u].map(String)\n";
    assert_eq!(fixed(index, lib), lib.replace("export { a }\n", ""));
}

#[test]
fn a_type_that_only_its_export_uses_keeps_it_where_unused_names_are_errors() {
    let index = "import { used } from './lib';\nconsole.log(used);\n";
    let lib = "export const used = 1;\nexport type Alone = 1;\nexport function helps() { return 1; }\nconsole.log(helps());\n";
    let strict = fix(&[
        ("tsconfig.json", r#"{"extends":"./base.json"}"#),
        (
            "base.json",
            r#"{"compilerOptions":{"noUnusedLocals":true}}"#,
        ),
        ("index.ts", index),
        ("lib.ts", lib),
    ]);
    assert_eq!(
        read(&strict, "lib.ts"),
        lib.replace("export function", "function")
    );
    let loose = fixed(index, lib);
    assert!(loose.contains("\ntype Alone"), "{loose}");
}

#[test]
fn an_export_that_a_file_that_stays_reaches_through_an_index_stays() {
    let index = "import { used } from './lib';\nconsole.log(used);\n";
    let lib = "export * from './cups';\nexport * as Tea from './tea';\nexport { milk as cream } from './milk';\nexport const used = 1;\n";
    let files = [
        ("index.ts", index),
        ("lib/index.ts", lib),
        (
            "lib/cups.ts",
            "export const cup = 1;\nexport const mug = 2;\n",
        ),
        ("lib/tea.ts", "export const green = 1;\n"),
        (
            "lib/milk.ts",
            "export const milk = 1;\nexport const oat = 2;\n",
        ),
        (
            "checks/lib.checks.ts",
            "import { cream, cup, Tea } from '../lib';\nconsole.log(cream, cup, Tea.green);\n",
        ),
    ];
    let dir = fix(&files);
    assert_eq!(
        read(&dir, "lib/cups.ts"),
        "export const cup = 1;\nconst mug = 2;\n"
    );
    assert_eq!(read(&dir, "lib/tea.ts"), "export const green = 1;\n");
    assert_eq!(
        read(&dir, "lib/milk.ts"),
        "export const milk = 1;\nconst oat = 2;\n"
    );
    assert_eq!(read(&dir, "lib/index.ts"), lib);
}

#[test]
fn a_package_whose_command_a_task_file_runs_stays() {
    let manifest = "{\"name\":\"app\",\"type\":\"module\",\"main\":\"index.ts\",\"devDependencies\":{\"left\":\"1\",\"rimraf\":\"6\",\"sweeper\":\"1\"}}";
    let installed =
        |name: &str, bin: &str| format!("{{\"name\":\"{name}\",\"version\":\"1.0.0\"{bin}}}");
    let files = [
        ("package.json", manifest),
        ("index.ts", "console.log(1);\n"),
        (
            "tasks.yml",
            "tasks:\n  clean: rimraf ./dist\n  sweep: [broom -a]\n  left: rimraf x\n",
        ),
        ("node_modules/left/package.json", &installed("left", "")),
        (
            "node_modules/rimraf/package.json",
            &installed("rimraf", ",\"bin\":\"r.js\""),
        ),
        (
            "node_modules/sweeper/package.json",
            &installed("sweeper", ",\"bin\":{\"broom\":\"b.js\"}"),
        ),
    ];
    let left = read(&fix(&files), "package.json");
    assert!(
        left.contains("rimraf") && left.contains("sweeper"),
        "{left}"
    );
    assert!(!left.contains("\"left\""), "{left}");
}
