use std::path::Path;
use std::process::Command;

fn lint(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        out.status.code(),
        text + &String::from_utf8_lossy(&out.stderr),
    )
}

fn fixed(how: &str, config: &str, file: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".oxlintrc.json"), config).unwrap();
    std::fs::write(dir.path().join(file), text).unwrap();
    drop(lint(dir.path(), &[how]));
    let now = std::fs::read_to_string(dir.path().join(file)).unwrap();
    let (code, said) = lint(dir.path(), &["-A", "all", "-D", "no-debugger"]);
    assert_eq!(code, Some(0), "{now}\n{said}");
    now
}

fn check(how: &str, config: &str, cases: &[(&str, &str, &str)]) {
    for (file, text, want) in cases {
        assert_eq!(fixed(how, config, file, text), *want, "{text}");
    }
}

#[test]
fn the_value_of_a_class_field_stays_out_of_the_comment() {
    check(
        "--fix",
        r#"{"rules": {"typescript/consistent-generic-constructors": "error"}}"#,
        &[
            (
                "a.ts",
                "export class Shop {\n  prices // by name\n    : Map<string, number> = new Map();\n}\n",
                "export class Shop {\n  prices // by name\n     = new Map<string, number>();\n}\n",
            ),
            (
                "a.ts",
                "export const prices // by name\n  : Map<string, number> = new Map();\n",
                "export const prices // by name\n   = new Map<string, number>();\n",
            ),
            (
                "a.ts",
                "export const prices: Map<string, number> = new Map();\n",
                "export const prices = new Map<string, number>();\n",
            ),
        ],
    );
}

#[test]
fn an_imported_name_stays_out_of_the_comment() {
    let tests = "describe('shop', () => { it('sells', () => {}); });\n";
    let config =
        r#"{"plugins": ["vitest"], "rules": {"vitest/prefer-importing-vitest-globals": "error"}}"#;
    for (before, after) in [
        (
            "import {\n  it // one test\n} from 'vitest';\n",
            "import { describe,\n  it // one test\n} from 'vitest';\n",
        ),
        (
            "import {\n  it, // one test\n} from 'vitest';\n",
            "import { describe,\n  it, // one test\n} from 'vitest';\n",
        ),
        (
            "import { it, /* one test */ } from 'vitest';\n",
            "import { describe, it, /* one test */ } from 'vitest';\n",
        ),
        (
            "import { it } from 'vitest';\n",
            "import { it, describe } from 'vitest';\n",
        ),
    ] {
        let (text, want) = (format!("{before}{tests}"), format!("{after}{tests}"));
        check("--fix", config, &[("a.test.js", &text, &want)]);
    }
}

#[test]
fn an_import_starts_on_its_own_line_after_the_fence() {
    check(
        "--fix",
        r#"{"plugins": ["vitest"], "rules": {"vitest/prefer-importing-vitest-globals": "error"}}"#,
        &[(
            "a.astro",
            "---\ndescribe('shop', () => {});\n---\n<p>a</p>\n",
            "---\nimport { describe } from 'vitest';\ndescribe('shop', () => {});\n---\n<p>a</p>\n",
        )],
    );
}

#[test]
fn a_function_type_stays_out_of_the_comment_of_its_member() {
    check(
        "--fix",
        r#"{"rules": {"typescript/prefer-function-type": "error"}}"#,
        &[
            (
                "a.ts",
                "export type Price = {\n  (name: string): number; // in cents\n};\n",
                "export type Price = // in cents\n(name: string) => number;\n",
            ),
            (
                "a.ts",
                "export type Price = { (name: string): number };\n",
                "export type Price = (name: string) => number;\n",
            ),
        ],
    );
}

#[test]
fn sorted_keys_stay_out_of_the_comments() {
    check(
        "--fix-suggestions",
        r#"{"rules": {"sort-keys": "error"}}"#,
        &[
            (
                "a.js",
                "export const a = { c: 1, // three\n  b: 2 };\n",
                "export const a = { c: 1, // three\n  b: 2 };\n",
            ),
            (
                "a.js",
                "export const a = { c: 1, b: 2, // two\n  d: 3 };\n",
                "export const a = { c: 1, b: 2, // two\n  d: 3 };\n",
            ),
            (
                "a.js",
                "export const a = {\n  c: 1, // three\n  b: 2,\n};\n",
                "export const a = {\n  b: 2,\n  c: 1, // three\n};\n",
            ),
            (
                "a.js",
                "export const a = {\n  c: 1, // three\n  b: 2\n};\n",
                "export const a = {\n  b: 2,\n  c: 1, // three\n};\n",
            ),
        ],
    );
}

#[test]
fn the_cause_of_an_error_keeps_its_comment() {
    let text = |cause: &str| {
        format!(
            "export function a() {{\n  try {{\n    b();\n  }} catch (error) {{\n    throw new Error('a', {{ cause{cause} }});\n  }}\n}}\n"
        )
    };
    let commented = text(": error // the text\n.message");
    let method = text("() { // the text\n }");
    check(
        "--fix-suggestions",
        r#"{"categories": {"correctness": "off"}, "rules": {"preserve-caught-error": "error"}}"#,
        &[
            ("a.ts", &commented, &commented),
            ("a.ts", &method, &method),
            ("a.ts", &text(": error.message"), &text(": error")),
        ],
    );
}

#[test]
fn an_index_signature_stays_out_of_the_comments() {
    check(
        "--fix",
        r#"{"rules": {"typescript/consistent-indexed-object-style": ["error", "index-signature"]}}"#,
        &[
            (
                "a.ts",
                "export type A = Record<\n  string, // the name\n  number // in cents\n>;\n",
                "export type A = Record<\n  string, // the name\n  number // in cents\n>;\n",
            ),
            (
                "a.ts",
                "export type A = Record<string // the name\n  , number>;\n",
                "export type A = Record<string // the name\n  , number>;\n",
            ),
            (
                "a.ts",
                "export type A = Record<string, number>;\n",
                "export type A = { [key: string]: number };\n",
            ),
        ],
    );
}

#[test]
fn an_import_without_type_stays_out_of_the_comment() {
    check(
        "--fix",
        r#"{"rules": {"typescript/consistent-type-imports": ["error", {"prefer": "no-type-imports"}]}}"#,
        &[
            (
                "a.ts",
                "import // the shop\n  type { Shop } from './shop';\nexport const a: Shop = 1;\n",
                "import // the shop\n   { Shop } from './shop';\nexport const a: Shop = 1;\n",
            ),
            (
                "a.ts",
                "import type { Shop } from './shop';\nexport const a: Shop = 1;\n",
                "import { Shop } from './shop';\nexport const a: Shop = 1;\n",
            ),
        ],
    );
}

#[test]
fn the_call_of_a_test_stays_out_of_the_comment() {
    for plugin in ["jest", "vitest"] {
        let config = format!(
            r#"{{"plugins": ["{plugin}"], "rules": {{"{plugin}/no-focused-tests": "error"}}}}"#
        );
        check(
            "--fix-suggestions",
            &config,
            &[
                (
                    "a.test.js",
                    "it. // for now\nonly('sells', () => {});\n",
                    "it. // for now\nonly('sells', () => {});\n",
                ),
                (
                    "a.test.js",
                    "it.only('sells', () => {});\n",
                    "it('sells', () => {});\n",
                ),
            ],
        );
    }
}

#[test]
fn a_comment_beside_a_useless_argument_breaks_nothing() {
    check(
        "--fix-suggestions",
        r#"{"plugins": ["unicorn"], "rules": {"unicorn/no-useless-collection-argument": "error"}}"#,
        &[
            (
                "a.js",
                "export const a = new Set(((globalThis.b ?? []) // none\n));\n",
                "export const a = new Set(((globalThis.b ?? []) // none\n));\n",
            ),
            (
                "a.js",
                "export const a = new Set([] // none\n,);\n",
                "export const a = new Set([] // none\n,);\n",
            ),
            (
                "a.js",
                "export const a = new Set(globalThis.b // the ids\n ?? []);\n",
                "export const a = new Set(globalThis.b // the ids\n ?? []);\n",
            ),
            (
                "a.js",
                "export const a = new Set((globalThis.b ?? []));\n",
                "export const a = new Set(globalThis.b);\n",
            ),
        ],
    );
}

#[test]
fn an_import_that_stays_is_not_imported_twice() {
    check(
        "--fix",
        r#"{"plugins": ["import"], "rules": {"import/no-duplicates": "error"}}"#,
        &[
            (
                "a.js",
                "import { b /* the name */ } from './b.js';\nimport c from './b.js';\nexport { b, c };\n",
                "import { b /* the name */ } from './b.js';\nimport c from './b.js';\nexport { b, c };\n",
            ),
            (
                "a.js",
                "import { b } from './b.js';\nimport c from './b.js';\nexport { b, c };\n",
                "import c, { b } from './b.js';\nexport { b, c };\n",
            ),
        ],
    );
}

#[test]
fn a_default_interface_with_a_comment_is_not_half_converted() {
    check(
        "--fix",
        r#"{"rules": {"typescript/consistent-type-definitions": ["error", "type"]}}"#,
        &[
            (
                "a.ts",
                "export default // the shop\ninterface Shop {\n  name: string;\n}\n",
                "export default // the shop\ninterface Shop {\n  name: string;\n}\n",
            ),
            (
                "a.ts",
                "export default interface Shop {\n  name: string;\n}\n",
                "type Shop = {\n  name: string;\n}\nexport default Shop\n",
            ),
        ],
    );
}

#[test]
fn a_modifier_stays_on_the_line_of_its_member() {
    check(
        "--fix-suggestions",
        r#"{"rules": {"typescript/explicit-member-accessibility": "error"}}"#,
        &[
            (
                "a.ts",
                "export class Shop {\n  @a() // the name\n  name() {}\n}\n",
                "export class Shop {\n  @a() // the name\n  name() {}\n}\n",
            ),
            (
                "a.ts",
                "export class Shop {\n  @a() name() {}\n}\n",
                "export class Shop {\n  @a() public name() {}\n}\n",
            ),
        ],
    );
}

#[test]
fn a_spied_function_keeps_what_is_called_on_it() {
    check(
        "--fix-suggestions",
        r#"{"plugins": ["jest"], "rules": {"jest/prefer-spy-on": "error"}}"#,
        &[
            (
                "a.test.js",
                "foo[bar] = jest.fn()./* c */mockReturnValue(1);\n",
                "jest.spyOn(foo, bar).mockImplementation()./* c */mockReturnValue(1);\n",
            ),
            (
                "a.test.js",
                "foo.a = jest.fn(). mockReturnValue(1);\n",
                "jest.spyOn(foo, 'a').mockImplementation(). mockReturnValue(1);\n",
            ),
            (
                "a.test.js",
                "foo.a = jest.fn(() => 1) // c\n  .mockName(\"a\");\n",
                "jest.spyOn(foo, 'a').mockImplementation(() => 1) // c\n  .mockName(\"a\");\n",
            ),
            (
                "a.test.js",
                "foo.a = jest.fn()[\"mockReturnValue\"](1).b;\n",
                "jest.spyOn(foo, 'a').mockImplementation()[\"mockReturnValue\"](1).b;\n",
            ),
            (
                "a.test.js",
                "foo.a = jest.fn()./* c */mockImplementation(b);\n",
                "jest.spyOn(foo, 'a')./* c */mockImplementation(b);\n",
            ),
        ],
    );
}

#[test]
fn a_property_that_is_removed_leaves_the_others_apart() {
    let component = |properties: &str| {
        format!(
            "function Test({{{properties}}}) {{ b(c); return <Test a={{a}} />; }}\nTest({{}});\n"
        )
    };
    let after = |properties: &str| component(properties).replace("a={a}", "");
    for (properties, left) in [
        (" b, a, c ", " b, c "),
        (" b /* d */, a, c ", " b /* d */, c "),
        ("a /* d */, b, c", " /* d */b, c"),
        (" b, a /* d */, c ", " b,  /* d */c "),
        (" b, c, a /* d */, ", " b, c /* d */"),
        ("a // d\n, b, c", " // d\nb, c"),
        ("a, b, c", "b, c"),
        (" b, c, a ", " b, c"),
        (" b, c, a, ", " b, c"),
    ] {
        let config = r#"{"rules": {"oxc/only-used-in-recursion": "error"}}"#;
        let text = component(properties);
        let now = fixed("--fix-dangerously", config, "a.jsx", &text);
        assert_eq!(now, after(left), "{text}");
    }
}

#[test]
fn an_import_that_moves_leaves_the_line_end_to_the_one_before_it() {
    let config = r#"{"plugins": ["import"], "rules": {"import/no-duplicates": "error"}}"#;
    check(
        "--fix",
        config,
        &[
            (
                "a.astro",
                "---\nimport {x} from './foo'; import {y} from './foo';\n---\n<p>{x}{y}</p>\n",
                "---\nimport {x,y} from './foo'; \n---\n<p>{x}{y}</p>\n",
            ),
            (
                "a.js",
                "import {x} from './foo'; import {y} from './foo';\nx(y);\n",
                "import {x,y} from './foo'; \nx(y);\n",
            ),
            (
                "a.js",
                "import {x} from './foo';\nimport {y} from './foo';\nx(y);\n",
                "import {x,y} from './foo';\nx(y);\n",
            ),
        ],
    );
}

#[test]
fn a_type_that_becomes_an_interface_keeps_its_comments() {
    check(
        "--fix-suggestions",
        r#"{"rules": {"typescript/consistent-type-definitions": ["error", "interface"]}}"#,
        &[
            (
                "a.ts",
                "export type Shop = // the shop\n{\n  name: string;\n};\n",
                "export type Shop = // the shop\n{\n  name: string;\n};\n",
            ),
            (
                "a.ts",
                "export type Shop = {\n  name: string; // its name\n};\n",
                "export interface Shop {\n  name: string; // its name\n}\n",
            ),
        ],
    );
}
